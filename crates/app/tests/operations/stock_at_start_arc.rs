//! #7370: a Contour that goes to its next level on an arc, with a level
//! link that lifts. The arc onto the second level runs past the ring, into
//! stock that the first level left. These Contours keep the read over the
//! box of the path, so the first level stays at Top and that arc is shallow.
//! The pin measures the axial engagement of each move.
//! Provenance: original synthetic frame (the block of
//! `stock_at_start_levels` with a square through hole).
//! Gate map: covers app::operation (top_stock::level_stock).

use super::*;

/// A 60 mm square block with a 34 mm square through hole.
fn frame() -> Mesh {
    let ring = |h: f64| [(-h, -h), (h, -h), (h, h), (-h, h)];
    let (o, i) = (ring(30.0), ring(17.0));
    let p = |(x, y): (f64, f64), z: f64| Point3::new(x, y, z);
    let mut f = Vec::new();
    for k in 0..4 {
        let n = (k + 1) % 4;
        for [a, b, c, d] in [
            [p(o[k], 36.0), p(o[n], 36.0), p(i[n], 36.0), p(i[k], 36.0)],
            [p(o[k], 0.0), p(i[k], 0.0), p(i[n], 0.0), p(o[n], 0.0)],
            [p(o[k], 0.0), p(o[n], 0.0), p(o[n], 36.0), p(o[k], 36.0)],
            [p(i[k], 0.0), p(i[k], 36.0), p(i[n], 36.0), p(i[n], 0.0)],
        ] {
            f.push(Triangle::new(a, b, c));
            f.push(Triangle::new(a, c, d));
        }
    }
    Mesh::from_facets(f)
}

/// Stock to leave 2.5, a linear lead of 8 mm in and an arc lead of 4 mm
/// out, entry Plunge, transition Arc, Top 36.5, Bottom 26, stepdown 4, in a
/// band of 16 mm that three rings cleared to Z36.5. With the read along the
/// plan the arc onto Z28.5 cuts 7.665 mm.
#[test]
fn an_arc_transition_that_lifts_cuts_no_deeper_than_the_stepdown() {
    for level in [Link::Retract, Link::Clearance] {
        let world = new_world();
        let mut history = History::default();
        history.execute(&world, ImportModel::from_mesh("part", frame()));
        let wide = StockShape::Box { dx: 110.0, dy: 110.0, dz: 47.0 };
        history.execute(&world, SetStock::new(&world, wide, Location::default()).expect("stock"));
        history.execute(&world, AddTool::new(&world, TOOL, catalog_tool(TOOL)).expect("tool"));
        let source = pocket_source(&world);
        let face = OpParams::Face {
            floor_stock: 0.0, holes: Default::default(), blend_turns: false, blend_radius: None, tilt: None,
            stepover: 4.0, clearance_z: Height::fixed(60.0), cut_z: Height::fixed(36.5), top_z: None, stepdown: None,
            feed: 1200.0, plunge_feed: 300.0, climb: true, picks: Default::default(),
        };
        let mut stock = Heights::new(110);
        stock.cut(&run(&world, &mut history, "FacePart", SrcRef::Entity("part".into()), face));
        for (name, leave) in [("R0", 0.0), ("R1", 4.5), ("R2", 10.0)] {
            let mut p = contour();
            if let OpParams::Contour { top_z, bottom_z, stepdown, stock_to_leave, side, .. } = &mut p {
                (*top_z, *bottom_z, *stepdown, *stock_to_leave, *side) = (Height::fixed(47.0), Height::fixed(36.5), 20.0, leave, Side::Outside);
            }
            stock.cut(&run(&world, &mut history, name, source.clone(), p));
        }
        let mut p = contour();
        if let OpParams::Contour { top_z, bottom_z, stepdown, stock_to_leave, side, lead, links, climb, .. } = &mut p {
            (*top_z, *bottom_z, *stepdown) = (Height::fixed(36.5), Height::fixed(26.0), 4.0);
            (*stock_to_leave, *side, *climb, *lead) = (2.5, Side::Outside, false, Lead::Linear { length: 8.0 });
            (links.level, links.transition) = (level, Some(Entry3D::Arc));
            links.approach.lead_out = Some(Lead::Arc { radius: 4.0 });
        }
        let path = run(&world, &mut history, "X", source, p);
        let depths = stock.cut(&path);
        for (k, (m, depth)) in path.moves.iter().zip(&depths).enumerate() {
            let allowed = if m.kind == MoveKind::Rapid { 0.0 } else { 4.0 + 1e-6 };
            assert!(*depth <= allowed, "{level:?}: move {k} of {} cuts {depth:.3} mm deep: {m:?}", path.moves.len());
        }
        assert_eq!(levels(&path), vec![36.5, 32.5, 28.5, 26.0], "{level:?}: {:?}", path.notes);
        let deepest = depths.iter().copied().fold(0.0, f64::max);
        assert!(deepest > 3.9, "{level:?}: a level cuts the whole stepdown: {deepest}");
    }
}

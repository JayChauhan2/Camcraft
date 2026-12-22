//! #7370: a lower level read does not make the level link Auto stay down.
//! With one lead-out at the bottom only, the tool leaves the ring through
//! stock that no level cut. The pin measures the axial engagement of each
//! move on its own height grid.
//! Provenance: original synthetic boss (the fixture of `stock_at_start_lead`).
//! Gate map: covers app::operation (generate, top_stock::level_stock),
//! motion::machining2d (contour_stay_default).

use super::*;

const N: usize = 200;

/// The stock 100 x 100 x 47 as one height for each 0.5 mm cell.
struct Heights(Vec<f64>);

impl Heights {
    /// Cuts `path` with the R3 tool. The deepest axial engagement of each move.
    fn cut(&mut self, path: &ClPath) -> Vec<f64> {
        path.moves.iter().map(|m| {
            m.segments3(0.01).into_iter().map(|(a, b)| self.chord(a, b)).fold(0.0, f64::max)
        }).collect()
    }

    fn chord(&mut self, a: Point3, b: Point3) -> f64 {
        let steps = ((b.x - a.x).hypot(b.y - a.y).max((b.z - a.z).abs()) / 0.25).ceil().max(1.0) as usize;
        let cell = |v: f64| (((v + 50.0) / 0.5).floor().max(0.0) as usize).min(N);
        let mut deepest = 0.0_f64;
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let (x, y, z) = (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t);
            for iy in cell(y - 3.0)..(cell(y + 3.0) + 1).min(N) {
                for ix in cell(x - 3.0)..(cell(x + 3.0) + 1).min(N) {
                    let (cx, cy) = (-49.75 + ix as f64 * 0.5, -49.75 + iy as f64 * 0.5);
                    let h = &mut self.0[iy * N + ix];
                    if (cx - x).hypot(cy - y) <= 3.0 && *h > z {
                        deepest = deepest.max(*h - z);
                        *h = z;
                    }
                }
            }
        }
        deepest
    }
}

/// A round boss, faced to Z36.5, with a band of 5 mm past the ring cleared
/// to Z36.5. The ring then cuts to Z26 with a stepdown of 4 mm, an 8 mm lead
/// and a ramp. Its levels start under Top, and no move cuts deeper than the
/// stepdown. The box of the path holds stock at Z47, 21 mm over the bottom:
/// more than the 15 mm of flute, so Auto lifts between the levels.
#[test]
fn a_lower_level_read_does_not_make_auto_stay_down() {
    let world = new_world();
    let mut history = History::default();
    history.execute(&world, ImportModel::from_mesh("part", round_boss()));
    let wide = StockShape::Box { dx: 100.0, dy: 100.0, dz: 47.0 };
    history.execute(&world, SetStock::new(&world, wide, Location::default()).expect("stock"));
    history.execute(&world, AddTool::new(&world, TOOL, catalog_tool(TOOL)).expect("tool"));
    assert_eq!(catalog_tool(TOOL).flute_len, 15.0);
    let source = pocket_source(&world);
    let face = OpParams::Face {
        floor_stock: 0.0, holes: Default::default(), blend_turns: false, blend_radius: None, tilt: None,
        stepover: 4.0, clearance_z: Height::fixed(60.0), cut_z: Height::fixed(36.5), top_z: None, stepdown: None,
        feed: 1200.0, plunge_feed: 300.0, climb: true, picks: Default::default(),
    };
    let ring = |leave: f64, shape: Lead, level: Link, ent: Entry3D, (top, bottom, step): (f64, f64, f64)| {
        let mut p = ring_params(leave, shape, level);
        if let OpParams::Contour { top_z, bottom_z, stepdown, entry, .. } = &mut p {
            (*top_z, *bottom_z, *stepdown, *entry) = (Height::fixed(top), Height::fixed(bottom), step, ent);
        }
        p
    };
    let clear = |leave: f64| ring(leave, Lead::None, Link::Clearance, Entry3D::Plunge, (47.0, 36.5, 20.0));
    let mut stock = Heights(vec![47.0; N * N]);
    stock.cut(&run(&world, &mut history, "FacePart", SrcRef::Entity("part".into()), face));
    stock.cut(&run(&world, &mut history, "Clear", source.clone(), clear(0.0)));
    stock.cut(&run(&world, &mut history, "Clear5", source.clone(), clear(5.0)));
    let lead = Lead::Linear { length: 8.0 };
    let path = run(&world, &mut history, "Lead", source, ring(0.0, lead, Link::Auto, Entry3D::Ramp, (36.5, 26.0, 4.0)));
    assert_eq!(levels(&path), vec![32.5, 28.5, 26.0], "no level at Top: {:?}", path.notes);
    let depths = stock.cut(&path);
    for (k, (m, depth)) in path.moves.iter().zip(&depths).enumerate() {
        let allowed = if m.kind == MoveKind::Feed { 4.0 + 1e-6 } else { 0.0 };
        assert!(*depth <= allowed, "move {k} of {} cuts {depth:.3} mm deep: {m:?}", path.moves.len());
    }
    let deepest = depths.iter().copied().fold(0.0, f64::max);
    assert!(deepest > 3.9, "the first level cuts the whole stepdown: {deepest}");
}

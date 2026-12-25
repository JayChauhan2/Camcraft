//! #9020: the Bore's R plane ("R plane (feed starts here)") and Retract Z.
//! The rapid down to each hole stops at R and the feed starts there, for
//! Rings and for Helical. A lower ring level re-enters over the floor
//! above as before. The holes link at the retract plane; the path starts
//! and ends at clearance. An R plane under a hole's top, or above the
//! plane that the holes link at, is refused by name.
//!
//! Provenance: our own tests over the kernel's R-plane law, which is the
//! drill cycle's R plane as RS-274 / ISO 6983 canned cycles state it (rapid
//! to R, feed from R; G99 returns to R between holes, G98 to the initial
//! plane); #1212 is the same law for the thread mill. No vendor material
//! consulted.
//!
//! Gate map: covers camcraft_motion::machining2d (bore, bore_helix, levels).

use camcraft_motion::cl::{MoveKind, Toolpath};
use camcraft_motion::entry::Entry3D;
use camcraft_motion::geo2d::Point2;
use camcraft_motion::geometry::Point3;
use camcraft_motion::links::Links;
use camcraft_motion::machining2d::{BoreHole, BoreParams, BoreStrategy, bore};

const TOP: f64 = 0.0;
const CLEAR: f64 = 25.0;
const A: Point2 = Point2 { x: -30.0, y: 0.0 };
const B: Point2 = Point2 { x: 30.0, y: 0.0 };

fn hole(xy: Point2, radius: f64) -> BoreHole {
    BoreHole { xy, radius, top_z: TOP, floor_z: -4.0, through: false, stepped: false }
}

/// Two Ø16 holes 60 mm apart, away from the start at the origin, a Ø6 flat end mill, 2 mm per level.
fn rings(r_z: Option<f64>, retract_z: Option<f64>) -> BoreParams {
    BoreParams {
        holes: vec![hole(A, 8.0), hole(B, 8.0)],
        r_z,
        tool_diameter: 6.0,
        corner_radius: 0.0,
        stock_to_leave: 0.0,
        stepdown: 2.0,
        through_allowance: 1.0,
        clearance_z: CLEAR,
        retract_z,
        feed: 800.0,
        plunge_feed: 200.0,
        climb: true,
        tolerance: 0.01,
        entry: Entry3D::Plunge,
        helix_radius: 0.0,
        strategy: BoreStrategy::Rings,
        links: Links::PLANAR,
    }
}

/// The same holes at Ø11, one helix each at 1 mm per turn.
fn helical(r_z: Option<f64>, retract_z: Option<f64>) -> BoreParams {
    BoreParams {
        holes: vec![hole(A, 5.5), hole(B, 5.5)],
        stepdown: 1.0,
        strategy: BoreStrategy::Helical { spring_pass: false },
        ..rings(r_z, retract_z)
    }
}

/// Where each feed starts after a rapid: the end of the rapid descent.
fn entries(path: &Toolpath) -> Vec<Point3> {
    path.moves
        .windows(2)
        .filter(|w| w[0].kind == MoveKind::Rapid && w[1].kind != MoveKind::Rapid)
        .map(|w| w[1].from)
        .collect()
}

/// The Z where the first feed into the hole at `xy` starts.
fn first_entry_z(path: &Toolpath, xy: Point2) -> f64 {
    entries(path)
        .into_iter()
        .find(|e| (e.x - xy.x).hypot(e.y - xy.y) < 8.0)
        .map_or(f64::NAN, |e| e.z)
}

/// The Z of each rapid that crosses from one hole to the other.
fn crossings(path: &Toolpath) -> Vec<(f64, f64)> {
    path.moves
        .iter()
        .filter(|m| m.kind == MoveKind::Rapid && (m.to.x - m.from.x).abs() > 10.0)
        .map(|m| (m.from.z, m.to.z))
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn the_rings_rapid_stops_at_the_r_plane_and_the_feed_starts_there() {
    for r in [TOP, 1.0, 10.0] {
        let path = bore(&rings(Some(r), None)).expect("bores");
        for xy in [A, B] {
            let z = first_entry_z(&path, xy);
            assert!(close(z, r), "R {r}: the first feed at ({}, {}) starts at z {z}", xy.x, xy.y);
        }
        // No feed starts in the air over the material at any other height.
        let over: Vec<f64> = entries(&path).iter().map(|e| e.z).filter(|&z| z > TOP + 1e-9).collect();
        assert!(over.iter().all(|&z| close(z, r)), "R {r}: feeds start over the top at {over:?}");
    }
    // Without an R plane, the feed starts at the plunge height over the top.
    let legacy = bore(&rings(None, None)).expect("bores");
    assert!(close(first_entry_z(&legacy, A), TOP + 2.0));
}

#[test]
fn a_lower_ring_level_re_enters_as_before() {
    let below = |p: &Toolpath| -> Vec<Point3> { entries(p).into_iter().filter(|e| e.z <= TOP + 1e-9).collect() };
    let legacy = below(&bore(&rings(None, None)).expect("bores"));
    assert!(!legacy.is_empty(), "the lower levels re-enter over the floor above");
    // R over the top, so the first level's entry is not one of these.
    for r in [1.0, 10.0] {
        assert_eq!(below(&bore(&rings(Some(r), None)).expect("bores")), legacy, "R {r}");
    }
}

#[test]
fn the_rings_link_the_holes_at_retract_z_and_end_at_clearance() {
    let path = bore(&rings(Some(5.0), Some(10.0))).expect("bores");
    let cross = crossings(&path);
    // The first traverse from the start, then the cross from A to B.
    assert_eq!(cross.len(), 2, "{cross:?}");
    assert!(close(cross[0].0, CLEAR) && close(cross[0].1, CLEAR), "the path starts at clearance: {cross:?}");
    assert!(close(cross[1].0, 10.0) && close(cross[1].1, 10.0), "the holes link at Retract Z: {cross:?}");
    let last = path.moves.last().expect("moves").to;
    assert!(close(last.z, CLEAR), "the path ends at clearance: {last:?}");
    // The feed starts at R in both holes.
    assert!(close(first_entry_z(&path, A), 5.0) && close(first_entry_z(&path, B), 5.0));
    // Without a retract plane the holes link at clearance, as before.
    let legacy = crossings(&bore(&rings(Some(5.0), None)).expect("bores"));
    assert!(legacy.iter().all(|&(a, b)| close(a, CLEAR) && close(b, CLEAR)), "{legacy:?}");
}

#[test]
fn the_helix_starts_at_the_r_plane_and_the_holes_link_at_retract_z() {
    let path = bore(&helical(Some(6.0), Some(8.0))).expect("bores");
    for xy in [A, B] {
        let z = first_entry_z(&path, xy);
        assert!(close(z, 6.0), "the helix at ({}, {}) starts at z {z}", xy.x, xy.y);
    }
    let cross = crossings(&path);
    assert_eq!(cross.len(), 2, "{cross:?}");
    assert!(close(cross[0].1, CLEAR), "the path starts at clearance: {cross:?}");
    assert!(close(cross[1].0, 8.0) && close(cross[1].1, 8.0), "the holes link at Retract Z: {cross:?}");
    assert!(close(path.moves.last().expect("moves").to.z, CLEAR), "the path ends at clearance");
    // Without an R plane, the helix starts at the plunge height over the top.
    let legacy = bore(&helical(None, Some(8.0))).expect("bores");
    assert!(close(first_entry_z(&legacy, A), TOP + 2.0));
}

#[test]
fn an_r_plane_under_a_hole_top_or_over_the_link_plane_is_refused_by_name() {
    let msg = |p: BoreParams| bore(&p).err().map(|e| e.to_string()).unwrap_or_default();
    for p in [rings(Some(-1.0), None), helical(Some(-1.0), None)] {
        let low = msg(p);
        assert!(low.contains("the R plane at z -1 is below the top of the hole at (-30, 0) at z 0"), "{low}");
    }
    let over_retract = msg(rings(Some(12.0), Some(10.0)));
    assert!(over_retract.contains("the R plane at z 12 stands above the 10 mm plane the holes link at"), "{over_retract}");
    let over_clear = msg(helical(Some(30.0), None));
    assert!(over_clear.contains("the R plane at z 30 stands above the 25 mm plane the holes link at"), "{over_clear}");
    // R on the link plane is in the air over every hole.
    assert!(bore(&rings(Some(10.0), Some(10.0))).is_ok());
}

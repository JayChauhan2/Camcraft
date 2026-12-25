//! #9020: the Bore's "R plane (feed starts here)" (`top_z`) and Retract Z
//! change the generated program. The rapid down to each hole stops at R
//! and the feed starts there, for Rings and for Helical; with Retract Z
//! set, the tool moves between the holes at Retract Z, not at Clearance
//! Z. A fixed R plane under a hole's top is refused by name when the
//! operation is made, and any R plane under a hole's top when it is
//! generated. A fresh Bore puts its R plane a clear gap over the model
//! top, as a fresh Drill does (#5613).
//!
//! Provenance: our own tests over the drill cycle's R plane as RS-274 /
//! ISO 6983 canned cycles state it (rapid to R, feed from R); #1212 is the
//! same law for the thread mill. No vendor material consulted.
//!
//! Gate map: covers app::operation (generate, the Bore arm; kinds, the
//! Bore seed; the command doors' named refusal), motion::machining2d
//! (bore, bore_helix).

use flecs_ecs::prelude::World;

use camcraft_app::cl::{MoveKind, Toolpath};
use camcraft_app::commands::{AddTool, CreateOperation, History, SetStock};
use camcraft_app::drilling::Hole;
use camcraft_app::geo2d::Point2;
use camcraft_app::machining2d::BoreStrategy;
use camcraft_app::operation::{self, Height, HeightReference, OpParams, OpType, SrcRef, seed_params};
use camcraft_app::schema::{Location, Operation};
use camcraft_app::stock::StockShape;
use camcraft_app::tools::catalog;
use camcraft_app::world::new_world;

const TOP: f64 = 20.0;
const CLEAR: f64 = 40.0;
const A: Point2 = Point2 { x: 15.0, y: 15.0 };
const B: Point2 = Point2 { x: 45.0, y: 45.0 };

/// A solid 60 x 60 x 20 block and an 8 mm end mill.
fn world() -> World {
    let world = new_world();
    let mut h = History::default();
    h.execute(&world, SetStock::new(&world, StockShape::Box { dx: 60.0, dy: 60.0, dz: TOP }, Location::default()).expect("stock"));
    let t = catalog().into_iter().find(|(n, _)| *n == "EM-0800-4FL").map(|(_, t)| t).expect("catalog entry");
    h.execute(&world, AddTool::new(&world, "EM", t).expect("tool"));
    world
}

fn hole(xy: Point2, radius: f64) -> Hole {
    Hole { xy, radius, entry_z: TOP, floor_z: 10.0, through: false, stepped: false }
}

/// A Bore of two Ø20 holes with the R plane at `r` and Retract Z `retract`.
fn bore(r: f64, retract: Option<f64>) -> OpParams {
    OpParams::Bore {
        entry: camcraft_app::machining3d::Entry3D::Plunge,
        pass_start: camcraft_app::machining2d::PassStart::Auto,
        break_through: None,
        strategy: BoreStrategy::Rings,
        links: camcraft_app::links::Links::PLANAR,
        clearance_z: Height::fixed(CLEAR),
        retract_z: retract.map(Height::fixed),
        top_z: Height::fixed(r),
        bottom_z: None,
        stock_to_leave: 0.0,
        stepdown: 5.0,
        feed: 500.0,
        plunge_feed: 150.0,
        climb: true,
        tolerance: 0.01,
        holes: vec![hole(A, 10.0), hole(B, 10.0)],
        picks: Default::default(),
    }
}

/// [`bore`] as one helix per Ø14 hole, 4 mm per turn.
fn helical(r: f64, retract: Option<f64>) -> OpParams {
    let mut p = bore(r, retract);
    if let OpParams::Bore { strategy, holes, stepdown, .. } = &mut p {
        *strategy = BoreStrategy::Helical { spring_pass: false };
        *holes = vec![hole(A, 7.0), hole(B, 7.0)];
        *stepdown = 4.0;
    }
    p
}

fn generate(world: &World, params: OpParams) -> Result<Toolpath, String> {
    let op = Operation {
        tool: "EM".into(),
        src: SrcRef::Stock,
        params,
        stamp: None,
        setup: None,
        area: Default::default(),
        coolant: Default::default(),
        after: Default::default(),
        suppressed: false,
        spindle_rpm: None,
    };
    operation::generate(world, &op, "B").map(|(p, _)| p).map_err(|e| e.to_string())
}

/// The Z where the first feed into the hole at `xy` starts: the end of
/// the rapid descent in front of it.
fn first_feed_z(path: &Toolpath, xy: Point2) -> f64 {
    path.moves
        .windows(2)
        .find(|w| w[0].kind == MoveKind::Rapid && w[1].kind != MoveKind::Rapid && (w[1].from.x - xy.x).hypot(w[1].from.y - xy.y) < 10.0)
        .map_or(f64::NAN, |w| w[1].from.z)
}

/// The Z of the rapid that crosses from hole A to hole B.
fn cross_z(path: &Toolpath) -> (f64, f64) {
    path.moves
        .iter()
        .find(|m| m.kind == MoveKind::Rapid && (m.from.x - A.x).abs() < 10.0 && (m.to.x - B.x).abs() < 10.0)
        .map_or((f64::NAN, f64::NAN), |m| (m.from.z, m.to.z))
}

#[test]
fn the_r_plane_moves_the_start_of_the_feed() {
    let world = world();
    for (name, op) in [("Rings", bore as fn(f64, Option<f64>) -> OpParams), ("Helical", helical)] {
        for r in [TOP, 30.0] {
            let path = generate(&world, op(r, None)).unwrap_or_else(|e| panic!("{name} R {r}: {e}"));
            for xy in [A, B] {
                assert_eq!(first_feed_z(&path, xy), r, "{name} R {r}: the feed into ({}, {}) starts at R", xy.x, xy.y);
            }
        }
    }
}

#[test]
fn retract_z_moves_the_tool_between_the_holes() {
    let world = world();
    for (name, op) in [("Rings", bore as fn(f64, Option<f64>) -> OpParams), ("Helical", helical)] {
        let path = generate(&world, op(25.0, Some(30.0))).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(cross_z(&path), (30.0, 30.0), "{name}: the holes link at Retract Z");
        assert_eq!(path.moves.last().map(|m| m.to.z), Some(CLEAR), "{name}: the path ends at clearance");
        let none = generate(&world, op(25.0, None)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(cross_z(&none), (CLEAR, CLEAR), "{name}: without Retract Z the holes link at clearance");
    }
}

#[test]
fn an_r_plane_under_a_hole_top_is_refused_by_name() {
    let world = world();
    let want = "the R plane at z 19 is below the top of the hole at (15, 15) at z 20";
    let made = CreateOperation::new(&world, "B", "EM", SrcRef::Stock, bore(19.0, None)).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(made.contains(want), "the door: {made}");
    let generated = generate(&world, helical(19.0, None)).err().unwrap_or_default();
    assert!(generated.contains(want), "the kernel: {generated}");
    let over = generate(&world, bore(35.0, Some(30.0))).err().unwrap_or_default();
    assert!(over.contains("the R plane at z 35 stands above the 30 mm plane the holes link at"), "{over}");
}

#[test]
fn a_fresh_bore_puts_its_r_plane_a_clear_gap_over_the_model_top() {
    let gap = Height::of(HeightReference::TopOfModel, camcraft_app::drilling::DEFAULT_R_CLEARANCE);
    let OpParams::Bore { top_z, .. } = seed_params(OpType::Bore.ordinal()) else { panic!("the Bore row is a Bore") };
    assert_eq!(top_z, gap);
}

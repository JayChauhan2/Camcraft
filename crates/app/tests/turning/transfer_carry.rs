//! #4599 part c: the carry of the kept piece. When setup Sub receives the part from setup Main
//! through a Transfer operation, Sub's stock is the piece the part-off keeps: the stage-1 field
//! cut at the kerf plane, turned over X into Sub and moved so that the gripped end stands the
//! grip length below the top of the jaws of the chuck bound to Sub. The pick-off Z is the
//! sub-spindle's machine Z (judged against its travel, b2); it does not place the piece. The bar remnant
//! stays in Main. Each case the carry cannot hold is refused by name, and a stage-2 operation
//! generates against the kept piece.
//!
//! Expected values come from the inputs and closed form (frame worked by hand in
//! docs/decisions/4599-sub-spindle.md section 9):
//! - the stock is a 32-side bar of radius 6 from z -16 to 28 (Main);
//! - the 3 mm blade parts at the plane z -10 with no back stock, so the kerf is z -13..-10 and
//!   the flank on the kept side is z -10; the kept piece is z -10..28, 38 mm long;
//! - the chuck face of Sub is at z 0 and the generic three-jaw chuck's jaws stand 30 mm high;
//!   a grip of 20 puts the gripped end (Main z 28) at Sub z 30 - 20 = 10, so the turn over X is
//!   z' = 38 - z, y' = -y, and the kept piece is Sub z 10..48;
//! - the volume of the kept piece is the 32-gon area (32 / 2) * 6^2 * sin(2 pi / 32) =
//!   112.372 mm^2 times 38 mm = 4270.1 mm^3. The field is read on a 0.5 mm sample grid, and the
//!   cut layer can take up to one cell at the kerf face, so the stated tolerance is 3 %.
//!
//! Gate map (#4599): covers camcraft_app::transfer_carry (the hand-over, the kept piece, the
//! remnant, the generation stock), camcraft_app::stock_sim (the carry entry), camcraft_app::rest
//! (the carry refusal), camcraft_app::operation (the stage-2 job stock).
//! Lane shape: all tests here run in seconds.

use flecs_ecs::prelude::*;

use camcraft_app::accessory::Accessory;
use camcraft_app::commands::{
    AccessoryPlacement, ActivateSetup, AlignPartToSetup, CreateOperation, CreateSetup, GenerateOperation, History,
    ImportModel, InsertAccessory, LoadMachine, SetSetupSpindle, SetSetupWorkOffset, SetStock,
};
use camcraft_app::geometry::Point3;
use camcraft_app::machine::Machine;
use camcraft_app::model;
use camcraft_app::operation::{Height, OpParams, OpStatus, PartOffCut, SrcRef, TransferOp};
use camcraft_app::schema::Location;

use super::turning_transfer::{add_tool, rod_mesh, sub_lathe};

const BLADE: &str = "GT-0300";
pub(super) const INSERT: &str = "TN-1600-0R8";
const NOSE: f64 = 0.8;
const MILL: &str = "EM-0600-4FL";

/// The parting plane: the kerf flank on the kept side (no back stock).
const PLANE: f64 = -10.0;
/// The far end of the Main stock: z -16 + 44.
const FAR_END: f64 = 28.0;
/// The sub-spindle's machine Z at the pick-off (inside its travel; it does not place the piece).
const PICKOFF: f64 = 25.0;
const GRIP: f64 = 20.0;
/// The jaw height of the generic three-jaw chuck (`accessory::chuck::generic`), from its face.
const JAW_TOP: f64 = 30.0;
/// The gripped end in Sub, from the chuck face at z 0: the grip length below the jaws' top.
const END_B: f64 = JAW_TOP - GRIP;
/// The kept length: the plane to the far end.
const KEPT: f64 = FAR_END - PLANE;
/// The Sub z of the kept piece's parted face.
const TOP_B: f64 = END_B + KEPT;
/// The top of the part in Sub: Main z -9 turned over.
const PART_TOP_B: f64 = END_B + FAR_END + 9.0;

/// The turn over X that puts Main's far end at Sub z `end`.
fn flip_at(end: f64) -> Location {
    Location { pos: Point3::new(0.0, 0.0, end + FAR_END), rot: [1.0, 0.0, 0.0, 0.0] }
}

fn cut() -> PartOffCut {
    let part = OpParams::Part {
        tolerance: 0.05,
        clearance_z: Height::fixed(20.0),
        top_z: Height::fixed(FAR_END),
        bottom_z: Height::fixed(PLANE),
        stepdown: 0.5,
        feed: 150.0,
        plunge_feed: 60.0,
        bar_load: false,
        bar_advance: 0.0,
        bar_unload: false,
        bar_transfer: false,
        inspect_tol: 0.0,
        kerf: Default::default(),
        picks: Default::default(),
    };
    PartOffCut::from_part(&part).expect("the Part params carry a cut")
}

pub(super) fn transfer() -> TransferOp {
    TransferOp {
        to_setup: "Sub".to_owned(),
        sync_rpm: 800.0,
        phase_deg: Some(0.0),
        pickoff_z: PICKOFF,
        grip_length: GRIP,
        withdraw_z: 450.0,
        seat_check: false,
        sever_check: false,
        unload: false,
        part_off: Some(cut()),
    }
}

/// A three-jaw chuck closed on the 12 mm bar, its face at z 0 on the Sub spindle line.
pub(super) fn sub_chuck() -> Accessory {
    match camcraft_app::accessory::chuck::generic("three_jaw_chuck") {
        Some(Accessory::ThreeJawChuck(c)) => Accessory::ThreeJawChuck(camcraft_app::accessory::JawChuck { grip_diameter: 12.0, ..c }),
        other => panic!("the generic three-jaw chuck: {other:?}"),
    }
}

/// The two-stage document of part c on `machine`: the bar stock in Main, the part r 6 from
/// z -9 to 28, setup Sub on the sub-spindle holding the part turned over with its far end at
/// Sub z `END_B`, and (when `chuck`) the three-jaw chuck bound to Sub. Main is active.
pub(super) fn carry_world(chuck: bool, machine: Machine) -> (World, History) {
    let world = camcraft_app::world::new_world();
    let mut h = History::default();
    h.execute(
        &world,
        SetStock::new(
            &world,
            camcraft_app::stock::StockShape::Cylinder { diameter: 12.0, height: 44.0 },
            Location { pos: Point3::new(0.0, 0.0, -16.0), ..Location::default() },
        )
        .expect("bar stock"),
    );
    h.execute(&world, LoadMachine::new(&world, "sub.mch".into(), Some(machine)).expect("machine"));
    h.execute(
        &world,
        camcraft_app::commands::SelectPost::new(&world, camcraft_app::schema::PostRef::Named("Fanuc Lathe".into()))
            .expect("lathe post"),
    );
    for tool in [BLADE, INSERT, MILL] {
        add_tool(&world, &mut h, tool);
    }
    h.execute(&world, ImportModel::from_mesh("part", rod_mesh(-9.0, FAR_END)));
    h.execute(&world, CreateSetup::new(&world, Some("Main"), None).expect("setup 1"));
    h.execute(&world, CreateSetup::new(&world, Some("Sub"), None).expect("setup 2"));
    h.execute(&world, SetSetupSpindle::new(&world, "Main", Some("main".into())).expect("main spindle"));
    h.execute(&world, SetSetupSpindle::new(&world, "Sub", Some("sub".into())).expect("sub spindle"));
    // Stage 2 has its own part zero: work offset 2 (G55).
    h.execute(&world, SetSetupWorkOffset::new(&world, "Sub", Some(1)).expect("G55"));
    h.execute(&world, AlignPartToSetup::new(&world, "Sub", Some(flip_at(END_B))).expect("turned over"));
    if chuck {
        let place = InsertAccessory::new(&world, &sub_chuck(), Some("Sub"), AccessoryPlacement::At(Location::default()))
            .expect("the sub chuck");
        h.execute(&world, place);
    }
    h.execute(&world, ActivateSetup::new(&world, Some("Main")).expect("activate"));
    (world, h)
}

/// The transfer T1 in Main, generated.
pub(super) fn hand_over(world: &World, h: &mut History, t: TransferOp) {
    h.execute(world, CreateOperation::new(world, "T1", BLADE, SrcRef::Entity("part".into()), OpParams::Transfer(t)).expect("T1"));
    h.execute(world, GenerateOperation::new(world, "T1").expect("T1 generates"));
}

fn facing() -> OpParams {
    OpParams::Facing {
        tolerance: 0.05,
        clearance_z: Height::fixed(60.0),
        top_z: Height::fixed(50.0),
        bottom_z: Height::fixed(PART_TOP_B),
        stepdown: 0.5,
        feed: 150.0,
        plunge_feed: 80.0,
        picks: Default::default(),
    }
}

/// The Facing F1 in Sub: `Ok` when it generates, else the refusal.
pub(super) fn face_in_sub(world: &World, h: &mut History) -> Result<(), String> {
    h.execute(world, ActivateSetup::new(world, Some("Sub")).expect("activate Sub"));
    h.execute(world, CreateOperation::new(world, "F1", INSERT, SrcRef::Entity("part".into()), facing()).expect("F1"));
    let generate = GenerateOperation::new(world, "F1").map_err(|e| e.to_string())?;
    h.execute(world, generate);
    Ok(())
}

/// The base document with T1 generated.
fn handed() -> (World, History) {
    let (world, mut h) = carry_world(true, sub_lathe());
    hand_over(&world, &mut h, transfer());
    (world, h)
}

/// The refusal of F1 in a document made by `make`.
fn refused(make: impl FnOnce() -> (World, History)) -> String {
    let (world, mut h) = make();
    match face_in_sub(&world, &mut h) {
        Ok(()) => "<generated>".to_owned(),
        Err(e) => e,
    }
}

#[test]
fn the_kept_piece_is_turned_over_with_its_end_the_grip_below_the_jaw_top() {
    let (world, _h) = handed();
    let got = camcraft_app::transfer_carry::carried_stock(&world, "Sub").expect("Sub receives the kept piece");
    let (lo, hi) = got.handover.kept_box();
    let near = |a: Point3, b: Point3| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && (a.z - b.z).abs() < 1e-9;
    assert!(near(lo, Point3::new(-6.0, -6.0, END_B)) && near(hi, Point3::new(6.0, 6.0, TOP_B)), "{lo:?} {hi:?}");
    assert!((got.handover.gripped_end() - END_B).abs() < 1e-9);
    assert!((got.handover.kept_len() - KEPT).abs() < 1e-9);
    let d = |x: f64, y: f64, z: f64| got.kept.distance(Point3::new(x, y, z));
    // Inside: on the axis near both ends, and off the axis inside the 32-gon (inradius 5.97).
    for (x, y, z) in [(0.0, 0.0, END_B + 1.0), (0.0, 0.0, TOP_B - 1.0), (5.5, 0.0, 24.0), (0.0, -5.5, 24.0)] {
        assert!(d(x, y, z) < 0.0, "material at ({x}, {y}, {z}): {}", d(x, y, z));
    }
    // Outside: below the gripped end, above the parted face, past the bar's radius.
    for (x, y, z) in [(0.0, 0.0, END_B - 0.5), (0.0, 0.0, TOP_B + 1.0), (6.5, 0.0, 24.0), (0.0, 0.0, TOP_B + 4.5)] {
        assert!(d(x, y, z) > 0.0, "air at ({x}, {y}, {z}): {}", d(x, y, z));
    }
    // The volume, by hand: the 32-gon prism, 38 mm long.
    let area = 16.0 * 36.0 * (std::f64::consts::TAU / 32.0).sin();
    let want = area * KEPT;
    let step = 0.5;
    let mut inside = 0usize;
    for i in 0..26 {
        for j in 0..26 {
            for k in 0..80 {
                let p = |n: usize, o: f64| o + (n as f64 + 0.5) * step;
                if d(p(i, -6.5), p(j, -6.5), p(k, END_B - 0.5)) < 0.0 {
                    inside += 1;
                }
            }
        }
    }
    let vol = inside as f64 * step * step * step;
    assert!((vol - want).abs() <= 0.03 * want, "volume {vol:.1} mm^3, by hand {want:.1} mm^3");
}

#[test]
fn only_the_kept_piece_moves_the_remnant_stays_in_the_main_spindle() {
    let (world, _h) = handed();
    let got = camcraft_app::transfer_carry::carried_stock(&world, "Sub").expect("Sub receives the kept piece");
    let d = |z: f64| got.remnant.distance(Point3::new(0.0, 0.0, z));
    // The bar on the main-spindle side of the kerf stays, in Main's frame.
    assert!(d(-15.0) < 0.0 && d(-14.0) < 0.0, "the remnant: {} {}", d(-15.0), d(-14.0));
    assert!(got.remnant.distance(Point3::new(5.0, 0.0, -14.5)) < 0.0);
    // The kerf is cut, and the kept piece is gone from Main.
    assert!(d(-11.5) > 0.0, "the kerf: {}", d(-11.5));
    for z in [0.0, 20.0, 27.0] {
        assert!(d(z) > 0.0, "the kept piece left Main at z {z}: {}", d(z));
    }
    // And the remnant did not go to Sub: Main z -14.5 would stand at Sub z (END_B + FAR_END) + 14.5.
    assert!(got.kept.distance(Point3::new(0.0, 0.0, END_B + FAR_END + 14.5)) > 0.0);
}

#[test]
fn a_stage_2_face_generates_against_the_carried_piece() {
    let (world, mut h) = handed();
    face_in_sub(&world, &mut h).expect("F1 generates in Sub");
    let e = model::find_by_name(&world, "F1").expect("F1");
    assert_eq!(camcraft_app::operation::status_of(&world, &e), OpStatus::Ok);
    let path = model::toolpath_of(&world, &e).expect("cached").path;
    // The facing passes are the radial feed moves (one Z each); the plunges down to them are
    // axial.
    let passes: Vec<_> = path
        .moves
        .iter()
        .filter(|m| m.kind == camcraft_app::cl::MoveKind::Feed && (m.from.z - m.to.z).abs() < 1e-9)
        .collect();
    assert!(!passes.is_empty(), "the face cuts");
    // The nose centre stands one nose radius over the station it faces. Every station is inside
    // the kept piece: from the part's top (z 47) up to the parted face (z 48), never up at the
    // stated Top Z 50.
    for m in &passes {
        let station = m.to.z - NOSE;
        assert!((PART_TOP_B - 1e-6..=TOP_B + 1e-6).contains(&station), "a pass outside the kept piece: {m:?}");
    }
    let lowest = passes.iter().map(|m| m.to.z - NOSE).fold(f64::INFINITY, f64::min);
    assert!((lowest - PART_TOP_B).abs() < 1e-6, "the last pass faces the part's top: {lowest}");
}

#[test]
fn an_unsevered_part_off_is_refused_by_name() {
    let err = refused(|| {
        let (world, h) = handed();
        // The cut stops 2 mm off the axis: every point nearer than that is moved out to 2 mm.
        let e = model::find_by_name(&world, "T1").expect("T1");
        let mut t = model::toolpath_of(&world, &e).expect("T1 cached");
        for m in &mut t.path.moves {
            for p in [&mut m.from, &mut m.to] {
                let r = p.x.hypot(p.y);
                if r < 2.0 {
                    *p = Point3::new(2.0, 0.0, p.z);
                }
            }
        }
        e.entity_view(&world).set(camcraft_app::schema::Toolpath::new(t.path, t.warnings));
        (world, h)
    });
    assert!(err.contains("T1") && err.contains("does not cut through") && err.contains("diameter 4.000"), "{err}");
}

#[test]
fn a_grip_of_zero_is_refused_by_name() {
    // The command door refuses it (b2) ...
    let (world, _h) = carry_world(true, sub_lathe());
    let door = CreateOperation::new(&world, "T1", BLADE, SrcRef::Entity("part".into()), OpParams::Transfer(TransferOp { grip_length: 0.0, ..transfer() }))
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(door.contains("T1") && door.contains("grip length"), "{door}");
    // ... and so does the carry, when a grip of zero comes in past the door.
    let err = refused(|| {
        let (world, h) = handed();
        let e = model::find_by_name(&world, "T1").expect("T1");
        let mut op = model::operation_of(&world, &e).expect("T1 op");
        op.params = OpParams::Transfer(TransferOp { grip_length: 0.0, ..transfer() });
        e.entity_view(&world).set(op);
        (world, h)
    });
    assert!(err.contains("T1") && err.contains("grip length"), "{err}");
}

#[test]
fn a_grip_longer_than_the_kept_piece_is_refused_by_name() {
    let err = refused(|| {
        let (world, mut h) = carry_world(true, sub_lathe());
        hand_over(&world, &mut h, TransferOp { grip_length: 40.0, ..transfer() });
        (world, h)
    });
    assert!(err.contains("T1") && err.contains("grip length 40") && err.contains("38.000"), "{err}");
}

#[test]
fn no_chuck_on_the_stage_2_setup_is_refused_by_name() {
    let err = refused(|| {
        let (world, mut h) = carry_world(false, sub_lathe());
        hand_over(&world, &mut h, transfer());
        (world, h)
    });
    assert!(err.contains("T1") && err.contains("no chuck") && err.contains("'Sub'"), "{err}");
}

/// A grip deeper than the jaws hold (35 mm into 30 mm jaws; the piece is 38 mm, so the length
/// check passes) is refused by name, with the jaw span.
#[test]
fn a_grip_deeper_than_the_jaws_is_refused_by_name() {
    let err = refused(|| {
        let (world, mut h) = carry_world(true, sub_lathe());
        h.execute(&world, AlignPartToSetup::new(&world, "Sub", Some(flip_at(JAW_TOP - 35.0))).expect("turned over"));
        hand_over(&world, &mut h, TransferOp { grip_length: 35.0, ..transfer() });
        (world, h)
    });
    assert!(err.contains("T1") && err.contains("grip length 35") && err.contains("30.000"), "{err}");
}

#[test]
fn a_stage_2_part_placed_off_the_grip_is_refused_by_name() {
    let err = refused(|| {
        let (world, mut h) = carry_world(true, sub_lathe());
        h.execute(&world, AlignPartToSetup::new(&world, "Sub", Some(flip_at(END_B + 2.0))).expect("turned over, 2 mm off"));
        hand_over(&world, &mut h, transfer());
        (world, h)
    });
    let (off, at) = (format!("z {:.3}", END_B + 2.0), format!("z {END_B:.3}"));
    assert!(err.contains("T1") && err.contains(&off) && err.contains(&at), "{err}");
}

#[test]
fn a_milled_stage_1_without_a_c_phase_is_refused_by_name() {
    let mill_turn = || Machine { kind: Some("mill-turn".to_owned()), ..sub_lathe() };
    let with_milling = |phase: Option<f64>| {
        let (world, mut h) = carry_world(true, mill_turn());
        let contour = camcraft_app::operation::seed_params(camcraft_app::operation::OpType::Contour.ordinal());
        h.execute(&world, CreateOperation::new(&world, "M1", MILL, SrcRef::Entity("part".into()), contour).expect("M1"));
        hand_over(&world, &mut h, TransferOp { phase_deg: phase, ..transfer() });
        (world, h)
    };
    let err = refused(|| with_milling(None));
    assert!(err.contains("T1") && err.contains("M1") && err.contains("C phase"), "{err}");
    // A stated phase lets the carry stand.
    assert_eq!(refused(|| with_milling(Some(90.0))), "<generated>");
}

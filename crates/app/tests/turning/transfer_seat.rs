//! #4599 with #8305: the workholding check of a setup that a Transfer hands the part to. The
//! transfer states how deep the chuck grips, so the piece stands off the chuck's face and that
//! gap is not a fault. The grip diameter is still judged.
//!
//! Expected values come from the inputs of `transfer_carry`: a 12 mm bar, a 20 mm grip in 30 mm
//! jaws (so a gap of 10 mm). A chuck set to 14 mm is 2 mm too wide, 1 mm on each side, which is
//! more than the 0.5 mm grid cell.
//!
//! Gate map (#4599): covers camcraft_app::seat_check (transfer), camcraft_app::transfer_carry
//! (the grab's chuck).
//! Lane shape: all tests here run in seconds.

use flecs_ecs::prelude::World;

use camcraft_app::accessory::{Accessory, JawChuck};
use camcraft_app::commands::{AccessoryPlacement, ConfirmHang, CreateOperation, GenerateOperation, History, InsertAccessory, SetAccessory};
use camcraft_app::operation::{Height, OpParams, SrcRef};
use camcraft_app::schema::Location;
use camcraft_app::seat_check::{self, Finding, Level};

use super::turning_transfer::sub_lathe;
use super::turning_transfer_carry::{INSERT, carry_world, face_in_sub, hand_over, sub_chuck, transfer};

const CHUCK: &str = "3-jaw chuck";

/// The two-stage document, with or without a stage-1 operation ahead of the transfer.
fn two_stage(cut_ahead: bool) -> (World, History) {
    let (world, mut h) = carry_world(true, sub_lathe());
    if cut_ahead {
        // It faces down to the bar's end at z 28: the program has an operation ahead, so the
        // piece is read from its field and not from the bar's number.
        let face = OpParams::Facing {
            tolerance: 0.05,
            clearance_z: Height::fixed(40.0),
            top_z: Height::fixed(30.0),
            bottom_z: Height::fixed(28.0),
            stepdown: 0.5,
            feed: 150.0,
            plunge_feed: 80.0,
            picks: Default::default(),
        };
        h.execute(&world, CreateOperation::new(&world, "F0", INSERT, SrcRef::Entity("part".into()), face).expect("F0"));
        h.execute(&world, GenerateOperation::new(&world, "F0").expect("F0 generates"));
    }
    hand_over(&world, &mut h, transfer());
    face_in_sub(&world, &mut h).expect("F1 generates in Sub");
    (world, h)
}

fn grip(world: &World, h: &mut History, d: f64) {
    let Accessory::ThreeJawChuck(c) = sub_chuck() else { panic!("a three-jaw chuck") };
    let next = Accessory::ThreeJawChuck(JawChuck { grip_diameter: d, ..c });
    h.execute(world, SetAccessory::new(world, CHUCK, next).expect("the grip"));
}

fn holds(world: &World) -> Vec<Finding> {
    seat_check::findings(world).into_iter().filter(|f| f.level == Level::Hold).collect()
}

#[test]
fn a_chuck_closed_on_the_uncut_bar_needs_no_word_for_the_gap_that_the_transfer_states() {
    let (world, _h) = two_stage(false);
    assert_eq!(seat_check::findings(&world), Vec::new());
}

#[test]
fn a_chuck_that_does_not_close_on_the_uncut_bar_holds_the_post() {
    let (world, mut h) = two_stage(false);
    grip(&world, &mut h, 14.0);
    let holds = holds(&world);
    assert_eq!(holds.len(), 1, "{holds:?}");
    let text = holds[0].text();
    assert!(text.contains(CHUCK) && text.contains("14.000") && text.contains("12.000") && text.contains("'T1'"), "{text}");
    assert!(holds[0].hang.is_none(), "no word covers jaws that do not touch");
    let gate = camcraft_app::posting::verification_gate(&world);
    assert!(gate.iter().any(|p| p.contains("14.000") && p.contains("12.000")), "{gate:?}");
}

#[test]
fn a_piece_that_stage_1_worked_waits_for_the_users_look_at_the_machine() {
    let (world, mut h) = two_stage(true);
    let before = holds(&world);
    assert_eq!(before.len(), 1, "{before:?}");
    assert!(before[0].by_eye() && before[0].text().contains("one grid cell"), "{}", before[0].text());
    h.execute(&world, ConfirmHang::new(&world, CHUCK).expect("the word"));
    assert_eq!(holds(&world), Vec::new());
    // The word is for these numbers: another grip asks again, and this one does not fit at all.
    grip(&world, &mut h, 14.0);
    let after = holds(&world);
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(after[0].hang.is_none() && after[0].text().contains("inside that"), "{}", after[0].text());
}

#[test]
fn other_steel_in_the_receiving_setup_is_never_passed_over() {
    let (world, mut h) = two_stage(false);
    let second = InsertAccessory::new(&world, &sub_chuck(), Some("Sub"), AccessoryPlacement::At(Location::default()));
    h.execute(&world, second.expect("a second chuck"));
    let holds = holds(&world);
    assert_eq!(holds.len(), 1, "{holds:?}");
    assert!(holds[0].fixture != CHUCK && holds[0].text().contains("cannot be judged"), "{}", holds[0].text());
}

//! Second review of #4600: the hand-off order and the stage-2 part zero, refused by name at the
//! door and in the program gate. A transfer to a setup on the same work offset would post stage 2
//! from the main spindle's part zero; a transfer with no cut of its own after a Part operation
//! grips a piece that is already free.
//!
//! Gate map (#4599): covers camcraft_app::operation::transfer (problems: work offset, part ahead,
//! the unload refusal of #7357 item 3: an operation behind an unload transfer, and a new
//! operation while one stands).
//! Lane shape: all tests here run in seconds.

use camcraft_app::commands::{CreateOperation, EditOperationParams, GenerateOperation, SetSetupWorkOffset};
use camcraft_app::operation::{OpParams, SrcRef, TransferOp};

use super::turning_transfer::{create, part_params, refusal, sub_lathe, transfer, two_stage_world};

#[test]
fn a_transfer_to_a_setup_on_the_same_work_offset_is_refused_by_name() {
    // Second review of #4600: stage 2 on stage 1's work offset posts its moves from the main
    // spindle's part zero. Refused at the door and, after the offset changes, in the gate.
    let (world, mut h) = two_stage_world();
    h.execute(&world, SetSetupWorkOffset::new(&world, "Sub", None).expect("back to G54"));
    let err = refusal(&world, transfer());
    assert!(
        err.contains("T1: transfer to setup 'Sub' posts at work offset 1 (G54), the same as setup 'Main'"),
        "{err}"
    );
    h.execute(&world, SetSetupWorkOffset::new(&world, "Sub", Some(1)).expect("G55"));
    create(&world, &mut h, "T1", OpParams::Transfer(transfer()));
    h.execute(&world, SetSetupWorkOffset::new(&world, "Sub", None).expect("back to G54"));
    let problems = camcraft_app::machine::check_document(&world, &sub_lathe()).expect("checks").problems;
    assert!(problems.iter().any(|p| p.starts_with("T1:") && p.contains("the same as setup 'Main'")), "{problems:?}");
}


#[test]
fn a_transfer_without_a_cut_after_a_part_operation_is_refused_by_name() {
    // Second review of #4600, finding 4: the Part operation frees the piece before the receiving
    // spindle grips it. Refused at the door, and in the gate when the Part is moved ahead.
    let (world, mut h) = two_stage_world();
    create(&world, &mut h, "P1", part_params());
    let err = refusal(&world, transfer());
    assert!(err.contains("T1: the Part operation 'P1' ahead of it in setup 'Main' cuts the piece free"), "{err}");
    let (world, mut h) = two_stage_world();
    // #7357 item 3 (changed by design): T1 keeps the part on the machine (`unload: false`), so a
    // Part operation may stand behind it. An unload transfer may not: the pins below refuse one.
    create(&world, &mut h, "T1", OpParams::Transfer(TransferOp { unload: false, ..transfer() }));
    create(&world, &mut h, "P1", part_params());
    h.execute(&world, camcraft_app::commands::ReorderOperation::new(&world, "P1", "T1", false).expect("P1 ahead"));
    for n in ["P1", "T1"] {
        h.execute(&world, GenerateOperation::new(&world, n).expect("regenerate"));
    }
    let problems = camcraft_app::machine::check_document(&world, &sub_lathe()).expect("checks").problems;
    assert!(problems.iter().any(|p| p.starts_with("T1:") && p.contains("'P1' ahead of it")), "{problems:?}");
}

#[test]
fn a_second_stage_after_an_unload_transfer_is_refused_by_name() {
    // #7357 item 3: a transfer that states unload drops the part to the catcher at its release,
    // so the program is complete after it. A new operation would be made behind it, cutting
    // against nothing: refused at the creation door, not in the generator.
    let (world, mut h) = two_stage_world();
    create(&world, &mut h, "T1", OpParams::Transfer(transfer()));
    let err = CreateOperation::new(&world, "P1", "GT-0300", SrcRef::Entity("bar".into()), part_params())
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("T1") && err.contains("unload") && err.contains("catcher"), "{err}");
}

#[test]
fn turning_unload_on_a_transfer_with_work_behind_it_is_refused_by_name() {
    // #7357 item 3: the same refusal at the edit door. T1 starts as a transfer that keeps the
    // part on the machine with P1 behind it; editing it to state unload would leave P1 cutting
    // against the catcher.
    let (world, mut h) = two_stage_world();
    create(&world, &mut h, "T1", OpParams::Transfer(TransferOp { unload: false, ..transfer() }));
    create(&world, &mut h, "P1", part_params());
    let err = EditOperationParams::new(&world, "T1", OpParams::Transfer(transfer()))
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("T1") && err.contains("'P1'") && err.contains("unload") && err.contains("catcher"), "{err}");
}

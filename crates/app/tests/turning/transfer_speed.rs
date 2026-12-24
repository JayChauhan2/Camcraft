//! #4599 part b2: the speed of a Transfer operation. Both spindles turn at the sync speed while
//! the part changes hands, so each chuck's stated limit and the blade's turning maximum judge it,
//! by name, in the program gate. A per-operation spindle speed is refused on a transfer.
//!
//! Expected values come from the inputs: every limit is the number that the test states.
//!
//! Gate map (#4599): covers camcraft_app::operation (transfer), camcraft_app::commands
//! (CreateOperation, ChangeOperationKind, ChangeTool), camcraft_app::posting (the gate).
//! Lane shape: all tests here run in seconds.

use flecs_ecs::prelude::World;

use camcraft_app::commands::{ChangeOperationKind, ChangeTool, CreateOperation, SetSetupWorkholdingRpm};
use camcraft_app::operation::{OpParams, OpType, SrcRef, TransferOp};
use camcraft_app::tools::{catalog, Tool, TurningData};

use super::turning_transfer::{create, part_params, sub_lathe, transfer, two_stage_world};
/// The workholding lines of the program gate (#1031's clause).
fn chuck_lines(world: &World) -> Vec<String> {
    camcraft_app::posting::verification_gate(world).into_iter().filter(|p| p.contains("workholding")).collect()
}

#[test]
fn a_sync_speed_over_the_giving_chucks_limit_is_refused_by_name() {
    // #4600 quick pass item 1: the sync speed, not the blade's catalog rpm (GT-0300 states
    // 2000), is the number the workholding limit judges.
    let (world, mut h) = two_stage_world();
    create(&world, &mut h, "T1", OpParams::Transfer(transfer()));
    assert!(chuck_lines(&world).is_empty(), "no stated limit states no problem");
    h.execute(&world, SetSetupWorkholdingRpm::new(&world, "Main", Some(600.0)).expect("limit"));
    let lines = chuck_lines(&world);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("T1:"), "{:?}", lines[0]);
    assert!(lines[0].contains("800") && lines[0].contains("600") && lines[0].contains("workholding"), "{:?}", lines[0]);
    assert!(lines[0].contains("transfer's sync speed"), "the fix names the sync speed: {:?}", lines[0]);
}

#[test]
fn a_sync_speed_over_the_receiving_chucks_limit_is_refused_by_name() {
    // The giving setup states no limit, so the section's own reading skips the operation;
    // the receiving clause still judges the sync speed against `to_setup`'s limit.
    let (world, mut h) = two_stage_world();
    create(&world, &mut h, "T1", OpParams::Transfer(transfer()));
    h.execute(&world, SetSetupWorkholdingRpm::new(&world, "Sub", Some(600.0)).expect("limit"));
    let lines = chuck_lines(&world);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("T1:") && lines[0].contains("800") && lines[0].contains("600"), "{:?}", lines[0]);
    assert!(lines[0].contains("'Sub'") && lines[0].contains("receiving"), "{:?}", lines[0]);
}

#[test]
fn a_sync_speed_over_the_blades_turning_max_is_refused_by_name() {
    // The machine's turning-max check reads the same one answer: a blade whose turning max
    // is 1500 refuses a transfer that syncs at 3500.
    let (world, mut h) = two_stage_world();
    let (_, tool) = catalog().into_iter().find(|(n, _)| *n == "GT-0300").expect("catalog entry");
    let blade =
        Tool { rpm: 1500.0, turning: Some(TurningData { vc: 170.0, feed_per_rev: 0.2, max_rpm: Some(1500.0) }), ..tool };
    h.execute(&world, ChangeTool::new(&world, "GT-0300", blade).expect("blade"));
    create(&world, &mut h, "T1", OpParams::Transfer(TransferOp { sync_rpm: 3500.0, ..transfer() }));
    let problems = camcraft_app::machine::check_document(&world, &sub_lathe()).expect("checks").problems;
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("T1:") && p.contains("3500") && p.contains("1500") && p.contains("turning max")),
        "{problems:?}"
    );
}

#[test]
fn a_transfer_refuses_a_per_operation_spindle_speed() {
    // #4600 quick pass item 2: the override door closes on a Transfer - it turns at its
    // sync speed and cannot carry its own spindle speed.
    let (world, _h) = two_stage_world();
    let err = CreateOperation::with_spindle_rpm(
        &world,
        "T1",
        "GT-0300",
        SrcRef::Entity("bar".into()),
        OpParams::Transfer(transfer()),
        Some(900.0),
        false,
    )
    .err()
    .expect("refused")
    .to_string();
    assert!(err.contains("Transfer") && err.contains("sync speed"), "{err}");
}

#[test]
fn an_edit_to_a_transfer_refuses_a_kept_spindle_speed() {
    // The same door on the retype that keeps an override: a Part with an
    // override cannot become a Transfer (#4600 quick pass item 2).
    let (world, mut h) = two_stage_world();
    h.execute(
        &world,
        CreateOperation::with_spindle_rpm(
            &world,
            "P1",
            "GT-0300",
            SrcRef::Entity("bar".into()),
            part_params(),
            Some(1200.0),
            false,
        )
        .expect("part with an override"),
    );
    let err = ChangeOperationKind::new(&world, "P1", OpType::Transfer.ordinal())
        .err()
        .expect("refused")
        .to_string();
    assert!(err.contains("Transfer") && err.contains("sync speed"), "{err}");
}

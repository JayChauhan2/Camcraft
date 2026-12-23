//! #7357 item 9, finding (d): the part-ahead law of #4600 covered the transfer with no part-off
//! cut of its own; the transfer that states its own cut was refused nowhere. The pair posted a
//! program whose grip closes on a piece the Part operation had already cut at its own plane: the
//! default Part (kerf kept `CutOff`) cuts the piece free, so the receiving spindle grips nothing
//! and the transfer's cut parts air or the remnant. The law now covers both, and this suite pins
//! the with-cut side.
//!
//! Gate map (#4599): covers camcraft_app::operation::transfer (problems: the part-ahead refusal
//! of the transfer with its own cut). The gate and the generation run the same `problems`
//! (`machine::check_document`, `transfer_cut::cutting_op`), so the door refusal here is the law
//! at every path; the no-cut pin in turning_transfer_order covers the gate path of the law.
//! Lane shape: the test runs in seconds.

use camcraft_app::operation::{PartOffCut, TransferOp};

use super::turning_transfer::{create, part_params, refusal, transfer, two_stage_world};

/// A transfer that parts the piece after the grip: the same hand-off as the no-cut fixture, with
/// the transfer's own part-off cut (built from the default `part_params`, whose kerf is the
/// default `CutOff`), and the piece kept on the machine (`unload: false`).
fn transfer_with_cut() -> TransferOp {
    TransferOp {
        unload: false,
        part_off: Some(PartOffCut::from_part(&part_params()).expect("the Part params carry a cut")),
        ..transfer()
    }
}

#[test]
fn a_part_operation_ahead_of_a_transfer_with_its_own_cut_is_refused_by_name() {
    // #7357 item 9, finding (d): the Part operation cuts at its own plane before the transfer
    // runs, so the piece the grip must hold is not there as the transfer assumes. Refused by
    // name at the door. Before the fix nothing refused the pair: the part-ahead check ran only
    // for the transfer with no cut of its own.
    let (world, mut h) = two_stage_world();
    create(&world, &mut h, "P1", part_params());
    let err = refusal(&world, transfer_with_cut());
    assert!(err.contains("T1: the Part operation 'P1' ahead of it in setup 'Main'"), "{err}");
    assert!(err.contains("delete 'P1'"), "{err}");
}
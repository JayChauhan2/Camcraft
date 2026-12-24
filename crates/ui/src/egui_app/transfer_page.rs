//! The operation page: the Transfer kind's fields (#4599 b2) - the hand-off to another setup's
//! work spindle, all on the Machine tab (the kind has no Heights, Passes or Feeds tab). The
//! optional part-off cut (b3) shows the Part page's own widgets for the cut numbers, under its
//! check box on the same tab. Every value edits the page draft; Apply rides the command history
//! (EditOperationParams, undoable), whose door refuses a bad hand-off or cut by name.
//!
//! Provenance: our own UI over our own transfer parameters (docs/decisions/4599-sub-spindle.md
//! 4.3); no vendor material or text.

use super::fields::*;
use camcraft_app::operation::{AutoField, OpType, PartOffCut, SeedInputs, TransferOp, auto_seed};

pub(super) fn fields(ui: &mut Ui, world: &World, params: &mut OpParams, cx: &mut Cx<'_>) {
    let (u, tab) = (cx.u, cx.tab);
    let OpParams::Transfer(TransferOp {
        to_setup,
        sync_rpm,
        phase_deg,
        pickoff_z,
        grip_length,
        withdraw_z,
        seat_check,
        sever_check,
        unload,
        part_off,
    }) = params
    else {
        return;
    };
    if tab != super::op_tabs::SEC_MACHINE {
        return;
    }
    text_row(ui, "Hand to setup", to_setup, "transfer.to_setup", CTRL_W);
    hint(ui, "the stage-2 setup: it runs on the other work spindle and takes the part from this one");
    prop_row(ui, "Sync speed", |ui| num_unit_row(ui, sync_rpm, "rpm"));
    hint(ui, "both spindles turn at this speed while the part changes hands");
    let phase = auto_seed(OpType::Transfer, AutoField::TransferPhase, SeedInputs::new());
    auto_opt(ui, "C phase", "Off", phase_deg, "no phase sync", phase, |ui, v| num_unit(ui, v, "°"));
    hint(ui, "the angle the two C axes sync to before the clamp, from 0 up to 360; Off syncs the speed only");
    prop_row(ui, "Pick-off Z", |ui| num(ui, u, pickoff_z));
    prop_row(ui, "Grip length", |ui| num(ui, u, grip_length));
    prop_row(ui, "Withdraw Z", |ui| num(ui, u, withdraw_z));
    hint(ui, "the receiving spindle's Z where its chuck grips, how much of the part it grips, and its Z after it withdraws with the part");
    check_row(ui, "Seat check", seat_check);
    check_row(ui, "Sever check", sever_check);
    check_row(ui, "Unload to the part catcher", unload);
    hint(ui, "the optional steps: a push-off check that the part is seated, a torque-limited withdraw that proves the part is cut off, and the unload after the withdraw");
    part_off_fields(ui, world, part_off, cx);
}

/// The owned part-off cut (b3): a check box, and when it is on, the cut numbers through the
/// Part page's own widgets (its Heights, Passes and Feeds rows, on a Part built from the cut).
/// Turning it on starts from the Part kind's seed numbers.
fn part_off_fields(ui: &mut Ui, world: &World, part_off: &mut Option<PartOffCut>, cx: &mut Cx<'_>) {
    let mut on = part_off.is_some();
    if check_row(ui, "Part-off cut", &mut on).changed() {
        *part_off = if on { PartOffCut::seed() } else { None };
    }
    hint(ui, "the transfer cuts the part off with the parting blade: the receiving spindle grips the part before the cut and withdraws with it after the cut; off hands over a part that is already free");
    let Some(cut) = part_off.as_mut() else {
        return;
    };
    let mut part = cut.part_params();
    let tab = cx.tab;
    for t in [super::op_tabs::SEC_HEIGHTS, super::op_tabs::SEC_PASSES, super::op_tabs::SEC_FEEDS] {
        cx.tab = t;
        super::turning_page::fields(ui, world, &mut part, cx);
    }
    cx.tab = tab;
    if let Some(edited) = PartOffCut::from_part(&part) {
        *cut = edited;
    }
}

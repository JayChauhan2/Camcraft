//! The Transfer operation against the world (#4599 part b2): the checks that refuse a hand-off
//! by name, and the work-spindle numbers the post writes for it. The checks of an owned part-off
//! cut (b3) are in `transfer_cut`.
//!
//! A transfer hands the part from the setup it belongs to (stage 1) to `to_setup` (stage 2). A
//! setup runs on the work spindle it states (`SetupDef::spindle`), else on its machine's first
//! work spindle. The same checks run when the operation is made or edited (`door`) and in the
//! program gate after a machine change (`problems`, from `machine::check_ops`).
//!
//! Provenance: our own design (docs/decisions/4599-sub-spindle.md 4.2-4.3) over the work
//! spindles of `camcraft_post::machine` (#4599 part a).

use flecs_ecs::prelude::World;

use super::{Carried, OpParams, TransferOp};
use crate::machine::Machine;

/// The registry seed (`KindInfo::seed`): a transfer carries no number from another kind.
pub(super) fn seed(_carried: &Carried) -> OpParams {
    OpParams::Transfer(TransferOp::seed())
}

/// The work spindle a setup runs on: the one it states, else the machine's first.
fn spindle_of(world: &World, setup: &str, machine: &Machine) -> Option<String> {
    crate::setup_spindle::of(world, Some(setup)).or_else(|| machine.work_spindles.first().map(|w| w.id.clone()))
}

/// "1 work spindle (main)", "2 work spindles (main, sub)", "no work spindle".
fn spindle_count(machine: &Machine) -> String {
    let ids: Vec<&str> = machine.work_spindles.iter().map(|w| w.id.as_str()).collect();
    match ids.len() {
        0 => "no work spindle".to_owned(),
        1 => format!("1 work spindle ({})", ids.join(", ")),
        n => format!("{n} work spindles ({})", ids.join(", ")),
    }
}

/// Why a stated Z of the receiving spindle cannot be reached, or `None`. A non-finite value is
/// always refused; a finite one is judged against the travel of the spindle's Z axis where the
/// machine states both the axis and its travel (an unstated limit checks nothing).
fn z_problem(name: &str, what: &str, z: f64, machine: &Machine, to_spindle: Option<&str>) -> Option<String> {
    if !z.is_finite() {
        return Some(format!("{name}: the transfer's {what} {z} must be a finite number"));
    }
    let spindle = machine.work_spindles.iter().find(|w| Some(w.id.as_str()) == to_spindle)?;
    let axis_name = spindle.z_axis.as_deref()?;
    let axis = machine.axes.iter().find(|a| a.name.eq_ignore_ascii_case(axis_name))?;
    let (lo, hi) = axis.travel?;
    (z < lo || z > hi).then(|| {
        format!(
            "{name}: the transfer's {what} {z} mm is outside the travel {lo}..{hi} mm of axis '{}' that work spindle '{}' stands on",
            axis.name, spindle.id
        )
    })
}

/// The numbers that need no world: the sync speed, the phase angle, the grip.
fn number_problems(name: &str, t: &TransferOp, out: &mut Vec<String>) {
    if !(t.sync_rpm.is_finite() && t.sync_rpm > 0.0) {
        out.push(format!("{name}: the transfer's sync speed {} rpm must be a finite number above 0", t.sync_rpm));
    }
    if let Some(p) = t.phase_deg
        && !(p.is_finite() && (0.0..360.0).contains(&p))
    {
        out.push(format!(
            "{name}: the transfer's C phase angle {p} deg must be from 0 up to (not including) 360, or phase sync off"
        ));
    }
    out.extend(grip_problem(name, t));
}

/// Why the grip length of transfer `name` is not a length, or `None`: the one rule the door
/// (b2) and the carry of the kept piece (#4599 part c) both read.
pub(crate) fn grip_problem(name: &str, t: &TransferOp) -> Option<String> {
    (!(t.grip_length.is_finite() && t.grip_length > 0.0))
        .then(|| format!("{name}: the transfer's grip length {} mm must be a finite number above 0", t.grip_length))
}

/// Every reason the transfer operation `name` (of setup `op_setup`, `None` = the first setup)
/// cannot hand its part over on `machine`; empty when it can, and for every other kind.
#[must_use]
pub fn problems(world: &World, name: &str, op_setup: Option<&str>, params: &OpParams, machine: Option<&Machine>) -> Vec<String> {
    let OpParams::Transfer(t) = params else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let from = crate::setup::effective(world, op_setup);
    let to = t.to_setup.as_str();
    let setups_ok = if to.is_empty() {
        out.push(format!("{name}: a transfer must name the setup it hands the part to (to_setup)"));
        false
    } else if !crate::setup::exists(world, to) {
        out.push(format!("{name}: transfer to setup '{to}': the document has no setup by that name"));
        false
    } else if from.as_deref() == Some(to) {
        out.push(format!("{name}: transfer to setup '{to}' is its own setup - a transfer hands the part to another setup"));
        false
    } else {
        true
    };
    // A hand-off stays inside one machine: both setups must mount the same machine file.
    if setups_ok && let Some(from_name) = from.as_deref() {
        let (from_file, to_file) =
            (crate::setup_mount::machine_of(world, Some(from_name)).0, crate::setup_mount::machine_of(world, Some(to)).0);
        if from_file != to_file {
            out.push(format!(
                "{name}: transfer to setup '{to}' mounts the machine '{to_file}', but setup '{from_name}' mounts '{from_file}' - a transfer stays inside one machine"
            ));
        }
    }
    // Second review of #4600: the receiving spindle's part has its own part zero. A stage 2 on the
    // work offset of stage 1 posts its (mirrored) moves from the main spindle's part zero, toward
    // the main chuck and the remnant.
    if setups_ok && let Some(from_name) = from.as_deref() {
        let (a, b) = (crate::setup_offsets::index(world, Some(from_name)), crate::setup_offsets::index(world, Some(to)));
        if a == b {
            let word = crate::setup_offsets::wcs_name(world, Some(to));
            out.push(format!(
                "{name}: transfer to setup '{to}' posts at work offset {b} ({word}), the same as setup '{from_name}' - the part on the receiving spindle needs its own part zero: give setup '{to}' another work offset"
            ));
        }
    }
    // #7357 item 9 (finding d): the part-ahead law covers the transfer with or without its own
    // cut - a Part operation of the setup ahead has already cut at its own plane.
    if let Some(from_name) = from.as_deref() {
        out.extend(part_ahead(world, name, from_name, t.part_off.is_some()));
    }
    // #7357 item 3: a transfer that states unload drops the piece to the catcher at its
    // release, so the program is complete after it. Any operation behind it would generate
    // and post cuts against nothing: refused at the door and in the gate alike.
    if t.unload {
        out.extend(unload_behind(world, name));
    }
    let Some(machine) = machine else {
        out.push(format!("{name}: a transfer needs a machine with two work spindles; its setup has no machine mounted"));
        number_problems(name, t, &mut out);
        out.extend(super::transfer_cut::problems(name, t));
        return out;
    };
    let two = machine.work_spindles.len() >= 2;
    if !two {
        out.push(format!(
            "{name}: a transfer needs two work spindles; the machine '{}' states {}",
            machine.model,
            spindle_count(machine)
        ));
    }
    let from_spindle = from.as_deref().and_then(|s| spindle_of(world, s, machine));
    let to_spindle = if setups_ok { spindle_of(world, to, machine) } else { None };
    if two
        && let (Some(from_name), Some(a), Some(b)) = (from.as_deref(), from_spindle.as_deref(), to_spindle.as_deref())
        && a == b
    {
        out.push(format!(
            "{name}: transfer to setup '{to}' runs on work spindle '{b}', the same spindle as setup '{from_name}'"
        ));
    }
    number_problems(name, t, &mut out);
    if t.sync_rpm.is_finite() && t.sync_rpm > 0.0 {
        for id in [from_spindle.as_deref(), to_spindle.as_deref()].into_iter().flatten() {
            if let Some(w) = machine.work_spindles.iter().find(|w| w.id == id)
                && let Some(max) = w.max_speed
                && t.sync_rpm > max
            {
                out.push(format!(
                    "{name}: the transfer's sync speed {} rpm is above the {max} rpm that work spindle '{id}' states",
                    t.sync_rpm
                ));
            }
        }
    }
    let target = to_spindle.as_deref();
    out.extend(z_problem(name, "pick-off Z", t.pickoff_z, machine, target));
    out.extend(z_problem(name, "withdraw Z", t.withdraw_z, machine, target));
    // #4599 b3: the owned part-off cut meets the Part operation's rules.
    out.extend(super::transfer_cut::problems(name, t));
    out
}

/// #7357 item 3: the operations behind a transfer that states `unload`. The part drops to the
/// catcher at the release, so the program is complete after the transfer: a stage two behind it
/// would generate and post cuts against nothing. Mirrors `part_ahead` over the same order; a
/// suppressed operation posts nothing and does not refuse.
fn unload_behind(world: &World, name: &str) -> Option<String> {
    let order = crate::setup::operation_order(world);
    let Some(at) = order.iter().position(|(n, _)| n == name) else { return None };
    order[at + 1..].iter().find_map(|(n, e)| {
        crate::model::operation_of(world, e).filter(|o| !o.suppressed)?;
        Some(format!(
            "{name}: the transfer states unload - the part drops to the catcher at its release, and the operation '{n}' behind it would cut against nothing: delete '{n}', or turn unload off if the part stays on the machine"
        ))
    })
}

/// #7357 item 3: the first transfer of the document that states `unload`, refused as the reason
/// a new operation cannot be made. The part drops to the catcher at its release: the program is
/// complete after it, and a new operation is made behind it, cutting against nothing.
pub fn unload_ahead(world: &World) -> Option<String> {
    for (name, e) in crate::setup::operation_order(world) {
        let Some(op) = crate::model::operation_of(world, &e) else { continue };
        if op.suppressed {
            continue;
        }
        if let OpParams::Transfer(t) = &op.params
            && t.unload
        {
            return Some(format!(
                "the transfer '{name}' states unload: the part drops to the catcher at its release, and the program is complete after it - a new operation behind it would cut against nothing"
            ));
        }
    }
    None
}

/// A transfer grips a part the giving chuck still holds (second review of #4600; #7357 item 9,
/// finding d extended it to the transfer with its own cut): a Part operation of the same setup
/// ahead of it has already cut at its own plane, so the piece the grip must hold is not there as
/// the transfer assumes. Refused by name, with or without the transfer's own cut: the transfer's
/// part-off cut parts the piece after the grip, so the Part operation ahead has no work left.
fn part_ahead(world: &World, name: &str, setup: &str, has_cut: bool) -> Option<String> {
    let order = crate::setup::operation_order(world);
    let at = order.iter().position(|(n, _)| n == name).unwrap_or(order.len());
    order[..at].iter().rev().find_map(|(n, e)| {
        let op = crate::model::operation_of(world, e).filter(|o| !o.suppressed)?;
        let here = crate::setup::effective(world, op.setup.as_deref()).as_deref() == Some(setup);
        (here && matches!(op.params, OpParams::Part { .. })).then(|| {
            let (danger, cure) = if has_cut {
                (
                    "cuts at its own plane before the transfer grips it - the grip would not find the piece the transfer assumes",
                    format!("delete '{n}' - the transfer's own part-off cut parts the piece after the grip"),
                )
            } else {
                (
                    "cuts the piece free before the receiving spindle grips it - it would close on nothing",
                    format!("give the transfer its own part-off cut (part_off) in place of '{n}'"),
                )
            };
            format!("{name}: the Part operation '{n}' ahead of it in setup '{setup}' {danger}: {cure}")
        })
    })
}

/// The command door (`CreateOperation`, `PasteOperation`, `EditOperationParams`,
/// `ChangeOperationKind`): the first of [`problems`] on the machine of the op's setup.
///
/// # Errors
/// The first problem, by name.
pub fn door(world: &World, name: &str, op_setup: Option<&str>, params: &OpParams) -> Result<(), String> {
    if !matches!(params, OpParams::Transfer(_)) {
        return Ok(());
    }
    let machine = crate::setup_mount::machine_of(world, op_setup).1;
    match problems(world, name, op_setup, params, machine.as_ref()).into_iter().next() {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// The 1-based places of the two setups' work spindles in `machine.work_spindles`: the
/// stations the part-transfer record names (from, to).
///
/// # Errors
/// A setup whose work spindle the machine does not list, by name.
pub fn stations(world: &World, name: &str, op_setup: Option<&str>, t: &TransferOp, machine: &Machine) -> Result<(u32, u32), String> {
    let place = |setup: &str| -> Result<u32, String> {
        let id = spindle_of(world, setup, machine)
            .ok_or_else(|| format!("{name}: setup '{setup}' runs on no work spindle of the machine '{}'", machine.model))?;
        let at = machine
            .work_spindles
            .iter()
            .position(|w| w.id == id)
            .ok_or_else(|| format!("{name}: setup '{setup}' runs on work spindle '{id}', which the machine '{}' does not state", machine.model))?;
        u32::try_from(at + 1).map_err(|_| format!("{name}: work spindle '{id}' is past the post's station numbers"))
    };
    let from = crate::setup::effective(world, op_setup).ok_or_else(|| format!("{name}: a transfer needs the setup it belongs to"))?;
    Ok((place(&from)?, place(&t.to_setup)?))
}

/// The stamp's arm (`OpParams::stamp_with`, and `transfer_cut::stamp_over` for a transfer with
/// a cut): every field, so an edit marks the cached path stale exactly as it changes what the
/// post writes. The cut's own numbers ride the stamp of its Part.
pub(super) fn stamp(t: &TransferOp, h: &mut std::hash::DefaultHasher) {
    use std::hash::{Hash, Hasher};
    t.to_setup.hash(h);
    for v in [t.sync_rpm, t.pickoff_z, t.grip_length, t.withdraw_z] {
        h.write(&v.to_bits().to_le_bytes());
    }
    match t.phase_deg {
        Some(p) => {
            h.write_u8(1);
            h.write(&p.to_bits().to_le_bytes());
        }
        None => h.write_u8(0),
    }
    h.write_u8(u8::from(t.seat_check) | u8::from(t.sever_check) << 1 | u8::from(t.unload) << 2);
    h.write_u8(u8::from(t.part_off.is_some()));
}

/// Whether the operation cuts nothing, so its generated path is empty by law: a transfer that
/// states no part-off cut. Every other operation (a transfer with a cut too) keeps the rule that
/// a cache with no moves is no cache.
#[must_use]
pub fn cuts_nothing(params: &OpParams) -> bool {
    matches!(params, OpParams::Transfer(TransferOp { part_off: None, .. }))
}

/// A transfer's generated (empty) cache counts as a cache: true when `entity` holds one.
pub(super) fn empty_cache(world: &World, entity: &flecs_ecs::prelude::Entity, params: &OpParams) -> bool {
    use flecs_ecs::core::EntityViewGet;
    cuts_nothing(params) && entity.entity_view(world).try_get::<&crate::schema::Toolpath>(|_| ()).is_some()
}

//! The carry of the kept piece (#4599 part c): when setup B receives the part from setup A
//! through a Transfer operation, B starts from the piece that the part-off keeps. The bar
//! remnant stays in A's spindle. This module reads the hand-over from the world and refuses by
//! name each case the carry cannot hold; the numbers and the cut are
//! `camcraft_sim::stock_sim::Handover`. The stock of B (the field, and the stock that
//! generation reads) is in `transfer_carry::stock`.
//!
//! ## The frame (docs/decisions/4599-sub-spindle.md section 9)
//!
//! - Frame A is setup A's frame. Its spindle line is the world Z line through A's work offset
//!   (the lathe posts' frame). The kept piece is the piece the blade cuts off the free end: it
//!   stands above the kerf flank, up to the far end of A's stock.
//! - Frame B is setup B's frame. The chuck bound to B stands face up on B's spindle line; its
//!   face is z = 0 of the chuck (`sim::chuck`).
//! - The chuck grips the piece the grip length deep, from the top of its jaws (a jaw chuck) or
//!   its nose (a collet chuck, at the face). So the gripped end (A's far end) stands at
//!   `face + jaw top - grip_length` in frame B. The pick-off Z is the sub-spindle's machine Z
//!   (judged against its travel in `operation::transfer`); it does not place the piece.
//! - The turn from A to B is the one that B's part alignment states (`transform_between`, the
//!   same turn every other carry reads). It must turn the part over, put A's spindle line on
//!   the chuck's axis, and put the gripped end where the transfer grips it. Else the stage-2
//!   operations would cut a part placed where the piece is not: refused by name.
//!
//! ## The laws here
//!
//! - **Only for a transfer, and only when it works.** The carry replaces the #321 refusal
//!   (a hand-off on a machine that is not a mill) only for a setup that a transfer of the setup
//!   before it names, and only when every check below passes.
//! - **Refused by name:** a grip that is not a length (b2's rule); no part-off ahead of the
//!   transfer; a part-off that keeps the piece in the main chuck; a cut that stops off the axis;
//!   a grip longer than the kept piece; a stage 1 that may leave the piece not round, without a
//!   stated C phase; no chuck bound to B that turns with the part; a grip outside the jaws; a
//!   part alignment of B that does not agree with the grip.
//! - **A stage-1 cut is round when it turns.** An operation of A ahead of the transfer is round
//!   when its cached path posts on the work spindle (`lathe_voice`: the Turn family, an
//!   on-centre drill), or, with no path yet, when it is of the Turn family. Every other one (live
//!   milling, a drill off the axis) may leave flats, so the C phase must be stated.
//!
//! Provenance: our own design (docs/decisions/4599-sub-spindle.md 4.3, 4.4, 9), from general
//! sub-spindle practice (the second spindle grips the free end, the part is turned end for end).
//! No vendor material consulted.

use flecs_ecs::prelude::{Entity, World};

use crate::accessory::Accessory;
use crate::geometry::{Point3, transform_point};
use crate::model;
use crate::operation::{OpParams, TransferOp};
use crate::schema::{Location, Operation};
use crate::stock_sim::{Handover, LatticeTurn};

#[path = "transfer_carry_stock.rs"]
mod stock;
pub use stock::{Handed, carried_stock};
pub(crate) use stock::job_stock;

/// How far (mm) the gripped end and the spindle lines may miss what the transfer states.
const FRAME_TOL: f64 = 1e-6;

/// The hand-over of one transfer: who, and the numbers.
#[derive(Clone, Debug)]
pub struct Grab {
    /// The transfer operation's name.
    pub transfer: String,
    /// Setup A, where the transfer runs.
    pub from: String,
    /// Setup B, the stage-2 setup.
    pub to: String,
    pub handover: Handover,
    /// The chuck of B that grips the piece, where it stands, and how deep it grips.
    pub chuck: (String, Accessory, Location),
    pub grip: f64,
}

impl Grab {
    /// What the stage-2 stock depends on, for the stamps of B's operations.
    #[must_use]
    pub fn digest(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        h.write(b"camcraft-transfer-carry-v1");
        (&self.transfer, &self.from, &self.to).hash(&mut h);
        // Debug prints each float so that it reads back exactly.
        h.write(format!("{:?}", self.handover).as_bytes());
        h.finish()
    }
}

/// One operation of the program: its name, its entity, its data.
type ProgramOp = (String, Entity, Operation);

/// The operations in program order that are not suppressed, with their operation data.
fn program(world: &World) -> Vec<ProgramOp> {
    crate::setup::operation_order(world)
        .into_iter()
        .filter_map(|(n, e)| model::operation_of(world, &e).filter(|o| !o.suppressed).map(|o| (n, e, o)))
        .collect()
}

/// Does the operation belong to setup `setup`?
fn in_setup(world: &World, op: &Operation, setup: &str) -> bool {
    crate::setup::effective(world, op.setup.as_deref()).as_deref() == Some(setup)
}

/// The last transfer of setup `from` that hands the part to `to`, and the operations of `from`
/// ahead of it.
fn transfer_into(world: &World, from: &str, to: &str) -> Option<(String, Entity, TransferOp, Vec<ProgramOp>)> {
    let ops: Vec<_> = program(world).into_iter().filter(|(_, _, o)| in_setup(world, o, from)).collect();
    let at = ops.iter().rposition(|(_, _, o)| matches!(&o.params, OpParams::Transfer(t) if t.to_setup == to))?;
    let mut ahead = ops;
    let (name, e, op) = ahead.get(at).cloned()?;
    ahead.truncate(at);
    let OpParams::Transfer(t) = op.params else { return None };
    Some((name, e, t, ahead))
}

/// The hand-over into setup `to` from the setup `from` before it: `None` when no transfer of
/// `from` names `to`, or when both stand on a mill (the column carry stands there); else the
/// grab, or the first reason it cannot be carried, by name.
pub(crate) fn grab(world: &World, from: &str, to: &str) -> Option<Result<Grab, String>> {
    let (name, entity, t, ahead) = transfer_into(world, from, to)?;
    let machine = match crate::stock_sim::carry::one_machine(world, from, to) {
        Ok(m) => m,
        Err(e) => return Some(Err(e)),
    };
    if crate::machine::kind(machine.1.as_ref()) == crate::machine::Kind::Mill {
        return None;
    }
    Some(build(world, from, to, (&name, entity, &t), &ahead))
}

/// The part-off cut the hand-over reads: its operation, its cached moves, its kept piece and
/// its blade width.
struct Cut {
    op: String,
    moves: Vec<crate::cl::Move>,
    kept: crate::turning::PartKept,
    width: f64,
}

/// The transfer's own cut. A Part operation ahead of a transfer is not read as its cut (second
/// review of #4600): it frees the piece before the receiving spindle grips it.
fn the_cut(world: &World, from: &str, (name, entity, t): (&str, Entity, &TransferOp)) -> Result<Cut, String> {
    let (op, e, kerf) = match &t.part_off {
        Some(c) => (name.to_owned(), entity, c.kerf),
        None => {
            return Err(format!(
                "{name}: the transfer states no part-off cut, so setup '{from}' hands over no piece cut off the bar - give the transfer its own part-off cut (part_off)"
            ));
        }
    };
    let path = model::toolpath_of(world, &e)
        .ok_or_else(|| format!("{name}: the part-off cut '{op}' has no toolpath yet - generate it"))?
        .path;
    let width = model::operation_of(world, &e)
        .and_then(|o| model::find_by_name(world, &o.tool))
        .and_then(|t| model::tool_of(world, &t))
        .map(|t| t.width)
        .filter(|w| w.is_finite() && *w > 0.0)
        .ok_or_else(|| format!("{name}: the blade of the part-off cut '{op}' states no width"))?;
    Ok(Cut { op, moves: path.moves, kept: kerf.kept, width })
}

/// Is the stage-1 operation `op` (entity `e`) sure to leave the piece round (the module law)?
fn round(world: &World, op: &Operation, e: &Entity, origin: Point3) -> bool {
    use crate::lathe_voice::{LatheVoice, voice};
    if matches!(op.params, OpParams::Probe { .. }) {
        return true; // a probe removes nothing
    }
    match model::toolpath_of(world, e) {
        Some(t) => voice(&op.params, &t.path, [origin.x, origin.y, origin.z]) == LatheVoice::WorkSpindle,
        None => op.params.kind().info().family() == crate::operation::Family::Turn,
    }
}

/// The chuck bound to setup `to` that turns with the part: its name, its placement, its
/// figures.
fn chuck_of(world: &World, name: &str, to: &str) -> Result<(String, Location, Accessory), String> {
    crate::fixture::tagged(world, Some(to))
        .into_iter()
        .find_map(|(n, e)| {
            let d = crate::fixture::def_of(world, &e)?;
            let a = d.accessory.filter(crate::accessory::chuck::is_chuck)?;
            (!d.fixed).then(|| (n, model::transform_of(world, &e).unwrap_or_default(), a))
        })
        .ok_or_else(|| {
            format!(
                "{name}: setup '{to}' has no chuck to take the part - bind a three-jaw, four-jaw or collet chuck to it that turns with the part (not fixed)"
            )
        })
}

/// Where the chuck holds the part, in its own frame from its face: the jaws of a jaw chuck
/// (from the step, or the face), or the nose of a collet chuck.
fn jaw_span(a: &Accessory) -> Option<(f64, f64)> {
    match a {
        Accessory::ThreeJawChuck(c) | Accessory::FourJawChuck(c) => {
            Some((if c.stepped() { c.step_height } else { 0.0 }, c.jaw_height))
        }
        Accessory::ColletChuck(c) => Some((-c.nose_length, 0.0)),
        _ => None,
    }
}

/// Every check, in order; the grab when all pass.
fn build(world: &World, from: &str, to: &str, tr: (&str, Entity, &TransferOp), ahead: &[ProgramOp]) -> Result<Grab, String> {
    let (name, _, t) = tr;
    if let Some(why) = crate::operation::transfer::grip_problem(name, t) {
        return Err(why);
    }
    let cut = the_cut(world, from, tr)?;
    if cut.kept != crate::turning::PartKept::CutOff {
        return Err(format!(
            "{name}: the part-off cut '{}' keeps the piece in the main chuck - a transfer hands over the piece cut off the free end",
            cut.op
        ));
    }
    let origin = crate::setup_turn::wcs_origin(world, from);
    let (r, station) = crate::stock_sim::deepest_cut(&cut.moves, [origin.x, origin.y])
        .ok_or_else(|| format!("{name}: the part-off cut '{}' has no cutting move", cut.op))?;
    if r > crate::stock_sim::SEVER_TOL {
        return Err(format!(
            "{name}: the part-off cut '{}' stops at diameter {:.3} mm - it does not cut through, so the piece is still joined to the bar",
            cut.op,
            2.0 * r
        ));
    }
    // The blade's CL is its band's centre; the whole kerf stands on the chuck side.
    let flank = station + 0.5 * cut.width;
    let stock = model::stock_world_aabb_for(world, Some(from)).ok_or_else(|| format!("{name}: setup '{from}' states no stock to hand over"))?;
    if !(flank > stock.min.z && flank < stock.max.z) {
        return Err(format!(
            "{name}: the kerf flank at z {flank:.3} is outside the stock of setup '{from}' (z {:.3}..{:.3})",
            stock.min.z, stock.max.z
        ));
    }
    let len = stock.max.z - flank;
    if t.grip_length > len + FRAME_TOL {
        return Err(format!(
            "{name}: the grip length {} mm is longer than the piece the transfer hands over: {len:.3} mm, from the kerf at z {flank:.3} to the stock end at z {:.3}",
            t.grip_length, stock.max.z
        ));
    }
    if t.phase_deg.is_none()
        && let Some((op, _, _)) = ahead.iter().find(|(_, e, o)| !round(world, o, e, origin))
    {
        return Err(format!(
            "{name}: stage 1 (setup '{from}') cuts the part with '{op}', so the piece may not be round - the transfer must state its C phase (phase sync) to hand it over"
        ));
    }
    let (chuck, at, figures) = chuck_of(world, name, to)?;
    let up = transform_point(Point3::new(0.0, 0.0, 1.0), Point3::ZERO, at.rot);
    if (up.z - 1.0).abs() > FRAME_TOL {
        return Err(format!("{name}: chuck '{chuck}' of setup '{to}' does not stand face up on the spindle line"));
    }
    let (j0, j1) = jaw_span(&figures)
        .ok_or_else(|| format!("{name}: chuck '{chuck}' of setup '{to}' states no jaws or nose to grip the part"))?;
    if j1 - t.grip_length < j0 - FRAME_TOL {
        return Err(format!(
            "{name}: the grip length {} mm is deeper than chuck '{chuck}' holds the part: z {j0:.3}..{j1:.3} from its face, {:.3} mm",
            t.grip_length,
            j1 - j0
        ));
    }
    let turn = frame_turn(world, name, from, to)?;
    let line = turn.apply(Point3::new(origin.x, origin.y, 0.0));
    if (line.x - at.pos.x).abs() > FRAME_TOL || (line.y - at.pos.y).abs() > FRAME_TOL {
        return Err(format!(
            "{name}: setup '{to}' holds the part off the axis of chuck '{chuck}': the main spindle line comes to x {:.3} y {:.3}, the chuck stands at x {:.3} y {:.3}",
            line.x, line.y, at.pos.x, at.pos.y
        ));
    }
    let want = at.pos.z + j1 - t.grip_length;
    let got = turn.apply(Point3::new(origin.x, origin.y, stock.max.z)).z;
    if (got - want).abs() > FRAME_TOL {
        return Err(format!(
            "{name}: setup '{to}' holds the part with its gripped end at z {got:.3}, but the transfer grips it at z {want:.3} (grip length {} below the jaw top at z {:.3} of chuck '{chuck}') - set the part alignment of '{to}' to match",
            t.grip_length,
            at.pos.z + j1
        ));
    }
    let handover = Handover { turn, stock: (stock.min, stock.max), flank };
    Ok(Grab {
        transfer: name.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        handover,
        chuck: (chuck, figures, at),
        grip: t.grip_length,
    })
}

/// The turn B's part alignment states from A to B, as a lattice turn that turns the part over.
fn frame_turn(world: &World, name: &str, from: &str, to: &str) -> Result<LatticeTurn, String> {
    let t = crate::setup_relative::transform_between(world, from, to).map_err(|e| format!("{name}: {e}"))?;
    let turn = LatticeTurn::from_matrix(crate::stock_sim::carry::matrix_of(t.rot), [t.pos.x, t.pos.y, t.pos.z])
        .map_err(|e| format!("{name}: setup '{to}' holds the part so that {e}"))?;
    if !turn.flips() {
        return Err(format!(
            "{name}: setup '{to}' does not hold the part end for end - the second spindle grips the free end, so its part alignment must turn the part over (180 deg about X or Y)"
        ));
    }
    Ok(turn)
}

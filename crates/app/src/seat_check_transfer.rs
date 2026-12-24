//! The chuck that takes the piece from a Transfer operation (#4599, `seat_check`).
//!
//! Provenance: our own design. General sub-spindle practice: the second spindle grips the free
//! end only as deep as the transfer states, so the piece does not lie on the chuck's face.
//!
//! ## The laws here
//!
//! - **The transfer is the word for the gap.** `transfer_carry::grab` proves that the piece
//!   stands the stated grip length in the jaws, on the axis of the chuck. Only that gap is
//!   said: with no working transfer the setup is judged as each other one.
//! - **The grip diameter is judged here.** An uncut round bar has its diameter as a number. A
//!   piece that stage 1 cut is read from its field, all round and over the whole grip: a
//!   difference of more than one grid cell holds the post, and what fits within the cell is
//!   compared with the machine by the user, as each stock that is known to a cell only.
//! - **Other steel of the setup is not judged**, and holds the post: the columns that the other
//!   rules read cannot be made from a turned program.

use flecs_ecs::prelude::World;

use super::{Finding, Hang, Level, NOT_KNOWN, Steel, finding, has_seat, other, unless_seen};
use crate::accessory::{Accessory, chuck::Grip};
use crate::geometry::Point3;
use crate::held_stock::TOL;
use crate::stock::StockShape;
use crate::transfer_carry::{self, Grab};
use crate::{active_program, model, setup};

/// In how many directions the piece is read round the chuck's axis.
const AROUND: u32 = 24;
/// The most heights that are read over the grip.
const HEIGHTS: u32 = 64;

/// Judge setup `name` when a transfer of setup `from` hands it the part. `false`: no working
/// transfer does, and nothing is said.
pub(super) fn judged(
    world: &World,
    (name, from): (&str, &str),
    tagged: &[Steel],
    word: Option<&Hang>,
    out: &mut Vec<Finding>,
) -> bool {
    let Some(Ok(grab)) = transfer_carry::grab(world, from, name) else { return false };
    let held = |s: &Steel, what: String| finding(&s.name, name, from, Level::Hold, NOT_KNOWN, what);
    for s in tagged.iter().filter(|s| has_seat(&s.def)) {
        if s.name != grab.chuck.0 {
            let why = format!("its seat cannot be judged: '{}' hands over a turned piece, and only the chuck that grips it is read", grab.transfer);
            out.push(held(s, why));
            continue;
        }
        match grip(world, &grab) {
            Ok(Fit::Exact) => {}
            Ok(Fit::WithinCell(cell)) => {
                let what = format!(
                    "its grip of {:.3} mm fits the piece that '{}' hands over to one grid cell, and that piece is read to {cell:.3} mm only",
                    other::grip_of(&grab.chuck.1),
                    grab.transfer
                );
                out.extend(unless_seen(held(s, what), word, s));
            }
            Ok(Fit::Off(what)) => {
                let mut f = held(s, what);
                f.kind = "fixture_off_the_stock";
                f.refusal = Some("set its grip diameter to the piece that the transfer hands over".into());
                out.push(f);
            }
            Err(why) => out.push(held(s, format!("its grip cannot be judged: {why}"))),
        }
    }
    true
}

/// How the chuck fits the piece.
enum Fit {
    Exact,
    /// Within one grid cell of this size.
    WithinCell(f64),
    /// Not: in words.
    Off(String),
}

fn grip(world: &World, grab: &Grab) -> Result<Fit, String> {
    let (_, chuck, at) = &grab.chuck;
    if let Accessory::ThreeJawChuck(c) | Accessory::FourJawChuck(c) = chuck
        && c.grip == Grip::Inside
    {
        return Err("an inside grip opens into the bore of the piece, which is not read".into());
    }
    let now = other::grip_of(chuck);
    if !(now.is_finite() && now > 0.0) {
        return Err("the chuck states no grip diameter".into());
    }
    if let Some(d) = uncut_bar(world, grab) {
        let (lo, hi) = grab.handover.kept_box();
        let off = (0.5 * (lo.x + hi.x) - at.pos.x).hypot(0.5 * (lo.y + hi.y) - at.pos.y);
        return Ok(if (d - now).abs() > TOL {
            Fit::Off(format!("it grips {now:.3} mm and the piece that '{}' hands over is {d:.3} mm", grab.transfer))
        } else if off > TOL {
            Fit::Off(format!("the piece that '{}' hands over stands {off:.3} mm off its axis", grab.transfer))
        } else {
            Fit::Exact
        });
    }
    let handed = transfer_carry::carried_stock(world, &grab.to)?;
    let cell = handed.cell;
    if !(cell.is_finite() && cell > 0.0) {
        return Err("the piece has no grid".into());
    }
    let end = grab.handover.gripped_end();
    // The end face and the jaw top are edges: read inside them.
    let edge = cell.min(0.25 * grab.grip);
    let step = (grab.grip - 2.0 * edge) / f64::from(HEIGHTS - 1);
    let mut worst = 0.0_f64;
    for i in 0..HEIGHTS {
        let z = end + edge + step * f64::from(i);
        for k in 0..AROUND {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / f64::from(AROUND)).sin_cos();
            let d = handed.kept.distance(Point3::new(at.pos.x + 0.5 * now * cos, at.pos.y + 0.5 * now * sin, z));
            if !d.is_finite() {
                return Err("the piece cannot be read where the jaws are".into());
            }
            if d.abs() > worst.abs() {
                worst = d;
            }
        }
    }
    Ok(if worst.abs() <= cell {
        Fit::WithinCell(cell)
    } else {
        Fit::Off(format!(
            "it grips {now:.3} mm, and the piece that '{}' hands over stands at least {:.3} mm {} there",
            grab.transfer,
            worst.abs(),
            if worst > 0.0 { "inside that" } else { "past that" }
        ))
    })
}

/// The diameter of the piece, when it is a round bar that nothing cut before the transfer.
fn uncut_bar(world: &World, grab: &Grab) -> Option<f64> {
    if active_program::active(world).first().is_none_or(|(n, _)| *n != grab.transfer) {
        return None;
    }
    let shape = setup::stock_entity(world, Some(&grab.from)).and_then(|e| model::stock_def_of(world, &e))?;
    let StockShape::Cylinder { diameter, .. } = shape else { return None };
    // It stands on the spindle axis: its box is as wide as its diameter.
    let (lo, hi) = grab.handover.kept_box();
    let (across, _) = camcraft_sim::chuck::round_stock(lo, hi).ok()?;
    ((across - diameter).abs() <= TOL).then_some(diameter)
}

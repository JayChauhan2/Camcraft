//! #7370: the capsules that the tool's disc sweeps along a plan, and the
//! stock read under them, for the level read of the 2D arms in place of the
//! plan's XY box. Provenance: our own design notes; the capsule of a chord
//! grown by the tool radius is standard computational geometry. No vendor
//! material.

use super::{Point2, PriorCell, Toolpath, arc_radii};
use crate::cl::{ArcPlane, Move};
use crate::stock_sim::{Capsule, SweptTop};

/// The path note when the sweep of a plan is too long to read, and stock
/// over the Top stands in its box.
pub(super) const BOX_READ_NOTE: &str = "Stock at start: the path is too long to read the stock along it, so the levels read the stock over \
     the whole box of the path. A pass at Top Z can run in air";

/// The capsules that hold the tool's disc of radius `r` along `mv` in XY:
/// one for each chord, grown by the chord's sagitta on an XY arc. `None`
/// for a vertical-plane arc and an arc with no radius.
pub(super) fn chord_sweeps(mv: &Move, r: f64) -> Option<Vec<Capsule>> {
    let chords = mv.chords(0.01);
    let extra = match mv.arc {
        None => 0.000_001, // Include sub-micron segments collapsed by capsule_region.
        Some(arc) if arc.plane.is_xy() => {
            let (radius, mismatch) = arc_radii(mv)?;
            // Each chord spans at most a full turn / chord count.
            // Bound its actual sagitta even if tessellation was capped.
            let half_angle = std::f64::consts::PI / chords.len() as f64;
            radius * (2.0 * (half_angle * 0.5).sin().powi(2)) + 2.0 * mismatch + 0.000_001
        }
        Some(_) => return None,
    };
    (!chords.is_empty()).then(|| chords.into_iter().map(|(a, b)| Capsule { a, b, r: r + extra }).collect())
}

/// The capsule of a vertical-plane arc: its whole circle along its own
/// axis, at the middle of its travel across it, grown by half that travel.
fn upright_arc_sweep(mv: &Move, r: f64) -> Option<Capsule> {
    let arc = mv.arc?;
    let rad = arc_radii(mv)?.0;
    let (lo, hi) = (arc.center.x - rad, arc.center.x + rad);
    let across = |from: f64, to: f64| ((from + to) * 0.5, r + (to - from).abs() * 0.5);
    match arc.plane {
        ArcPlane::Xy => None,
        ArcPlane::Xz => {
            let (y, r) = across(mv.from.y, mv.to.y);
            Some(Capsule { a: Point2::new(lo, y), b: Point2::new(hi, y), r })
        }
        ArcPlane::Yz => {
            let (x, r) = across(mv.from.x, mv.to.x);
            Some(Capsule { a: Point2::new(x, lo), b: Point2::new(x, hi), r })
        }
    }
}

/// The highest stock that the tool's disc of radius `r` can meet along
/// `path`, rapids included, on the grid the program ahead leaves.
pub(super) fn sweep_top(path: &Toolpath, r: f64, prior: &mut PriorCell) -> SweptTop {
    let mut capsules = Vec::with_capacity(path.moves.len());
    for mv in &path.moves {
        match chord_sweeps(mv, r) {
            Some(chords) => capsules.extend(chords),
            None => match upright_arc_sweep(mv, r) {
                Some(c) => capsules.push(c),
                None => return SweptTop::NoReading,
            },
        }
    }
    prior.swept_top(&capsules)
}

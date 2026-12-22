//! #7370: the region that the tool's disc sweeps along a plan, for the
//! level read of the 2D arms in place of the plan's XY box. Provenance:
//! our own design notes; the capsule of a chord grown by the tool radius
//! is standard computational geometry. No vendor material.

use super::{Point2, Region, Toolpath, arc_radii, rect, swept_bounds};
use crate::cl::Move;
use crate::machining2d::capsule_region;

/// A plan with more moves than this is read over its box (the union of
/// its capsules costs too much time; the box holds the sweep).
const MAX_SWEPT_MOVES: usize = 4000;

/// The capsules that hold the tool's disc of radius `r` along `mv` in XY:
/// one for each chord, grown by the chord's sagitta on an XY arc. `None`
/// for a vertical-plane arc, an arc with no radius, or a failed capsule.
pub(super) fn chord_sweeps(mv: &Move, r: f64) -> Option<Vec<Region>> {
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
    if chords.is_empty() {
        return None;
    }
    chords.into_iter().map(|(a, b)| capsule_region(a, b, r + extra).ok()).collect()
}

/// The region that the tool's disc of radius `r` sweeps along `path`,
/// clipped to `bounds`, the box of the same path ([`swept_bounds`]). A
/// vertical-plane arc adds its own box. The box itself when the sweep
/// cannot be built or the path is too long; `None` only when the box is
/// no region.
pub(super) fn swept_region(path: &Toolpath, r: f64, bounds: (Point2, Point2)) -> Option<Region> {
    let boxed = rect(bounds)?;
    if path.moves.len() > MAX_SWEPT_MOVES {
        return Some(boxed);
    }
    let mut loops = Vec::new();
    for mv in &path.moves {
        let parts = match chord_sweeps(mv, r) {
            Some(caps) => caps,
            None if mv.arc.is_some_and(|a| !a.plane.is_xy()) => {
                match swept_bounds(&Toolpath::new(vec![*mv]), r).ok().and_then(rect) {
                    Some(b) => vec![b],
                    None => return Some(boxed),
                }
            }
            None => return Some(boxed),
        };
        loops.extend(parts.iter().flat_map(|p| p.loops().iter().cloned()));
    }
    let swept = Region::union_all(loops).and_then(|u| u.intersect(&boxed));
    Some(swept.ok().filter(|s| !s.is_empty()).unwrap_or(boxed))
}

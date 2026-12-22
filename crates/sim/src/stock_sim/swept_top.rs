//! #7370: the highest column that a set of capsules (the tool's disc along
//! the chords of a plan) can meet. Each capsule tests only the cells near
//! it, so the cost follows the path and not its box. Provenance: our own
//! design notes; the distance of a point to a segment is standard
//! computational geometry. No vendor material.

use super::{Columns, ProgramAhead, StockAtStart};
use crate::geo2d::Point2;

/// The disc of radius `r` swept along the segment from `a` to `b`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capsule {
    pub a: Point2,
    pub b: Point2,
    pub r: f64,
}

/// The read of one set of capsules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SweptTop {
    /// The highest column that a capsule can meet.
    Top(f64),
    /// No column was read, or a column has no verdict: unknown, never air.
    NoReading,
    /// The capsules cover more than [`MAX_CELL_TESTS`] cells.
    TooLong,
}

/// The most cells one read tests, repeats included: a bound of its time.
pub const MAX_CELL_TESTS: usize = 400_000_000;

/// The highest column of `dex` that a capsule can meet: every cell whose
/// centre lies within one cell diagonal of a capsule, the law of
/// [`super::region_top`]. The grid's columns outside its lattice do not
/// count, as there.
pub fn swept_top(capsules: &[Capsule], dex: &Columns<'_>) -> SweptTop {
    swept_top_within(capsules, dex, MAX_CELL_TESTS)
}

pub(super) fn swept_top_within(capsules: &[Capsule], dex: &Columns<'_>, max_tests: usize) -> SweptTop {
    let cell = dex.cell();
    let pad = cell * std::f64::consts::SQRT_2;
    let good = |c: &Capsule| [c.a.x, c.a.y, c.b.x, c.b.y, c.r + pad].into_iter().all(f64::is_finite) && c.r >= 0.0;
    if !(cell > 0.0 && capsules.iter().all(good)) {
        return SweptTop::NoReading;
    }
    // The cost first: a read that is too long tests no cell.
    let tests = capsules.iter().flat_map(|c| rows(c, c.r + pad, dex)).try_fold(0_usize, |sum, (_, row)| {
        sum.checked_add(row.len()).filter(|n| *n <= max_tests)
    });
    if tests.is_none() {
        return SweptTop::TooLong;
    }
    let mut top: Option<f64> = None;
    for c in capsules {
        let reach = c.r + pad;
        let (dx, dy) = (c.b.x - c.a.x, c.b.y - c.a.y);
        let len2 = dx * dx + dy * dy;
        for (iy, row) in rows(c, reach, dex) {
            for ix in row {
                let q = dex.center(ix, iy);
                let t = if len2 > 0.0 { (((q.x - c.a.x) * dx + (q.y - c.a.y) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let (ex, ey) = (q.x - c.a.x - dx * t, q.y - c.a.y - dy * t);
                if ex * ex + ey * ey <= reach * reach {
                    let z = dex.top_at(ix, iy);
                    if z.is_nan() {
                        return SweptTop::NoReading;
                    }
                    top = Some(top.map_or(z, |a| a.max(z)));
                }
            }
        }
    }
    top.filter(|z| z.is_finite()).map_or(SweptTop::NoReading, SweptTop::Top)
}

/// The cells of each grid row that can lie within `reach` of the segment
/// of `c`: the part of the segment near the row, grown by `reach` in X.
fn rows<'a>(c: &'a Capsule, reach: f64, dex: &'a Columns<'_>) -> impl Iterator<Item = (usize, std::ops::Range<usize>)> + 'a {
    let (cell, o) = (dex.cell(), dex.origin());
    // One cell more on each side for the rounding; the distance decides.
    let span = move |lo: f64, hi: f64, origin: f64, n: usize| {
        let first = ((lo - origin) / cell - 1.5).floor().clamp(0.0, n as f64) as usize;
        let last = ((hi - origin) / cell + 1.5).ceil().clamp(0.0, n as f64) as usize;
        first..last
    };
    let (dx, dy) = (c.b.x - c.a.x, c.b.y - c.a.y);
    span(c.a.y.min(c.b.y) - reach, c.a.y.max(c.b.y) + reach, o.y, dex.ny()).map(move |iy| {
        let y = dex.center(0, iy).y;
        let (t0, t1) = if dy.abs() > 1e-9 {
            let (p, q) = ((y - reach - c.a.y) / dy, (y + reach - c.a.y) / dy);
            (p.min(q).clamp(0.0, 1.0), p.max(q).clamp(0.0, 1.0))
        } else {
            (0.0, 1.0)
        };
        let (x0, x1) = (c.a.x + dx * t0, c.a.x + dx * t1);
        (iy, span(x0.min(x1) - reach, x0.max(x1) + reach, o.x, dex.nx()))
    })
}

impl<P: ProgramAhead> StockAtStart<P> {
    /// [`swept_top`] on the grid that the program ahead leaves standing.
    /// [`SweptTop::NoReading`] when no grid can be read.
    pub fn swept_top(&mut self, capsules: &[Capsule]) -> SweptTop {
        self.left().map_or(SweptTop::NoReading, |d| swept_top(capsules, &Columns::of_grid(d)))
    }
}

#[cfg(test)]
#[path = "swept_top_tests.rs"]
mod tests;

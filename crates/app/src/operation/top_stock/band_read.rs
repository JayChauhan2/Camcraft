//! #7205 and #6555: the picked-ring band read, checked against the
//! actual tool sweep in both plans. Provenance: our own design notes.

use super::swept_read::chord_sweeps;
use super::{LevelStock, PriorCell, Region, Toolpath};

impl LevelStock<'_> {
    pub(in crate::operation) fn reread_rings<E>(
        &self,
        prior: &mut PriorCell,
        notes: &mut Vec<String>,
        raw: Option<f64>,
        first: &Toolpath,
        band: Option<&Region>,
        mut plan: impl FnMut(Option<f64>, &mut PriorCell) -> Result<Toolpath, E>,
    ) -> Result<Option<Toolpath>, E> {
        if let (Some(band), Some(top), Some(raw)) = (band, self.top, raw)
            && raw > top + super::super::Z_TOL
            && self.doubt.is_none()
            && prior.has_ahead()
            && let Some(z) = self.remaining(band, prior).filter(|z| *z <= top)
            // Both plans must also prove the sweep outside the band.
            && self.band_covers_sweep(first, band, prior, top)
            && let Ok(again) = plan(Some(z), prior)
            && self.band_covers_sweep(&again, band, prior, top)
        {
            return Ok(Some(again));
        }
        self.reread(prior, notes, raw, first, plan, |p| p)
    }

    fn band_covers_sweep(&self, path: &Toolpath, band: &Region, prior: &mut PriorCell, top: f64) -> bool {
        !path.moves.is_empty() && path.moves.iter().all(|mv| {
            // A vertical-plane arc, an arc with no radius or a failed
            // capsule has no sweep to prove.
            let Some(sweeps) = chord_sweeps(mv, self.tool_r) else {
                return false;
            };
            sweeps.into_iter().all(|sweep| match sweep.difference(band) {
                Ok(outside) if outside.is_empty() => true,
                Ok(_) => prior.lowered_top(f64::MAX, &sweep).is_some_and(|z| z <= top),
                Err(_) => false,
            })
        })
    }
}

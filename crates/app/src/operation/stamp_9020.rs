//! The scoped salt of #9020: a Bore's rapid down to each hole stops at
//! its R plane (`top_z`, "R plane (feed starts here)") and the feed starts
//! there, where it started at the plunge height over the hole's top; with
//! Retract Z set, the holes link at the retract plane, where they linked
//! at clearance. The path moves on unchanged inputs, so a cache made
//! before reads Stale once. Every Bore is in scope: Rings and Helical
//! both read the R plane. Every other kind keeps its stamp.
//! Provenance: our own staleness design (`stamp`, the #3704 law, the
//! #8279 pattern); no vendor material.

use std::hash::Hasher;

use super::OpParams;

/// Write the #9020 salt into `h` for a Bore.
pub(in crate::operation) fn write(params: &OpParams, h: &mut std::hash::DefaultHasher) {
    if matches!(params, OpParams::Bore { .. }) && !skip_salt() {
        h.write(b"bore-r-plane-retract-9020");
    }
}

#[cfg(test)]
thread_local! {
    /// Test seam: digest as a document saved before the salt did.
    static SKIP_BORE_R_PLANE_SALT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn skip_salt() -> bool {
    SKIP_BORE_R_PLANE_SALT.with(std::cell::Cell::get)
}

#[cfg(not(test))]
const fn skip_salt() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{AddTool, History, ImportModel};
    use crate::geometry::{Point3, cube};
    use crate::operation::{OpType, SrcRef, current_stamp, seed_params};

    const TOOL: &str = "EM-0600-4FL";

    fn world() -> flecs_ecs::prelude::World {
        let world = crate::world::new_world();
        let mut h = History::default();
        h.execute(&world, ImportModel::from_mesh("part", cube(Point3::new(-5.0, -5.0, 0.0), Point3::new(5.0, 5.0, 10.0))));
        let tool = crate::tools::catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
        h.execute(&world, AddTool::new(&world, TOOL, tool).expect("tool"));
        world
    }

    /// The stamp of `kind`'s seed as a cache made before #9020 has it, and
    /// the stamp now.
    fn seed_stamps(kind: OpType) -> (u64, u64) {
        let world = world();
        let (part, p) = (SrcRef::Entity("part".into()), seed_params(kind.ordinal()));
        let at = |before: bool| {
            SKIP_BORE_R_PLANE_SALT.with(|c| c.set(before));
            let s = current_stamp(&world, TOOL, &part, &p, "B", None).expect("digest").0;
            SKIP_BORE_R_PLANE_SALT.with(|c| c.set(false));
            s
        };
        (at(true), at(false))
    }

    #[test]
    fn a_bore_cache_made_before_9020_reads_stale() {
        let (old, now) = seed_stamps(OpType::Bore);
        assert_ne!(old, now, "a Bore must read stale");
    }

    #[test]
    fn the_kinds_whose_path_does_not_change_keep_their_stamp() {
        for kind in [OpType::Drill, OpType::Thread, OpType::Circular, OpType::Pocket] {
            let (old, now) = seed_stamps(kind);
            assert_eq!(old, now, "{kind:?} keeps its stamp");
        }
    }

    #[test]
    fn the_stamp_writes_the_salt() {
        let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/operation/stamp.rs")).expect("stamp.rs");
        assert!(src.contains("stamp_9020::write(params, &mut h)"), "stamp_full must call the #9020 salt");
    }
}

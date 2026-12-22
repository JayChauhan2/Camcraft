//! The scoped salt of #7370: the level read of the 2D Contour (on picked
//! geometry, a sketch or an open boundary), 2D Offset, 2D Adaptive and
//! Circular arms looks over the sweep of the plan, not over its box. Where
//! stock stood only at a corner of the box, the level at Top goes: those
//! caches read Stale once. Every other op keeps its stamp.
//! Provenance: our own staleness design (`stamp`, the #3704 law); no vendor
//! material.

use std::hash::Hasher;

use super::OpParams;

/// Whether this op is of a kind whose arm reads its levels over the plan.
pub(super) fn applies(params: &OpParams) -> bool {
    matches!(params, OpParams::Contour { .. } | OpParams::Offset2D { .. } | OpParams::Adaptive2D { .. } | OpParams::Circular { .. })
}

/// Write the #7370 salt into `h` where [`applies`] holds.
pub(super) fn write(params: &OpParams, h: &mut std::hash::DefaultHasher) {
    if applies(params) {
        h.write(b"level-read-over-the-sweep-7370");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation::{OpType, seed_params};

    #[test]
    fn the_salt_moves_the_digest_of_the_arms_that_read_over_the_plan_only() {
        let digest = |p: &OpParams| {
            let mut h = std::hash::DefaultHasher::new();
            write(p, &mut h);
            h.finish()
        };
        let empty = std::hash::DefaultHasher::new().finish();
        for kind in [OpType::Contour, OpType::Offset2D, OpType::Adaptive2D, OpType::Circular] {
            assert_ne!(digest(&seed_params(kind.ordinal())), empty, "{kind:?} reads stale once");
        }
        for kind in [OpType::Pocket, OpType::Face] {
            assert_eq!(digest(&seed_params(kind.ordinal())), empty, "{kind:?} keeps its stamp");
        }
    }

    #[test]
    fn the_stamp_writes_the_salt() {
        let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/operation/stamp.rs")).expect("stamp.rs");
        assert!(src.contains("stamp_7370::write(params, &mut h)"), "stamp_full must call the scoped salt");
    }
}

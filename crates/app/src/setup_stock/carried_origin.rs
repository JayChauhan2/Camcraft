//! Which setup's block the carried stock stands on (#8737): the origin
//! walk behind `setup_stock`'s carried origin readers.
//!
//! Provenance: our own design; the walk mirrors the program sim's setup
//! walk (`stock_sim_carry::step_setups` and `walk`), behaviour only. No
//! vendor implementation inspected.

use flecs_ecs::prelude::World;

use crate::setup;
use crate::setup_stock::{StockSource, effective, previous};

/// The carried origin of a `StockSource::FromPrevious` setup: the setup
/// whose own stock block the carried read stands on, with the target
/// setup. `None` when the setup uses its own stock or the carried chain
/// has no end. `require_valid_carry` refuses when an edge the program
/// sim verifies on the way to the target is not one the sim takes there:
/// not a carry, and not a clip between two setups on one machine.
pub(super) fn walk(
    world: &World,
    setup: Option<&str>,
    require_valid_carry: bool,
) -> Option<(String, String)> {
    let target = setup::effective(world, setup)?;
    if effective(world, &target) != Some(StockSource::FromPrevious) {
        return None;
    }
    // #8737: a setup the program never enters is not a step of the
    // program sim's walk (`stock_sim_carry::step_setups`): it cuts
    // nothing and passes through what it received, so the walk steps
    // over it to the setup the program last entered. The skip applies
    // while the program has operations; a program without them keeps
    // the declaration-driven stop (#8681): there the empty setup
    // stands, and the sim stops on its own copy too. A suppressed
    // operation is in the document and not in the program
    // (`active_program`), so its setup is no step either.
    let active = crate::active_program::active(world);
    let skip = !active.is_empty();
    let order = setup::names(world);
    let at = setup::rank(&order, Some(target.as_str()));
    // The setups the program enters before the target, in program order.
    let entered: Vec<String> = active
        .into_iter()
        .filter_map(|(_, e)| crate::model::operation_of(world, &e))
        .filter_map(|op| setup::effective(world, op.setup.as_deref()))
        .filter(|s| setup::rank(&order, Some(s.as_str())) < at)
        .collect();
    let limit = order.len();
    let mut cur = target.clone();
    for _ in 0..limit {
        if skip && !entered.contains(&cur) {
            let Some(behind) = previous(world, &cur) else { break };
            cur = behind;
            continue;
        }
        // The declared walk: it stops where the chain of carrying
        // setups ends, at the setup that starts its own block.
        if effective(world, &cur) != Some(StockSource::FromPrevious) {
            break;
        }
        let prev = previous(world, &cur)?;
        // #8681: the declaration-driven walk of a program without
        // operations - the read stands on the edges of that chain, and
        // each one is verified as a carry here.
        if !skip && require_valid_carry
            && !matches!(
                crate::stock_sim::carry::hop(world, Some(prev.as_str()), Some(cur.as_str())),
                Ok(crate::stock_sim::carry::Hop::Carry(_))
            )
        {
            return None;
        }
        cur = prev;
    }
    if cur == target || effective(world, &cur) == Some(StockSource::FromPrevious) {
        return None;
    }
    // The carry edges the program sim verifies on the way to the target
    // are the neighbours of the list the program enters before the
    // target, with the target added - never a hop of the declaration
    // chain the sim does not take as adjacent. The origin the walk
    // stopped at stands in the list even when no operation runs in it:
    // without it an empty list holds the target alone and no edge is
    // checked, so a refused carry would still hand out its block.
    // Each of those edges must be one the sim takes on that hop: the
    // answer comes from the sim's own hop function
    // (`stock_sim_carry::hop`, which the walk calls), so a carry, or a
    // clip between two setups on one machine, goes on and every other
    // answer refuses. A new block on the way makes the carried read
    // stand on a block the sim never gave the target, so the read
    // refuses (fail closed). An edge before the origin leaves the
    // origin's own block untouched and is not read.
    if require_valid_carry && skip {
        let mut list = entered;
        if !list.contains(&cur) {
            list.insert(0, cur.clone());
        }
        list.push(target.clone());
        let from = list.iter().position(|s| s == &cur).unwrap_or(0);
        for pair in list[from..].windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a == b {
                continue;
            }
            match crate::stock_sim::carry::hop(world, Some(a.as_str()), Some(b.as_str())) {
                Ok(crate::stock_sim::carry::Hop::Carry(_)) => {}
                // #8790 rework: the sim enters a same-hold setup by a
                // clip on one machine (#404), and the shared hop answer
                // is the walk's own - it never differs.
                Ok(crate::stock_sim::carry::Hop::Clip) => {}
                _ => return None,
            }
        }
    }
    Some((cur, target))
}

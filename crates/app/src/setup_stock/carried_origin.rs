//! Which setup's block the carried stock stands on (#8737): the origin
//! walk behind `setup_stock`'s carried origin readers.
//!
//! Provenance: our own design; the walk mirrors the program sim's setup
//! walk (`stock_sim_carry::step_setups` and `walk`), behaviour only. No
//! vendor implementation inspected.

use flecs_ecs::prelude::World;

use crate::setup;
use crate::setup_stock::{StockSource, effective, previous};

/// The setups the program enters: the effective setup of each program
/// operation (#8737). A setup with no operation is never a step of the
/// program sim's walk (`stock_sim_carry::step_setups`), so it cuts
/// nothing and passes through what it received.
fn entered_setups(world: &World) -> Vec<String> {
    crate::setup::operation_order(world)
        .into_iter()
        .filter_map(|(_, e)| crate::model::operation_of(world, &e))
        .filter_map(|op| crate::setup::effective(world, op.setup.as_deref()))
        .collect()
}

/// The carried origin of a `StockSource::FromPrevious` setup: the setup
/// whose own stock block the carried read stands on, with the target
/// setup. `None` when the setup uses its own stock or the carried chain
/// has no end. `require_valid_carry` refuses when a carry edge the
/// program sim verifies is not a carry.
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
    // nothing and passes through what it received. The walk steps over
    // it to the setup the program last entered, and the carry verified
    // on the jump is the one the sim verifies: the edge from the setup
    // behind to the target. A program without operations keeps the
    // declaration-driven stop (#8681): there the empty setup stands,
    // and the sim stops on its own copy too.
    let entered = entered_setups(world);
    let limit = setup::names(world).len();
    let mut cur = target.clone();
    for _ in 0..limit {
        if !entered.is_empty() && !entered.contains(&cur) {
            let Some(behind) = previous(world, &cur) else { break };
            if require_valid_carry {
                match crate::stock_sim::carry::entry(world, Some(&behind), Some(&target)) {
                    Ok(crate::stock_sim::carry::Entry::Carry(_)) => {}
                    _ => return None,
                }
            }
            cur = behind;
            continue;
        }
        // The declared walk: it stops where the chain of carrying
        // setups ends, at the setup that starts its own block.
        if effective(world, &cur) != Some(StockSource::FromPrevious) {
            break;
        }
        let prev = previous(world, &cur)?;
        if require_valid_carry {
            match crate::stock_sim::carry::entry(world, Some(&prev), Some(&cur)) {
                Ok(crate::stock_sim::carry::Entry::Carry(_)) => {}
                _ => return None,
            }
        }
        cur = prev;
    }
    if cur == target || effective(world, &cur) == Some(StockSource::FromPrevious) {
        return None;
    }
    Some((cur, target))
}
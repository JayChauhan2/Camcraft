//! Pins of the stage catalogue (#7710).

use super::{CATALOGUE, row};
use crate::verdict::Stage;

/// Every `Stage` value. The match has no wildcard: a new value does not
/// compile here until it is listed, and then the test below asks for its row.
fn every_stage() -> Vec<Stage> {
    let all = vec![
        Stage::Recipe,
        Stage::Region,
        Stage::Guide,
        Stage::Order,
        Stage::Load,
        Stage::Link,
        Stage::Entry,
        Stage::Exit,
        Stage::Boundary,
        Stage::Distance,
        Stage::Finish,
        Stage::Fit,
    ];
    for s in &all {
        match s {
            Stage::Recipe
            | Stage::Region
            | Stage::Guide
            | Stage::Order
            | Stage::Load
            | Stage::Link
            | Stage::Entry
            | Stage::Exit
            | Stage::Boundary
            | Stage::Distance
            | Stage::Finish
            | Stage::Fit => {}
        }
    }
    all
}

#[test]
fn each_stage_has_one_row_and_the_list_is_pinned() {
    let all = every_stage();
    for s in &all {
        let rows = CATALOGUE.iter().filter(|r| r.stage == *s).count();
        assert_eq!(rows, 1, "the stage {s:?} has {rows} catalogue rows: add exactly one");
        assert!(row(*s).is_some(), "{s:?}");
    }
    assert_eq!(CATALOGUE.len(), all.len(), "a row names no stage of the list");
    let names: Vec<&str> = CATALOGUE.iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        ["Recipe", "Region", "Guide", "Order", "Load", "Link", "Entry", "Exit", "Boundary", "Distance", "Finish", "Fit"]
    );
}

#[test]
fn each_row_reads_and_gives_typed_ports() {
    for r in CATALOGUE {
        assert!(!r.inputs.is_empty(), "{} reads nothing", r.name);
        assert!(!r.outputs.is_empty(), "{} gives nothing", r.name);
        let ports: Vec<_> = r.inputs.iter().chain(r.outputs).chain(r.params).collect();
        for p in &ports {
            assert!(!p.name.is_empty() && !p.ty().is_empty(), "{}: a port with no name or type", r.name);
        }
        for side in [r.inputs, r.outputs, r.params] {
            let mut names: Vec<_> = side.iter().map(|p| p.name).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), side.len(), "{}: two ports of one side share a name", r.name);
        }
    }
    let region = row(Stage::Guide).map(|r| r.inputs[0].ty());
    assert_eq!(region, Some("camcraft_pathkernel::region::KernelRegion"), "the type is the kernel's own name");
}

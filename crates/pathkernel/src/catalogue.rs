//! The stage catalogue (#7710): each `Stage` value with its typed input,
//! output and parameter ports, read off the stage traits and functions.
//! Provenance: our own design notes `docs/design/custom-ops.md` (sub-issue 1,
//! rule 3) and `docs/design/path-kernel-k0-rev3.md` section 4.
//!
//! A port names a value and its Rust type. The type is the compiler's name
//! of the kernel type (`std::any::type_name`), so a port cannot name a type
//! that does not exist. A stage with no row fails the catalogue test.

use std::any::type_name;

use crate::boundary::{BoundaryField, CornerPlace, FieldInput};
use crate::distance::{DistInput, DistanceField};
use crate::entry::{Entry, EntryChoice, Exit, Seed};
use crate::finish::{Finish, FinishInput};
use crate::fit::FitArc;
use crate::frame::{ToolShape, WorkPlane};
use crate::guide::{GuideChoice, GuideSet};
use crate::link::{Hop, Level, LinkPolicy, LinkTally};
use crate::load::{Controlled, LoadControl, StockRead};
use crate::order::{OrderChoice, OrderedSet};
use crate::plan::Cut;
use crate::recipe::Recipe;
use crate::recipe_spiral::{SpiralPlan, SpiralRecipe};
use crate::region::{Bounds, KernelRegion, MaterialSide};
use crate::selection::Selection;
use crate::verdict::Stage;
use crate::{Point2, Region};

/// One port of a stage: the name of the value and its Rust type.
#[derive(Clone, Copy, Debug)]
pub struct Port {
    pub name: &'static str,
    ty: fn() -> &'static str,
}

impl Port {
    const fn of(name: &'static str, ty: fn() -> &'static str) -> Self {
        Port { name, ty }
    }

    /// The Rust type of the value, as the compiler names it.
    #[must_use]
    pub fn ty(&self) -> &'static str {
        (self.ty)()
    }
}

/// The row of one stage: what it reads, what it gives and what it is set by.
#[derive(Clone, Copy, Debug)]
pub struct StageRow {
    pub stage: Stage,
    pub name: &'static str,
    pub inputs: &'static [Port],
    pub outputs: &'static [Port],
    pub params: &'static [Port],
}

/// Each stage of the kernel, in the order of the `Stage` values.
pub const CATALOGUE: &[StageRow] = &[
    StageRow {
        stage: Stage::Recipe,
        name: "Recipe",
        inputs: &[Port::of("recipe", type_name::<SpiralRecipe<'static>>)],
        outputs: &[Port::of("plan", type_name::<SpiralPlan>)],
        params: &[Port::of("choices", type_name::<Recipe>)],
    },
    StageRow {
        stage: Stage::Region,
        name: "Region",
        inputs: &[Port::of("selection", type_name::<Selection>)],
        outputs: &[Port::of("region", type_name::<KernelRegion>)],
        params: &[
            Port::of("material", type_name::<MaterialSide>),
            Port::of("bounds", type_name::<Bounds>),
            Port::of("plane", type_name::<WorkPlane>),
            Port::of("tool", type_name::<ToolShape>),
            Port::of("leave", type_name::<f64>),
        ],
    },
    StageRow {
        stage: Stage::Guide,
        name: "Guide",
        inputs: &[Port::of("region", type_name::<KernelRegion>)],
        outputs: &[Port::of("guides", type_name::<GuideSet>)],
        params: &[Port::of("choice", type_name::<GuideChoice>), Port::of("tol", type_name::<f64>)],
    },
    StageRow {
        stage: Stage::Order,
        name: "Order",
        inputs: &[
            Port::of("guides", type_name::<GuideSet>),
            Port::of("region", type_name::<KernelRegion>),
            Port::of("stock", type_name::<Option<Region>>),
        ],
        outputs: &[Port::of("ordered", type_name::<OrderedSet>)],
        params: &[Port::of("choice", type_name::<OrderChoice>)],
    },
    StageRow {
        stage: Stage::Load,
        name: "Load",
        inputs: &[
            Port::of("ordered", type_name::<OrderedSet>),
            Port::of("region", type_name::<KernelRegion>),
            Port::of("stock", type_name::<dyn StockRead>),
        ],
        outputs: &[Port::of("controlled", type_name::<Controlled>)],
        params: &[Port::of("control", type_name::<LoadControl>), Port::of("tool_r", type_name::<f64>)],
    },
    StageRow {
        stage: Stage::Link,
        name: "Link",
        inputs: &[
            Port::of("from", type_name::<Cut>),
            Port::of("to", type_name::<Cut>),
            Port::of("region", type_name::<KernelRegion>),
            Port::of("level", type_name::<Level<'static>>),
        ],
        outputs: &[Port::of("hop", type_name::<Hop>), Port::of("tally", type_name::<LinkTally>)],
        params: &[Port::of("policy", type_name::<LinkPolicy>)],
    },
    StageRow {
        stage: Stage::Entry,
        name: "Entry",
        inputs: &[
            Port::of("first", type_name::<Cut>),
            Port::of("region", type_name::<KernelRegion>),
            Port::of("cleared", type_name::<Region>),
        ],
        outputs: &[Port::of("entry", type_name::<Entry>)],
        params: &[Port::of("choice", type_name::<EntryChoice>)],
    },
    StageRow {
        stage: Stage::Exit,
        name: "Exit",
        inputs: &[
            Port::of("last", type_name::<Cut>),
            Port::of("region", type_name::<KernelRegion>),
            Port::of("cleared", type_name::<Region>),
        ],
        outputs: &[Port::of("exit", type_name::<Exit>)],
        params: &[],
    },
    StageRow {
        stage: Stage::Boundary,
        name: "Boundary",
        inputs: &[Port::of("region", type_name::<KernelRegion>), Port::of("seed", type_name::<Seed>)],
        outputs: &[Port::of("field", type_name::<BoundaryField>)],
        params: &[Port::of("input", type_name::<FieldInput>)],
    },
    StageRow {
        stage: Stage::Distance,
        name: "Distance",
        inputs: &[Port::of("region", type_name::<KernelRegion>), Port::of("seed", type_name::<Seed>)],
        outputs: &[Port::of("field", type_name::<DistanceField>)],
        params: &[Port::of("input", type_name::<DistInput>)],
    },
    StageRow {
        stage: Stage::Finish,
        name: "Finish",
        inputs: &[
            Port::of("lap", type_name::<KernelRegion>),
            Port::of("swept", type_name::<Region>),
            Port::of("cuts", type_name::<Vec<Vec<Point2>>>),
            Port::of("places", type_name::<Vec<CornerPlace>>),
        ],
        outputs: &[Port::of("finish", type_name::<Finish>)],
        params: &[Port::of("input", type_name::<FinishInput>)],
    },
    StageRow {
        stage: Stage::Fit,
        name: "Fit",
        inputs: &[Port::of("points", type_name::<Vec<(Point2, f64)>>)],
        outputs: &[Port::of("arcs", type_name::<Vec<FitArc>>)],
        params: &[],
    },
];

/// The row of `stage`; `None` for a stage that has no row yet.
#[must_use]
pub fn row(stage: Stage) -> Option<&'static StageRow> {
    CATALOGUE.iter().find(|r| r.stage == stage)
}

#[cfg(test)]
#[path = "catalogue_tests.rs"]
mod tests;

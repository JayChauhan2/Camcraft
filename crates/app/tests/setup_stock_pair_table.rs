//! #8790 rework (REQ of 2026-12-25): the pair-matrix table. One table over
//! all pairs: each setup empty, suppressed or cut x the target held the
//! same way, flipped or on another machine x the origin stock grown or the
//! same x chains of 3 and 4 setups. Every cell builds the document and,
//! at every setup whose carried read applies, compares the block the
//! heights stand on (`effective_stock_aabb`) with the block the
//! simulation's own stock reads (`incoming`): the footprint (X, Y) is the
//! block's identity and must agree to 1e-6; Z must agree while no setup
//! before has cut, and while one has cut the simulation's body may only
//! shrink inside the carried box (a face removes material - #7396); a
//! refused carry and a refusing simulation agree (both None / both Err).
//! Cells that disagree are collected and listed by the final assert, so
//! one run names every cell that does not agree. A cell whose two readers
//! stand on different blocks for a known, filed reason is a documented
//! class, not a failure: #8770 (the sim's first step reads an old or
//! missing block: the unlinked target of a same-hold cell with no entered
//! setup before it, the flipped target of a grown cell, the cut middle of
//! a same-hold cell) and #8844 (the sim carries Setup1's grown material
//! through the non-shrinking clip while the carried walk-back stops at the
//! stale copy of the last entered setup). A documented cell passes when
//! the two readers agree or when they show exactly the class's shape; any
//! other shape fails, so a regression and a fix that changes a shape are
//! both visible, and a fix that makes a cell agree needs no change here.
//! Gate map (#8790): covers app::setup_stock (carried_origin::walk,
//! effective_stock_aabb, incoming, uses_carried_stock), app::stock_sim
//! (carry walk, hop, step_setups), app::setup_align, app::commands.
//! Lane shape: the table runs in tens of seconds (216 documents).

use flecs_ecs::prelude::World;

use camcraft_app::commands::{
    ActivateSetup, AddTool, AlignPartToSetup, CreateOperation, CreateSetup, EditOperationParams, GenerateOperation,
    History, ImportModel, RegenerateProgram, SetSetupMachine, SetStock,
};
use camcraft_app::geometry::{Point3, cube};
use camcraft_app::model;
use camcraft_app::operation::{Height, OpParams, OpStatus, SrcRef, status_of};
use camcraft_app::schema::Location;
use camcraft_app::setup_align::AlignPreset;
use camcraft_app::setup_stock;
use camcraft_app::stock::StockShape;
use camcraft_app::tools::catalog;
use camcraft_app::world::new_world;

const TOOL: &str = "EM-0400-2FL";
const TOL: f64 = 1e-6;

/// What a setup does in the program: nothing, one suppressed Face, or a
/// generated (cut) Face.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Empty,
    Suppressed,
    Cut,
}

/// How the target is held against the setup before it: the same hold
/// (unlinked, and the last setup before it flipped so the target carries),
/// flipped (linked, FlipX), or on another machine (linked, FlipX, and the
/// machine change - #404).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hold {
    Same,
    Flipped,
    OtherMachine,
}

/// One document of the table. `states[i]` is the state of `Setup{i+1}`;
/// the target (the last setup) is always cut - its Face generated, except
/// on another machine where generation is the refusal the cell pins.
struct Cell {
    chain: usize,
    states: [State; 3],
    hold: Hold,
    grown: bool,
}

fn cells() -> Vec<Cell> {
    let states = [State::Empty, State::Suppressed, State::Cut];
    let holds = [Hold::Same, Hold::Flipped, Hold::OtherMachine];
    let mut out = vec![];
    for &chain in &[3usize, 4] {
        for &s1 in states.iter() {
            for &s2 in states.iter() {
                // A chain of 3 has two setups before the target: states[2]
                // is read only by a chain of 4, so it does not vary there.
                let s3s: &[State] = if chain == 3 { &states[0..1] } else { &states };
                for &s3 in s3s.iter() {
                    for &hold in holds.iter() {
                        for &grown in &[false, true] {
                            out.push(Cell { chain, states: [s1, s2, s3], hold, grown });
                        }
                    }
                }
            }
        }
    }
    out
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn fresh(world: &World, op: &str) -> bool {
    let e = model::find_by_name(world, op).expect("op");
    status_of(world, &e) == OpStatus::Ok
}

fn face(clearance: Height, cut: Height) -> OpParams {
    OpParams::Face {
        floor_stock: 0.0,
        holes: Default::default(),
        tilt: None,
        blend_turns: false,
        blend_radius: None,
        stepover: 3.0,
        clearance_z: clearance,
        cut_z: cut,
        top_z: None,
        stepdown: None,
        feed: 1200.0,
        plunge_feed: 300.0,
        climb: true,
        picks: Default::default(),
    }
}

fn face_params() -> OpParams {
    face(Height::fixed(30.0), Height::fixed(16.0))
}

/// Builds one cell's document: the chain of setups with their states and
/// holds, then - for a grown cell - Setup1's stock at 90x70 at X10 and one
/// regenerate. The stock copies of the setups made before the growth stay
/// the old 60x60, the shape the grown-stock dimension is about.
fn build(world: &World, h: &mut History, cell: &Cell) {
    h.execute(
        world,
        ImportModel::from_mesh("part", cube(Point3::new(-30.0, -30.0, 0.0), Point3::new(30.0, 30.0, 16.0))),
    );
    let tool = catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
    h.execute(world, AddTool::new(world, TOOL, tool).expect("add tool"));

    for i in 1..=cell.chain {
        let name = format!("Setup{i}");
        let prev = (i > 1).then(|| format!("Setup{}", i - 1));
        // The target's link follows the hold: the same hold is not linked
        // (P3's shape), flipped and other-machine are linked copies.
        let link: Option<&str> = if i == 1 || (i == cell.chain && cell.hold == Hold::Same) {
            None
        } else {
            prev.as_deref()
        };
        h.execute(world, CreateSetup::new(world, Some(name.as_str()), link).expect("create setup"));
        h.execute(world, ActivateSetup::new(world, Some(name.as_str())).expect("activate"));

        if i == 1 {
            // Stock is centred on XY and its Z bottom sits at pos.z.
            let at = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
            h.execute(
                world,
                SetStock::new(world, StockShape::Box { dx: 60.0, dy: 60.0, dz: 26.0 }, at).expect("stock1"),
            );
        }

        // The hold: the same-hold target carries only against a flipped
        // neighbour, so the last setup before it is flipped; the flipped
        // and other-machine targets are flipped themselves.
        let flip = (cell.hold == Hold::Same && i == cell.chain - 1)
            || (i == cell.chain && cell.hold != Hold::Same);
        if flip {
            h.execute(world, AlignPartToSetup::preset(world, &name, AlignPreset::FlipX).expect("flip"));
        }
        if i == cell.chain && cell.hold == Hold::OtherMachine {
            h.execute(world, SetSetupMachine::builtin(world, &name, "VMC 3-axis").expect("machine"));
        }

        let state = if i == cell.chain { State::Cut } else { cell.states[i - 1] };
        let face = format!("Face{i}");
        match state {
            State::Empty => {}
            State::Suppressed => {
                h.execute(
                    world,
                    CreateOperation::new(world, &face, TOOL, SrcRef::Stock, face_params()).expect("create op"),
                );
                h.execute(world, GenerateOperation::new(world, &face).expect("gen op"));
                h.execute(
                    world,
                    EditOperationParams::with_suppressed(world, &face, true).expect("suppress"),
                );
            }
            State::Cut => {
                h.execute(
                    world,
                    CreateOperation::new(world, &face, TOOL, SrcRef::Stock, face_params()).expect("create op"),
                );
                // On another machine the generation is the refusal the cell
                // pins (G1's shape): the Face is created and not generated.
                if !(i == cell.chain && cell.hold == Hold::OtherMachine) {
                    h.execute(world, GenerateOperation::new(world, &face).expect("gen op"));
                }
            }
        }
    }

    if cell.grown {
        h.execute(world, ActivateSetup::new(world, Some("Setup1")).expect("activate Setup1"));
        // 90x70 centred at X10: X -35..55.
        let at = Location { pos: Point3::new(10.0, 0.0, -2.0), ..Default::default() };
        h.execute(
            world,
            SetStock::new(world, StockShape::Box { dx: 90.0, dy: 70.0, dz: 26.0 }, at).expect("grow"),
        );
        h.execute(world, RegenerateProgram::new(world));
    }
}

/// The cell's name in a disagreement line.
fn label(cell: &Cell) -> String {
    let s = |st: State| match st {
        State::Empty => "empty",
        State::Suppressed => "suppressed",
        State::Cut => "cut",
    };
    let h = match cell.hold {
        Hold::Same => "same",
        Hold::Flipped => "flipped",
        Hold::OtherMachine => "other-machine",
    };
    let stock = if cell.grown { "grown" } else { "same" };
    let n = cell.chain - 1;
    format!(
        "c{} [{} {} {}] hold={h} stock={stock}",
        cell.chain,
        s(cell.states[0]),
        if n > 1 { s(cell.states[1]) } else { "-" },
        if n > 2 { s(cell.states[2]) } else { "-" },
    )
}

/// The known disagreement of one (cell, setup) pair: the two readers stand
/// on different blocks until their issue is fixed. The matrix stays strict
/// at every pair the classes do not name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Known {
    /// #8770: the target is the program's first step and has no stock
    /// entity (unlinked, same hold): the sim refuses "no stock - the
    /// program sim judges material, not air", the carried read stands on
    /// Setup1's block.
    SimRefusesNoStock,
    /// #8770: the sim's first step reads its own stale 60x60 copy - the
    /// flipped target of a grown cell, or the cut middle of a same-hold
    /// cell - while the carried read stands on Setup1's grown block.
    SimReadsStaleCopy,
    /// #8844: the sim carries Setup1's grown material through the
    /// non-shrinking clip; the carried walk-back stops at the stale copy of
    /// the last entered setup.
    CarriedThroughClip,
}

/// The state of setup `k` (1-based): the target (the last setup) always
/// holds the Cut role; the setups before it read `cell.states`.
fn state_of(cell: &Cell, k: usize) -> State {
    if k == cell.chain {
        State::Cut
    } else {
        cell.states[k - 1]
    }
}

/// Whether a setup before `upto` (1-based, exclusive) cut. A suppressed
/// operation is in the document and not in the program, so it is no entry.
fn cut_before(cell: &Cell, upto: usize) -> bool {
    (1..upto).any(|k| state_of(cell, k) == State::Cut)
}

/// The setup the carried walk-back (`setup_stock::carried_origin::walk`)
/// stops at for setup `i` (1-based): it steps over the setups the program
/// does not enter, and over a flipped setup (the walk continues through
/// it), and stops at the first entered setup that starts its own block.
/// There is no setup before Setup1, so the stop is Setup1 when the walk
/// runs out.
fn walk_stop(cell: &Cell, i: usize) -> usize {
    let flipped = |k: usize| cell.hold == Hold::Same && k == cell.chain - 1;
    let mut j = i;
    while j >= 1 {
        if j < i && j < cell.chain && state_of(cell, j) == State::Cut && !flipped(j) {
            return j;
        }
        j -= 1;
    }
    1
}

/// The known class of the carried read of setup `i` (1-based) in the cell,
/// or `None` when the pair must agree strictly. Only the compared setups
/// reach it: the target (always), and the flipped middle of a same-hold
/// cell. The classes are exclusive: each one's guard excludes the others'
/// (the #8770 classes need no cut before the middle, the #8844 class needs
/// Setup1 to have cut and the walk to stop below it).
fn known(cell: &Cell, i: usize) -> Option<Known> {
    if cell.hold == Hold::OtherMachine {
        // The machine change is the cell's subject (G1's shape): the
        // shared hop refuses the carry, so the carried read refuses and
        // the sim refuses too, and the two agree.
        return None;
    }
    let n = cell.chain;
    if i == n {
        if cell.hold == Hold::Same && !cut_before(cell, n) {
            return Some(Known::SimRefusesNoStock);
        }
        if cell.hold == Hold::Flipped && cell.grown && !cut_before(cell, n) {
            return Some(Known::SimReadsStaleCopy);
        }
    }
    if cell.hold == Hold::Same
        && cell.grown
        && state_of(cell, n - 1) == State::Cut
        && !cut_before(cell, n - 1)
        && (i == n - 1 || i == n)
    {
        // #8770 at the cut middle: the middle is the program's first step
        // and reads its own stale copy; the carried read stands on Setup1's
        // grown block.
        return Some(Known::SimReadsStaleCopy);
    }
    if cell.grown
        && state_of(cell, 1) == State::Cut
        && walk_stop(cell, i) != 1
        && (i == n || (cell.hold == Hold::Same && i == n - 1))
    {
        return Some(Known::CarriedThroughClip);
    }
    None
}

/// One known class's check: the cell passes when the two readers agree, or
/// when they show exactly the class's current shape. Any other shape is a
/// line: a regression, or a fix that changes a shape without dropping the
/// encoding.
fn check_known(
    cell: &Cell,
    setup: &str,
    kind: Known,
    carried: Option<camcraft_app::geometry::Aabb>,
    sim: Result<setup_stock::Incoming, String>,
    cut_before: bool,
    out: &mut Vec<String>,
) {
    let at = format!("{} {setup}", label(cell));
    let stale = [-30.0, 30.0, -30.0, 30.0];
    let grown = [-35.0, 55.0, -35.0, 35.0];
    let (want_carried, want_sim, cite) = match kind {
        Known::SimRefusesNoStock => (if cell.grown { grown } else { stale }, None, "#8770"),
        Known::SimReadsStaleCopy => (grown, Some(stale), "#8770"),
        Known::CarriedThroughClip => (stale, Some(grown), "#8844"),
    };
    let xy = |a: &camcraft_app::geometry::Aabb| [a.min.x, a.max.x, a.min.y, a.max.y];
    let same_xy = |p: [f64; 4], q: [f64; 4]| p.iter().zip(q).all(|(a, b)| near(*a, b));
    // The two readers agree on the footprint: the cell is fine. The
    // encoding stays until its issue is fixed and the class is dropped.
    if let (Some(a), Ok(inc)) = (&carried, &sim)
        && same_xy(xy(a), [inc.min[0], inc.max[0], inc.min[1], inc.max[1]])
    {
        return;
    }
    let shape = |w: [f64; 4]| format!("X {}..{} Y {}..{}", w[0], w[1], w[2], w[3]);
    match (&carried, &sim, want_sim) {
        (Some(a), Err(e), None) => {
            if !e.contains("no stock") {
                out.push(format!("{at}: {cite} shape broken: the sim refuses with a different reason: {e}"));
            } else if !same_xy(xy(a), want_carried) {
                out.push(format!(
                    "{at}: {cite} shape broken: the carried read stands on {}, expected {}",
                    shape(xy(a)),
                    shape(want_carried)
                ));
            }
        }
        (Some(a), Ok(inc), Some(w)) => {
            let mut bad = vec![];
            if !same_xy(xy(a), want_carried) {
                bad.push(format!("the carried read stands on {}, expected {}", shape(xy(a)), shape(want_carried)));
            }
            let sim_xy = [inc.min[0], inc.max[0], inc.min[1], inc.max[1]];
            if !same_xy(sim_xy, w) {
                bad.push(format!("the sim reads {}, expected {}", shape(sim_xy), shape(w)));
            }
            // Z follows the strict rule: equal while no setup before cut,
            // and the machined remainder inside the carried box after one
            // (#7396).
            let z_ok = if cut_before {
                inc.min[2] >= a.min.z - TOL && inc.max[2] <= a.max.z + TOL
            } else {
                near(inc.min[2], a.min.z) && near(inc.max[2], a.max.z)
            };
            if !z_ok {
                bad.push(format!("Z sim {}..{} outside the carried box {}..{}", inc.min[2], inc.max[2], a.min.z, a.max.z));
            }
            if !bad.is_empty() {
                out.push(format!("{at}: {cite} shape broken: {}", bad.join("; ")));
            }
        }
        (carried, sim, _) => {
            out.push(format!("{at}: {cite} shape broken: carried {carried:?}, sim {sim:?}"));
        }
    }
}

/// Compares the two reads of one setup. `cut_before` says whether a setup
/// before it cut: then the simulation's body is the machined remainder and
/// may only shrink inside the carried box (#7396).
fn compare(
    cell: &Cell,
    setup: &str,
    carried: Option<camcraft_app::geometry::Aabb>,
    sim: Result<setup_stock::Incoming, String>,
    cut_before: bool,
    out: &mut Vec<String>,
) {
    let at = label(cell);
    match (carried, sim) {
        (None, Err(_)) => {}
        (Some(a), Ok(inc)) => {
            let mut bad = vec![];
            if !(near(inc.min[0], a.min.x) && near(inc.max[0], a.max.x)) {
                bad.push(format!("X carried {}..{} sim {}..{}", a.min.x, a.max.x, inc.min[0], inc.max[0]));
            }
            if !(near(inc.min[1], a.min.y) && near(inc.max[1], a.max.y)) {
                bad.push(format!("Y carried {}..{} sim {}..{}", a.min.y, a.max.y, inc.min[1], inc.max[1]));
            }
            let z_ok = if cut_before {
                inc.min[2] >= a.min.z - TOL && inc.max[2] <= a.max.z + TOL
            } else {
                near(inc.min[2], a.min.z) && near(inc.max[2], a.max.z)
            };
            if !z_ok {
                bad.push(format!(
                    "Z carried {}..{} sim {}..{} (cut_before={cut_before})",
                    a.min.z, a.max.z, inc.min[2], inc.max[2]
                ));
            }
            if !bad.is_empty() {
                out.push(format!("{at} {setup}: {}", bad.join("; ")));
            }
        }
        (Some(a), Err(e)) => out.push(format!("{at} {setup}: carried reads {:?} but the simulation refuses: {e}", a)),
        (None, Ok(inc)) => out.push(format!("{at} {setup}: the simulation reads {:?} but the carried read refuses", inc)),
    }
}

/// The whole matrix, one document per cell, every carried read against
/// the simulation's own stock. The assert lists every disagreeing cell of
/// the run, so one run names them all.
#[test]
fn every_pair_matrix_cell_agrees() {
    let mut out: Vec<String> = vec![];
    let mut compared = 0usize;
    let mut cells_run = 0usize;
    let mut known_runs = 0usize;
    for cell in cells() {
        cells_run += 1;
        let world = new_world();
        let mut h = History::default();
        build(&world, &mut h, &cell);

        for i in 1..=cell.chain {
            let name = format!("Setup{i}");
            if !setup_stock::uses_carried_stock(&world, Some(name.as_str())) {
                continue;
            }
            compared += 1;
            let cut_before = (1..i).any(|k| cell.states[k - 1] == State::Cut);
            let carried = setup_stock::effective_stock_aabb(&world, Some(name.as_str()));
            let sim = setup_stock::incoming(&world, &name);
            match known(&cell, i) {
                Some(kind) => {
                    known_runs += 1;
                    check_known(&cell, &name, kind, carried, sim, cut_before, &mut out);
                }
                None => compare(&cell, &name, carried, sim, cut_before, &mut out),
            }
        }

        // The target's job must generate on the block it stands on, except
        // on another machine where the refusal is the cell's subject (G1).
        let target = format!("Setup{}", cell.chain);
        if cell.hold != Hold::OtherMachine && !fresh(&world, &format!("Face{}", cell.chain)) {
            out.push(format!("{} {target}: the target's Face did not generate", label(&cell)));
        }
    }
    assert!(
        out.is_empty(),
        "{} of {compared} carried reads over {cells_run} cells disagree outside their documented class ({known_runs} reads are in a documented class):\n{}",
        out.len(),
        out.join("\n")
    );
}
//! #8737: an empty middle setup - one the program never enters - leaves
//! what it received, so the carried origin is the setup the program last
//! entered (or the first, which always starts the block), and the
//! measured incoming read and the stock the heights stand on are the
//! same block. A program with no operation keeps the declaration-driven
//! stop: #8681 covers that case.
//! Gate map (#8737): covers app::setup_stock (carried_origin::walk, carried_origin_stock,
//! effective_stock_aabb, incoming), app::stock_sim (carry walk, step_setups), app::setup_align,
//! app::commands, app::operation.
//! The #8790 rework pins live here too: the suppressed middle Face (row P1),
//! the long carry chain (P2), the clip edge on one machine (P3) and the
//! machine change with no entered setup (G1 and its control).
//! Lane shape: all tests here run in seconds.

use flecs_ecs::prelude::World;

use camcraft_app::commands::{
    ActivateSetup, AddTool, AlignPartToSetup, CreateOperation, CreateSetup, EditOperationParams, GenerateOperation,
    History, ImportModel, RegenerateProgram, SetSetupMachine, SetSetupStockSource, SetStock,
};
use camcraft_app::geometry::{Point3, cube};
use camcraft_app::model;
use camcraft_app::operation::{Height, OpParams, OpStatus, SrcRef, status_of};
use camcraft_app::schema::Location;
use camcraft_app::setup_align::AlignPreset;
use camcraft_app::setup_stock::{self, StockSource};
use camcraft_app::stock::StockShape;
use camcraft_app::tools::catalog;
use camcraft_app::world::new_world;

const TOOL: &str = "EM-0400-2FL";

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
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

/// The issue's chain: Setup1 (60x60 stock + Face), Setup2 from Setup1 with
/// no operation, Setup1's stock grown to 90x70 at X10 and the Face
/// regenerated, then Setup3 from Setup1 flipped over X taking what Setup2
/// leaves behind. The two reads of Setup3's stock must be the same block:
/// X -35..55, Y -35..35 in Setup3's frame (FlipX over X keeps x, turns y
/// and z), never Setup2's stale 60x60 copy.
#[test]
fn empty_middle_setup_carries_the_origin_block_not_its_own_copy() {
    let world = new_world();
    let mut h = History::default();
    h.execute(
        &world,
        ImportModel::from_mesh("part", cube(Point3::new(-30.0, -30.0, 0.0), Point3::new(30.0, 30.0, 16.0))),
    );
    let tool = catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
    h.execute(&world, AddTool::new(&world, TOOL, tool).expect("add tool"));

    // Step 1: Setup1 with a 60x60 box stock and a Face.
    h.execute(&world, CreateSetup::new(&world, Some("Setup1"), None).expect("Setup1"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    // Stock is centred on XY and its Z bottom sits at pos.z.
    let at1 = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 60.0, dy: 60.0, dz: 26.0 }, at1).expect("stock1"),
    );
    h.execute(
        &world,
        CreateOperation::new(&world, "Face1", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face1"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face1").expect("gen Face1"));
    assert!(fresh(&world, "Face1"), "Face1 generates on the 60x60 stock");

    // Step 2: Setup2 from Setup1 (it copies the stock), no operation.
    h.execute(&world, CreateSetup::new(&world, Some("Setup2"), Some("Setup1")).expect("Setup2"));
    assert_eq!(
        setup_stock::effective(&world, "Setup2"),
        Some(StockSource::Own),
        "the empty middle holds the part the same way: its own stock"
    );

    // Step 3: Setup1's stock becomes 90x70 at X10; regenerate.
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1_new = Location { pos: Point3::new(10.0, 0.0, -2.0), ..Default::default() }; // 90x70 centred at X10: X -35..55
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 90.0, dy: 70.0, dz: 26.0 }, at1_new).expect("grow 90x70"),
    );
    h.execute(&world, RegenerateProgram::new(&world));
    assert!(fresh(&world, "Face1"), "Face1 regenerates on the new stock");

    // Step 4: Setup3 from Setup1, flipped over X, takes what Setup2 leaves behind.
    h.execute(&world, CreateSetup::new(&world, Some("Setup3"), Some("Setup1")).expect("Setup3"));
    h.execute(&world, AlignPartToSetup::preset(&world, "Setup3", AlignPreset::FlipX).expect("flip"));
    // FlipX holds the part differently from Setup1 and Setup2, so #317's
    // implicit rule already makes Setup3 take what Setup2 leaves behind -
    // the issue's step 4. Picking it explicitly is refused: the setup
    // already uses that stock.
    assert_eq!(
        setup_stock::effective(&world, "Setup3"),
        Some(StockSource::FromPrevious),
        "FlipX takes what the setup before leaves behind"
    );

    // Both reads are the same block (#8737): X -35..55, Y -35..35 in Setup3's frame.
    let inc = setup_stock::incoming(&world, "Setup3").expect("incoming reads");
    let eff = setup_stock::effective_stock_aabb(&world, Some("Setup3")).expect("effective");
    assert!(near(inc.min[0], -35.0, 1e-6) && near(inc.max[0], 55.0, 1e-6), "incoming X -35..55: {inc:?}");
    assert!(near(inc.min[1], -35.0, 1e-6) && near(inc.max[1], 35.0, 1e-6), "incoming Y -35..35: {inc:?}");
    assert!(
        near(eff.min.x, -35.0, 1e-6) && near(eff.max.x, 55.0, 1e-6),
        "effective X -35..55, the same block as incoming: {eff:?}"
    );
    assert!(
        near(eff.min.y, -35.0, 1e-6) && near(eff.max.y, 35.0, 1e-6),
        "effective Y -35..35, the same block as incoming: {eff:?}"
    );
    // The uncut origin box, flipped: FlipX pivots at the part centre z 8, so
    // Setup1 Z -2..24 reads Z -8..18 in Setup3 (z maps to 16 - z).
    assert!(near(eff.min.z, -8.0, 1e-6) && near(eff.max.z, 18.0, 1e-6), "effective Z -8..18: {eff:?}");
}

/// The same chain with no operation anywhere: the program has no operation,
/// the sim walk has no step, and that case is #8681 ("the simulation starts
/// from an old copy when no earlier setup has an operation"), a different
/// fault. Until #8681 decides it, the declaration-driven stop stands: the
/// empty Setup2 stops the walk and the heights stand on its 60x60 copy.
/// This test pins the scope boundary of #8737: the skip applies to programs
/// that have operations, and to no program without them.
#[test]
fn no_operation_program_keeps_the_declaration_driven_carry_stop() {
    let world = new_world();
    let mut h = History::default();
    h.execute(
        &world,
        ImportModel::from_mesh("part", cube(Point3::new(-30.0, -30.0, 0.0), Point3::new(30.0, 30.0, 16.0))),
    );
    h.execute(&world, CreateSetup::new(&world, Some("Setup1"), None).expect("Setup1"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    // Stock is centred on XY and its Z bottom sits at pos.z.
    let at1 = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 60.0, dy: 60.0, dz: 26.0 }, at1).expect("stock1"),
    );
    // Setup2 copies the 60x60 stock; Setup1 then grows to 90x70.
    h.execute(&world, CreateSetup::new(&world, Some("Setup2"), Some("Setup1")).expect("Setup2"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1_new = Location { pos: Point3::new(10.0, 0.0, -2.0), ..Default::default() }; // 90x70 centred at X10: X -35..55
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 90.0, dy: 70.0, dz: 26.0 }, at1_new).expect("grow 90x70"),
    );
    h.execute(&world, CreateSetup::new(&world, Some("Setup3"), Some("Setup1")).expect("Setup3"));
    h.execute(&world, AlignPartToSetup::preset(&world, "Setup3", AlignPreset::FlipX).expect("flip"));
    // FlipX holds the part differently from Setup1 and Setup2, so #317's
    // implicit rule already makes Setup3 take what Setup2 leaves behind -
    // the issue's step 4. Picking it explicitly is refused: the setup
    // already uses that stock.
    assert_eq!(
        setup_stock::effective(&world, "Setup3"),
        Some(StockSource::FromPrevious),
        "FlipX takes what the setup before leaves behind"
    );

    let (origin, eff, _) = setup_stock::carried_origin_stock(&world, Some("Setup3")).expect("carried origin");
    assert_eq!(origin, "Setup2", "with no operation the declaration-driven stop stands (#8681 case)");
    assert!(near(eff.min.x, -30.0, 1e-6) && near(eff.max.x, 30.0, 1e-6), "the 60x60 copy, X -30..30: {eff:?}");
    assert!(near(eff.min.y, -30.0, 1e-6) && near(eff.max.y, 30.0, 1e-6), "the 60x60 copy, Y -30..30: {eff:?}");
    // FlipX pivots at the part centre z 8: Setup1 Z -2..24 reads Z -8..18 (z maps to 16 - z).
    assert!(near(eff.min.z, -8.0, 1e-6) && near(eff.max.z, 18.0, 1e-6), "flipped Z -8..18: {eff:?}");
}

/// The other side of the boundary: Setup2 has an operation, so the program
/// enters it, and Setup3 stops at Setup2's own block. The skip of #8737 is
/// for setups the program never enters only.
#[test]
fn entered_middle_setup_stops_the_carry_at_its_own_block() {
    let world = new_world();
    let mut h = History::default();
    h.execute(
        &world,
        ImportModel::from_mesh("part", cube(Point3::new(-20.0, -20.0, 0.0), Point3::new(20.0, 20.0, 10.0))),
    );
    let tool = catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
    h.execute(&world, AddTool::new(&world, TOOL, tool).expect("add tool"));

    // Setup1: a 40x40x12 box, Z -2..10, faced to 8.
    h.execute(&world, CreateSetup::new(&world, Some("Setup1"), None).expect("Setup1"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1 = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 40.0, dy: 40.0, dz: 12.0 }, at1).expect("stock1"),
    );
    h.execute(
        &world,
        CreateOperation::new(&world, "Face1", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(8.0)))
            .expect("Face1"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face1").expect("gen Face1"));

    // Setup2: its own 40x40x15 box, Z -5..10 (overlapping Setup1's material),
    // faced to 6. The program enters it.
    h.execute(&world, CreateSetup::new(&world, Some("Setup2"), None).expect("Setup2"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup2")).expect("activate Setup2"));
    let at2 = Location { pos: Point3::new(0.0, 0.0, -5.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 40.0, dy: 40.0, dz: 15.0 }, at2).expect("stock2"),
    );
    h.execute(
        &world,
        CreateOperation::new(&world, "Face2", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(6.0)))
            .expect("Face2"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face2").expect("gen Face2"));

    // Setup3 takes what Setup2 leaves behind, with no operation of its own.
    // No alignment here, so the implicit rule holds Setup3 at its own stock
    // and the explicit pick is the declaration.
    h.execute(&world, CreateSetup::new(&world, Some("Setup3"), None).expect("Setup3"));
    h.execute(
        &world,
        SetSetupStockSource::new(&world, "Setup3", StockSource::FromPrevious).expect("carry"),
    );

    let (origin, eff, _) = setup_stock::carried_origin_stock(&world, Some("Setup3")).expect("carried origin");
    assert_eq!(origin, "Setup2", "the program enters Setup2: it stops the carry");
    assert!(near(eff.min.x, -20.0, 1e-6) && near(eff.max.x, 20.0, 1e-6), "X -20..20: {eff:?}");
    assert!(near(eff.min.z, -5.0, 1e-6) && near(eff.max.z, 10.0, 1e-6), "Setup2's own block Z -5..10: {eff:?}");
}

/// #8790 rework, row P1: Setup2 holds one suppressed Face. A suppressed
/// operation is in the document and not in the program
/// (`active_program`), so Setup2 is no step of the walk: the origin stays
/// on Setup1's grown 90x70 block, the block the sim cuts, never Setup2's
/// stale 60x60 copy.
#[test]
fn suppressed_middle_face_does_not_stop_the_carry() {
    let world = new_world();
    let mut h = History::default();
    h.execute(
        &world,
        ImportModel::from_mesh("part", cube(Point3::new(-30.0, -30.0, 0.0), Point3::new(30.0, 30.0, 16.0))),
    );
    let tool = catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
    h.execute(&world, AddTool::new(&world, TOOL, tool).expect("add tool"));

    // Setup1: a 60x60 box stock and a Face.
    h.execute(&world, CreateSetup::new(&world, Some("Setup1"), None).expect("Setup1"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1 = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 60.0, dy: 60.0, dz: 26.0 }, at1).expect("stock1"),
    );
    h.execute(
        &world,
        CreateOperation::new(&world, "Face1", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face1"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face1").expect("gen Face1"));
    assert!(fresh(&world, "Face1"), "Face1 generates on the 60x60 stock");

    // Setup2 from Setup1 with one Face, generated, then suppressed.
    h.execute(&world, CreateSetup::new(&world, Some("Setup2"), Some("Setup1")).expect("Setup2"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup2")).expect("activate Setup2"));
    h.execute(
        &world,
        CreateOperation::new(&world, "Face2", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face2"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face2").expect("gen Face2"));
    h.execute(
        &world,
        EditOperationParams::with_suppressed(&world, "Face2", true).expect("suppress Face2"),
    );

    // Setup1's stock becomes 90x70 at X10; regenerate.
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1_new = Location { pos: Point3::new(10.0, 0.0, -2.0), ..Default::default() }; // 90x70 centred at X10: X -35..55
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 90.0, dy: 70.0, dz: 26.0 }, at1_new).expect("grow 90x70"),
    );
    h.execute(&world, RegenerateProgram::new(&world));
    assert!(fresh(&world, "Face1"), "Face1 regenerates on the new stock");

    // Setup3 from Setup1, flipped: the walk steps over Setup2 (its only
    // operation is suppressed) and stands on Setup1's grown block.
    h.execute(&world, CreateSetup::new(&world, Some("Setup3"), Some("Setup1")).expect("Setup3"));
    h.execute(&world, AlignPartToSetup::preset(&world, "Setup3", AlignPreset::FlipX).expect("flip"));
    let (origin, eff, _) = setup_stock::carried_origin_stock(&world, Some("Setup3")).expect("carried origin");
    assert_eq!(origin, "Setup1", "the suppressed Face2 is not in the program: Setup2 is no step");
    assert!(near(eff.min.x, -35.0, 1e-6) && near(eff.max.x, 55.0, 1e-6), "X -35..55: {eff:?}");
    assert!(near(eff.min.y, -35.0, 1e-6) && near(eff.max.y, 35.0, 1e-6), "Y -35..35: {eff:?}");
}

/// #8790 rework, row P2: the chain Setup1 cut, Setup2 empty, Setup3
/// flipped and cut, Setup4 held as Setup1. Every neighbour pair on the
/// way to Setup4 is a carry, so the read stands on Setup1's block and
/// the job on Setup4 generates on it.
#[test]
fn four_setup_carry_chain_reaches_the_origin_block() {
    let world = new_world();
    let mut h = History::default();
    h.execute(
        &world,
        ImportModel::from_mesh("part", cube(Point3::new(-30.0, -30.0, 0.0), Point3::new(30.0, 30.0, 16.0))),
    );
    let tool = catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
    h.execute(&world, AddTool::new(&world, TOOL, tool).expect("add tool"));

    // Setup1: a 60x60 box stock and a Face, cut.
    h.execute(&world, CreateSetup::new(&world, Some("Setup1"), None).expect("Setup1"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1 = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 60.0, dy: 60.0, dz: 26.0 }, at1).expect("stock1"),
    );
    h.execute(
        &world,
        CreateOperation::new(&world, "Face1", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face1"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face1").expect("gen Face1"));
    assert!(fresh(&world, "Face1"), "Face1 generates on the 60x60 stock");

    // Setup2 from Setup1: empty, no operation. The walk steps over it.
    h.execute(&world, CreateSetup::new(&world, Some("Setup2"), Some("Setup1")).expect("Setup2"));

    // Setup3 from Setup1, flipped over X, with a Face, cut.
    h.execute(&world, CreateSetup::new(&world, Some("Setup3"), Some("Setup1")).expect("Setup3"));
    h.execute(&world, AlignPartToSetup::preset(&world, "Setup3", AlignPreset::FlipX).expect("flip"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup3")).expect("activate Setup3"));
    h.execute(
        &world,
        CreateOperation::new(&world, "Face2", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face2"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face2").expect("gen Face2"));
    assert!(fresh(&world, "Face2"), "Face2 generates on the carried block");

    // Setup4: not linked and the same hold as Setup1, no stock pick. Its
    // neighbour Setup3 holds the part differently, so Setup4 takes what
    // the setup before leaves behind.
    h.execute(&world, CreateSetup::new(&world, Some("Setup4"), None).expect("Setup4"));
    assert_eq!(
        setup_stock::effective(&world, "Setup4"),
        Some(StockSource::FromPrevious),
        "the flipped neighbour makes Setup4 carry"
    );
    let (origin, eff, _) = setup_stock::carried_origin_stock(&world, Some("Setup4")).expect("carried origin");
    assert_eq!(origin, "Setup1", "the walk crosses the empty Setup2 and the entered Setup3 to Setup1");
    // Setup4 holds the part the same way as Setup1: the transform is the
    // identity, so the block reads as Setup1's own 60x60.
    assert!(near(eff.min.x, -30.0, 1e-6) && near(eff.max.x, 30.0, 1e-6), "X -30..30: {eff:?}");
    assert!(near(eff.min.y, -30.0, 1e-6) && near(eff.max.y, 30.0, 1e-6), "Y -30..30: {eff:?}");
    assert!(near(eff.min.z, -2.0, 1e-6) && near(eff.max.z, 24.0, 1e-6), "Z -2..24: {eff:?}");

    // The job on Setup4 generates on the carried block.
    h.execute(&world, ActivateSetup::new(&world, Some("Setup4")).expect("activate Setup4"));
    h.execute(
        &world,
        CreateOperation::new(&world, "Face3", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face3"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face3").expect("gen Face3"));
    assert!(fresh(&world, "Face3"), "Face3 generates on Setup1's block");
}

/// #8790 rework, row P3 (BLOCKER candidate 1 of the pre-read): Setup1
/// cut, Setup2 empty and flipped, Setup3 held as Setup1. Setup1 and
/// Setup3 hold the part the same way, so the sim enters Setup3 from
/// Setup1 by a clip on one machine (`stock_sim_carry::walk` checks the
/// machine, then clips). The pair loop accepts that edge as the sim
/// takes it and the job on Setup3 generates on Setup1's block. Before
/// the rework the loop accepted only a carry: the job was refused
/// "no stock: set it up in Setup first" in a chain whose stock is
/// Setup1's.
#[test]
fn same_hold_clip_edge_is_not_refused() {
    let world = new_world();
    let mut h = History::default();
    h.execute(
        &world,
        ImportModel::from_mesh("part", cube(Point3::new(-30.0, -30.0, 0.0), Point3::new(30.0, 30.0, 16.0))),
    );
    let tool = catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
    h.execute(&world, AddTool::new(&world, TOOL, tool).expect("add tool"));

    // Setup1: a 60x60 box stock and a Face, cut.
    h.execute(&world, CreateSetup::new(&world, Some("Setup1"), None).expect("Setup1"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1 = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 60.0, dy: 60.0, dz: 26.0 }, at1).expect("stock1"),
    );
    h.execute(
        &world,
        CreateOperation::new(&world, "Face1", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face1"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face1").expect("gen Face1"));
    assert!(fresh(&world, "Face1"), "Face1 generates on the 60x60 stock");

    // Setup2: empty and flipped over X. The walk steps over it.
    h.execute(&world, CreateSetup::new(&world, Some("Setup2"), None).expect("Setup2"));
    h.execute(&world, AlignPartToSetup::preset(&world, "Setup2", AlignPreset::FlipX).expect("flip"));

    // Setup3: not linked and the same hold as Setup1, no stock pick. Its
    // neighbour Setup2 holds the part differently, so Setup3 takes what
    // the setup before leaves behind; between Setup1 and Setup3 the two
    // holds are the same, the sim's clip edge.
    h.execute(&world, CreateSetup::new(&world, Some("Setup3"), None).expect("Setup3"));
    assert_eq!(
        setup_stock::effective(&world, "Setup3"),
        Some(StockSource::FromPrevious),
        "the flipped neighbour makes Setup3 carry"
    );
    let (origin, eff, _) = setup_stock::carried_origin_stock(&world, Some("Setup3")).expect("carried origin");
    assert_eq!(origin, "Setup1", "the clip edge from Setup1 is the sim's own hop");
    // Setup3 holds the part the same way as Setup1: the transform is the
    // identity, so the block reads as Setup1's own 60x60.
    assert!(near(eff.min.x, -30.0, 1e-6) && near(eff.max.x, 30.0, 1e-6), "X -30..30: {eff:?}");
    assert!(near(eff.min.y, -30.0, 1e-6) && near(eff.max.y, 30.0, 1e-6), "Y -30..30: {eff:?}");
    assert!(near(eff.min.z, -2.0, 1e-6) && near(eff.max.z, 24.0, 1e-6), "Z -2..24: {eff:?}");

    // The job on Setup3 generates on the carried block.
    h.execute(&world, ActivateSetup::new(&world, Some("Setup3")).expect("activate Setup3"));
    h.execute(
        &world,
        CreateOperation::new(&world, "Face3", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face3"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face3").expect("gen Face3"));
    assert!(fresh(&world, "Face3"), "Face3 generates on Setup1's block");
}

/// #8790 rework, row G1 (BLOCKER candidate 2 of the pre-read): Setup1
/// has a stock and no operation, Setup2 is flipped, has the Face and
/// mounts a different machine. The entered list is empty, so before the
/// rework no edge was checked and the carried read handed out Setup1's
/// block for a carry `carry_refusal` refuses by name - the Face
/// generated and posted with no warning. The read now fails closed on
/// the machine change, like the sim. The control (Setup1 has a Face
/// too, so the entered list is not empty) was refused in every version:
/// the pair check catches the machine change there.
#[test]
fn machine_change_with_no_entered_setup_is_refused() {
    let world = new_world();
    let mut h = History::default();
    h.execute(
        &world,
        ImportModel::from_mesh("part", cube(Point3::new(-30.0, -30.0, 0.0), Point3::new(30.0, 30.0, 16.0))),
    );
    let tool = catalog().into_iter().find(|(n, _)| *n == TOOL).map(|(_, t)| t).expect("tool");
    h.execute(&world, AddTool::new(&world, TOOL, tool).expect("add tool"));

    // Setup1: the 60x60 box stock, no operation.
    h.execute(&world, CreateSetup::new(&world, Some("Setup1"), None).expect("Setup1"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    let at1 = Location { pos: Point3::new(0.0, 0.0, -2.0), ..Default::default() };
    h.execute(
        &world,
        SetStock::new(&world, StockShape::Box { dx: 60.0, dy: 60.0, dz: 26.0 }, at1).expect("stock1"),
    );

    // Setup2: flipped, on its own machine, with the Face.
    h.execute(&world, CreateSetup::new(&world, Some("Setup2"), None).expect("Setup2"));
    h.execute(&world, AlignPartToSetup::preset(&world, "Setup2", AlignPreset::FlipX).expect("flip"));
    h.execute(&world, SetSetupMachine::builtin(&world, "Setup2", "VMC 3-axis").expect("Setup2's own machine"));
    h.execute(&world, ActivateSetup::new(&world, Some("Setup2")).expect("activate Setup2"));
    h.execute(
        &world,
        CreateOperation::new(&world, "Face2", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face2"),
    );

    // The carry is refused by name, and every carried read fails closed.
    assert!(
        setup_stock::carry_refusal(&world, "Setup2").is_some(),
        "the machine change is refused by name"
    );
    assert!(
        setup_stock::carried_origin_stock(&world, Some("Setup2")).is_none(),
        "refused carry returns None"
    );
    assert!(
        setup_stock::effective_stock_aabb(&world, Some("Setup2")).is_none(),
        "effective_stock_aabb fails closed"
    );

    // The control: Setup1 cuts too, so the program enters it and the
    // entered list is not empty. The machine change is refused the same
    // way with the pair check on a non-empty list.
    h.execute(&world, ActivateSetup::new(&world, Some("Setup1")).expect("activate Setup1"));
    h.execute(
        &world,
        CreateOperation::new(&world, "Face1", TOOL, SrcRef::Stock, face(Height::fixed(30.0), Height::fixed(16.0)))
            .expect("Face1"),
    );
    h.execute(&world, GenerateOperation::new(&world, "Face1").expect("gen Face1"));
    assert!(fresh(&world, "Face1"), "Face1 generates on Setup1's own stock");
    assert!(
        setup_stock::carried_origin_stock(&world, Some("Setup2")).is_none(),
        "control: the machine change is still refused"
    );
    assert!(
        setup_stock::effective_stock_aabb(&world, Some("Setup2")).is_none(),
        "control: fails closed"
    );
}
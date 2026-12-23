//! #7357 blocker item 6: the travel check mirrors Z before the band for
//! a section whose work spindle's Z the post mirrors (`z_sense: post`).
//! The slide receives the machine-frame value the post writes, never the
//! program value, so a stage-2 face on the sub spindle is judged on the
//! negated Z against the machine's own Z band.
//!
//! The document is the proven two-stage carry document (#4599 part c,
//! `transfer_carry.rs`): the transfer T1 in Main, the facing F1 in Sub
//! generated against the carried piece. A minimal document with a Sub
//! setup is not a valid stage-2 fixture: the Sub setup's stock comes
//! from the carry, so F1 only generates on this document. The post
//! mirrors F1's Z (`transfer_post.rs` pins the posted words).
//!
//! Expected values come from the inputs: F1's path stands at program Z
//! 47..60 (the part's top at 47, the clearance plane at 60), so its
//! machine-frame values are -47..-60. T1's program Z spans -10..48.
//! The bands are chosen so only the mirrored reading decides:
//! - band -20..100: T1's -10..48 fits, and F1's program values 47..60
//!   fit, but the mirrored values -47..-60 stand below the floor - the
//!   check refuses F1 by name, says the value is mirrored, and nothing
//!   posts;
//! - band -100..40: the mirrored values -47..-60 fit - the mirror
//!   acquits F1 even though its program values 47..60 sit past the
//!   ceiling. T1's 48 past the ceiling refuses T1 by name; that is the
//!   check working, and this test reads only F1's lines.
//!
//! Gate map (#7357): covers camcraft_app::machine (lathe_stroke's mirror
//! judgement and the mounted machine), camcraft_app::posting (the
//! MachineLimits gate over the check's problems), and the carry fixture
//! of camcraft_app::transfer_carry.
//! Lane shape: the carry document's tests run in seconds.

use flecs_ecs::prelude::World;

use camcraft_app::machine::{self, check_document, AxisLimits, Machine};
use camcraft_app::posting;
use camcraft_post::machine::ZSense;

use super::turning_transfer::sub_lathe;

/// The sub lathe with a stated machine Z band `band` and the sub
/// spindle mirroring Z for the post. The sub-spindle's own axis Z2
/// keeps its travel: the pick-off and the withdraw stay inside it, so
/// only the machine Z is judged here.
fn mirror_lathe(band: (f64, f64)) -> Machine {
    let mut m = sub_lathe();
    m.axes.insert(0, AxisLimits { name: "Z".to_owned(), travel: Some(band), ..AxisLimits::default() });
    if let Some(sub) = m.work_spindles.iter_mut().find(|w| w.id == "sub") {
        sub.z_sense = Some(ZSense::Post);
    }
    m
}

/// The two-stage document on `mirror_lathe(band)`: T1 handed over in
/// Main, F1 faced in Sub against the carried piece.
fn mirrored_two_stage(band: (f64, f64)) -> World {
    use super::turning_transfer_carry::{carry_world, face_in_sub, hand_over, transfer as carry_transfer};
    let (world, mut h) = carry_world(true, mirror_lathe(band));
    hand_over(&world, &mut h, carry_transfer());
    face_in_sub(&world, &mut h).expect("F1 generates in Sub");
    world
}

/// The document's Z problems, from either verdict shape.
fn z_problems(world: &World) -> Vec<String> {
    let (_, m) = machine::of(world);
    let c = check_document(world, &m.expect("a mounted machine"));
    let problems = match c {
        Ok(c) => c.problems,
        Err(e) => vec![e],
    };
    problems.into_iter().filter(|p| p.contains(" in Z")).collect()
}

#[test]
fn a_mirrored_stage_two_is_judged_on_its_machine_frame_z() {
    // Program Z 47..60 sits inside the band -20..100, so the program
    // value acquits the op. The post mirrors the section's Z (setup Sub
    // stands on `sub`, z_sense post), so the slide receives -47..-60 -
    // below the floor. The check refuses F1 by name, says the value is
    // mirrored, and nothing posts.
    let world = mirrored_two_stage((-20.0, 100.0));
    let p = z_problems(&world);
    assert!(
        p.iter().any(|l| l.starts_with("F1:")
            && l.contains("mirrored for work spindle 'sub'")
            && l.contains("the stroke is -20.000..100.000")),
        "{p:?}"
    );
    let report = posting::verification_report(&world);
    assert!(report.problems.iter().any(|p| p.contains("the stroke is")), "{:?}", report.problems);
    let path = std::env::temp_dir().join(format!("camcraft_mirror_stroke_{}.nc", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let posted = posting::post_setup(&world, &path);
    let _ = std::fs::remove_file(&path);
    assert!(posted.is_err(), "a mirrored over-travel never posts");
}

#[test]
fn the_mirror_acquits_a_stage_two_z_the_machine_frame_fits() {
    // The same F1 (program Z 47..60) on the band -100..40: the program
    // value is outside it (47..60 past the ceiling), the mirrored
    // values (-47..-60) are all inside. The slide receives the mirrored
    // values, so the check acquits F1 - the program value never judges
    // the machine's own band. T1's 48 past the ceiling refuses T1 by
    // name; that is the check working, and this test reads only F1's
    // lines.
    let world = mirrored_two_stage((-100.0, 40.0));
    let p = z_problems(&world);
    assert!(!p.iter().any(|l| l.starts_with("F1:")), "F1's machine-frame Z fits the band: {p:?}");
}
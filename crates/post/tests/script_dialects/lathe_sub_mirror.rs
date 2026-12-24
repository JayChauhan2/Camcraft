//! #4599 part d (decision 4.5): the Z mirror of a setup on a sub-spindle, on the Fanuc LATHE post.
//! A section names its work spindle (`PARAM WorkSpindle`). On a sub-spindle with `z_sense: post`
//! the engine writes the machine's frame: Z negated, a G18 arc reversed, the tool orientation
//! number mirrored in Z, a thread half-turn reversed and the spindle direction turned, so the
//! thread hand stays. With `z_sense: control` the program posts as it is.
//!
//! Expected values by hand, from the stream numbers below: an arc from (r 10, z 1) to (r 12,
//! z -1) about (r 11, z 0), clockwise seen from +Y (G02 X24. Z-1. I1. K-1.); mirrored in Z it
//! runs from z -1 to z 1 about z 0 and turns the other way (G03 X24. Z1. I1. K1.). Orientation 2
//! (tip offset X -1, Z -1) mirrored in Z is (X -1, Z +1): orientation 1. A right-hand thread
//! half-turn, clockwise seen from +Z toward the chuck under M03, posts in the machine frame as
//! G32 toward +Z under M04 (the same hand: a half turn about X keeps it). On the sub-spindle the
//! start and stop are its own stated words (`sub_words`: M203 forward, M204 reverse, M205 stop),
//! never the plain M03/M04/M05 of the first spindle (second review of #4600). The first spindle
//! posts its own stated words too, never the plain codes (#7357 item 5).
//!
//! Gate map (#4599): covers camcraft_post::post (sub_spindle_z, invert), assets/posts/fanuc-lathe.cps.
//! Lane shape: all tests here run in milliseconds.

use camcraft_post::cl::{ArcPlane, MoveKind};
use camcraft_post::machine::{SpindleCodes, ZSense};
use camcraft_post::post::cnc::{self, MoveRec, Record};
use camcraft_post::post::{engine, PostError};
use serde_json::json;

use super::lathe_sub_spindle::{mv, sub, sub_lathe, sub_lathe_words};

const LATHE_CPS: &str = include_str!("../../../../assets/posts/fanuc-lathe.cps");

fn section(spindle: &str, body: Vec<Record>) -> String {
    let mut r = vec![
        Record::Param { name: "OperationName".into(), value: json!("S2") },
        Record::Param { name: "WorkSpindle".into(), value: json!(spindle) },
        Record::Param { name: "SpindleSpeed".into(), value: json!(1000.0) },
        Record::Param { name: "ToolOrientation".into(), value: json!(2) },
        Record::Tool { number: 1, name: "TURN".into() },
        Record::Section { begin: true },
    ];
    r.extend(body);
    r.push(Record::Section { begin: false });
    cnc::serialize(&r)
}

fn arc_body() -> Vec<Record> {
    vec![
        mv(MoveKind::Rapid, 10.0, 5.0, None),
        mv(MoveKind::Feed, 10.0, 1.0, Some(200.0)),
        Record::Move(MoveRec {
            kind: MoveKind::Feed, x: 12.0, y: 0.0, z: -1.0, feed: Some(200.0),
            center: Some((11.0, 0.0)), ccw: false, plane: ArcPlane::Xz, abc: None,
        }),
    ]
}

fn post(z_sense: ZSense, spindle: &str, body: Vec<Record>) -> engine::PostOutput {
    engine::run(LATHE_CPS, &sub_lathe(sub(z_sense, None)), &section(spindle, body)).expect("the script runs")
}

#[test]
fn a_g18_arc_on_a_post_mirrored_sub_spindle_flips_g2_g3_and_negates_z() {
    let out = post(ZSense::Post, "sub", arc_body());
    let p = &out.program;
    assert!(out.warnings.is_empty(), "{:?}\n{p}", out.warnings);
    assert!(p.contains("G00 X20. Z-5.") && p.contains("G01 X20. Z-1."), "{p}");
    assert!(p.contains("G03 X24. Z1. I1. K1."), "{p}");
    assert!(!p.contains("G02"), "{p}");
}

#[test]
fn the_tip_orientation_mirrors_in_z() {
    let out = post(ZSense::Post, "sub", arc_body());
    assert!(out.program.contains("ORIENTATION 1"), "{}", out.program);
    let out = post(ZSense::Control, "sub", arc_body());
    assert!(out.program.contains("ORIENTATION 2"), "{}", out.program);
}

#[test]
fn a_control_mirrored_sub_spindle_and_the_main_spindle_post_as_they_are() {
    for (z_sense, spindle, start, stop) in [(ZSense::Control, "sub", "M203", "M205"), (ZSense::Post, "main", "M03", "M05")] {
        let out = post(z_sense, spindle, arc_body());
        let p = &out.program;
        assert!(out.warnings.is_empty(), "{:?}\n{p}", out.warnings);
        assert!(p.contains("G00 X20. Z5.") && p.contains("G02 X24. Z-1. I1. K-1."), "{spindle}: {p}");
        assert!(p.contains(&format!("G97 S1000 {start}")) && !p.contains("Z MIRRORED"), "{spindle}: {p}");
        assert!(p.lines().any(|l| l == stop), "{spindle} stops with {stop}: {p}");
    }
}

#[test]
fn the_thread_hand_is_kept_by_the_spindle_direction() {
    // A right-hand half-turn: clockwise seen from +Z, half a 2 mm lead toward the chuck (-Z).
    let half_turn = Record::Move(MoveRec {
        kind: MoveKind::Feed, x: -5.0, y: 0.0, z: 1.0, feed: Some(2000.0),
        center: Some((0.0, 0.0)), ccw: false, plane: ArcPlane::Xy, abc: None,
    });
    let body = || vec![mv(MoveKind::Rapid, 5.0, 2.0, None), half_turn.clone()];
    let as_is = post(ZSense::Control, "sub", body());
    assert!(as_is.warnings.is_empty(), "{:?}\n{}", as_is.warnings, as_is.program);
    assert!(as_is.program.contains("G97 S1000 M203") && as_is.program.contains("G32 Z1. F2."), "{}", as_is.program);
    let flipped = post(ZSense::Post, "sub", body());
    let p = &flipped.program;
    assert!(flipped.warnings.is_empty(), "{:?}\n{p}", flipped.warnings);
    assert!(p.contains("G97 S1000 M204") && p.contains("G00 X10. Z-2.") && p.contains("G32 Z-1. F2."), "{p}");
    assert!(!p.contains("THREAD HAND NEEDS"), "a right-hand thread needs no reverse insert: {p}");
}

#[test]
fn a_mirror_through_a_script_that_does_not_declare_it_is_refused_by_name() {
    let cps = LATHE_CPS.replace("subSpindleZ = true;", "");
    match engine::run(&cps, &sub_lathe(sub(ZSense::Post, None)), &section("sub", arc_body())) {
        Err(PostError::Refused(why)) => assert!(why.contains("subSpindleZ") && why.contains("'sub'") && why.contains("S2"), "{why}"),
        other => panic!("refused, not {:?}", other.map(|o| o.program)),
    }
    match engine::run(LATHE_CPS, &sub_lathe(sub(ZSense::Post, None)), &section("nope", arc_body())) {
        Err(PostError::Refused(why)) => assert!(why.contains("'nope'"), "{why}"),
        other => panic!("refused, not {:?}", other.map(|o| o.program)),
    }
}

/// A post that reads no `WorkSpindle` writes the plain start of the first spindle, while the
/// part stands in the second one. Each such post is refused, also when the control mirrors Z.
#[test]
fn a_lathe_post_that_knows_no_sub_spindle_is_refused_for_one_by_name() {
    const OTHERS: [(&str, &str); 4] = [
        ("haas", include_str!("../../../../assets/posts/haas-lathe.cps")),
        ("tormach", include_str!("../../../../assets/posts/tormach-lathe.cps")),
        ("centroid", include_str!("../../../../assets/posts/centroid-lathe.cps")),
        ("doosan-puma", include_str!("../../../../assets/posts/doosan-puma-lathe.cps")),
    ];
    for (name, cps) in OTHERS {
        for z_sense in [ZSense::Control, ZSense::Post] {
            match engine::run(cps, &sub_lathe(sub(z_sense, None)), &section("sub", arc_body())) {
                Err(PostError::Refused(why)) => assert!(why.contains("'sub'") && why.contains("S2"), "{name}: {why}"),
                other => panic!("{name}, {z_sense:?}: refused, not {:?}", other.map(|o| (o.program, o.warnings))),
            }
        }
        // The first work spindle is the one that these posts start: no such refusal.
        let main = engine::run(cps, &sub_lathe(sub(ZSense::Control, None)), &section("main", arc_body()));
        assert!(main.is_ok(), "{name}: {:?}", main.err());
    }
}

#[test]
fn a_sub_spindle_section_without_its_own_spindle_words_is_refused_by_name() {
    // Second review of #4600: the plain M03/M04/M05 would drive the first spindle (which holds
    // the bar remnant) while the part on the sub-spindle stands still. Both senses of z_sense.
    for z_sense in [ZSense::Post, ZSense::Control] {
        let mut ws = sub(z_sense, None);
        ws.spindle_words = None;
        let out = engine::run(LATHE_CPS, &sub_lathe(ws), &section("sub", arc_body())).expect("the script runs");
        assert!(
            out.warnings.iter().any(|w| w.contains("'sub'") && w.contains("spindle word") && w.contains("spindle_words")),
            "{z_sense:?}: {:?}",
            out.warnings
        );
        assert!(!out.program.contains("G97 S1000 M0"), "{z_sense:?}: never the plain start: {}", out.program);
    }
}

#[test]
fn the_first_spindle_posts_its_own_stated_words() {
    // #7357 item 5: on a control that selects the spindle with its own word, the plain M03
    // drives the selected spindle - not the one the section names. A first spindle that states
    // its words posts them, and the plain M03/M04/M05 appear nowhere. Made-up words: no
    // machine builder's real codes.
    let words = SpindleCodes {
        forward: Some("M03P11".into()),
        reverse: Some("M04P11".into()),
        stop: Some("M05P11".into()),
    };
    let out = engine::run(
        LATHE_CPS,
        &sub_lathe_words(Some(words), sub(ZSense::Control, None)),
        &section("main", arc_body()),
    )
    .expect("the script runs");
    let p = &out.program;
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    assert!(p.contains("G97 S1000 M03P11"), "{p}");
    assert!(p.lines().any(|l| l == "M05P11"), "it stops with its own stop word: {p}");
    assert!(
        !p.split_whitespace().any(|w| w == "M03" || w == "M04" || w == "M05"),
        "no plain code while the file states words: {p}"
    );
    // The control: the same section on the fixture machine, whose first spindle states no word.
    let plain = post(ZSense::Control, "main", arc_body());
    let p = &plain.program;
    assert!(plain.warnings.is_empty(), "{:?}", plain.warnings);
    assert!(p.contains("G97 S1000 M03") && p.lines().any(|l| l == "M05"), "{p}");
}

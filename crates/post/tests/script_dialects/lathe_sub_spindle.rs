//! #4599 part d: the pick-off on the Fanuc LATHE post. A Transfer operation's stream carries the
//! hand-off numbers on its `PART TRANSFER` line and a `PART RELEASE` line after the cut; the post
//! writes the sequence of decision 4599 4.3 in order, with the words the machine file states for
//! the receiving work spindle. A used step whose word the file does not state is refused by name.
//! A script that keeps the comment default is refused by the engine. The legacy line keeps its
//! comment.
//!
//! Expected values by hand: the made-up M codes of `codes()` (no real builder's codes), S at the
//! sync speed, G53 B at the pick-off and withdraw Z in machine coordinates (mm, or the value / 25.4
//! under G20), the grip in the same unit, the phase angle on the stated address.
//!
//! Gate map (#4599): covers camcraft_post::post (engine, cnc_transfer, transfer_hook),
//! camcraft_post::machine (transfer_codes, work_spindle), assets/posts/fanuc-lathe.cps.
//! Lane shape: all tests here run in milliseconds.

use camcraft_post::cl::MoveKind;
use camcraft_post::machine::{parse_mch, Machine, SpindleCodes, TransferCodes, WorkSpindle, ZSense};
use camcraft_post::post::cnc::{self, Record};
use camcraft_post::post::cnc_transfer::{HandOff, ReleaseRec};
use camcraft_post::post::{engine, PostError};
use serde_json::{json, Value};

const LATHE_CPS: &str = include_str!("../../../../assets/posts/fanuc-lathe.cps");

/// Made-up words: no machine builder's real codes.
fn codes() -> TransferCodes {
    let w = |s: &str| Some(s.to_owned());
    TransferCodes {
        sync_on: w("M701"),
        sync_off: w("M702"),
        phase_sync: w("M703"),
        phase_address: w("R"),
        clamp: w("M711"),
        unclamp: w("M712"),
        torque_skip: w("M721"),
        catcher: w("M731"),
    }
}

pub(super) fn sub_lathe(sub: WorkSpindle) -> Value {
    sub_lathe_words(None, sub)
}

/// The two-spindle machine with stated spindle words on the first spindle too (#7357 item 5):
/// a machine whose control runs a select word of its own before the plain start code.
pub(super) fn sub_lathe_words(main_words: Option<SpindleCodes>, sub: WorkSpindle) -> Value {
    camcraft_post::post::machine::mirror(&Machine {
        model: "TestBench sub lathe".into(),
        kind: Some("lathe".into()),
        spindle_max: Some(4000.0),
        work_spindles: vec![
            WorkSpindle { id: "main".into(), spindle_words: main_words, ..WorkSpindle::default() },
            sub,
        ],
        ..Default::default()
    })
}

pub(super) fn sub(z_sense: ZSense, transfer: Option<TransferCodes>) -> WorkSpindle {
    WorkSpindle {
        id: "sub".into(),
        z_axis: Some("B".into()),
        z_sense: Some(z_sense),
        transfer,
        spindle_words: Some(sub_words()),
        ..WorkSpindle::default()
    }
}

/// The sub-spindle's own start and stop words (second review of #4600). Made-up words: no
/// machine builder's real codes.
pub(super) fn sub_words() -> SpindleCodes {
    SpindleCodes { forward: Some("M203".into()), reverse: Some("M204".into()), stop: Some("M205".into()) }
}

pub(super) fn mv(kind: MoveKind, x: f64, z: f64, feed: Option<f64>) -> Record {
    Record::Move(cnc::MoveRec { kind, x, y: 0.0, z, feed, center: None, ccw: false, plane: Default::default(), abc: None })
}

fn hand(phase: Option<f64>, seat: bool) -> HandOff {
    HandOff { sync_rpm: 800.0, phase_deg: phase, pickoff_z: 127.0, grip: 25.4, seat_check: seat }
}

fn release(sever: bool, unload: bool) -> ReleaseRec {
    ReleaseRec { from: 1, to: 2, withdraw_z: 254.0, sever_check: sever, unload, open_from: false }
}

/// The transfer section of stage 1: the hand-off, a part-off plunge, the release.
fn stream(h: HandOff, r: ReleaseRec) -> String {
    cnc::serialize(&[
        Record::Param { name: "OperationName".into(), value: json!("T1") },
        Record::Param { name: "WorkSpindle".into(), value: json!("main") },
        Record::Param { name: "SpindleSpeed".into(), value: json!(800.0) },
        Record::Tool { number: 1, name: "BLADE".into() },
        Record::Section { begin: true },
        Record::Transfer { from: 1, to: 2, hand: Some(h) },
        mv(MoveKind::Rapid, 8.0, -10.0, None),
        mv(MoveKind::Feed, 0.0, -10.0, Some(40.0)),
        mv(MoveKind::Rapid, 8.0, -10.0, None),
        Record::Release(r),
        Record::Section { begin: false },
    ])
}

fn post(mch: &Value, text: &str, options: &Value) -> engine::PostOutput {
    engine::run_with(LATHE_CPS, mch, text, options).expect("the script runs")
}

fn at(text: &str, what: &str) -> usize {
    text.find(what).unwrap_or_else(|| panic!("{what:?} not in:\n{text}"))
}

#[test]
fn the_stream_line_round_trips_and_a_bare_line_stays_legacy() {
    let records = vec![
        Record::Transfer { from: 1, to: 2, hand: Some(hand(Some(90.0), true)) },
        Record::Transfer { from: 1, to: 2, hand: Some(hand(None, false)) },
        Record::Release(release(true, true)),
        Record::Release(release(false, false)),
    ];
    let text = cnc::serialize(&records);
    assert!(text.contains("PART TRANSFER 1 2 SYNC 800.000000 PHASE 90.000000 PICKOFF 127000 GRIP 25400 SEAT 1\n"), "{text}");
    assert!(text.contains("PART RELEASE 1 2 WITHDRAW 254000 SEVER 1 UNLOAD 1\n"), "{text}");
    assert_eq!(cnc::parse(&text).expect("parses"), records);
    let bare = cnc::parse("; HSMW-CNC v1\nPART TRANSFER 1 2\n").expect("parses");
    assert_eq!(bare, vec![Record::Transfer { from: 1, to: 2, hand: None }]);
    for bad in ["PART TRANSFER 1 2 SYNC 800\n", "PART TRANSFER 1 2 SYNC 1 PICKOFF 2 GRIP 3 SYNC 4\n", "PART RELEASE 1 2\n", "PART RELEASE 1 2 WITHDRAW 1 HOLD 1\n"] {
        let err = cnc::parse(&format!("; HSMW-CNC v1\n{bad}")).expect_err("refused");
        assert!(err.to_string().contains("PART"), "{bad}: {err}");
    }
}

#[test]
fn the_hand_off_posts_in_order_with_the_machine_words() {
    let out = post(&sub_lathe(sub(ZSense::Post, Some(codes()))), &stream(hand(Some(90.0), true), release(false, false)), &Value::Null);
    let p = &out.program;
    assert!(out.warnings.is_empty(), "{:?}\n{p}", out.warnings);
    // Steps 1-4 before the cut, in order.
    let order = ["G97 S800 M03", "(PART TRANSFER 1->2 - GRIP 25.4)", "M701", "M703 R90.", "M712", "G53 B127.", "M711", "M721", "G01 X0."];
    for w in order.windows(2) {
        assert!(at(p, w[0]) < at(p, w[1]), "{} before {}:\n{p}", w[0], w[1]);
    }
    // Steps 6-8 after the cut: withdraw, then sync off. No sever check and no unload asked.
    let last_cut = at(p, "G01 X0.");
    assert!(last_cut < at(p, "G53 B254.") && at(p, "G53 B254.") < at(p, "M702"), "{p}");
    assert_eq!(p.matches("M721").count(), 1, "the seat check only: {p}");
    assert!(!p.contains("M731"), "no unload asked: {p}");
    assert!(!p.contains("(PART TRANSFER 1->2)"), "a transfer is never a comment: {p}");
}

#[test]
fn the_sever_check_and_the_unload_follow_the_withdraw_rule() {
    let out = post(&sub_lathe(sub(ZSense::Post, Some(codes()))), &stream(hand(None, false), release(true, true)), &Value::Null);
    let p = &out.program;
    assert!(out.warnings.is_empty(), "{:?}\n{p}", out.warnings);
    assert!(!p.contains("M703"), "no phase sync asked: {p}");
    let order = ["G01 X0.", "M721", "G53 B254.", "M702", "M731"];
    for w in order.windows(2) {
        assert!(at(p, w[0]) < at(p, w[1]), "{} before {}:\n{p}", w[0], w[1]);
    }
    // The unload opens the chuck after the catcher: the second M712 (the first opens it for the grip).
    assert!(p.rfind("M712").is_some_and(|i| i > at(p, "M731")), "{p}");
}

#[test]
fn a_used_step_without_its_machine_word_is_refused_by_name() {
    let no_skip = TransferCodes { torque_skip: None, ..codes() };
    let out = post(&sub_lathe(sub(ZSense::Post, Some(no_skip))), &stream(hand(None, true), release(false, false)), &Value::Null);
    assert!(out.warnings.iter().any(|w| w.contains("torque_skip") && w.contains("'sub'")), "{:?}", out.warnings);
    assert!(!out.program.contains("G53 B127."), "nothing of the refused hand-off is written: {}", out.program);
    let out = post(&sub_lathe(sub(ZSense::Post, None)), &stream(hand(None, false), release(false, false)), &Value::Null);
    assert!(out.warnings.iter().any(|w| w.contains("sync_on") && w.contains("clamp")), "{:?}", out.warnings);
}

#[test]
fn inch_units_scale_the_z_words_and_the_grip_but_not_the_sync_speed() {
    let out = post(&sub_lathe(sub(ZSense::Post, Some(codes()))), &stream(hand(None, false), release(false, false)), &json!({ "Units": "inch" }));
    let p = &out.program;
    assert!(out.warnings.is_empty(), "{:?}\n{p}", out.warnings);
    // 127 mm = 5 in, 254 mm = 10 in, 25.4 mm = 1 in; 800 rpm stays 800.
    assert!(p.contains("G20") && p.contains("G97 S800 M03"), "{p}");
    assert!(p.contains("(PART TRANSFER 1->2 - GRIP 1 IN)"), "{p}");
    assert!(p.contains("G53 B5.") && p.contains("G53 B10."), "{p}");
}

#[test]
fn the_phase_angle_follows_the_c_sense_of_the_receiving_spindle() {
    // A sub-spindle C that turns about -Z (#2103): the posted angle is negated.
    let mut m = sub_lathe(WorkSpindle { c_axis: Some("C".into()), ..sub(ZSense::Post, Some(codes())) });
    m["kinematics"]["static"]["rotaries"] = json!([{ "letter": "C", "direction": [0.0, 0.0, -1.0] }]);
    let out = post(&m, &stream(hand(Some(90.0), false), release(false, false)), &Value::Null);
    assert!(out.program.contains("M703 R-90."), "{:?}\n{}", out.warnings, out.program);
}

#[test]
fn a_script_without_a_real_on_part_transfer_is_refused_by_name() {
    let text = stream(hand(None, false), release(false, false));
    let mch = sub_lathe(sub(ZSense::Post, Some(codes())));
    let bare = "description = \"bare\";\nfunction onOpen() {}\nfunction onLinear() {}\nfunction onRapid() {}\n";
    match engine::run(bare, &mch, &text) {
        Err(PostError::Refused(why)) => assert!(why.contains("onPartTransfer") && why.contains("T1"), "{why}"),
        other => panic!("refused, not {:?}", other.map(|o| o.program)),
    }
    let half = format!("{bare}function onPartTransfer() {{ writeComment(\"x\"); }}\n");
    match engine::run(&half, &mch, &text) {
        Err(PostError::Refused(why)) => assert!(why.contains("onPartRelease"), "{why}"),
        other => panic!("refused, not {:?}", other.map(|o| o.program)),
    }
}

#[test]
fn the_legacy_line_keeps_its_comment_on_the_lathe_post() {
    let text = cnc::serialize(&[
        Record::Param { name: "SpindleSpeed".into(), value: json!(800.0) },
        Record::Tool { number: 1, name: "BLADE".into() },
        Record::Section { begin: true },
        mv(MoveKind::Feed, 0.0, -10.0, Some(40.0)),
        Record::Transfer { from: 1, to: 2, hand: None },
        Record::Section { begin: false },
    ]);
    let out = post(&sub_lathe(sub(ZSense::Post, None)), &text, &Value::Null);
    assert!(out.program.contains("\n(PART TRANSFER 1->2)\n") && !out.program.contains("G53"), "{}", out.program);
}

#[test]
fn the_transfer_block_reads_from_the_machine_file_and_a_bad_one_is_refused() {
    let file = |block: Value| {
        json!({
            "general": { "model": "SUB LATHE", "vendor": "Camcraft", "kind": "lathe" },
            "kinematics": { "default": { "units": { "length": "mm", "angle": "degrees" }, "parts": [
                { "id": "bed", "name": "bed", "type": "table", "parts": [
                    { "id": "x", "name": "X", "type": "linear", "parts": [{ "id": "z", "name": "Z", "type": "linear" }] },
                    { "id": "ms", "name": "main", "type": "head", "work_spindle": { "id": "main" }, "spindle": { "max_speed": 4000.0 } },
                    { "id": "b", "name": "B", "type": "linear", "parts": [
                        { "id": "ss", "name": "sub", "type": "head", "spindle": { "max_speed": 4000.0 },
                          "work_spindle": { "id": "sub", "z_axis": "B", "z_sense": "post", "transfer": block } }
                    ] }
                ] }
            ] } }
        })
        .to_string()
    };
    let m = parse_mch(&file(json!({ "sync_on": "M701", "clamp": "M711", "phase_address": "R" }))).expect("valid");
    let t = m.work_spindles[1].transfer.clone().expect("stated");
    assert_eq!(t.sync_on.as_deref(), Some("M701"));
    assert_eq!(t.clamp.as_deref(), Some("M711"));
    assert_eq!(t.sync_off, None);
    let props = camcraft_post::post::machine::script_props(&camcraft_post::post::machine::mirror(&m));
    assert_eq!(props["workSpindles"][1]["transfer"]["syncOn"], json!("M701"));
    assert_eq!(props["workSpindles"][1]["transfer"]["syncOff"], Value::Null);
    for (bad, word) in [(json!("M701"), "object"), (json!({ "grab": "M1" }), "grab"), (json!({ "clamp": 11 }), "clamp"), (json!({ "clamp": "M 11" }), "clamp")] {
        let err = parse_mch(&file(bad.clone())).expect_err("refused");
        assert!(err.contains("transfer") && err.contains(word) && err.contains("'sub'"), "{bad}: {err}");
    }
    // #7357 item 2: opposite actions must state different words, and a phase address must be
    // one address letter that is not a code letter. The equal words load today and post a
    // transfer that closes the receiving chuck where the program means to open it.
    for (bad, word) in [
        (json!({ "clamp": "M711", "unclamp": "M711" }), "clamp and unclamp"),
        (json!({ "clamp": "m711", "unclamp": "M711" }), "clamp and unclamp"),
        (json!({ "sync_on": "M701", "sync_off": "M701" }), "sync_on and sync_off"),
        (json!({ "phase_address": "M" }), "phase_address"),
        (json!({ "phase_address": "T" }), "phase_address"),
        (json!({ "phase_address": "M25" }), "phase_address"),
        (json!({ "phase_address": "R2" }), "phase_address"),
    ] {
        let err = parse_mch(&file(bad.clone())).expect_err("refused");
        assert!(err.contains("transfer") && err.contains(word) && err.contains("'sub'"), "{bad}: {err}");
    }
    // The valid readings keep their words: R is an address letter, and one word per step.
    let ok = parse_mch(&file(json!({ "clamp": "M711", "unclamp": "M712", "phase_address": "R" }))).expect("valid");
    let t = ok.work_spindles[1].transfer.clone().expect("stated");
    assert_eq!(t.clamp.as_deref(), Some("M711"));
    assert_eq!(t.unclamp.as_deref(), Some("M712"));
    assert_eq!(t.phase_address.as_deref(), Some("R"));
}

#[test]
fn a_z_letter_this_post_cannot_write_is_refused_by_name() {
    // W is the incremental Z of G-code system A; Z2 would read as Z = 2...
    for letter in ["W", "Z2"] {
        let ws = WorkSpindle { z_axis: Some(letter.into()), ..sub(ZSense::Post, Some(codes())) };
        let out = post(&sub_lathe(ws), &stream(hand(None, false), release(false, false)), &Value::Null);
        assert!(out.warnings.iter().any(|w| w.contains(&format!("'{letter}'")) && w.contains("z_axis")), "{letter}: {:?}", out.warnings);
        assert!(!out.program.contains("G53"), "{}", out.program);
    }
}

/// The sub lathe with the main spindle's own words `main_codes`.
fn sub_lathe_with_main(main_codes: Option<TransferCodes>, sub: WorkSpindle) -> Value {
    camcraft_post::post::machine::mirror(&Machine {
        model: "TestBench sub lathe".into(),
        kind: Some("lathe".into()),
        spindle_max: Some(4000.0),
        work_spindles: vec![WorkSpindle { id: "main".into(), transfer: main_codes, ..WorkSpindle::default() }, sub],
        ..Default::default()
    })
}

#[test]
fn an_open_release_opens_the_giving_chuck_before_the_withdraw() {
    // Second review of #4600: a transfer with no part-off cut hands over a part the giving chuck
    // still holds. `OPEN 1` opens it, in the giving spindle's own stated word, before the withdraw.
    let open = ReleaseRec { open_from: true, ..release(false, false) };
    let text = cnc::serialize(&[Record::Release(open)]);
    assert!(text.contains("PART RELEASE 1 2 WITHDRAW 254000 OPEN 1\n"), "{text}");
    assert_eq!(cnc::parse(&text).expect("parses"), vec![Record::Release(open)]);
    let main = TransferCodes { unclamp: Some("M612".into()), ..TransferCodes::default() };
    let out = post(&sub_lathe_with_main(Some(main), sub(ZSense::Post, Some(codes()))), &stream(hand(None, false), open), &Value::Null);
    let p = &out.program;
    assert!(out.warnings.is_empty(), "{:?}\n{p}", out.warnings);
    assert!(at(p, "M711") < at(p, "M612") && at(p, "M612") < at(p, "G53 B254."), "clamp, open the giver, withdraw:\n{p}");
    // Without the giving spindle's open word the withdraw would pull against a closed chuck.
    let out = post(&sub_lathe(sub(ZSense::Post, Some(codes()))), &stream(hand(None, false), open), &Value::Null);
    assert!(out.warnings.iter().any(|w| w.contains("unclamp") && w.contains("'main'")), "{:?}", out.warnings);
    assert!(!out.program.contains("G53 B254."), "no withdraw against a closed chuck: {}", out.program);
}

// ------------------------------------------------- the rpm ceilings of a work spindle (#4599)

/// The blocker's lathe: the machine states 5000 and the sub-spindle states its own 1500. A
/// section on the sub is judged by the sub's ceiling, never by the machine's alone.
fn ceiling_lathe() -> Value {
    camcraft_post::post::machine::mirror(&Machine {
        model: "TestBench ceiling lathe".into(),
        kind: Some("lathe".into()),
        spindle_max: Some(5000.0),
        work_spindles: vec![
            WorkSpindle { id: "main".into(), ..WorkSpindle::default() },
            WorkSpindle {
                id: "sub".into(),
                max_speed: Some(1500.0),
                z_axis: Some("B".into()),
                z_sense: Some(ZSense::Post),
                transfer: Some(codes()),
                spindle_words: Some(sub_words()),
                ..WorkSpindle::default()
            },
        ],
        ..Default::default()
    })
}

/// One section that names a work spindle and asks one speed: no transfer record, only the
/// section's own S word.
fn section_on(spindle: Option<&str>, speed: f64) -> String {
    let mut r = vec![];
    if let Some(id) = spindle {
        r.push(Record::Param { name: "WorkSpindle".into(), value: json!(id) });
    }
    r.push(Record::Param { name: "SpindleSpeed".into(), value: json!(speed) });
    r.push(Record::Tool { number: 2, name: "BLADE".into() });
    r.push(Record::Section { begin: true });
    r.push(mv(MoveKind::Feed, 0.0, -10.0, Some(40.0)));
    r.push(Record::Section { begin: false });
    cnc::serialize(&r)
}

#[test]
fn a_speed_over_the_receiving_spindle_own_maximum_is_said_by_the_spindle_name() {
    // The blocker's numbers: the machine 5000, the sub 1500, the section on the sub asks 2500.
    // The machine maximum does not speak of it - the sub's own maximum does.
    let out = post(&ceiling_lathe(), &section_on(Some("sub"), 2500.0), &Value::Null);
    let p = &out.program;
    assert!(
        out.warnings.iter().any(|w| w.contains("spindle rpm over work spindle 'sub' maximum")),
        "{:?}",
        out.warnings
    );
    assert!(
        !out.warnings.iter().any(|w| w.contains("machine maximum")),
        "2500 is under the machine's 5000: {:?}",
        out.warnings
    );
    // The program still carries the asked S word on the sub's own spin word - its reverse word
    // M204, because the engine turns a mirrored section's direction (the sub-spindle faces the
    // main spindle): the app's gate refuses the transfer by name
    // (crates/app/tests/turning/transfer.rs), and the post says by name why the number is
    // over the spindle.
    assert!(p.contains("G97 S2500 M204"), "{p}");
    // At the sub's own ceiling there is no word of warning.
    let out = post(&ceiling_lathe(), &section_on(Some("sub"), 1500.0), &Value::Null);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
}

#[test]
fn a_g96_section_on_the_sub_spindle_clamps_to_the_sub_spindle_own_maximum() {
    // The #891 re-issue reads the spindle's own maximum now: the machine 5000, the sub 1500 -
    // the G96 section on the sub runs under a clamp of 1500, never of 5000.
    let text = cnc::serialize(&[
        Record::Param { name: "WorkSpindle".into(), value: json!("sub") },
        Record::Param { name: "SurfaceSpeed".into(), value: json!(200.0) },
        Record::Param { name: "SpindleSpeed".into(), value: json!(800.0) },
        Record::Tool { number: 2, name: "BLADE".into() },
        Record::Section { begin: true },
        mv(MoveKind::Feed, 0.0, -10.0, Some(40.0)),
        Record::Section { begin: false },
    ]);
    let out = post(&ceiling_lathe(), &text, &Value::Null);
    let p = &out.program;
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    // The program start writes the machine's clamp; the section's own cap is re-issued before
    // the G96 word. The spin word is the sub's reverse word M204: the engine turns a mirrored
    // section's direction.
    assert!(p.contains("G50 S5000"), "{p}");
    assert!(at(p, "G50 S1500") < at(p, "G96 S200 M204"), "{p}");
}

#[test]
fn the_machine_ceiling_still_judges_a_section_that_names_no_spindle_or_names_the_main() {
    // A section on the main spindle (which states no maximum of its own): the machine's 5000
    // judges it.
    let out = post(&ceiling_lathe(), &section_on(Some("main"), 5500.0), &Value::Null);
    assert!(
        out.warnings.iter().any(|w| w.contains("spindle rpm over machine maximum")),
        "{:?}",
        out.warnings
    );
    // A section that names no spindle: the machine's ceiling, as it always was.
    let out = post(&ceiling_lathe(), &section_on(None, 5500.0), &Value::Null);
    assert!(
        out.warnings.iter().any(|w| w.contains("spindle rpm over machine maximum")),
        "{:?}",
        out.warnings
    );
    // A work spindle that states no maximum of its own checks nothing but the machine's
    // (sub_lathe: the machine 4000, the sub states no max).
    let out = post(&sub_lathe(sub(ZSense::Post, None)), &section_on(Some("sub"), 4500.0), &Value::Null);
    assert!(
        out.warnings.iter().any(|w| w.contains("spindle rpm over machine maximum")),
        "{:?}",
        out.warnings
    );
}

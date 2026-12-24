//! #4599: the rpm ceilings of a work spindle on the Fanuc LATHE post. A section that names a
//! work spindle is judged by that spindle's own maximum, and a G96 section clamps to it. A
//! section that names none, or the main spindle without a maximum, keeps the machine's ceiling.
//!
//! Expected values by hand, from the stated ceilings: the machine 5000, the sub-spindle 1500.
//!
//! Gate map (#4599): covers camcraft_post::post (engine), camcraft_post::machine (work_spindle),
//! assets/posts/fanuc-lathe.cps.
//! Lane shape: all tests here run in milliseconds.

use camcraft_post::cl::MoveKind;
use camcraft_post::machine::{Machine, WorkSpindle, ZSense};
use camcraft_post::post::cnc::{self, Record};
use serde_json::{json, Value};

use super::lathe_sub_spindle::{at, codes, mv, post, sub, sub_lathe, sub_words};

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

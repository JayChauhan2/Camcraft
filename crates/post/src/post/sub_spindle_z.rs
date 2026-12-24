//! The Z mirror of a setup on a sub-spindle (#4599 part d, decision 4.5).
//!
//! Provenance: plane geometry plus the public G-code standards (RS-274 / ISO 6983: G2/G3 read
//! from the plane normal's positive end) and the lathe tool-orientation chart of
//! `camcraft_tools::orientation` (LinuxCNC Lathe User Information, public docs). The rules are
//! ours; the mirror itself is `invert::translate_rules`, not a copy of it.
//!
//! A section states `PARAM WorkSpindle <id>`: the work spindle of its setup. A setup on a
//! sub-spindle is programmed in its own frame (the chuck below, the free end at +Z). The
//! sub-spindle faces the main spindle, so in the machine's frame the piece stands turned a half
//! turn about X: the machine Z is the program Z negated. The machine file says who applies it
//! (`z_sense` of the work spindle):
//! - `control`: the control mirrors Z for that spindle. The post writes the program as it is.
//! - `post`: the post writes the machine's frame. The section is mirrored in Z by
//!   `invert::translate_rules` under the lathe rules: Z words, arc centres, the start point and the
//!   work-offset origin negate; a meridian arc (G18) reverses (G2 <-> G3); a thread half-turn
//!   (an XY arc) reverses, as a turn about the spindle axis does under that half turn (the post
//!   writes no Y, so the meridian keeps its side); the threading record's Z ends negate; the tool
//!   orientation number mirrors in Z (1 <-> 2, 3 <-> 4, 5 <-> 7). The spindle direction turns
//!   (a `PARAM SpindleDirection reverse` is removed, or added when absent): M03 of the machine's
//!   frame is the other way round seen from the sub-spindle's own headstock, so the thread hand
//!   and the cut stay the ones the program states.
//!
//! Refused by name: a work spindle the machine does not list; a sub-spindle (not the first work
//! spindle, on a Z axis of its own) that states no `z_sense` (the file reader requires it, so
//! only a machine built in code can lack it; a fixed headstock is programmed in the turret's Z); a section on any work spindle but the
//! first through a script that does not declare `subSpindleZ = true`, whoever mirrors its Z (such a script reads no
//! `WorkSpindle`, so it would start the first spindle); and every refusal of the mirror (a canned cycle on the inverted Z,
//! C-axis live tooling, probing).

use serde_json::{Value, json};

use super::PostError;
use super::cnc::Record;
use super::invert::{Flip, Rules, translate_rules};
use super::js::{Script, is_true};
use super::wcs_rotate::chunk_bounds;

/// The stream parameter that names a section's work spindle.
pub const PARAM: &str = "WorkSpindle";

/// The tool orientation number mirrored in Z (the 1-9 chart: the Z part of the tip offset
/// changes sign, the X part stays). A number outside the chart is kept (the post refuses it).
#[must_use]
pub fn mirror_tip(q: i64) -> i64 {
    match q {
        1 => 2,
        2 => 1,
        3 => 4,
        4 => 3,
        5 => 7,
        7 => 5,
        other => other,
    }
}

/// [`mirror_tip`] of a stream value (the stream writes it as a real); `None` when it is not a
/// whole number.
#[must_use]
pub fn mirror_tip_value(v: &Value) -> Option<Value> {
    let n = v.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e6)?;
    #[allow(clippy::cast_possible_truncation)]
    let q = n as i64;
    Some(json!(mirror_tip(q)))
}

fn param<'a>(chunk: &'a [Record], name: &str) -> Option<&'a Value> {
    chunk.iter().rev().find_map(|r| match r {
        Record::Param { name: n, value } if n == name => Some(value),
        _ => None,
    })
}

/// The place of the work spindle `id` in the machine's list, and whether the post mirrors its Z.
fn mirrored(list: &Value, id: &str, op: &str) -> Result<(usize, bool), PostError> {
    let spindles = list.as_array().map(Vec::as_slice).unwrap_or_default();
    let Some(at) = spindles.iter().position(|w| w.get("id").and_then(Value::as_str) == Some(id)) else {
        return Err(PostError::Refused(format!(
            "{op}its setup is on work spindle '{id}', which the machine does not list"
        )));
    };
    let ws = spindles.get(at);
    let moves = ws.and_then(|w| w.get("zAxis")).is_some_and(|z| !z.is_null());
    match ws.and_then(|w| w.get("zSense")).and_then(Value::as_str) {
        Some("post") => Ok((at, true)),
        Some(_) => Ok((at, false)),
        // A fixed headstock (no Z axis of its own) is programmed in the turret's Z.
        None if at == 0 || !moves => Ok((at, false)),
        None => Err(PostError::Refused(format!(
            "{op}its setup is on the sub-spindle '{id}', and the machine does not state its z_sense \
             (\"control\" or \"post\") - the post cannot tell who mirrors its Z"
        ))),
    }
}

/// Turn the section's spindle direction: remove `SpindleDirection reverse`, or add it.
fn turn_spindle(chunk: &mut Vec<Record>) {
    let reverse = |r: &Record| matches!(r, Record::Param { name, value } if name == "SpindleDirection" && value.as_str() == Some("reverse"));
    if chunk.iter().any(reverse) {
        chunk.retain(|r| !reverse(r));
        return;
    }
    let at = chunk.iter().position(|r| matches!(r, Record::Section { begin: true })).unwrap_or(0);
    chunk.insert(at, Record::Param { name: "SpindleDirection".into(), value: json!("reverse") });
}

/// Mirror each section on a sub-spindle whose `z_sense` is `post`; a stream that names no work
/// spindle returns untouched.
///
/// # Errors
/// The refusals named in the module text.
pub fn apply(records: Vec<Record>, mch: &Value, s: &mut Script) -> Result<Vec<Record>, PostError> {
    if !records.iter().any(|r| matches!(r, Record::Param { name, .. } if name == PARAM)) {
        return Ok(records);
    }
    let list = super::machine_spindles::listed(mch);
    let declared = is_true(&s.eval_src("typeof subSpindleZ !== \"undefined\" && subSpindleZ === true")?);
    let spans = chunk_bounds(&records);
    let mut out = Vec::with_capacity(records.len() + 2);
    let mut rest = records.into_iter();
    for (start, end) in spans {
        let chunk: Vec<Record> = rest.by_ref().take(end.saturating_sub(start)).collect();
        let op = param(&chunk, "OperationName").and_then(Value::as_str).map_or_else(String::new, |o| format!("operation {o}: "));
        let Some(id) = param(&chunk, PARAM).and_then(Value::as_str).map(str::to_owned) else {
            out.extend(chunk);
            continue;
        };
        let (at, mirror) = mirrored(&list, &id, &op)?;
        if !declared && (mirror || at > 0) {
            return Err(PostError::Refused(format!(
                "{op}its setup is on the work spindle '{id}', and this post script does not declare subSpindleZ = true: it \
                 would start the first spindle and mirror no Z - post with a script that does (the Fanuc lathe post does)"
            )));
        }
        if !mirror {
            out.extend(chunk);
            continue;
        }
        let rules = Rules { probing: false, helix: true, lathe: true, cause: "a sub-spindle Z that the post mirrors" };
        let mut chunk = translate_rules(chunk, Flip { x: false, y: false, z: true }, rules)
            .map_err(|why| PostError::Refused(format!("work spindle '{id}': {}", why.join("; "))))?;
        turn_spindle(&mut chunk);
        out.extend(chunk);
    }
    Ok(out)
}

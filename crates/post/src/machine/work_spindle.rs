// Provenance: clean-room `.mch` work-spindle field (#4599 part a), specced in
// docs/decisions/4599-sub-spindle.md 4.1 from the lathe kinematics grammar of assets/machines/AGENTS.md.

//! Work spindles: the heads that turn the part (#4599).
//!
//! A `head` part may state `"work_spindle": { "id", "z_axis"?, "c_axis"?, "z_sense"?, "transfer"?,
//! "spindle_words"? }`. Its limits are the head's own `spindle` numbers. A second work spindle (a
//! sub-spindle) must state the linear axis it stands on (`z_axis`) and who mirrors its Z
//! (`z_sense`): the control, or the post. A file that states no work spindle reads, on a lathe or a mill-turn, with its first
//! spindle head as the work spindle `main`; a mill has none. `Machine.spindles` keeps its own
//! meaning (every head that states a spindle), so old documents get the same gate result.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::def::AxisLimits;
use super::kind::Kind;

/// Who mirrors the Z axis of a work spindle that faces the main spindle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZSense {
    /// The control mirrors Z for this spindle (the post writes the program Z as it is).
    Control,
    /// The post negates Z for this spindle (the control does not mirror it).
    Post,
}

impl ZSense {
    /// The `.mch` word.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::Post => "post",
        }
    }

    /// Parse `"control"` or `"post"`.
    #[must_use]
    pub fn from_word(w: &str) -> Option<Self> {
        match w {
            "control" => Some(Self::Control),
            "post" => Some(Self::Post),
            _ => None,
        }
    }
}

/// One work spindle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkSpindle {
    /// Stable id that setups and transfers name.
    pub id: String,
    /// Speed floor, rpm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_speed: Option<f64>,
    /// Speed ceiling, rpm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_speed: Option<f64>,
    /// Power, kW.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<f64>,
    /// The linear axis the spindle stands on (a sub-spindle's own Z).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_axis: Option<String>,
    /// The rotary letter of the spindle's C axis, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c_axis: Option<String>,
    /// Who mirrors Z for this spindle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_sense: Option<ZSense>,
    /// The hand-off words (#4599 part d), when the file states them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<super::transfer_codes::TransferCodes>,
    /// The words that start and stop this spindle (second review of #4600), when the file states
    /// them: a work spindle that is not the first is never driven by the plain M03/M04/M05, and a
    /// first spindle that states words is driven by them (#7357 item 5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spindle_words: Option<super::spindle_codes::SpindleCodes>,
}

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite() && *x >= 0.0)
}

fn limits(head: &Value, id: String) -> WorkSpindle {
    let sp = head.get("spindle");
    WorkSpindle {
        id,
        min_speed: num(sp.and_then(|s| s.get("min_speed"))),
        max_speed: num(sp.and_then(|s| s.get("max_speed"))),
        power: num(sp.and_then(|s| s.get("power"))),
        ..WorkSpindle::default()
    }
}

fn part_name(p: &Value) -> &str {
    p.get("id").or_else(|| p.get("name")).and_then(Value::as_str).unwrap_or("?")
}

fn opt_word(ws: &Value, key: &str, head: &str) -> Result<Option<String>, String> {
    match ws.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.clone())),
        Some(x) => Err(format!("machine file: work_spindle of head '{head}': {key} must be an axis letter, not {x}")),
    }
}

fn parse_one(head: &Value) -> Result<WorkSpindle, String> {
    let name = part_name(head);
    let ws = head.get("work_spindle").unwrap_or(&Value::Null);
    if !ws.is_object() {
        return Err(format!("machine file: work_spindle of head '{name}' must be an object, not {ws}"));
    }
    let id = ws.get("id").and_then(Value::as_str).unwrap_or("");
    let id_ok = !id.is_empty()
        && id.len() <= 32
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !id_ok {
        return Err(format!(
            "machine file: work_spindle of head '{name}': id must be 1-32 letters, digits, '_' or '-', not {:?}",
            ws.get("id")
        ));
    }
    let z_sense = match ws.get("z_sense") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_str().and_then(ZSense::from_word).ok_or_else(|| {
            format!("machine file: work_spindle '{id}': z_sense must be \"control\" or \"post\", not {v}")
        })?),
    };
    let mut out = limits(head, id.to_owned());
    out.z_axis = opt_word(ws, "z_axis", name)?;
    out.c_axis = opt_word(ws, "c_axis", name)?;
    out.z_sense = z_sense;
    out.transfer = super::transfer_codes::parse(ws.get("transfer"), id)?;
    out.spindle_words = super::spindle_codes::parse(ws.get("spindle_words"), id)?;
    Ok(out)
}

/// Every stated work spindle in tree order, and the first spindle head.
fn walk<'a>(parts: &'a Value, stated: &mut Vec<WorkSpindle>, first: &mut Option<&'a Value>) -> Result<(), String> {
    let Some(arr) = parts.as_array() else { return Ok(()) };
    for p in arr {
        let is_head = p.get("type").and_then(Value::as_str) == Some("head");
        let has_ws = p.get("work_spindle").is_some_and(|w| !w.is_null());
        if has_ws && !is_head {
            return Err(format!(
                "machine file: part '{}' states work_spindle, but only a head turns the part",
                part_name(p)
            ));
        }
        if is_head && first.is_none() && p.get("spindle").is_some_and(|s| !s.is_null()) {
            *first = Some(p);
        }
        if has_ws {
            stated.push(parse_one(p)?);
        }
        if let Some(children) = p.get("parts") {
            walk(children, stated, first)?;
        }
    }
    Ok(())
}

/// The work spindles of a machine file, checked against its axes.
pub(super) fn parse_work_spindles(parts: &Value, kind: Kind, axes: &[AxisLimits]) -> Result<Vec<WorkSpindle>, String> {
    let mut stated = Vec::new();
    let mut first = None;
    walk(parts, &mut stated, &mut first)?;
    if stated.is_empty() {
        return Ok(match (kind, first) {
            (Kind::Lathe | Kind::MillTurn, Some(head)) => vec![limits(head, "main".to_owned())],
            _ => Vec::new(),
        });
    }
    for (i, ws) in stated.iter().enumerate() {
        if stated[..i].iter().any(|o| o.id == ws.id) {
            return Err(format!("machine file: work_spindle id '{}' is stated twice", ws.id));
        }
        if i > 0 && ws.z_axis.is_none() {
            return Err(format!(
                "machine file: work_spindle '{}' needs z_axis: the linear axis that it stands on",
                ws.id
            ));
        }
        if i > 0 && ws.z_sense.is_none() {
            return Err(format!(
                "machine file: work_spindle '{}' needs z_sense: \"control\" or \"post\" mirrors its Z",
                ws.id
            ));
        }
        if let Some(z) = &ws.z_axis
            && !axes.iter().any(|a| !a.rotary && a.name == *z)
        {
            return Err(format!("machine file: work_spindle '{}': z_axis '{z}' is not a linear axis of the file", ws.id));
        }
        if let Some(c) = &ws.c_axis
            && !axes.iter().any(|a| a.rotary && a.name == *c)
        {
            return Err(format!("machine file: work_spindle '{}': c_axis '{c}' is not a rotary axis of the file", ws.id));
        }
    }
    Ok(stated)
}

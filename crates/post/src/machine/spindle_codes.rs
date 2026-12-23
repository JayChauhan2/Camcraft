// Provenance: clean-room `.mch` field (second review of #4600), specced in
// docs/decisions/4599-sub-spindle.md 4.1. The words are machine data, as the hand-off words are
// (`transfer_codes`); the key names are ours.

//! The spindle words of a work spindle (second review of #4600; the first spindle keeps its own
//! stated words, #7357 item 5).
//!
//! A work spindle may state `"spindle_words": { "forward", "reverse", "stop" }`. Each value is one
//! word of the control, as the builder states it for this spindle: `forward` and `reverse` start
//! it in the senses that M03 and M04 have for the first work spindle, each seen from the
//! spindle's own headstock toward its chuck, and `stop` stops it. On a twin-spindle control the
//! plain M03, M04 and M05 drive the selected spindle, normally the first, so the post never
//! writes them for another work spindle: a section on one that states no word for the step it
//! needs is refused by name. The first work spindle keeps the plain M03/M04/M05 only while it
//! states no words of its own (#7357 item 5): a first spindle that states words is driven by
//! them, because a select control runs the plain M03 on the selected spindle, not on the one the
//! section names. An unknown key, or a value that is not one word, is refused when the
//! file is read.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// The stated spindle words of one work spindle. `None`: not stated.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpindleCodes {
    /// Start the spindle in M03's sense.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<String>,
    /// Start the spindle in M04's sense.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverse: Option<String>,
    /// Stop the spindle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<String>,
}

/// The `.mch` keys, in file order (the script uses the same names).
pub const SPINDLE_KEYS: [&str; 3] = ["forward", "reverse", "stop"];

impl SpindleCodes {
    fn slot(&mut self, key: &str) -> Option<&mut Option<String>> {
        Some(match key {
            "forward" => &mut self.forward,
            "reverse" => &mut self.reverse,
            "stop" => &mut self.stop,
            _ => return None,
        })
    }

    fn get(&self, key: &str) -> Option<&str> {
        match key {
            "forward" => self.forward.as_deref(),
            "reverse" => self.reverse.as_deref(),
            "stop" => self.stop.as_deref(),
            _ => None,
        }
    }

    /// The script's object: each stated word by its name, `null` when not stated.
    #[must_use]
    pub fn props(&self) -> Value {
        let mut o = Map::new();
        for key in SPINDLE_KEYS {
            o.insert(key.to_owned(), self.get(key).map_or(Value::Null, |w| json!(w)));
        }
        Value::Object(o)
    }
}

/// Parse the `spindle_words` block of the work spindle `id`; `None` when the file states none.
///
/// # Errors
/// A block that is not an object, an unknown key, or a value that is not one control word.
pub(super) fn parse(v: Option<&Value>, id: &str) -> Result<Option<SpindleCodes>, String> {
    let obj = match v {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Object(o)) => o,
        Some(x) => {
            return Err(format!(
                "machine file: work_spindle '{id}': spindle_words must be an object of control words, not {x}"
            ));
        }
    };
    let mut out = SpindleCodes::default();
    for (key, val) in obj {
        let Some(slot) = out.slot(key) else {
            return Err(format!(
                "machine file: work_spindle '{id}': spindle_words key '{key}' is not one of {}",
                SPINDLE_KEYS.join(", ")
            ));
        };
        match val {
            Value::Null => {}
            Value::String(w) if super::transfer_codes::is_word(w.trim()) => *slot = Some(w.trim().to_owned()),
            other => {
                return Err(format!(
                    "machine file: work_spindle '{id}': spindle_words {key} must be one control word (such as M203), not {other}"
                ));
            }
        }
    }
    Ok(Some(out))
}

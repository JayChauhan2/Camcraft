//! The MCP setup-spindle tool (#4599 b1): state, change or clear the work spindle a setup runs
//! on. One `SetSetupSpindle` run through the session History, so `undo` walks it; every refusal
//! is the command's own text, returned as a tool error.
//!
//! Provenance: our own tool surface over this repo's setup command.

use super::setup_tools::{cmd_err, obj, setup_or_active};
use super::tools::Tool;
use crate::commands::SetSetupSpindle;
use crate::script::Env;

use serde_json::{json, Map, Value};

pub(super) const TOOLS: &[Tool] = &[Tool {
    name: "set_setup_spindle",
    description: "State the work spindle a lathe setup runs on, by the machine file's work_spindle id (for example main or sub; null clears it: the machine's first work spindle). A spindle the setup's machine does not state is refused by name. One undo step.",
    schema: s_spindle,
    run: set_setup_spindle,
}];

fn set_setup_spindle(env: &mut Env, a: &Map<String, Value>) -> Result<Value, String> {
    let next = match a.get("spindle") {
        None => return Err("\"spindle\" is required (a work spindle id, or null to clear)".into()),
        Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => return Err(format!("\"spindle\" must be a string or null, got {other}")),
    };
    let name = setup_or_active(env, a)?.ok_or("no setup is declared - add_setup first (the spindle belongs to a setup)")?;
    let cmd = SetSetupSpindle::new(env.session.world(), &name, next).map_err(cmd_err)?;
    env.session.execute(cmd);
    let now = crate::setup_spindle::of(env.session.world(), Some(&name));
    Ok(json!({ "setup": name, "spindle": now }))
}

fn s_spindle() -> Value {
    obj(
        json!({
            "spindle": { "type": ["string", "null"], "description": "A work_spindle id of the setup's machine; null clears it." },
            "setup": { "type": "string", "description": "A declared setup; defaults to the active one." }
        }),
        &["spindle"],
    )
}

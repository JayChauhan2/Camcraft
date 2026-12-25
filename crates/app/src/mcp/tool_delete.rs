//! `delete_tool` (#734): remove a document tool through the app's
//! undoable [`DeleteTool::unused`], refusing a tool an operation still uses.
//!
//! Provenance: our own tool surface over this repo's command layer.

use super::tools::req_str;
use crate::commands::DeleteTool;
use crate::model;
use crate::script::Env;

use serde_json::{json, Map, Value};

pub(super) fn delete_tool(env: &mut Env, a: &Map<String, Value>) -> Result<Value, String> {
    let name = req_str(a, "name")?;
    let entity = model::find_by_name(env.session.world(), name).ok_or_else(|| format!("no tool named '{name}'"))?;
    if model::tool_of(env.session.world(), &entity).is_none() {
        return Err(format!("'{name}' is not a tool"));
    }
    let cmd = DeleteTool::unused(env.session.world(), name).map_err(|e| e.to_string())?;
    env.session.execute(cmd);
    Ok(json!({ "deleted": name }))
}

#[cfg(test)]
mod tests {
    use super::super::tools;
    use crate::model;
    use crate::request::Request;
    use crate::script::Env;
    use serde_json::json;

    const TOOL: &str = "EM-0400-2FL";
    const OTHER: &str = "EM-0600-4FL";

    fn seeded() -> Env {
        let mut env = Env::fresh();
        tools::call(&mut env, "set_stock", &json!({ "box": { "dx": 60.0, "dy": 60.0, "dz": 20.0 } }), true).expect("stock");
        tools::call(&mut env, "add_tool", &json!({ "catalog": TOOL }), true).expect("tool");
        env
    }

    #[test]
    fn delete_tool_and_both_requests_agree_on_a_used_tool() {
        let mut env = seeded();
        tools::call(&mut env, "add_operation", &json!({ "kind": "Face", "tool": TOOL, "name": "F1" }), true).expect("F1");
        let rev = env.session.revision();

        let args = json!({ "name": TOOL });
        let map = args.as_object().expect("object");
        let mcp_err = super::delete_tool(&mut env, map).expect_err("MCP refuses");
        let req_tool = env.session.apply(&Request::DeleteTool { name: TOOL.into() }).expect_err("DeleteTool refuses");
        let req_entity = env.session.apply(&Request::DeleteEntity { name: TOOL.into() }).expect_err("DeleteEntity refuses");
        assert_eq!(mcp_err, "tool 'EM-0400-2FL' is used by operation F1 - give the operation another tool first (set_tool); nothing deleted");
        assert_eq!(req_tool, mcp_err);
        assert_eq!(req_entity, mcp_err);
        assert_eq!(env.session.revision(), rev, "a refusal leaves the revision");
        assert!(model::find_by_name(env.session.world(), TOOL).is_some());
        assert!(model::find_by_name(env.session.world(), "F1").is_some(), "no cascade onto the operation");

        tools::call(&mut env, "add_operation", &json!({ "kind": "Face", "tool": TOOL, "name": "F2" }), true).expect("F2");
        let mcp_two = super::delete_tool(&mut env, map).expect_err("MCP refuses two");
        let req_two = env.session.apply(&Request::DeleteTool { name: TOOL.into() }).expect_err("DeleteTool refuses two");
        let ent_two = env.session.apply(&Request::DeleteEntity { name: TOOL.into() }).expect_err("DeleteEntity refuses two");
        assert!(mcp_two.contains("operation F1 (and 1 more)"), "{mcp_two}");
        assert_eq!(req_two, mcp_two);
        assert_eq!(ent_two, mcp_two);
    }

    #[test]
    fn delete_tool_succeeds_after_set_tool_moves_the_operation_off_it() {
        let mut env = seeded();
        tools::call(&mut env, "add_tool", &json!({ "catalog": OTHER }), true).expect("second tool");
        tools::call(&mut env, "add_operation", &json!({ "kind": "Face", "tool": TOOL, "name": "F1" }), true).expect("F1");
        tools::call(&mut env, "set_tool", &json!({ "operation": "F1", "tool": OTHER }), true).expect("set_tool");
        let out = tools::call(&mut env, "delete_tool", &json!({ "name": TOOL }), true).expect("unused tool deletes");
        assert_eq!(out["deleted"], json!(TOOL));
        assert!(model::find_by_name(env.session.world(), TOOL).is_none());
        tools::call(&mut env, "undo", &json!({}), true).expect("undo");
        assert!(model::find_by_name(env.session.world(), TOOL).is_some());
    }
}

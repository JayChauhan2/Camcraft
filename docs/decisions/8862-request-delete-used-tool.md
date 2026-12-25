## #8862 - `Request::DeleteTool` and `Request::DeleteEntity` refuse a tool that an operation uses

**Decided.** `Request::DeleteTool` and `Request::DeleteEntity` refuse to delete a tool while any operation still names it, with the same refusal text as the MCP `delete_tool` door (`"tool '<name>' is used by operation <first> (and <n> more) - give the operation another tool first (set_tool); nothing deleted"`), leaving the session revision and history untouched:

1. Added `DeleteTool::refuse_if_used(world, name)` and `DeleteTool::unused(world, name)` in `crates/app/src/commands/tool_delete.rs`. `refuse_if_used` returns `Ok(())` when `name` is absent or is not a tool so `Request::DeleteEntity` can run it ahead of `DeleteEntity::unreferenced` without masking not-found, setup, or model-reference refusals.
2. Switched `Request::DeleteTool` in `crates/app/src/request_apply.rs` from `DeleteTool::new` to `DeleteTool::unused`, ran `DeleteTool::refuse_if_used` in `Request::DeleteEntity`, and pointed `crates/app/src/mcp/tool_delete.rs` at `DeleteTool::unused` so all three non-interactive doors share one check.
3. Kept `DeleteTool::new` and `DeleteEntity::unreferenced` unchanged so the UI tool-library delete prompt (`CommandKind::DeleteTool`, where the user confirms that operations using the tool will be blocked by name until another tool is chosen) and the UI Browser delete path keep their existing behaviour.

**Why.** Taking the issue's recommended option ("refuse, as the MCP does") keeps non-interactive `Session::apply` / `Session::replay` callers from stranding operations on a missing tool name, matches `Request::DeleteEntity`'s existing refusal of models used by stocks or operations (#8784), and keeps MCP `delete_tool` behaviour identical when MCP deletes route through `Session::apply` (#6898).

**Dropped.**
- Permitting the delete and letting each operation fail later by missing tool name (the UI tool-library prompt behaviour): `Request` has no confirmation prompt, and a headless or replayed batch should fail at the offending request rather than leave dangling references.
- Cascading the delete onto operations that use the tool: silently deleting operations was neither how MCP nor how UI behaved and would destroy user operations without asking.
- Putting the check inside `DeleteTool::new` or `DeleteEntity::unreferenced`: `CommandKind::DeleteTool` in `crates/ui/src/state.rs` calls `DeleteTool::new` after the tool-library confirmation dialog explicitly tells the user that operations using the tool will be blocked by name.

**What it would cost to change later.** Small and local: if `Request` ever gains an explicit force flag or if UI and MCP unify on one rule, only `DeleteTool::unused` / `refuse_if_used` and the call sites in `request_apply.rs` and `mcp/tool_delete.rs` move. The pinning tests in `request::issue_8862_tests` and `mcp::tool_delete::tests` fail first on any change.

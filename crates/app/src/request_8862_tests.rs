//! #8862: `DeleteTool` and `DeleteEntity` requests refuse a tool that an
//! operation uses, with the words of the MCP `delete_tool`.
//! Provenance: our own fixtures; no vendor material consulted.

use super::tests::seeded_session;
use super::Request;
use crate::commands::CreateOperation;
use crate::model;
use crate::operation::{Height, OpParams, SrcRef};
use crate::session::Session;

const TOOL: &str = "EM-1000-4FL";
const USED_BY_FACE1: &str =
    "tool 'EM-1000-4FL' is used by operation Face1 - give the operation another tool first (set_tool); nothing deleted";

fn face_params() -> OpParams {
    OpParams::Face {
        floor_stock: 0.0,
        holes: Default::default(),
        tilt: None,
        blend_turns: false,
        blend_radius: None,
        stepover: 8.0,
        clearance_z: Height::fixed(25.0),
        cut_z: Height::fixed(10.0),
        top_z: Some(Height::fixed(12.0)),
        stepdown: Some(1.0),
        feed: 500.0,
        plunge_feed: 100.0,
        climb: true,
        picks: Default::default(),
    }
}

fn with_face(names: &[&str]) -> Session {
    let mut s = seeded_session();
    for name in names {
        let op = CreateOperation::new(s.world(), name, TOOL, SrcRef::Entity("part".into()), face_params()).expect("op");
        s.execute(op);
    }
    s
}

fn refused(s: &mut Session, request: &Request) -> String {
    let rev = s.revision();
    let err = s.apply(request).expect_err(request.name());
    assert_eq!(s.revision(), rev, "{}: a refusal keeps the revision", request.name());
    assert!(model::find_by_name(s.world(), TOOL).is_some(), "{}: the tool stays", request.name());
    err
}

#[test]
fn delete_tool_refuses_a_tool_an_operation_uses() {
    let mut s = with_face(&["Face1"]);
    let err = refused(&mut s, &Request::DeleteTool { name: TOOL.into() });
    assert_eq!(err, USED_BY_FACE1);
    // Nothing went to the history: undo takes back the operation.
    assert_eq!(s.apply(&Request::Undo {}), Ok(true));
    assert!(model::find_by_name(s.world(), "Face1").is_none());
    assert_eq!(s.apply(&Request::DeleteTool { name: TOOL.into() }), Ok(true), "an unused tool is deleted");
    assert!(model::find_by_name(s.world(), TOOL).is_none());
}

#[test]
fn delete_entity_refuses_a_tool_an_operation_uses() {
    let mut s = with_face(&["Face1"]);
    let err = refused(&mut s, &Request::DeleteEntity { name: TOOL.into() });
    assert_eq!(err, USED_BY_FACE1);
    assert_eq!(s.apply(&Request::DeleteEntity { name: "Face1".into() }), Ok(true), "the operation itself is deleted");
    assert_eq!(s.apply(&Request::DeleteEntity { name: TOOL.into() }), Ok(true), "an unused tool is deleted");
    assert!(model::find_by_name(s.world(), TOOL).is_none());
}

#[test]
fn the_two_requests_name_the_first_user_and_count_the_others() {
    let mut s = with_face(&["Face1", "Face2", "Face3"]);
    let by_tool = refused(&mut s, &Request::DeleteTool { name: TOOL.into() });
    let by_entity = refused(&mut s, &Request::DeleteEntity { name: TOOL.into() });
    assert_eq!(by_tool, by_entity, "the two doors agree");
    assert!(by_tool.contains("operation Face1 (and 2 more)"), "{by_tool}");
}

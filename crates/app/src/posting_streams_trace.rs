//! What the post built, in order, for the tests of `posting_streams` (#8435).
//! Provenance: test support of our own; no external source.

use std::cell::RefCell;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Event {
    GateFinished,
    StreamBuilt(String),
}

thread_local! {
    static EVENTS: RefCell<Option<Vec<Event>>> = const { RefCell::new(None) };
}

pub(super) fn capture<T>(f: impl FnOnce() -> T) -> (T, Vec<Event>) {
    EVENTS.with(|cell| *cell.borrow_mut() = Some(Vec::new()));
    let out = f();
    let events = EVENTS.with(|cell| cell.borrow_mut().take().unwrap_or_default());
    (out, events)
}

pub(in crate::posting) fn record_gate_finished() {
    EVENTS.with(|cell| {
        if let Some(log) = cell.borrow_mut().as_mut() {
            log.push(Event::GateFinished);
        }
    });
}

pub(super) fn record_stream_built(name: &str) {
    EVENTS.with(|cell| {
        if let Some(log) = cell.borrow_mut().as_mut() {
            log.push(Event::StreamBuilt(name.to_owned()));
        }
    });
}

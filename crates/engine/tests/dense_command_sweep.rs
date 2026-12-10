//! Opt-in dense-document smoke and timing for every registered operation.
//! A clean rejection is not a passing functional test; it is logged separately.
//! Existing per-feature tests exercise valid parameters for the operation under test.
use std::time::Instant;

use serde_json::json;
use vectorcraft_doc::{Appearance, Document, Node};
use vectorcraft_engine::{Session, command_specs};
use vectorcraft_geom::{Rect, shapes};
use vectorcraft_testkit::{catch_quiet, fixtures, invariants::check_session};

#[test]
#[ignore = "explicit desktop QA performance run; emits one row per command"]
fn dense_command_sweep() {
    let base = fixtures::rich_session();
    let mut doc: Document = (*base.doc().unwrap().doc).clone();
    let layer = doc.default_layer();
    let n = std::env::var("VECTORCRAFT_DENSE_SWEEP_OBJECTS").ok().and_then(|x| x.parse::<usize>().ok()).unwrap_or(1000).clamp(100, 4000);
    let mut ids = Vec::with_capacity(n);
    for i in 0..n {
        let x = ((i % 50) * 7) as f64;
        let y = ((i / 50) * 7) as f64;
        let id = doc.alloc_id();
        let node = Node::path(id, shapes::rectangle(Rect::new(x, y, x + 3.0, y + 3.0)), Appearance::default_art());
        doc.insert(layer, usize::MAX, node).unwrap();
        ids.push(id);
    }
    for spec in command_specs() {
        let mut session = Session::new();
        session.add_document(doc.clone(), None);
        session.active_mut().unwrap().selection.set(ids.iter().copied());
        eprintln!("DENSE_START {}", spec.id);
        let started = Instant::now();
        let empty = catch_quiet(|| session.execute(spec.id, &json!({})));
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let state = match empty {
            Ok(Ok(_)) => "ran",
            Ok(Err(_)) => "rejected",
            Err(_) => "panic",
        };
        eprintln!("DENSE_QA {} {} {ms:.2}", spec.id, state);
        assert_ne!(state, "panic", "{}", spec.id);
        assert!(!session.in_interaction(), "{}", spec.id);
        // Invariant check is deliberately outside the operation timing.
        check_session(&session).unwrap_or_else(|e| panic!("{}: {e}", spec.id));
    }
}

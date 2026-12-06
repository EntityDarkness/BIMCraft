use std::sync::{Arc, Barrier};
use std::thread;

use bimcraft_core::engine::{
    Session,
    speculative::{self, Commit},
};
use bimcraft_core::geom::P2;
use serde_json::{Value, json};

fn wall_params(y: i64) -> Value {
    json!({"points": [[0, y], [4000, y]]})
}

fn wall(s: &mut Session, y: i64) -> u64 {
    s.execute("wall", &wall_params(y)).unwrap()["ids"][0].as_u64().unwrap()
}

fn movement(id: u64, x: i64) -> Value {
    json!({"ids": [id], "by": [x, 0]})
}

fn done(commit: Commit) -> Result<Value, String> {
    match commit {
        Commit::Done(result) => result,
        Commit::Retry(_) => panic!("a proposal made on the exact current snapshot must not retry"),
    }
}

fn retry(commit: Commit) -> speculative::Edit {
    match commit {
        Commit::Retry(edit) => edit,
        Commit::Done(_) => panic!("older snapshot should be checked on a worker"),
    }
}

#[test]
fn same_snapshot_disjoint_workers_both_publish_and_undo_preserves_the_first_edit() {
    let mut s = Session::new();
    let a = wall(&mut s, 0);
    let b = wall(&mut s, 12000);
    let edit_a = speculative::start(&s, "move", &movement(a, 200)).unwrap();
    let edit_b = speculative::start(&s, "move", &movement(b, 600)).unwrap();

    let (a_ready, b_ready) = thread::scope(|scope| {
        let start = Barrier::new(3);
        // Keep the barrier in the outer scope by using Arc in each worker.
        let start = Arc::new(start);
        let x = Arc::clone(&start);
        let first = scope.spawn(move || {
            x.wait();
            speculative::calculate(edit_a)
        });
        let x = Arc::clone(&start);
        let second = scope.spawn(move || {
            x.wait();
            speculative::calculate(edit_b)
        });
        start.wait();
        (first.join().unwrap(), second.join().unwrap())
    });

    done(speculative::publish(&mut s, a_ready)).unwrap();
    let edit_b = retry(speculative::publish(&mut s, b_ready));
    let b_ready = thread::spawn(move || speculative::calculate(edit_b)).join().unwrap();
    done(speculative::publish(&mut s, b_ready)).unwrap();
    assert_eq!(s.model.wall(a).unwrap().start, P2(200.0, 0.0));
    assert_eq!(s.model.wall(b).unwrap().start, P2(600.0, 12000.0));
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(s.model.wall(a).unwrap().start, P2(200.0, 0.0));
    assert_eq!(s.model.wall(b).unwrap().start, P2(0.0, 12000.0));
    s.execute("redo", &json!({})).unwrap();
    assert_eq!(s.model.wall(b).unwrap().start, P2(600.0, 12000.0));
    s.model.check().unwrap();
}

#[test]
fn a_delayed_worker_does_not_stop_reads_or_an_unrelated_interactive_write() {
    let mut s = Session::new();
    let a = wall(&mut s, 0);
    let b = wall(&mut s, 12000);
    let edit = speculative::start(&s, "move", &movement(a, 200)).unwrap();
    let (unblock, wait) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        wait.recv().unwrap();
        speculative::calculate(edit)
    });
    assert!(s.execute("inspect", &json!({})).is_ok());
    s.execute("move", &movement(b, 600)).unwrap();
    assert_eq!(s.model.wall(a).unwrap().start, P2(0.0, 0.0));
    unblock.send(()).unwrap();
    let refreshed = retry(speculative::publish(&mut s, worker.join().unwrap()));
    done(speculative::publish(&mut s, speculative::calculate(refreshed))).unwrap();
    assert_eq!(s.model.wall(a).unwrap().start, P2(200.0, 0.0));
    assert_eq!(s.model.wall(b).unwrap().start, P2(600.0, 12000.0));
}

#[test]
fn overlap_is_rejected_with_no_partial_changes_or_undo_entry() {
    let mut s = Session::new();
    let a = wall(&mut s, 0);
    let b = wall(&mut s, 12000);
    let edit = speculative::start(&s, "move", &json!({"ids": [a,b], "by": [800, 0]})).unwrap();
    let ready = speculative::calculate(edit);
    s.execute("move", &movement(a, 400)).unwrap();
    let current = Arc::clone(&s.model);
    let history = s.history().len();
    let refreshed = retry(speculative::publish(&mut s, ready));
    let result = done(speculative::publish(&mut s, speculative::calculate(refreshed)));
    assert!(result.unwrap_err().contains("conflicts"));
    assert!(Arc::ptr_eq(&s.model, &current));
    assert_eq!(s.history().len(), history);
    assert_eq!(s.model.wall(b).unwrap().start, P2(0.0, 12000.0));
}

#[test]
fn a_new_join_invalidates_an_earlier_empty_neighbour_query() {
    let mut s = Session::new();
    let a = wall(&mut s, 0);
    let edit = speculative::start(&s, "move", &json!({"ids": [a], "by": [0, 1000]})).unwrap();
    let ready = speculative::calculate(edit);
    let neighbour = s.execute("wall", &json!({"points": [[4000, 0], [4000, 5000]]})).unwrap()["ids"][0].as_u64().unwrap();
    let refreshed = retry(speculative::publish(&mut s, ready));
    assert!(done(speculative::publish(&mut s, speculative::calculate(refreshed))).unwrap_err().contains("conflicts"));
    assert_eq!(s.model.wall(a).unwrap().start, P2(0.0, 0.0));
    assert_eq!(s.model.wall(neighbour).unwrap().start, P2(4000.0, 0.0));
}

#[test]
fn concurrent_creations_use_current_ids_and_two_undo_steps() {
    let mut s = Session::new();
    let a = speculative::calculate(speculative::start(&s, "wall", &wall_params(0)).unwrap());
    let b = speculative::calculate(speculative::start(&s, "wall", &wall_params(12000)).unwrap());
    let a = done(speculative::publish(&mut s, a)).unwrap()["ids"][0].as_u64().unwrap();
    let refreshed = retry(speculative::publish(&mut s, b));
    let b = done(speculative::publish(&mut s, speculative::calculate(refreshed))).unwrap()["ids"][0].as_u64().unwrap();
    assert_ne!(a, b);
    assert_ne!(s.model.guid(a), s.model.guid(b));
    s.execute("undo", &json!({})).unwrap();
    assert!(s.model.wall(a).is_some());
    assert!(s.model.wall(b).is_none());
}

#[test]
fn an_edit_cannot_publish_into_a_different_session_even_with_the_same_model() {
    let mut s = Session::new();
    let a = wall(&mut s, 0);
    let ready = speculative::calculate(speculative::start(&s, "move", &movement(a, 400)).unwrap());
    let mut another = Session::new();
    another.model = Arc::clone(&s.model);
    assert!(done(speculative::publish(&mut another, ready)).unwrap_err().contains("active project"));
    assert!(Arc::ptr_eq(&s.model, &another.model));
}

#[test]
#[ignore = "large mixed-model acceptance case"]
fn mixed_tower_accepts_independent_edits_and_an_interleaved_read() {
    let mut s = Session::new();
    s.execute("tower", &json!({"storeys": 4})).unwrap();
    let categories: std::collections::BTreeSet<_> = s.model.elements.values().map(|e| e.category()).collect();
    eprintln!("{} elements across {} categories before the probe", s.model.elements.len(), categories.len());
    assert!(s.model.elements.len() >= 30_000 && categories.len() >= 10);
    let a = wall(&mut s, -1_000_000);
    let b = wall(&mut s, 1_000_000);
    let ta = speculative::start(&s, "move", &movement(a, 200)).unwrap();
    let tb = speculative::start(&s, "move", &movement(b, 600)).unwrap();
    let a_worker = thread::spawn(move || speculative::calculate(ta));
    let b_worker = thread::spawn(move || speculative::calculate(tb));
    assert!(s.execute("inspect", &json!({})).is_ok());
    done(speculative::publish(&mut s, a_worker.join().unwrap())).unwrap();
    let refreshed = retry(speculative::publish(&mut s, b_worker.join().unwrap()));
    done(speculative::publish(&mut s, speculative::calculate(refreshed))).unwrap();
    assert_eq!(s.model.wall(a).unwrap().start, P2(200.0, -1_000_000.0));
    assert_eq!(s.model.wall(b).unwrap().start, P2(600.0, 1_000_000.0));
    s.model.check().unwrap();
}

#[test]
fn parameter_edit_rebases_after_an_independent_wall_creation() {
    let mut s = Session::new();
    let a = wall(&mut s, 0);
    let params = json!({"id": a, "height": 4400});
    let edit = speculative::calculate(speculative::start(&s, "modify", &params).unwrap());
    let created = wall(&mut s, 12000);
    let refreshed = retry(speculative::publish(&mut s, edit));
    done(speculative::publish(&mut s, speculative::calculate(refreshed))).unwrap();
    assert_eq!(s.model.wall(a).unwrap().height, 4400.0);
    assert!(s.model.wall(created).is_some());
}

#[test]
fn background_bridge_does_not_bypass_read_only_or_detach_from_its_project() {
    use bimcraft_core::bridge::{Access, Request, background_edit};
    let mut s = Session::new();
    let a = wall(&mut s, 0);
    let params = movement(a, 200);
    let request = Request::Execute { command: "move".into(), params: params.clone(), read_only: false };
    assert!(background_edit(&s, &request, Access::Read).is_none());
    let readonly = Request::Execute { command: "move".into(), params, read_only: true };
    assert!(background_edit(&s, &readonly, Access::Edit).is_none());
    let edit = speculative::calculate(background_edit(&s, &request, Access::Edit).unwrap());
    s.read_only = Some("test: editing was disabled");
    assert!(done(speculative::publish(&mut s, edit)).is_err());
    assert_eq!(s.model.wall(a).unwrap().start, P2(0.0, 0.0));
}

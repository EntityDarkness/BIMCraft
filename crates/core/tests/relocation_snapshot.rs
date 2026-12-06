use std::sync::Arc;

use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use serde_json::{Value, json};

fn wall(s: &mut Session, a: [i64; 2], b: [i64; 2]) -> u64 {
    s.execute("wall", &json!({"points": [a, b]})).unwrap()["ids"][0].as_u64().unwrap()
}

fn element(s: &mut Session, id: u64) -> Value {
    s.execute("elements", &json!({})).unwrap()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap()
        .clone()
}

#[test]
fn relocation_keeps_hosted_opening_and_round_trips_one_history_step() {
    let mut s = Session::new();
    let bottom = wall(&mut s, [0, 0], [8000, 0]);
    let right = wall(&mut s, [8000, 0], [8000, 6000]);
    let top = wall(&mut s, [8000, 6000], [0, 6000]);
    wall(&mut s, [0, 6000], [0, 0]);
    let unrelated = wall(&mut s, [20000, 0], [24000, 0]);
    let door = s.execute("door", &json!({"at": [6000, 0]})).unwrap()["id"].as_u64().unwrap();
    let window = s.execute("window", &json!({"at": [8000, 1500]})).unwrap()["id"].as_u64().unwrap();
    let before = Arc::clone(&s.model);
    s.execute("move", &json!({"ids": [right], "by": [1000, 0]})).unwrap();
    let after = Arc::clone(&s.model);

    assert_eq!(after.wall(bottom).unwrap().end, P2(9000.0, 0.0));
    assert_eq!(after.wall(top).unwrap().start, P2(9000.0, 6000.0));
    assert_eq!(element(&mut s, door)["at"], json!([6000.0, 0.0]));
    assert_eq!(element(&mut s, window)["at"], json!([9000.0, 1500.0]));
    assert_eq!(after.elements.revision(unrelated), before.elements.revision(unrelated));
    assert!(after.check().is_ok());

    s.execute("undo", &json!({})).unwrap();
    assert_eq!(&*s.model, &*before);
    s.execute("redo", &json!({})).unwrap();
    assert_eq!(&*s.model, &*after);
}

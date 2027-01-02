//! Which Space a terminal is in, from the Spaces that the clients of this machine saved (D45).

use super::{Open, Space};
use crate::space_state::StoredSpace;
use serde_json::Value;

/// The Space whose saved layout has the terminal. None if no Space has it, or several do: one of
/// them is out of date, and choosing would show an agent the memory of another Space.
pub fn place_of(spaces: &[StoredSpace], (terminal, started): Open) -> Option<Space> {
    // A layout older than the terminal speaks of another one that had its number.
    let mut found = spaces.iter().filter(|stored| !stored.deleted && stored.saved_unix >= started).filter_map(|stored| {
        let space: Value = serde_json::from_str(&stored.json).ok()?;
        // One of another machine, which reaches this one by SSH.
        let is_local = space["host"].is_null();
        (is_local && has_terminal(&space["tabs"], terminal)).then(|| Space { id: stored.id.clone(), name: text(&space["name"]), folder: text(&space["cwd"]) })
    });
    found.next().filter(|_| found.next().is_none())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

fn has_terminal(layout: &Value, terminal: u64) -> bool {
    match layout {
        Value::Object(panel) if panel.get("kind").is_some_and(|kind| kind == "terminal") => panel.get("state").is_some_and(|state| state["sessionId"] == terminal),
        Value::Object(fields) => fields.values().any(|value| has_terminal(value, terminal)),
        Value::Array(items) => items.iter().any(|item| has_terminal(item, terminal)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn saved(id: &str, saved_unix: u64, terminals: &[u64], host: Value) -> StoredSpace {
        let panel = |n: &u64| json!({ "type": "panel", "kind": "terminal", "state": { "cwd": "/w", "sessionId": n } });
        let tree = json!({ "type": "split", "children": terminals.iter().map(panel).collect::<Vec<_>>() });
        let space = json!({ "id": id, "name": format!("Space {id}"), "cwd": "/w", "host": host, "tabs": [{ "id": "t", "tree": { "type": "panel", "kind": "editor", "state": { "sessionId": 99 } } }, { "id": "u", "tree": tree }] });
        StoredSpace { id: id.into(), rev: 1, saved_unix, json: space.to_string(), deleted: false }
    }

    #[test]
    fn a_terminal_is_in_the_only_space_that_was_saved_with_it() {
        let spaces = [saved("a", 20, &[1, 2], Value::Null), saved("b", 20, &[3, 4], Value::Null), saved("c", 20, &[4], Value::Null), saved("d", 20, &[5], json!("server"))];
        let id = |terminal| place_of(&spaces, terminal).map(|space| space.id);
        assert_eq!(place_of(&spaces, (2, 10)), Some(Space { id: "a".into(), name: "Space a".into(), folder: "/w".into() }));
        assert_eq!(id((3, 20)), Some("b".into()), "saved in the same second");
        assert_eq!(id((3, 21)), None, "another terminal took the number after it was saved");
        assert_eq!((id((4, 10)), id((5, 10)), id((99, 10))), (None, None, None), "in two, of another machine, not a terminal");
        assert_eq!(place_of(&[StoredSpace { deleted: true, ..saved("a", 20, &[1], Value::Null) }], (1, 10)), None);
        assert_eq!(place_of(&[StoredSpace { json: "{".into(), ..saved("a", 20, &[1], Value::Null) }], (1, 10)), None);
    }
}

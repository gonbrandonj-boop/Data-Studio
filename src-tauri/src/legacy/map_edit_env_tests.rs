//! A map's `.env` timeline edited through the client's change list: a record's light colour and light divisor are
//! saved and read back; a value the client refuses and a rename (a `.env` has no name lists) change nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::map_edit_tests::set;
use super::super::route::tests::{client_of, entry, state};
use super::{self as map_edit, Op};
use crate::commands::legacy_open::open;

const ENV: &str = r"world\2.env";

/// One record, all day: light (10, 20, 30), fog (40, 50, 60), sky names "day", "", "", "", divisors 50 and 25.
fn timeline() -> Vec<u8> {
    let mut out = b"V2".to_vec();
    out.extend(1u32.to_le_bytes());
    for v in [0i32, 2359, 10, 20, 30, 40, 50, 60, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    for s in [b"day".as_slice(), b"", b"", b""] {
        out.extend((s.len() as u32).to_le_bytes());
        out.extend(s);
    }
    for v in [0.0f32, 0.0, 0.0, 50.0, 25.0, 0.0] {
        out.extend(v.to_le_bytes());
    }
    out.push(0);
    out.extend(2000i32.to_le_bytes());
    out
}

#[test]
fn a_timelines_light_is_saved_and_read_back_and_a_refused_value_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = client_of(
        &dir.path().join("EP8"),
        &[("world", vec![("2.env", timeline())])],
    );
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, ENV);
    let view = map_edit::edit_view(&state, id, at, None, Vec::new(), Some("hours")).unwrap();
    assert_eq!(
        view.lists.iter().map(|l| l.key).collect::<Vec<_>>(),
        ["hours", "light"]
    );
    for bad in [
        vec![set("hours", 0, "lightR", "300")],
        vec![Op::Rename {
            names: "sky".into(),
            at: 0,
            name: "x".into(),
            held: None,
            was: None,
        }],
    ] {
        assert!(map_edit::edit_view(&state, id, at, Some(&view.base), bad, None).is_err());
    }
    let ops = vec![
        set("hours", 0, "lightR", "200"),
        set("light", 0, "world", "75"),
    ];
    map_edit::save(&state, id, at, &view.seen, &view.base, ops, None).unwrap();
    let again = map_edit::edit_view(&state, id, at, None, Vec::new(), Some("light")).unwrap();
    let world = again.lists[1]
        .columns
        .iter()
        .position(|c| c.key == "world")
        .unwrap();
    assert_eq!(again.rows[0][world], "75");
    let hours = map_edit::edit_view(&state, id, at, None, Vec::new(), Some("hours")).unwrap();
    assert_eq!(hours.rows[0][2], "200");
}

//! The Content Browser's replace through the tab's edit list: rows take another file by its name in the map's own
//! names, a name the map lacks is added after the last, the save is one Replace of the change list that Undo takes
//! back, and rows that name another file than the edit was made for are not replaced.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::changes::{self, Change};
use super::changes_tests::kept;
use super::map_edit::{self, Op};
use super::map_edit_tests::field_with;
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;

const WLD: &str = r"world\0.wld";

fn replace(rows: &[usize], from: &str, name: &str) -> Op {
    Op::Replace {
        list: "place0".into(),
        rows: rows.to_vec(),
        from: from.into(),
        name: name.into(),
    }
}

#[test]
fn rows_replaced_are_saved_as_one_change_that_undo_takes_back_and_stale_rows_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let world = field_with(
        false,
        &[b"house.smod", b"tower.smod"],
        &[(0, 1.0), (1, 2.0), (0, 3.0)],
    );
    let client = client_of(
        &dir.path().join("EP4"),
        &[("world", vec![("0.wld", world)])],
    );
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, WLD);
    let before = super::route::bytes_now(&state, id, at).unwrap();
    let read = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();

    // The two houses become barns (a name the map does not hold), then one of those a tower (a name it holds).
    let ops = vec![
        replace(&[0, 2], "house.smod", "barn.smod"),
        replace(&[2], "BARN.smod", "Tower.SMOD"),
    ];
    let view = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&read.base),
        ops.clone(),
        Some("place0"),
    )
    .unwrap();
    assert!(view.changed);
    assert_eq!(
        view.names.iter().find(|n| n.key == "place0").unwrap().names,
        ["house.smod", "tower.smod", "barn.smod"]
    );
    let files: Vec<&str> = view.rows.iter().map(|r| r[0].as_str()).collect();
    assert_eq!(files, ["2", "1", "1"]);
    // Where each stands did not change.
    let xs: Vec<&str> = view.rows.iter().map(|r| r[1].as_str()).collect();
    assert_eq!(xs, ["1", "2", "3"]);

    let saved = map_edit::save(&state, id, at, &view.seen, &view.base, ops, None).unwrap();
    assert!(saved.message.contains("change list"), "{}", saved.message);
    let after = super::route::bytes_now(&state, id, at).unwrap();
    assert_eq!(after.len(), before.len() + 256);
    let replaces: Vec<u64> = (kept(&state, id).changes.iter())
        .filter(|s| matches!(s.change, Change::Replace { entry, .. } if entry == at))
        .map(|s| s.id)
        .collect();
    assert_eq!(replaces.len(), 1);

    // An edit made for houses, when row 1 is a tower by now: nothing of it is applied.
    let now = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let stale = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&now.base),
        vec![replace(&[0, 1], "barn.smod", "house.smod")],
        Some("place0"),
    )
    .unwrap_err();
    assert!(stale.message.contains("does not name"), "{}", stale.message);
    assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), after);

    changes::undo(&state, id, replaces[0]).unwrap();
    assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), before);
}

//! An old client's world files edited through its change list. A building moved and a tree file added
//! are saved as one Replace that Undo takes back; the change list's copy is what opens next; a refused edit, a stale
//! tab and a second save change nothing; heights go out and come back in without a change; Save As writes a new file
//! and never into a client.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::changes::{self, Change};
use super::changes_tests::kept;
use super::map_edit::{self, Op};
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::state::AppState;

const WLD: &str = r"world\0.wld";
const ZON: &str = r"world\TacticsZone.zon";

/// A field of extent 2 with one building, `house.smod`, at (1, 0, 1), nothing else placed. `episode8`: one of Episode
/// 8's dynamic objects where Episodes 4 to 6 have 12 bytes, so only Episode 8's rule reads it.
pub(crate) fn field(episode8: bool) -> Vec<u8> {
    field_with(episode8, &[b"house.smod"], &[(0, 1.0)])
}

/// [`field`] with the building files `files` and a building of file `f` at (x, 0, 1) for each `(f, x)` of `rows`.
pub(crate) fn field_with(episode8: bool, files: &[&[u8]], rows: &[(u32, f32)]) -> Vec<u8> {
    let mut w = Vec::new();
    let name = |w: &mut Vec<u8>, t: &[u8]| {
        let mut slot = [0u8; 256];
        slot[..t.len()].copy_from_slice(t);
        w.extend(slot);
    };
    w.extend(b"FLD\0");
    w.extend(2u32.to_le_bytes());
    [0u16, 100, 200, 300]
        .iter()
        .for_each(|h| w.extend(h.to_le_bytes()));
    w.extend([0u8; 4]);
    w.extend(1u32.to_le_bytes());
    name(&mut w, b"grass.tga");
    w.extend(4.0f32.to_le_bytes());
    name(&mut w, b"");
    name(&mut w, b"lake");
    w.extend((files.len() as u32).to_le_bytes());
    files.iter().for_each(|f| name(&mut w, f));
    w.extend((rows.len() as u32).to_le_bytes());
    for &(f, x) in rows {
        w.extend(f.to_le_bytes());
        [x, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]
            .iter()
            .for_each(|v| w.extend(v.to_le_bytes()));
    }
    w.extend([0u8; 6 * 8]); // six empty placement lists
    w.extend([0u8; 8]); // no MANI names or rows
    name(&mut w, b"0.eft");
    w.extend([0u8; 4]); // no effects
    match episode8 {
        true => {
            w.extend(1u32.to_le_bytes());
            name(&mut w, b"crate.smod");
            w.extend(1u32.to_le_bytes());
            w.extend([0u8; 76 + 4]);
        }
        false => w.extend([0u8; 12]),
    }
    w.extend([0u8; 12 * 4]); // twelve empty counts up to the NPCs
    for sky in [&b"sky"[..], b"", b""] {
        name(&mut w, sky);
    }
    w.extend([0u8; 9 * 4]);
    w.extend(10.0f32.to_le_bytes());
    w.extend(300.0f32.to_le_bytes());
    w
}

/// Version 5, one zone on map 0 with the text `ab`.
fn zones() -> Vec<u8> {
    let mut w = Vec::new();
    w.extend(5u32.to_le_bytes());
    w.extend(1i32.to_le_bytes());
    w.extend([1, 0, 0]);
    [0.0f32; 12]
        .iter()
        .chain(&[0.0, 50.0])
        .for_each(|v| w.extend(v.to_le_bytes()));
    w.extend(0u16.to_le_bytes());
    w.extend(2u32.to_le_bytes());
    w.extend(b"ab");
    w
}

/// An Episode 4 client with the field, the zones and a tree model, open in a state.
pub(super) fn opened(dir: &Path) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let folders = [(
        "world",
        vec![
            ("0.wld", field(false)),
            ("8.wld", field(true)),
            ("TacticsZone.zon", zones()),
        ],
    )];
    let client = client_of(&dir.join("EP4"), &folders);
    let id = open(&state, &client).unwrap().id;
    (state, id)
}

/// `op` as the tab made it, before any reading: without what its row held and what it took the place of.
fn unread(op: &mut Op) {
    if let Some(held) = op.held_mut() {
        *held = None;
    }
    match op {
        Op::Set { was, .. } => was.clear(),
        Op::Rename { was, .. } => *was = None,
        _ => {}
    }
}

pub(super) fn set(list: &str, row: usize, column: &str, value: &str) -> Op {
    Op::Set {
        list: list.into(),
        row,
        column: column.into(),
        value: value.into(),
        also: Vec::new(),
        held: None,
        was: Vec::new(),
    }
}

fn now(state: &AppState, id: u64, path: &str) -> Vec<u8> {
    super::route::bytes_now(state, id, entry(state, id, path)).unwrap()
}

#[test]
fn a_building_moved_and_a_tree_added_are_saved_as_one_replace_that_undo_takes_back() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let before = now(&state, id, WLD);
    let ops = vec![
        set("place0", 0, "x", "5.5"),
        Op::Add {
            list: "place2".into(),
            name: "pine.smod".into(),
            like: None,
            place: None,
            held: None,
        },
    ];
    // Every edit goes with the base of the reading it was made on.
    let read = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();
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
    assert_eq!(view.rows[0][1], "5.5");
    assert_eq!(
        view.names.iter().find(|n| n.key == "place2").unwrap().names,
        ["pine.smod"]
    );
    assert_eq!(
        view.lists.iter().find(|l| l.key == "place2").unwrap().count,
        1
    );
    assert_eq!(view.side, Some(2));

    let saved = map_edit::save(&state, id, at, &view.seen, &view.base, ops, None).unwrap();
    assert!(saved.message.contains("change list"), "{}", saved.message);
    let list = kept(&state, id);
    let replaces: Vec<u64> = (list.changes.iter())
        .filter(|s| matches!(s.change, Change::Replace { entry, .. } if entry == at))
        .map(|s| s.id)
        .collect();
    assert_eq!(replaces.len(), 1);
    // The building's x is the only change before the added tree's name and place.
    let after = now(&state, id, WLD);
    assert_eq!(after.len(), before.len() + 256 + 40);
    let x = 4 + 4 + 8 + 4 + 4 + 516 + 256 + 4 + 256 + 4 + 4;
    let differ: Vec<usize> = (0..x + 40).filter(|&i| before[i] != after[i]).collect();
    assert!(
        !differ.is_empty() && differ.iter().all(|i| (x..x + 4).contains(i)),
        "{differ:?}"
    );
    // Opened again: the copy in the change list, and the map reads it.
    let again = map_edit::edit_view(&state, id, at, None, Vec::new(), Some("place2")).unwrap();
    assert!(!again.changed && again.rows.len() == 1);
    let map = crate::commands::legacy_maps::open_map(&state, id, at).unwrap();
    assert_eq!(
        map.view.value.unwrap()["placements"][2]["names"][0],
        "pine.smod"
    );
    // The tab's old base is stale now: nothing is saved over the change list's copy.
    let stale = map_edit::save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![set("place0", 0, "x", "9")],
        None,
    )
    .unwrap_err();
    assert!(
        stale.message.contains("changed since its edits began"),
        "{}",
        stale.message
    );

    changes::undo(&state, id, replaces[0]).unwrap();
    assert_eq!(now(&state, id, WLD), before);
}

#[test]
fn an_edit_the_client_would_refuse_and_a_second_save_change_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let refused = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&view.base),
        vec![set("place0", 0, "file", "3")],
        None,
    )
    .unwrap_err();
    assert!(
        refused.message.starts_with("Edit 1 was refused"),
        "{}",
        refused.message
    );
    assert!(
        refused
            .message
            .contains("Login object reference outside name array"),
        "{}",
        refused.message
    );
    let renamed = Op::Rename {
        names: "place0".into(),
        at: 0,
        name: "..\\house.smod".into(),
        held: None,
        was: None,
    };
    assert!(map_edit::save(&state, id, at, &view.seen, &view.base, vec![renamed], None).is_err());
    let held = map_edit::Saving::start(&state.archive(id).unwrap().canonical).unwrap();
    let busy = map_edit::save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![set("place0", 0, "x", "2")],
        None,
    )
    .unwrap_err();
    drop(held);
    assert!(
        busy.message.contains("Another save is running"),
        "{}",
        busy.message
    );
    assert!(kept(&state, id).changes.is_empty());
    let same = map_edit::save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![set("place0", 0, "x", "1")],
        None,
    )
    .unwrap();
    assert!(same.message.contains("nothing to save") && same.changes.is_none());
}

#[test]
fn heights_go_out_and_come_back_in_without_a_change_and_a_painted_one_moves_one_height() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for name in ["h.raw", "h.bmp"] {
        let file = out.join(name);
        map_edit::heights_out(&state, id, (at, None), &view.base, Vec::new(), &file).unwrap();
        let op = Op::Heights {
            path: file.clone(),
            sha256: None,
        };
        let back = map_edit::edit_view(&state, id, at, Some(&view.base), vec![op], None).unwrap();
        assert!(!back.changed, "{name}");
        let Op::Heights {
            sha256: Some(_), ..
        } = &back.ops[0]
        else {
            panic!("{name}: the heights file's SHA-256 is kept");
        };
        // changed after it was brought in, the edit still reads as it was brought in.
        std::fs::write(&file, b"other").unwrap();
        let still = map_edit::edit_view(&state, id, at, None, back.ops.clone(), None).unwrap();
        assert!(
            !still.changed && still.notes.is_empty() && still.ops == back.ops,
            "{name}"
        );
    }
    let raw = out.join("h.raw");
    std::fs::write(
        &raw,
        [0u16, 100, 200, 250]
            .iter()
            .flat_map(|h| h.to_le_bytes())
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    let op = Op::Heights {
        path: raw,
        sha256: None,
    };
    let file = out.join("edited.wld");
    let saved = map_edit::save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![op],
        Some(&file),
    )
    .unwrap();
    assert!(saved.changes.is_none() && saved.message.contains("edited.wld"));
    assert!(
        saved.message.contains("the new file was opened again"),
        "{}",
        saved.message
    );
    let written = std::fs::read(&file).unwrap();
    // The check a save makes of its new file: the readers take it whole, and not half of it.
    let form = studio_formats::legacy::world_write::Form::World { episode8: false };
    map_edit::reads(form, &written).unwrap();
    assert!(map_edit::reads(form, &written[..written.len() / 2]).is_err());
    assert!(map_edit::reads(form, b"FLD").is_err());
    // A save over a file that is there replaces it only by a file that passed; the source says so in one call.
    let source = include_str!("map_edit.rs");
    assert!(source.contains("write_kept(target, &e.bytes, |back| reads(e.form, back))"));
    let before = now(&state, id, WLD);
    let differ: Vec<usize> = (0..before.len())
        .filter(|&i| before[i] != written[i])
        .collect();
    assert_eq!(differ, [14, 15]);
    assert!(kept(&state, id).changes.is_empty());
}

#[test]
fn save_as_never_writes_into_a_client_and_a_zone_saves_its_map_and_text() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, ZON);
    let view = map_edit::edit_view(&state, id, at, None, Vec::new(), Some("zones")).unwrap();
    assert_eq!(view.rows[0].last().unwrap(), "ab");
    let ops = vec![
        set("zones", 0, "map", "42"),
        set("zones", 0, "text", "North gate"),
    ];
    let inside = dir.path().join("EP4").join("zones.zon");
    assert!(
        map_edit::save(
            &state,
            id,
            at,
            &view.seen,
            &view.base,
            ops.clone(),
            Some(&inside)
        )
        .is_err()
    );
    assert!(!inside.exists());
    assert!(
        map_edit::edit_view(
            &state,
            id,
            at,
            None,
            vec![Op::Delete {
                list: "zones".into(),
                at: 0,
                held: None,
            }],
            None
        )
        .is_err()
    );
    map_edit::save(&state, id, at, &view.seen, &view.base, ops, None).unwrap();
    let again = map_edit::edit_view(&state, id, at, None, Vec::new(), Some("zones")).unwrap();
    let map = again.lists[0]
        .columns
        .iter()
        .position(|c| c.key == "map")
        .unwrap();
    assert_eq!(
        (
            again.rows[0][map].as_str(),
            again.rows[0].last().unwrap().as_str()
        ),
        ("42", "North gate")
    );
}

#[test]
fn a_world_file_only_the_other_episode_reads_is_not_written_r523() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\8.wld");
    // The map view reads it by Episode 8's rule with a note; the edits refuse it.
    assert!(crate::commands::legacy_maps::open_map(&state, id, at).is_ok());
    let refused = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap_err();
    assert!(
        refused
            .message
            .contains("by Episodes 4 to 6's rule, which refuses it"),
        "{}",
        refused.message
    );
    assert!(kept(&state, id).changes.is_empty());
}

/// A heights file changed after it was brought in holds no other edit. The edits around it, Undo (the list
/// without its last), Heights out, Save as and Save all go on with the heights as they were brought in; bringing it in
/// again reads the file as it is now. Were the kept bytes gone, only that edit is taken out, with words.
#[test]
fn a_heights_file_changed_after_it_was_brought_in_holds_no_other_edit_c2() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let base = map_edit::edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let le = |h: [u16; 4]| h.iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<u8>>();
    let raw = dir.path().join("c2.raw");
    std::fs::write(&raw, le([7, 8, 9, 10])).unwrap();
    let heights = Op::Heights {
        path: raw.clone(),
        sha256: None,
    };
    let first = vec![set("place0", 0, "x", "5.5"), heights];
    let mut ops = map_edit::edit_view(&state, id, at, Some(&base), first, None)
        .unwrap()
        .ops;
    ops.push(set("place0", 0, "z", "2.5"));
    std::fs::write(&raw, le([1, 1, 1, 1])).unwrap();

    let all =
        map_edit::edit_view(&state, id, at, Some(&base), ops.clone(), Some("place0")).unwrap();
    assert_eq!(
        (all.ops.len(), &all.rows[0][1], &all.rows[0][3]),
        (3, &"5.5".to_owned(), &"2.5".to_owned())
    );
    assert!(all.notes.is_empty(), "{:?}", all.notes);
    let undo = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&base),
        ops[..2].to_vec(),
        Some("place0"),
    )
    .unwrap();
    assert_eq!((undo.ops.len(), &undo.rows[0][3]), (2, &"1".to_owned()));
    let out = dir.path().join("out.raw");
    map_edit::heights_out(&state, id, (at, None), &base, ops.clone(), &out).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), le([7, 8, 9, 10]));
    let file = dir.path().join("as.wld");
    map_edit::save(&state, id, at, &all.seen, &base, ops.clone(), Some(&file)).unwrap();
    let heights = |b: &[u8]| {
        studio_formats::legacy::world_write::heights(false, b)
            .unwrap()
            .1
    };
    assert_eq!(heights(&std::fs::read(&file).unwrap()), [7, 8, 9, 10]);
    let saved = map_edit::save(&state, id, at, &all.seen, &base, ops.clone(), None).unwrap();
    assert_eq!(saved.changes.unwrap().rows.len(), 1);
    assert_eq!(heights(&now(&state, id, WLD)), [7, 8, 9, 10]);

    // Brought in again: the file as it is now.
    let again = Op::Heights {
        path: raw.clone(),
        sha256: None,
    };
    let back = map_edit::edit_view(&state, id, at, None, vec![again], None).unwrap();
    assert!(back.changed);
    // The kept bytes gone (as `HOLD` lets go of the oldest) and the file changed: only that edit is taken out, in
    // words; a save refuses it rather than save without it.
    let Op::Heights {
        sha256: Some(sha), ..
    } = &ops[1]
    else {
        panic!("the heights edit keeps its SHA-256");
    };
    map_edit::forget(sha);
    // The saved file's row 0 no longer holds what the first edit was made on, so it is not applied there.
    let moved = map_edit::edit_view(&state, id, at, None, ops.clone(), None).unwrap();
    assert_eq!(moved.refused[0].op, ops[0]);
    // The same edits made afresh on the file as it is now: read there first, with its base.
    let bare = |ops: &[Op]| -> Vec<Op> {
        let mut ops = ops.to_vec();
        ops.iter_mut().for_each(unread);
        ops
    };
    let ops = bare(&ops);
    let kept_rest =
        map_edit::edit_view(&state, id, at, Some(&moved.base), ops.clone(), None).unwrap();
    assert_eq!(bare(&kept_rest.ops), [ops[0].clone(), ops[2].clone()]);
    // The heights the studio no longer holds are not applied, and not dropped either: the edit stays listed with
    // why, so no later save is taken to hold them.
    assert_eq!(kept_rest.refused.len(), 1, "{:?}", kept_rest.refused);
    assert_eq!(
        bare(std::slice::from_ref(&kept_rest.refused[0].op)),
        [ops[1].clone()]
    );
    assert!(
        kept_rest.refused[0]
            .why
            .starts_with("The heights brought in were not applied: ")
            && kept_rest.refused[0]
                .why
                .ends_with("bring the heights in again."),
        "{}",
        kept_rest.refused[0].why
    );
    let refused =
        map_edit::save(&state, id, at, &all.seen, &kept_rest.base, ops, Some(&file)).unwrap_err();
    assert!(
        refused.message.starts_with("Edit 2 was refused"),
        "{}",
        refused.message
    );
}

#[test]
fn a_move_in_3d_is_one_edit_of_its_rows_own_cells_on_the_file_the_page_read_l2() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let before = now(&state, id, WLD);
    // The page's reading names the very bytes the editor edits.
    let page = crate::commands::legacy_maps::open_map(&state, id, at).unwrap();
    let probe = map_edit::edit_view(&state, id, at, Some(&page.sha256), Vec::new(), None).unwrap();
    assert_eq!(probe.base, page.sha256);
    // A move as the 3D view sends it: x and z of the building, one op. An op kept without `also` reads.
    let moved: Op = serde_json::from_str(
        r#"{"op":"set","list":"place0","row":0,"column":"x","value":"4.5","also":[{"column":"z","value":"-3"}]}"#,
    )
    .unwrap();
    let typed: Op =
        serde_json::from_str(r#"{"op":"set","list":"place0","row":0,"column":"y","value":"2"}"#)
            .unwrap();
    assert_eq!(typed, set("place0", 0, "y", "2"));
    let ops = vec![typed.clone(), moved.clone()];
    let view = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&page.sha256),
        ops.clone(),
        Some("place0"),
    )
    .unwrap();
    // Each comes back with what its row held when it was first read, and is otherwise as sent.
    let mut back = view.ops.clone();
    for op in &mut back {
        assert!(op.held_mut().unwrap().is_some());
        unread(op);
    }
    assert_eq!(back, ops);
    assert_eq!(view.rows[0][1..4], ["4.5", "2", "-3"]);
    // Back to the tab as it came: `also` kept, and left out of an op that has none.
    let sent = serde_json::to_value(&view.ops).unwrap();
    assert_eq!(sent[1]["also"][0]["column"], "z");
    assert!(sent[0].get("also").is_none());
    // Undo drops the last edit: the whole move.
    let undone = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&view.base),
        vec![typed],
        Some("place0"),
    )
    .unwrap();
    assert_eq!(undone.rows[0][1..4], ["1", "2", "1"]);
    // Saved: only the building's x, y and z changed; the page's next reading is the change list's copy.
    map_edit::save(&state, id, at, &view.seen, &view.base, ops, None).unwrap();
    let after = now(&state, id, WLD);
    let x = 4 + 4 + 8 + 4 + 4 + 516 + 256 + 4 + 256 + 4 + 4;
    let differ: Vec<usize> = (0..before.len())
        .filter(|&i| before[i] != after[i])
        .collect();
    assert!(
        after.len() == before.len()
            && !differ.is_empty()
            && differ.iter().all(|i| (x..x + 12).contains(i)),
        "{differ:?}"
    );
    let again = crate::commands::legacy_maps::open_map(&state, id, at).unwrap();
    assert_ne!(again.sha256, page.sha256);
    let fresh = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    assert_eq!(fresh.base, again.sha256);
    // A move made on the page's old reading changes nothing.
    let stale =
        map_edit::edit_view(&state, id, at, Some(&page.sha256), vec![moved], None).unwrap_err();
    assert!(
        stale.message.contains("changed since its edits began"),
        "{}",
        stale.message
    );
}

/// On a real EP8 sample (read only; one file read out of its data.saf): an extracted folder of Episode 8's
/// files (one of its own tables proves it, and its index reads version 1) edits `data\world\116.wld` by Episode
/// 8's portal columns, so portal 3's Faction set to 0 leaves its map 4444. The same file in a folder whose episode is not
/// known never opens, so it never reaches the editor.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn an_episode_8_folders_world_file_is_edited_by_episode_8s_columns_r528() {
    use studio_formats::legacy::world_write::{self as ww, Cell, Form};
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    let before = super::real_tests::listing(&samples);
    let ep8 = samples.join("EP8");
    let index = studio_formats::sah::Sah::read(&ep8.join("data.sah")).unwrap();
    let saf = studio_formats::sah::Saf::open(&ep8.join("data.saf")).unwrap();
    let wld = (index.files().into_iter())
        .find(|(p, _)| {
            studio_formats::file_name::decode_ansi(p).eq_ignore_ascii_case(r"data\world\116.wld")
        })
        .map(|(_, f)| saf.read(f.offset, f.size).unwrap())
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let write = super::changes_tests::write;

    let unknown = dir.path().join("Unknown").join("Data");
    write(&unknown.join("world").join("116.wld"), &wld);
    let asked = super::extract::open_folder(&state, &unknown, None).unwrap_err();
    assert_eq!(asked.code, super::folder_facts::EPISODE_NEEDED);

    let data = dir.path().join("EP8 files").join("Data");
    write(&data.join("BinarySData").join("DBItemData.SData"), b"rows");
    write(&data.join("world").join("116.wld"), &wld);
    let id = super::extract::open_folder(&state, &data, None).unwrap().id;
    let at = {
        let archive = state.archive(id).unwrap();
        (0..archive.pack.entries().len())
            .find(|&i| {
                archive
                    .pack
                    .display_name(i)
                    .to_ascii_lowercase()
                    .ends_with(r"world\116.wld")
            })
            .unwrap()
    };
    let view = map_edit::edit_view(&state, id, at, None, Vec::new(), Some("portals")).unwrap();
    let portals = view.lists.iter().find(|l| l.key == "portals").unwrap();
    let column = |key: &str| portals.columns.iter().position(|c| c.key == key).unwrap();
    assert!(
        portals.columns.iter().any(|c| c.key == "minLevel"),
        "Episode 8's columns"
    );
    assert_eq!(view.rows[3][column("map")], "4444");
    let ops = vec![set("portals", 3, "faction", "0")];
    let edited = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&view.base),
        ops.clone(),
        Some("portals"),
    )
    .unwrap();
    assert_eq!(
        (
            &edited.rows[3][column("faction")],
            &edited.rows[3][column("map")]
        ),
        (&"0".to_owned(), &"4444".to_owned())
    );
    let file = dir.path().join("116.wld");
    map_edit::save(&state, id, at, &view.seen, &view.base, ops, Some(&file)).unwrap();
    let written = std::fs::read(&file).unwrap();
    let form = Form::World { episode8: true };
    let map = ww::map(form, &written).unwrap();
    let list = map.list("portals").unwrap();
    let row = list.rows[3];
    let differ: Vec<usize> = (0..wld.len()).filter(|&i| wld[i] != written[i]).collect();
    assert!(
        differ.iter().all(|i| (row + 532..row + 536).contains(i)),
        "{differ:?}"
    );
    let by = |key: &str| {
        ww::cell(
            &written,
            row,
            list.columns.iter().find(|c| c.key == key).unwrap(),
        )
    };
    assert_eq!(by("map"), Cell::Number("4444".into()));
    assert_eq!(
        super::real_tests::listing(&samples),
        before,
        "nothing written in the samples"
    );
}

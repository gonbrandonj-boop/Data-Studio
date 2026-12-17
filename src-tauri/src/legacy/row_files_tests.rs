//! In an old client: a row's files renamed with the row, as one change that one Undo takes back;
//! a file another row or set names is renamed only once asked; a refused rename changes nothing.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sah::Sah;
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::super::changes::{self, Change};
use super::super::changes_tests::{kept, seen};
use super::super::convert::tests::{client, human, mesh_333, mlt};
use super::super::route::tests::{entry, state};
use super::*;
use crate::commands::legacy_open::open;
use crate::commands::legacy_stage;
use crate::commands::legacy_stage::tests::{Opened, list};
use crate::commands::tables::{close_table, open_table, redo, stage, undo, with_doc, with_edit};
use crate::legacy::row_files::uses::Kind;

/// The new name `name` for the file at `path`.
fn to(path: &str, name: &str) -> (String, String) {
    (path.to_owned(), name.to_owned())
}

fn face(name: &str) -> [(String, String); 1] {
    [to(r"Character\Human\3DC\face.3DC", name)]
}

/// A `.MON` (MO2) of two records: record 0 has the parts `body` and `head`, both of `mob.dds`, and walks by `w.ANI`;
/// record 1 the part `BODY.3dc` of `other.dds`, idling by `w.ANI`.
fn mon() -> Vec<u8> {
    let text = |out: &mut Vec<u8>, t: &str| {
        out.extend((t.len() as u32).to_le_bytes());
        out.extend(t.as_bytes());
    };
    let mut out = b"MO2".to_vec();
    out.extend(2u32.to_le_bytes());
    let records: [(usize, &[(&str, &str)]); 2] = [
        (0, &[("body.3DC", "mob.dds"), ("head.3DC", "mob.dds")]),
        (6, &[("BODY.3dc", "other.dds")]),
    ];
    for (slot, parts) in records {
        text(&mut out, "label");
        out.push(255);
        (0..17).for_each(|at| text(&mut out, if at == slot { "w.ANI" } else { "" }));
        out.extend((parts.len() as u32).to_le_bytes());
        for (mesh, texture) in parts {
            text(&mut out, mesh);
            text(&mut out, texture);
        }
        out.extend([0u8; 8]);
    }
    out
}

#[test]
fn a_mon_rows_parts_and_clips_are_renamed_in_every_row_naming_them_asked_first_and_undone_at_once()
{
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client(
        &dir.path().join("EP6"),
        &[
            (r"Monster\Monster.MON", mon()),
            (r"Monster\3DC\body.3DC", mesh_333()),
            (r"Monster\3DC\head.3DC", mesh_333()),
            (r"Monster\DDS\mob.dds", b"DDS ".to_vec()),
            (r"Monster\ANI\w.ANI", b"clip".to_vec()),
        ],
    );
    let before = std::fs::read(&sah).unwrap();
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Monster\Monster.MON");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let files = row_files(&state, table, 0).unwrap().files;
    let shown: Vec<_> = (files.iter())
        .map(|f| (&*f.named.what, &*f.named.name, f.held, f.follow.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Mesh of part 1", "body.3DC", true, vec![0, 1]),
            ("Texture of part 1", "mob.dds", true, vec![0]),
            ("Mesh of part 2", "head.3DC", true, vec![0]),
            ("Clip: walk", "w.ANI", true, vec![0, 1]),
        ]
    );
    let seen = seen(&state, id);
    let rename = |names: &[(String, String)], confirm| {
        rename_row_files(&state, table, 0, &seen, names, confirm)
    };
    // A file only this row names needs no question; here one that row 1 names too is asked about, and nothing changes.
    let wanted = [
        to(r"Monster\3DC\body.3DC", "wolf.3DC"),
        to(r"Monster\DDS\mob.dds", "wolf.dds"),
        to(r"Monster\ANI\w.ANI", "wolf.ANI"),
    ];
    let asked = rename(&wanted, false).unwrap().asked.unwrap();
    assert_eq!(
        asked,
        r"Monster\3DC\body.3DC is also named by row 1 of this list: they follow the new name. Monster\ANI\w.ANI is also named by row 1 of this list: they follow the new name."
    );
    assert!(kept(&state, id).changes.is_empty());
    let gone = rename(&[to(r"Monster\3DC\gone.3DC", "x.3DC")], true).unwrap_err();
    assert!(gone.message.contains("does not name"), "{}", gone.message);

    assert!(rename(&wanted, true).unwrap().asked.is_none());
    let names = |row| -> Vec<String> {
        let files = row_files(&state, table, row).unwrap().files;
        files.into_iter().map(|f| f.named.name).collect()
    };
    assert_eq!(names(0), ["wolf.3DC", "wolf.dds", "head.3DC", "wolf.ANI"]);
    assert_eq!(names(1), ["wolf.3DC", "other.dds", "wolf.ANI"]);
    let staged = bytes_now(&state, id, at).unwrap();
    for old in [&b"body.3DC"[..], b"mob.dds", b"\x05\0\0\0w.ANI"] {
        assert!(
            !(staged.windows(old.len())).any(|w| w.eq_ignore_ascii_case(old)),
            "{old:?}"
        );
    }
    let list = kept(&state, id);
    let first = list.changes[0].id;
    assert_eq!(list.changes.len(), 4);
    assert!(list.changes[1..].iter().all(|s| s.with == Some(first)));
    close_table(&state, table, true).unwrap();
    changes::undo(&state, id, first).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(std::fs::read(&sah).unwrap(), before);
}

/// A client of the list `mon` with the files of [`mon`], opened, and its list's table.
fn monsters(dir: &std::path::Path, state: &AppState, mon: Vec<u8>) -> (u64, u64) {
    let sah = client(
        &dir.join("EP6"),
        &[
            (r"Monster\Monster.MON", mon),
            (r"Monster\3DC\body.3DC", mesh_333()),
            (r"Monster\3DC\head.3DC", mesh_333()),
            (r"Monster\DDS\mob.dds", b"DDS ".to_vec()),
            (r"Monster\ANI\w.ANI", b"clip".to_vec()),
        ],
    );
    let id = open(state, &sah).unwrap().id;
    let at = entry(state, id, r"Monster\Monster.MON");
    (id, block_on(open_table(state, id, at)).unwrap().table_id)
}

const BODY: &str = r"Monster\3DC\body.3DC";
const HEAD: &str = r"Monster\3DC\head.3DC";

#[test]
fn two_files_never_get_one_name_in_one_rename_nor_one_the_change_list_gives_already() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (id, table) = monsters(dir.path(), &state, mon());
    let seen = seen(&state, id);
    let rename = |names: &[(String, String)]| {
        rename_row_files(&state, table, 0, &seen, names, true).map(|r| r.changes.is_some())
    };
    for twin in ["x.3DC", "X.3dc"] {
        let e = rename(&[to(BODY, "x.3DC"), to(HEAD, twin)]).unwrap_err();
        assert!(e.message.contains("makes already"), "{}", e.message);
        assert!(kept(&state, id).changes.is_empty());
    }
    // The tree's own rename first: the row's gets no name it gave, and the tree's none the row's gave.
    let entry = |path| entry(&state, id, path);
    changes::rename(
        &state,
        id,
        &seen,
        changes::Target::File(entry(HEAD)),
        "x.3DC",
    )
    .unwrap();
    assert!(rename(&[to(BODY, "x.3DC")]).is_err());
    assert!(rename(&[to(BODY, "y.3DC")]).unwrap());
    let e = changes::rename(
        &state,
        id,
        &seen,
        changes::Target::File(entry(HEAD)),
        "Y.3DC",
    );
    assert!(e.unwrap_err().message.contains("makes already"));
    // The file at its own new name again is no twin of itself.
    changes::rename(
        &state,
        id,
        &seen,
        changes::Target::File(entry(HEAD)),
        "X.3DC",
    )
    .unwrap();
}

#[test]
fn a_renamed_monster_is_drawn_before_the_client_is_saved() {
    let o = Opened::new();
    let table = o.table(r"Monster\Monster.MON");
    let names = [
        to(BODY, "body2.3DC"),
        to(r"Monster\DDS\mob.dds", "mob2.dds"),
        to(r"Monster\ANI\i.ANI", "i2.ANI"),
    ];
    rename_row_files(&o.state, table, 0, &seen(&o.state, o.id), &names, true).unwrap();
    let t = legacy_stage::target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(t.parts[0].mesh, r"Monster\3DC\body2.3DC");
    assert_eq!(t.parts[0].texture.as_deref(), Some(r"Monster\DDS\mob2.dds"));
    assert_eq!(t.entry, entry(&o.state, o.id, BODY));
    let info = legacy_stage::open_parts(&o.state, o.id, &t.parts).unwrap();
    assert!(info.textures[0].entry_name.is_some(), "{:?}", info.textures);
    assert!(
        t.clips.iter().any(|c| c.ends_with("i2.ANI")),
        "{:?}",
        t.clips
    );
    legacy_stage::pose_parts(
        &o.state,
        info.model_id,
        o.id,
        &t.parts,
        &t.clips[0],
        0.0,
        false,
    )
    .unwrap();
}

#[test]
fn a_file_renamed_before_the_list_is_saved_is_followed_by_the_next_rename() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (id, table) = monsters(dir.path(), &state, mon());
    let rename = |from: &str, name: &str| {
        let seen = seen(&state, id);
        rename_row_files(&state, table, 0, &seen, &[to(from, name)], true)
    };
    rename(BODY, "one.3DC").unwrap();
    let files = row_files(&state, table, 0).unwrap().files;
    assert_eq!((&*files[0].named.name, files[0].held), ("one.3DC", true));
    let archive = state.archive(id).unwrap();
    // "Used by" of the file as data.sah names it, and by its new name.
    for path in [BODY, r"Monster\3DC\one.3DC"] {
        let users = users_of(&state, &archive, id, path, &mut Default::default()).unwrap();
        assert_eq!(users[0].words, "Monster.MON rows 0, 1", "{path}");
    }
    let back = rename(r"Monster\3DC\one.3DC", "body.3DC").unwrap_err();
    assert!(back.message.contains("undo its rename"), "{}", back.message);
    rename(r"Monster\3DC\one.3DC", "two.3DC").unwrap();
    let files = row_files(&state, table, 1).unwrap().files;
    assert_eq!(files[0].named.name, "two.3DC");
    // One rename of the file and one list are left, one change together: one Undo takes both back.
    let list = kept(&state, id);
    let names: Vec<&[u8]> = (list.changes.iter())
        .filter_map(|s| match &s.change {
            Change::RenameFile { name, .. } => Some(name.as_slice()),
            _ => None,
        })
        .collect();
    assert_eq!((names, list.changes.len()), (vec![&b"two.3DC"[..]], 2));
    close_table(&state, table, true).unwrap();
    changes::undo(&state, id, list.changes[0].id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
}

/// The file names the change list gives.
fn renamed(state: &AppState, id: u64) -> Vec<String> {
    (kept(state, id).changes.iter())
        .filter_map(|s| match &s.change {
            Change::RenameFile { name, .. } => Some(decode_ansi(name)),
            _ => None,
        })
        .collect()
}

/// The client at `sah` made an Episode 8 one: the only one whose game has colour masks.
fn episode8(sah: PathBuf) -> PathBuf {
    let mut index = Sah::read(&sah).unwrap();
    index.version = 1;
    std::fs::write(&sah, index.to_bytes().unwrap()).unwrap();
    sah
}

/// The game finds the colour mask `<texture>_M.dds` by the texture's name (ps0032 0x51f6b4), so it goes with it; rows
/// that find the mask by another texture's name are asked about as any other user of a file.
#[test]
fn a_body_textures_colour_mask_is_renamed_with_it_and_undone_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let upper = mlt(&["a.3DC"], &["a.dds", "A.tga", "b.dds"], &[(0, 0), (0, 2)]);
    let sah = client(
        &dir.path().join("EP8"),
        &[
            (r"Character\Human\humf_upper.MLT", upper),
            (
                r"Character\Human\humf_lower.MLT",
                mlt(&["a.3DC"], &["A.tga"], &[(0, 0)]),
            ),
            (
                r"Character\Human\humf_face.MLT",
                mlt(&["a.3DC"], &["a.dds"], &[(0, 0)]),
            ),
            (r"Character\Human\3DC\a.3DC", mesh_333()),
            (r"Character\Human\DDS\a.dds", b"DDS ".to_vec()),
            (r"Character\Human\DDS\a_M.dds", b"DDS ".to_vec()),
            (r"Character\Human\DDS\b.dds", b"DDS ".to_vec()),
        ],
    );
    let id = open(&state, &episode8(sah)).unwrap().id;
    let at = entry(&state, id, r"Character\Human\humf_upper.MLT");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let rename = |row, from: &str, name: &str, confirm| {
        let seen = seen(&state, id);
        rename_row_files(&state, table, row, &seen, &[to(from, name)], confirm)
    };
    let texture = r"Character\Human\DDS\a.dds";
    let asked = rename(0, texture, "x.dds", false).unwrap().asked.unwrap();
    assert_eq!(
        asked,
        r"The colour mask Character\Human\DDS\a_M.dds is renamed with its texture, and is also used by humf_face.MLT row 0 (as the colour mask of its texture); humf_lower.MLT row 0 (as the colour mask of its texture): there the game finds no mask then. Character\Human\DDS\a.dds is also named by humf_face.MLT row 0. Renamed, those keep the old name, which then names no file: the game draws nothing there."
    );
    assert!(kept(&state, id).changes.is_empty());
    rename(0, texture, "x.dds", true).unwrap();
    assert_eq!(renamed(&state, id), ["x.dds", "x_M.dds"]);
    // Again, from the name the change list gives.
    rename(0, r"Character\Human\DDS\x.dds", "y.dds", true).unwrap();
    assert_eq!(renamed(&state, id), ["y.dds", "y_M.dds"]);
    // A texture without a mask is renamed alone.
    rename(1, r"Character\Human\DDS\b.dds", "c.dds", true).unwrap();
    assert_eq!(renamed(&state, id), ["y.dds", "y_M.dds", "c.dds"]);
    (0..3).for_each(|_| drop(undo(&state, table).unwrap()));
    assert!(kept(&state, id).changes.is_empty());
    // Only the case changes: the mask takes it too, and one Undo takes both back.
    rename(0, texture, "A.DDS", true).unwrap();
    assert_eq!(renamed(&state, id), ["A.DDS", "A_M.dds"]);
    undo(&state, table).unwrap();
    assert!(kept(&state, id).changes.is_empty());
}

/// "Used by" of a mask names the rows whose texture has it.
#[test]
fn a_colour_mask_is_used_by_the_rows_of_its_texture() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let users = |sah: &Path| -> Vec<String> {
        let id = open(&state, sah).unwrap().id;
        let archive = state.archive(id).unwrap();
        let mask = r"Character\Human\DDS\a_m.dds";
        let users = users_of(&state, &archive, id, mask, &mut Default::default()).unwrap();
        users.into_iter().map(|u| u.words).collect()
    };
    // The games before Episode 8 have no colour masks.
    assert!(users(&human(&dir.path().join("old"))).is_empty());
    assert_eq!(
        users(&episode8(human(&dir.path().join("new")))),
        [
            "humf_face.MLT row 0 (as the colour mask of its texture)",
            "humf_upper.MLT rows 0, 1 (as the colour mask of their texture)",
        ]
    );
}

/// The readers let no name with a folder through (a `.MON`'s reads as none, as the game reads it; a `.MLT` with one
/// does not open); a name without an extension is a file as any other.
#[test]
fn an_odd_name_never_fails_the_dialog_and_no_clip_gets_the_word_for_none() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let with = |name: &[u8; 8]| {
        let mut bytes = mon();
        let at = bytes.windows(8).position(|w| w == b"head.3DC").unwrap();
        bytes[at..at + 8].copy_from_slice(name);
        bytes
    };
    let shown = |table| -> Vec<(String, bool)> {
        let files = row_files(&state, table, 0).unwrap().files;
        files.into_iter().map(|f| (f.named.name, f.held)).collect()
    };
    let (_, table) = monsters(&dir.path().join("a"), &state, with(br"h\ad.3DC"));
    let held = |name: &str| (name.to_owned(), true);
    let sound = [held("body.3DC"), held("mob.dds"), held("w.ANI")];
    assert_eq!(shown(table), sound);
    let (id, table) = monsters(&dir.path().join("b"), &state, with(b"head_3DC"));
    assert_eq!(shown(table)[2], ("head_3DC".to_owned(), false));
    let seen = seen(&state, id);
    let load = [to(r"Monster\ANI\w.ANI", "load")];
    let e = rename_row_files(&state, table, 0, &seen, &load, true).unwrap_err();
    assert!(e.message.contains("word for no clip"), "{}", e.message);
    assert!(kept(&state, id).changes.is_empty());
}

fn names(state: &AppState, table: u64) -> (String, String) {
    with_doc(state, table, |doc| {
        let named = uses::of_row(
            r"Character\Human\humf_upper.MLT",
            &doc.session.doc.schema,
            &doc.session.doc.root,
            0,
        )?;
        Ok((named[0].name.clone(), named[1].name.clone()))
    })
    .unwrap()
}

#[test]
fn a_rows_files_are_renamed_with_the_row_as_one_change_and_one_undo_takes_all_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = human(dir.path());
    let before = std::fs::read(&sah).unwrap();
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Character\Human\humf_upper.MLT");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;

    // Rows 0 and 1 name the mesh's place, row 2 the same file by another place (`A.3dc`): all three follow. The
    // set list and the face list (its texture) are other files, asked about.
    let files = row_files(&state, table, 0).unwrap();
    let mesh = &files.files[0];
    assert_eq!(
        (mesh.named.path.as_str(), mesh.held, mesh.follow.as_slice()),
        (r"Character\Human\3DC\a.3DC", true, &[0, 1, 2][..])
    );
    let others: Vec<&str> = mesh.others.iter().map(|u| u.words.as_str()).collect();
    assert_eq!(others, ["humf.MLX set 0 (upper)"]);

    // Asked first, naming every other list and set: nothing changes.
    let names_to = [
        to(r"Character\Human\3DC\a.3DC", "b.3DC"),
        to(r"Character\Human\DDS\a.dds", "b.dds"),
    ];
    let asked = rename_row_files(&state, table, 0, &seen(&state, id), &names_to, false).unwrap();
    let asked = asked.asked.unwrap();
    assert!(
        asked.contains(r"Character\Human\3DC\a.3DC is also named by humf.MLX set 0 (upper).")
            && asked.contains(r"Character\Human\DDS\a.dds is also named by humf_face.MLT row 0."),
        "{asked}"
    );
    assert!(kept(&state, id).changes.is_empty());

    // Said yes: the Replace of the list and the two renames, one change; the tabs on the list are told.
    let done = rename_row_files(&state, table, 0, &seen(&state, id), &names_to, true).unwrap();
    assert!(done.asked.is_none());
    assert_eq!(done.changes.unwrap().replaced, [at]);
    let list = kept(&state, id);
    let kinds: Vec<&str> = list
        .changes
        .iter()
        .map(|s| match &s.change {
            Change::Replace { .. } => "replace",
            Change::RenameFile { name, .. } => std::str::from_utf8(name).unwrap(),
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["replace", "b.3DC", "b.dds"]);
    let first = list.changes[0].id;
    assert!(
        list.changes[1..].iter().all(|s| s.with == Some(first)),
        "{list:?}"
    );
    // The table has the new names, saved: its own file is the staged one. No row of it names the old file any more.
    assert_eq!(names(&state, table), ("b.3DC".into(), "b.dds".into()));
    let old = with_doc(&state, table, |doc| {
        let (schema, root) = (&doc.session.doc.schema, &doc.session.doc.root);
        let list = r"Character\Human\humf_upper.MLT";
        Ok(
            uses::rows_naming(list, schema, root, Kind::Mesh, &["a.3DC"])?.len()
                + uses::rows_naming(list, schema, root, Kind::Texture, &["a.dds"])?.len(),
        )
    })
    .unwrap();
    assert_eq!(old, 0);
    assert!(with_doc(&state, table, |doc| Ok(!doc.session.dirty())).unwrap());
    let staged = bytes_now(&state, id, at).unwrap();
    assert!(staged.windows(5).any(|w| w == b"b.3DC") && staged.windows(5).any(|w| w == b"b.dds"));
    assert!(!staged.windows(5).any(|w| w.eq_ignore_ascii_case(b"a.3DC")));

    // One Undo takes the three back, the table closed as for any replacement; data.sah was never written.
    assert!(
        changes::undo(&state, id, first)
            .unwrap_err()
            .message
            .contains("close it, then undo")
    );
    close_table(&state, table, true).unwrap();
    changes::undo(&state, id, first).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(std::fs::read(&sah).unwrap(), before);
}

/// Ctrl+Z in the table takes back the names, its staged copy and the renames, and gives back the save before them.
#[test]
fn undo_in_the_table_takes_the_renames_with_the_names_and_redo_brings_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &human(dir.path())).unwrap().id;
    let at = entry(&state, id, r"Character\Human\humf_upper.MLT");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let names_to = [
        to(r"Character\Human\3DC\a.3DC", "b.3DC"),
        to(r"Character\Human\DDS\a.dds", "b.dds"),
    ];
    let all = || {
        let list = kept(&state, id).changes;
        (
            list,
            names(&state, table),
            bytes_now(&state, id, at).unwrap(),
        )
    };
    let pristine = all();
    // Once on the client's own list, once over a save of the table.
    for saved in [false, true] {
        if saved {
            edit_and_save(&state, table);
        }
        let before = all();
        rename_row_files(&state, table, 0, &seen(&state, id), &names_to, true).unwrap();
        let after = all();
        for _ in 0..2 {
            assert!(!undo(&state, table).unwrap().dirty);
            assert_eq!(all(), before);
            assert!(!redo(&state, table).unwrap().dirty);
            assert_eq!(all(), after);
        }
        undo(&state, table).unwrap();
    }
    undo(&state, table).unwrap();
    stage(&state, table).unwrap();
    assert_eq!(all().2, pristine.2);
}

/// Adds a row to the list and saves it into the change list.
fn edit_and_save(state: &AppState, table: u64) {
    with_doc(state, table, |doc| {
        let list = doc.session.main_path();
        doc.session.insert_row(&list, None, Some(0))?;
        Ok(())
    })
    .unwrap();
    stage(state, table).unwrap();
}

#[test]
fn undo_in_the_table_is_refused_whole_once_a_rename_is_gone_from_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &human(dir.path())).unwrap().id;
    let at = entry(&state, id, r"Character\Human\humf_upper.MLT");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let names_to = [to(r"Character\Human\3DC\a.3DC", "b.3DC")];
    rename_row_files(&state, table, 0, &seen(&state, id), &names_to, true).unwrap();
    // A later save of the table, undone there, is no reason.
    edit_and_save(&state, table);
    undo(&state, table).unwrap();
    undo(&state, table).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    redo(&state, table).unwrap();

    let work = changes::work_of(&state, &state.archive(id).unwrap()).unwrap();
    let mut list = changes::read(&work).unwrap();
    list.changes
        .retain(|s| matches!(s.change, Change::Replace { .. }));
    changes::write(&work, &list).unwrap();
    let e = undo(&state, table).unwrap_err();
    assert!(
        e.message.contains("was undone or changed since"),
        "{}",
        e.message
    );
    assert_eq!(names(&state, table).0, "b.3DC");
    assert_eq!(kept(&state, id).changes, list.changes);
}

#[test]
fn a_rename_of_a_table_with_edits_a_bad_name_or_no_new_name_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &human(dir.path())).unwrap().id;
    let at = entry(&state, id, r"Character\Human\humf_face.MLT");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let seen = seen(&state, id);
    let bad = rename_row_files(&state, table, 0, &seen, &face(r"x\y.3DC"), true).unwrap_err();
    assert!(
        bad.message.contains("cannot be a name in the client"),
        "{}",
        bad.message
    );
    let none = rename_row_files(&state, table, 0, &seen, &face("face.3DC"), true).unwrap_err();
    assert!(none.message.contains("Type a new name"));
    // A name another file of the folder has: refused, the table's names as they were.
    let twin = rename_row_files(&state, table, 0, &seen, &face("L.3dc"), true).unwrap_err();
    assert!(
        twin.message
            .contains(r"Character\Human\3DC\l.3DC is there already"),
        "{}",
        twin.message
    );
    assert!(
        with_doc(&state, table, |doc| Ok(uses::of_row(
            r"Character\Human\humf_face.MLT",
            &doc.session.doc.schema,
            &doc.session.doc.root,
            0
        )?[0]
            .name
            .clone()))
        .unwrap()
            == "face.3DC"
    );
    with_edit(&state, table, |doc| {
        Ok(doc.session.set(
            &[
                Step::Field("entries".into()),
                Step::Index(0),
                Step::Field("alpha".into()),
            ],
            "1",
        )?)
    })
    .unwrap();
    let dirty = rename_row_files(&state, table, 0, &seen, &face("face2.3DC"), true).unwrap_err();
    assert!(
        dirty.message.contains("has edits not saved"),
        "{}",
        dirty.message
    );
    assert!(kept(&state, id).changes.is_empty());
    assert!(row_files(&state, table + 100, 0).is_err());
}

/// A list new in the change list was not looked at: the question says so, and never that it names the file.
#[test]
fn the_question_tells_a_list_not_looked_at_from_one_that_names_the_file() {
    let user = |rows: Vec<(usize, usize)>, words: &str| Users {
        file: String::new(),
        sets: false,
        rows,
        words: words.to_owned(),
        mask: false,
    };
    let file = RowFile {
        named: Named {
            kind: Kind::Mesh,
            at: 0,
            what: String::new(),
            name: "a.3DC".to_owned(),
            path: "a.3DC".to_owned(),
        },
        held: true,
        entry: Some(0),
        follow: vec![0],
        places: Vec::new(),
        others: vec![
            user(vec![(1, 0)], "b.MLT row 1"),
            user(Vec::new(), "c.MLT is new in the change list: not looked at"),
        ],
        mask: None,
    };
    let asked = question(0, &[(file, "x.3DC".to_owned())]).unwrap();
    assert!(
        asked.starts_with("a.3DC is also named by b.MLT row 1. Renamed,"),
        "{asked}"
    );
    assert!(
        asked.ends_with(" c.MLT is new in the change list: not looked at."),
        "{asked}"
    );
}

/// A client may hold a path twice, and each copy be renamed: "Used by" of that path knows every name given.
#[test]
fn every_rename_of_a_path_is_looked_for_not_the_last_alone() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client(
        &dir.path().join("EP6"),
        &[
            (r"Monster\Monster.MON", mon()),
            (r"Monster\3DC\old.3DC", mesh_333()),
            (r"Monster\3DC\old.3DC", mesh_333()),
        ],
    );
    let id = open(&state, &sah).unwrap().id;
    let archive = state.archive(id).unwrap();
    let copies: Vec<usize> = (0..archive.pack.entries().len())
        .filter(|&i| archive.pack.display_name(i).ends_with("old.3DC"))
        .collect();
    assert_eq!(copies.len(), 2);
    for (copy, name) in copies.into_iter().zip(["body.3DC", "head.3DC"]) {
        let seen = seen(&state, id);
        changes::rename(&state, id, &seen, changes::Target::File(copy), name).unwrap();
    }
    let users = |path| users_of(&state, &archive, id, path, &mut Default::default()).unwrap();
    assert_eq!(
        users(r"Monster\3DC\old.3DC")[0].rows,
        [(0, 0), (0, 1), (1, 0)]
    );
    assert_eq!(users(BODY)[0].rows, [(0, 0), (1, 0)]);
}

/// The game folds `A`..`Z` alone, so `\xC9` and `\xE9` (one letter's two cases in Windows-1252) are two files to it.
#[test]
fn accented_letters_keep_their_case_as_in_the_games_hash() {
    use studio_formats::sah::name_hash;
    assert_ne!(name_hash(b"\xC9ad.3DC"), name_hash(b"\xE9ad.3DC"));
    assert_eq!(name_hash(b"\xE9AD.3dc"), name_hash(b"\xE9ad.3DC"));
    for byte in 0x80..=0xFFu8 {
        let text = decode_ansi(&[byte]);
        assert_eq!(encode_ansi(&text), Some(vec![byte]), "one byte, one letter");
        assert!(
            (0x80..=0xFFu8)
                .all(|b| { decode_ansi(&[b]).eq_ignore_ascii_case(&text) == (b == byte) })
        );
    }

    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let patched = |mut bytes: Vec<u8>| {
        for (from, to) in [(b"body.3DC", b"\xC9ody.3DC"), (b"head.3DC", b"\xE9ody.3dc")] {
            let at = bytes.windows(8).position(|w| w == from).unwrap();
            bytes[at..at + 8].copy_from_slice(to);
        }
        bytes
    };
    let sah = client(
        &dir.path().join("EP6"),
        &[
            (r"Monster\Monster.MON", patched(mon())),
            (BODY, mesh_333()),
            (HEAD, mesh_333()),
        ],
    );
    std::fs::write(&sah, patched(std::fs::read(&sah).unwrap())).unwrap();
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Monster\Monster.MON");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let pack = &state.archive(id).unwrap().pack;
    let files = row_files(&state, table, 0).unwrap().files;
    let meshes: Vec<&RowFile> = files
        .iter()
        .filter(|f| f.named.kind == Kind::Mesh)
        .collect();
    for (file, bytes) in meshes.iter().zip([&b"\xC9ody.3DC"[..], b"\xE9ody.3dc"]) {
        assert_eq!(file.named.name, decode_ansi(bytes));
        let found = pack.entry_name_bytes(file.entry.unwrap()).unwrap();
        assert_eq!(basename(found), bytes);
        assert_eq!(
            file.places.len(),
            1,
            "the other letter's rows do not follow"
        );
    }
    // The other letter's name is free, and a rename of one leaves the other.
    let seen = seen(&state, id);
    rename_row_files(
        &state,
        table,
        0,
        &seen,
        &[to(&meshes[0].named.path, "n.3DC")],
        true,
    )
    .unwrap();
    let names: Vec<String> = (row_files(&state, table, 0).unwrap().files.into_iter())
        .map(|f| f.named.name)
        .collect();
    assert_eq!(
        [&names[0], &names[2]],
        ["n.3DC", &decode_ansi(b"\xE9ody.3dc")]
    );
}

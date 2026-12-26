//! Two small old clients beside each other ([`super`]).

use std::path::Path;

use studio_formats::sdata::envelope;
use studio_formats::tables::Step;
use studio_formats::tables::session::FieldEdit;

use super::super::changes::delete;
use super::super::changes_tests::AT;
use super::super::changes_tests::seen;
use super::super::format_set_tests::item_sdata;
use super::super::import::{import, replace};
use super::super::route::tests::{client_of, entry, state};
use super::super::save::save;
use super::super::tables_tests::ep8_client;
use super::super::tests::listing;
use super::*;
use crate::commands::archive::close;
use crate::commands::compare as beside;
use crate::commands::legacy_open::open;
use crate::commands::tables::{close_table, open_table, set_fields};

/// A weapon list whose rows are drawn with `alpha`.
fn weapons(alphas: &[u32]) -> Vec<u8> {
    let mut out = b"ITM".to_vec();
    out.extend([1u32, 5].map(u32::to_le_bytes).concat());
    out.extend(b"a.3DO");
    out.extend([0; 4]);
    out.extend((alphas.len() as u32).to_le_bytes());
    for alpha in alphas {
        for number in [0, u32::MAX, 0, 0, 0, *alpha] {
            out.extend(number.to_le_bytes());
        }
    }
    out
}

fn compared(state: &AppState, a: u64, b: u64) -> Compared {
    let flag = AtomicBool::new(false);
    compare(state, a, b, &flag, &mut |_, _| {})
        .unwrap()
        .unwrap()
}

fn lines(c: &Compared) -> Vec<(&str, How, bool)> {
    (c.files.iter())
        .map(|f| (f.path.as_str(), f.how, f.table))
        .collect()
}

/// Two clients open in one state: the items are the same in another form, the weapons and a picture differ, and each
/// has a file of its own; a picture outside `Item` is not looked at.
fn two(dir: &Path) -> (AppState, u64, u64) {
    let sealed = item_sdata();
    let plain = envelope::open(&sealed).unwrap();
    let state = state(&dir.join("profile"));
    let one = [
        (
            "Item",
            vec![
                ("Item.SData", sealed),
                ("01.ITM", weapons(&[1])),
                ("02.ITM", weapons(&[2])),
                ("a.dds", b"A".to_vec()),
                ("mine.dds", b"M".to_vec()),
            ],
        ),
        ("Effect", vec![("e.dds", b"1".to_vec())]),
    ];
    let two = [
        (
            "item",
            vec![
                ("ITEM.SData", plain),
                ("01.itm", weapons(&[1, 3])),
                ("02.ITM", weapons(&[2])),
                ("a.dds", b"B".to_vec()),
                ("theirs.dds", b"T".to_vec()),
            ],
        ),
        ("Effect", vec![("e.dds", b"2".to_vec())]),
    ];
    let [a, b] = [("A", &one), ("B", &two)]
        .map(|(name, files)| open(&state, &client_of(&dir.join(name), files)).unwrap().id);
    (state, a, b)
}

#[test]
fn the_tables_and_item_files_that_differ_are_listed_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, b) = two(dir.path());
    let was = [
        listing(&dir.path().join("A")),
        listing(&dir.path().join("B")),
    ];
    let found = compared(&state, a, b);
    assert_eq!(
        lines(&found),
        [
            ("Item\\01.ITM", How::Changed, true),
            ("Item\\a.dds", How::Changed, false),
            ("Item\\mine.dds", How::OnlyHere, false),
            ("item\\theirs.dds", How::OnlyThere, false),
        ]
    );
    assert_eq!(
        (found.same, found.changed, found.only_here, found.only_there),
        (2, 2, 1, 1)
    );
    assert!(found.unread.is_empty(), "{:?}", found.unread);
    let weapon = &found.files[0];
    assert_eq!(weapon.here, Some(entry(&state, a, "Item\\01.ITM")));
    assert_eq!(weapon.there, Some(entry(&state, b, "item\\01.itm")));
    let now = [
        listing(&dir.path().join("A")),
        listing(&dir.path().join("B")),
    ];
    assert_eq!(now, was);
}

/// What differs in a pair of tables of the list ([`beside`]), as a click on it opens them.
fn pair(state: &AppState, (here, there): (u64, u64), file: &Difference) -> CommandResult<usize> {
    let open = open_table(state, here, file.here.unwrap());
    let table = tauri::async_runtime::block_on(open)?.table_id;
    let entry = file.there.unwrap();
    let index = |id| index_of(&state.archive(id).unwrap()).unwrap();
    let other = beside::Other::Entry {
        archive_id: there,
        entry,
        index: index(there),
        own: index(here),
    };
    let found = beside::start(state, table, &other)
        .and_then(|started| beside::page(state, table, started.run, 0, 10));
    close_table(state, table, true)?;
    Ok(found?.total)
}

#[test]
fn a_pair_of_the_list_opens_beside_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, b) = two(dir.path());
    let found = compared(&state, a, b);
    // The other client has one weapon more.
    assert_eq!(pair(&state, (a, b), &found.files[0]).unwrap(), 1);
}

#[test]
fn what_is_not_saved_yet_counts() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, b) = two(dir.path());
    let mine = entry(&state, a, "Item\\mine.dds");
    delete(&state, a, &seen(&state, a), &[mine], &[]).unwrap();
    let items = entry(&state, a, "Item\\Item.SData");
    let table = tauri::async_runtime::block_on(open_table(&state, a, items))
        .unwrap()
        .table_id;
    let row = serde_json::from_value::<Vec<Step>>(serde_json::json!(["items", 0])).unwrap();
    let icon = serde_json::json!({ "path": ["icon"], "text": "9" });
    let icon = serde_json::from_value::<FieldEdit>(icon).unwrap();
    set_fields(&state, table, &row, &[icon], None).unwrap();

    let found = compared(&state, a, b);
    assert_eq!(found.only_here, 0);
    assert!(lines(&found).contains(&("Item\\Item.SData", How::Changed, true)));
    close_table(&state, table, true).unwrap();
}

#[test]
fn a_client_is_not_compared_with_itself_and_cancel_stops_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, b) = two(dir.path());
    let run = |there, stop| {
        let flag = AtomicBool::new(stop);
        compare(&state, a, there, &flag, &mut |_, _| {})
    };
    assert!(
        run(a, false)
            .unwrap_err()
            .message
            .contains("another client")
    );
    assert!(run(b, true).unwrap().is_none());
}

/// Stages a weapon file outside `Item` in `id`: a table that no client has yet.
fn add_weapons(state: &AppState, dir: &Path, id: u64, name: &str) {
    let file = dir.join(name);
    std::fs::write(&file, weapons(&[7])).unwrap();
    import(state, id, &seen(state, id), 2, &[file], &[], None).unwrap();
}

#[test]
fn an_added_table_counts_wherever_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, b) = two(dir.path());
    add_weapons(&state, dir.path(), a, "New.ITM");
    let found = compared(&state, a, b);
    let new = (found.files.iter()).find(|f| f.path == "Effect\\New.ITM");
    let new = new.unwrap();
    assert_eq!((new.how, new.table, new.here), (How::OnlyHere, true, None));
    add_weapons(&state, dir.path(), b, "New.ITM");
    assert_eq!(compared(&state, a, b).same, found.same + 1);
}

/// Check files looks a name up as the game does, so `data\` before the path of a staged add makes no difference.
#[test]
fn a_file_added_under_data_is_not_called_missing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let files = [
        ("Item", vec![("01.ITM", weapons(&[1]))]),
        ("data", vec![("x.txt", b"x".to_vec())]),
    ];
    let client = open(&state, &client_of(&dir.path().join("A"), &files)).unwrap();
    let missing = || {
        let flag = AtomicBool::new(false);
        let check = crate::checks::files::check_client(&state, client.id, &flag, &mut |_, _| {});
        let check = check.unwrap().unwrap();
        check.idle.into_iter().map(|f| f.name).collect::<Vec<_>>()
    };
    assert_eq!(missing(), ["Item\\3DO\\a.3DO"]);
    let add = dir.path().join("Item");
    std::fs::create_dir_all(add.join("3DO")).unwrap();
    std::fs::write(add.join("3DO").join("a.3DO"), b"mesh").unwrap();
    import(
        &state,
        client.id,
        &seen(&state, client.id),
        2,
        &[add],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(missing(), [""; 0]);
}

#[test]
fn of_two_files_of_one_path_the_one_the_game_reads_counts() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let one = [(
        "Item",
        vec![("a.dds", b"old".to_vec()), ("A.dds", b"new".to_vec())],
    )];
    let two = [("Item", vec![("a.dds", b"new".to_vec())])];
    let [a, b] = [("A", &one[..]), ("B", &two[..])].map(|(name, files)| {
        open(&state, &client_of(&dir.path().join(name), files))
            .unwrap()
            .id
    });
    let found = compared(&state, a, b);
    assert_eq!((found.same, found.files.len()), (1, 0));
    let twin = Twin {
        path: "Item\\A.dds".into(),
        here: true,
    };
    assert_eq!(found.twins, [twin]);
}

#[test]
fn every_language_of_a_table_is_compared() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let with = |name: &str| {
        let mut folders = ep8_client();
        let files = &mut folders[0].1;
        let of = |files: &[(&str, Vec<u8>)], name: &str| files.iter().position(|f| f.0 == name);
        let from = of(files, "DBMonsterText_GER.SData").unwrap();
        let to = of(files, name).unwrap();
        // The other language's names, or with its own name nothing.
        files[to].1 = match to == from {
            true => files[of(files, "DBMonsterText_USA.SData").unwrap()]
                .1
                .clone(),
            false => files[from].1.clone(),
        };
        open(&state, &client_of(&dir.path().join(name), &folders))
            .unwrap()
            .id
    };
    let plain = open(&state, &client_of(&dir.path().join("plain"), &ep8_client()))
        .unwrap()
        .id;
    let tables = |found: &Compared| -> Vec<String> {
        assert_eq!(found.changed, found.files.len());
        (found.files.iter()).map(|f| f.path.clone()).collect()
    };
    let german = compared(&state, plain, with("DBMonsterText_GER.SData"));
    assert_eq!(tables(&german), ["BinarySData\\DBMonsterText_GER.SData"]);
    // The table opens with the English names, so it differs itself too.
    let english = compared(&state, plain, with("DBMonsterText_USA.SData"));
    assert_eq!(
        tables(&english),
        [
            "BinarySData\\DBMonsterData.SData",
            "BinarySData\\DBMonsterText_USA.SData"
        ]
    );
}

#[test]
fn a_table_with_other_columns_is_another_form() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, _) = two(dir.path());
    let side = Side::read(&state, a).unwrap();
    let doc = |path: &str| {
        let file = &side.files[path];
        side.table(&state, file.entry().unwrap(), side.bytes(file).unwrap())
            .unwrap()
    };
    let (items, weapons) = (doc("item\\item.sdata"), doc("item\\01.itm"));
    assert_eq!(between(&items, &weapons).unwrap(), Some(How::OtherForm));
    assert_eq!(
        between(&weapons, &doc("item\\02.itm")).unwrap(),
        Some(How::Changed)
    );
    assert_eq!(between(&items, &items).unwrap(), None);
}

/// A table opened by its own columns keeps their names in its layout: one whose column was renamed is another table,
/// though every cell is the same.
#[test]
fn a_table_by_its_own_columns_with_a_column_renamed_is_another_form() {
    use studio_formats::sdata::ep8_file::Ep8Format;
    use studio_formats::tables::legacy_layout::{LAYOUT, store};
    let doc = |columns: &[&str], rows: &[&[i64]]| {
        let bytes = crate::legacy::tables_own_columns_tests::file(columns, rows);
        let format =
            Ep8Format::of_bytes("DBMysteryData.SData", &bytes, Default::default()).unwrap();
        let store = store().unwrap();
        let table = format.open(&bytes, None, LAYOUT, &store).unwrap();
        Session::open(&table, &store, Default::default()).unwrap()
    };
    let one = doc(&["id", "bonus"], &[&[1, 2]]);
    assert_eq!(
        between(&one, &doc(&["id", "bonus"], &[&[1, 2]])).unwrap(),
        None
    );
    assert_eq!(
        between(&one, &doc(&["id", "bonus"], &[&[1, 3]])).unwrap(),
        Some(How::Changed)
    );
    assert_eq!(
        between(&one, &doc(&["id", "penalty"], &[&[1, 2]])).unwrap(),
        Some(How::OtherForm)
    );
}

#[test]
fn what_changes_while_they_are_compared_does_not_count_and_a_close_ends_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, b) = two(dir.path());
    let before = lines(&compared(&state, a, b)).len();
    let cancel = AtomicBool::new(false);
    let during = |act: &dyn Fn()| {
        compare(&state, a, b, &cancel, &mut |done, _| {
            if done == 0 {
                act();
            }
        })
    };
    let found = during(&|| {
        let weapon = entry(&state, b, "item\\02.ITM");
        let file = dir.path().join("02.ITM");
        std::fs::write(&file, weapons(&[9])).unwrap();
        replace(&state, b, &seen(&state, b), weapon, &file).unwrap();
    });
    assert_eq!(lines(&found.unwrap().unwrap()).len(), before);
    let again = compared(&state, a, b);
    assert_eq!(again.files.len(), before + 1);
    // A save waits for what reads the client, and nothing is lost by it.
    let during_save = during(&|| {
        let refused = save(&state, b, &seen(&state, b), AT).unwrap();
        assert!(!refused.saved && refused.message.contains("being read right now"));
    });
    assert!(during_save.unwrap().is_some());
    assert!(save(&state, b, &seen(&state, b), AT).unwrap().saved);
    // The list made before the save opens nothing: its numbers are of the index before it.
    let [own, index] = again.index;
    assert!(still(&state, a, &own).is_ok() && still(&state, b, &index).is_err());
    let here = entry(&state, a, "Item\\01.ITM");
    let table = tauri::async_runtime::block_on(open_table(&state, a, here))
        .unwrap()
        .table_id;
    let other = beside::Other::Entry {
        archive_id: b,
        entry: entry(&state, b, "item\\01.itm"),
        index,
        own,
    };
    let e = beside::start(&state, table, &other).unwrap_err();
    assert_eq!(e.code, "conflict", "{}", e.message);
    let closed = during(&|| close(&state, b).unwrap()).unwrap_err().message;
    assert!(closed.contains("Compare them again"), "{closed}");
}

#[test]
fn a_list_of_another_index_is_found_again_and_stays_as_it_is_on_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let (state, a, b) = two(dir.path());
    let mine = entry(&state, a, "Item\\mine.dds");
    delete(&state, a, &seen(&state, a), &[mine], &[]).unwrap();
    let work = changes::work_of(&state, &state.archive(a).unwrap()).unwrap();
    let mut list = changes::read(&work).unwrap();
    list.index_sha256 = "00".repeat(32);
    changes::write(&work, &list).unwrap();
    // Not the folder of the copies: the lock of the delete is still going from it.
    let kept = || (listing(&work).into_iter()).filter(|(name, ..)| name.ends_with(".json"));
    let was: Vec<_> = kept().collect();
    assert_eq!(compared(&state, a, b).only_here, 0);
    assert!(kept().eq(was));
}

/// What it finds between four real clients is printed; they are the same after it. Needs `STUDIO_LEGACY_SAMPLES`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_sample_clients_are_compared() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from) else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let work = tempfile::tempdir().unwrap();
    let state = state(work.path());
    let [a, b, c, d] = ["EP4", "EP5", "EP6", "EP8"].map(|client| {
        let sah = samples.join(client).join("data.sah");
        open(&state, &sah).unwrap().id
    });
    for (one, other) in [(a, b), (b, c), (c, d)] {
        let was = std::time::Instant::now();
        let read = Side::read(&state, one).unwrap();
        eprintln!("read one: {:?}, {} files", was.elapsed(), read.files.len());
        let was = std::time::Instant::now();
        let found = compared(&state, one, other);
        eprintln!(
            "{:?}: {} same, {} changed, {} other form, {} only here, {} only there; unread {:?}; twins {:?}",
            was.elapsed(),
            found.same,
            found.changed,
            found.other_form,
            found.only_here,
            found.only_there,
            found.unread,
            found.twins
        );
        for file in &found.files {
            if file.table && file.how == How::Changed {
                let lines = pair(&state, (one, other), file).map_err(|e| e.message);
                eprintln!("  {}: {lines:?}", file.path);
            }
        }
        assert!(found.same > 0 && found.changed > 0);
    }
}

//! Imports. Key material in every spelling, envelopes of the other
//! form, empty folders inside an imported folder, an import differing from its plan, and a copy
//! that fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::Sah;
use studio_formats::sdata::{envelope, file as sdata_file};

use super::changes;
#[cfg(windows)]
use super::changes::view;
use super::changes_more1_tests::work;
use super::changes_tests::{AT, Opened, copies, file_of, kept, sdata_client, seen, write};
use super::import::{import, import_plan, replace};
use super::save::save;
use super::tests::{Saf, folder, refusal, state};
use crate::commands::legacy_open::open;
use crate::state::AppState;

fn folders(sah: &Path) -> Vec<String> {
    let index = Sah::read(sah).unwrap();
    let mut out: Vec<String> = changes::folder_paths(&index)
        .into_iter()
        .map(|n| String::from_utf8_lossy(&n).into_owned())
        .collect();
    out.sort();
    out
}

// ---- key material in every spelling ----------------------------------------------------------------------------

// ---- envelopes of the other form ------------------------------------------------------------------------

/// A client holding `DBItemData.SData` in Episode 8's own envelope and `Item.SData` in the legacy one.
fn envelopes_client(dir: &Path) -> PathBuf {
    let mut saf = Saf::default();
    let db = sdata_file::sealed_as("DBItemData.SData", b"OLD DB BODY").unwrap();
    let legacy = envelope::seal(b"OLD LEGACY BODY").unwrap();
    let files = vec![
        saf.file(b"DBItemData.SData", &db),
        saf.file(b"Item.SData", &legacy),
    ];
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", files, vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf.0).unwrap();
    dir.join("data.sah")
}

/// The bytes of the copy change `i` of the list keeps.
fn copy_bytes(state: &AppState, id: u64, i: usize) -> (Vec<u8>, bool) {
    let list = kept(state, id);
    let copy = list.changes[i].change.copy().unwrap().clone();
    let bytes = std::fs::read(work(state, id).join("changes").join(&copy.file)).unwrap();
    (bytes, copy.sealed)
}

/// An enveloped import in the other form than the file it replaces or joins is opened and sealed
/// again in that file's form; one in its form goes as it is; one whose envelope opens in neither
/// form is refused in words. A plain file over a damaged entry is sealed by the entry's name, never refused as
/// "Episode 8's DB form".
#[test]
fn i5_an_envelope_of_the_other_form_is_opened_and_sealed_to_match() {
    let dir = tempfile::tempdir().unwrap();
    let sah = envelopes_client(&dir.path().join("EP"));
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    let s = seen(&state, id);
    let input = dir.path().join("in");

    // The legacy form over Episode 8's DB form: sealed again as a DB table.
    let legacy = write(
        &input.join("a.SData"),
        &envelope::seal(b"NEW BODY").unwrap(),
    );
    replace(&state, id, &s, 0, &legacy).unwrap();
    let (bytes, sealed) = copy_bytes(&state, id, 0);
    assert!(sealed);
    assert_eq!(envelope::open_db(&bytes).unwrap(), b"NEW BODY");
    assert!(
        envelope::open(&bytes).is_err(),
        "not left in the legacy form"
    );

    // The DB form over the legacy one: sealed again in the legacy form.
    let db = write(
        &input.join("b.SData"),
        &sdata_file::sealed_as("DBItemData.SData", b"NEW LEGACY").unwrap(),
    );
    replace(&state, id, &s, 1, &db).unwrap();
    let (bytes, sealed) = copy_bytes(&state, id, 1);
    assert!(sealed);
    assert_eq!(envelope::open(&bytes).unwrap(), b"NEW LEGACY");

    // Its own form: kept byte for byte.
    let own = sdata_file::sealed_as("DBItemData.SData", b"OWN").unwrap();
    replace(&state, id, &s, 0, &write(&input.join("c.SData"), &own)).unwrap();
    let (bytes, sealed) = copy_bytes(&state, id, 1);
    assert_eq!((&bytes, sealed), (&own, false));

    // A new file joins by its own name: the legacy form under a DB table's name is sealed as one.
    let joins = write(
        &input.join("DBSkillData.SData"),
        &envelope::seal(b"SKILLS").unwrap(),
    );
    import(&state, id, &s, 0, std::slice::from_ref(&joins), &[], None).unwrap();
    let (bytes, sealed) = copy_bytes(&state, id, 2);
    assert!(sealed);
    assert_eq!(envelope::open_db(&bytes).unwrap(), b"SKILLS");

    // An envelope that opens in neither form: refused, nothing kept.
    let mut broken = envelope::SIGNATURE.to_vec();
    broken.extend([0xEE; 40]);
    let broken = write(&input.join("d.SData"), &broken);
    let refused = refusal(replace(&state, id, &s, 1, &broken));
    assert!(refused.contains("envelope does not open"), "{refused}");
    assert_eq!(kept(&state, id).changes.len(), 3);
    assert!(save(&state, id, &s, AT).unwrap().saved);
    assert_eq!(file_of(&sah, b"DBItemData.SData").unwrap(), own);
    assert!(envelope::open(&file_of(&sah, b"Item.SData").unwrap()).is_ok());

    // A plain file over a damaged entry is sealed by that entry's name, not refused.
    let dir2 = tempfile::tempdir().unwrap();
    let mut damaged = envelope::SIGNATURE.to_vec();
    damaged.extend([0xEE; 40]);
    let sah = sdata_client(&dir2.path().join("EP"), &damaged);
    let state = super::tests::state(&dir2.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    let plain = write(&input.join("Item.SData"), b"PLAIN");
    replace(&state, id, &seen(&state, id), 0, &plain).unwrap();
    let (bytes, sealed) = copy_bytes(&state, id, 0);
    assert!(sealed);
    assert_eq!(envelope::open(&bytes).unwrap(), b"PLAIN");
}

/// The empty folders inside an imported folder are made too, and the plan names them.
#[test]
fn m4_empty_folders_inside_an_imported_folder_are_made() {
    let o = Opened::new(false);
    let s = o.seen();
    let pack = o.dir.path().join("in").join("pack");
    write(&pack.join("x.txt"), b"X");
    std::fs::create_dir_all(pack.join("sub").join("deeper")).unwrap();
    std::fs::create_dir_all(pack.join("empty2")).unwrap();
    let plan = import_plan(&o.state, o.id, &s, 0, std::slice::from_ref(&pack)).unwrap();
    let mut empty = plan.empty.clone();
    empty.sort();
    assert_eq!(empty, ["Data\\pack\\empty2", "Data\\pack\\sub\\deeper"]);
    import(&o.state, o.id, &s, 0, &[pack], &[], Some(&plan.token)).unwrap();
    assert!(save(&o.state, o.id, &s, AT).unwrap().saved);
    let made = folders(&o.sah);
    for f in ["pack\\empty2", "pack\\sub", "pack\\sub\\deeper"] {
        assert!(made.contains(&f.to_owned()), "{f}: {made:?}");
    }
    assert_eq!(file_of(&o.sah, b"pack\\x.txt").unwrap(), b"X");
}

/// An import whose chosen files differ from the plan the user saw is refused; nothing is kept.
#[test]
fn m14_an_import_differing_from_its_plan_is_refused() {
    let o = Opened::new(false);
    let s = o.seen();
    let pack = o.dir.path().join("in").join("pack");
    write(&pack.join("x.txt"), b"X");
    let plan = import_plan(&o.state, o.id, &s, 0, std::slice::from_ref(&pack)).unwrap();
    write(
        &pack.join("readme.txt"),
        b"would replace without a question",
    );
    let refused = refusal(import(
        &o.state,
        o.id,
        &s,
        0,
        std::slice::from_ref(&pack),
        &[],
        Some(&plan.token),
    ));
    assert!(refused.contains("changed since"), "{refused}");
    assert!(kept(&o.state, o.id).changes.is_empty());
    assert!(copies(&o.state, o.id).is_empty());
}

/// An import copies outside the list's hold; one whose copy fails keeps nothing: no copy, no change, and no
/// unfinished copy named.
#[cfg(windows)]
#[test]
fn m5_an_import_whose_copy_fails_keeps_nothing() {
    let o = Opened::new(false);
    let s = o.seen();
    let (a, b) = (o.file("a.txt", b"A"), o.file("b.txt", b"B"));
    let held = studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        &b,
        studio_formats::share::Hold::Alone,
    )
    .unwrap();
    let refused = refusal(import(&o.state, o.id, &s, 0, &[a, b], &[], None));
    drop(held);
    assert!(refused.contains("b.txt"), "{refused}");
    assert!(kept(&o.state, o.id).changes.is_empty());
    let left: Vec<String> = std::fs::read_dir(work(&o.state, o.id).join("changes"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".part") || n.ends_with(".copy"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    assert!(view(&o.state, o.id).unwrap().leftovers.is_empty());
}

/// A plain NpcQuest.SData gets its envelope in the Npc folder of a client that has none yet, as the games refuse a plain
/// one there; over a plain one it stays plain. Another folder's, one that holds no quests, and another new plain table
/// stay as they are.
#[test]
fn a_new_plain_npc_quest_gets_its_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = envelopes_client(&dir.path().join("EP"));
    let id = open(&state, &sah).unwrap().id;
    let quests = super::tables_tests::quests();
    let npc = dir.path().join("in").join("Npc");
    let quest = write(&npc.join("NpcQuest.SData"), &quests);
    write(&npc.join("Monster.SData"), b"MONSTERS");
    let odd = dir.path().join("odd").join("Npc");
    write(&odd.join("NpcQuest.SData"), b"QUESTS");
    let add = |file: &Path| {
        import(
            &state,
            id,
            &seen(&state, id),
            0,
            &[file.to_path_buf()],
            &[],
            None,
        )
        .unwrap();
    };
    let of = |path: &[u8]| {
        let list = kept(&state, id);
        let n = list.changes.iter().position(|c| c.change.path() == path);
        copy_bytes(&state, id, n.expect("it is listed"))
    };
    add(&npc);
    add(&quest);
    let (bytes, sealed) = of(b"Npc\\NpcQuest.SData");
    assert!(sealed);
    assert_eq!(envelope::open(&bytes).unwrap(), quests);
    assert_eq!(of(b"Npc\\Monster.SData"), (b"MONSTERS".to_vec(), false));
    assert_eq!(of(b"NpcQuest.SData"), (quests.clone(), false));
    add(&odd);
    assert_eq!(of(b"Npc\\NpcQuest.SData"), (b"QUESTS".to_vec(), false));

    let mut saf = Saf::default();
    let files = vec![saf.file(b"NpcQuest.SData", b"PLAIN")];
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", files, vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let plain = dir.path().join("Plain");
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(plain.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(plain.join("data.saf"), saf.0).unwrap();
    let id = open(&state, &plain.join("data.sah")).unwrap().id;
    import(&state, id, &seen(&state, id), 0, &[quest], &[], None).unwrap();
    assert_eq!(copy_bytes(&state, id, 0), (quests, false));
}

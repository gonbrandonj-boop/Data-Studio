//! Patches of an old client, on small clients made here: made from the saved changes since the last
//! patch, an earlier patch with them, or a folder; never over a file or into a client's folder; deletions and unsaved
//! changes named; opened read only; applied in number order into the change list alone; a refused patch changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::patch::{Patch, write_new};
use studio_formats::sah::build::{Sink, of_files};

use super::changes::{self, Target, delete, rename};
use super::changes_tests::{AT, Opened, copies, file_of, kept};
use super::import::{import, replace};
use super::patch::{self, PatchFrom};
use super::patch_apply::{self, Shown};
use super::save::save;
use super::tests::{listing, refusal};
use crate::error::CommandResult;

const LATER: &str = "2026-12-11 15.00.00";
const VERSION_INI: &[u8] =
    b"[Version]\r\nCheckVersion=3\r\nCurrentVersion=55\r\nStartUpdate=UPDATE_END\r\n";

/// Makes patch `number` of `from` in `out` as the job does; its words.
fn made(o: &Opened, from: &PatchFrom, out: &Path, number: u32) -> CommandResult<String> {
    let cancel = AtomicBool::new(false);
    let made = patch::making(&o.state, from, out, number, &cancel)?.unwrap();
    let written = patch::run(&made, AT, &cancel, |_, _, _| {})?;
    Ok(patch::message(&made, &written))
}

fn client_from(o: &Opened) -> PatchFrom {
    PatchFrom::Client {
        id: o.id,
        seen: o.seen(),
    }
}

/// Every file of the patch `path` and its bytes, by path.
fn contents(path: &Path) -> Vec<(Vec<u8>, Vec<u8>)> {
    let patch = Patch::open(path).unwrap();
    let mut out: Vec<(Vec<u8>, Vec<u8>)> = (patch.index.files().into_iter())
        .map(|(name, file)| {
            let mut bytes = Vec::new();
            patch
                .pieces(file, &mut |p| {
                    bytes.extend_from_slice(p);
                    Ok(())
                })
                .unwrap();
            (name, bytes)
        })
        .collect();
    out.sort();
    out
}

/// A patch `ps<number>` of `files` written in `dir` by the format alone; it and the token Open gives.
fn patch_of(dir: &Path, number: u32, files: &[(&[u8], &[u8])]) -> Shown {
    std::fs::create_dir_all(dir).unwrap();
    let sized: Vec<(Vec<u8>, u64)> = files
        .iter()
        .map(|(p, b)| (p.to_vec(), b.len() as u64))
        .collect();
    let index = of_files(&sized, false).unwrap();
    let bytes: Vec<&[u8]> = (index.files().iter())
        .map(|(name, _)| files.iter().find(|(p, _)| *p == name.as_slice()).unwrap().1)
        .collect();
    let path = dir.join(studio_formats::patch::file_name(number));
    let read = |i: usize, sink: &mut Sink<'_>| sink(bytes[i]);
    write_new(
        &index,
        &path,
        AT,
        read,
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    let token = hex::encode(Patch::open(&path).unwrap().sha256);
    Shown { path, token }
}

/// The entry of the file `name` of the client `sah` as it is now.
fn entry_of(sah: &Path, name: &[u8]) -> usize {
    let index = studio_formats::sah::Sah::read(sah).unwrap();
    index.files().iter().position(|(n, _)| n == name).unwrap()
}

/// The client changed and saved: its .3do replaced, `Empty\new.txt` imported, `Effect\DDS\b.dds` deleted.
fn changed_and_saved(o: &Opened) {
    let seen = o.seen();
    let mesh = o.file("mesh.3do", b"A BIGGER MESH");
    let new = o.file("new.txt", b"a new file");
    replace(&o.state, o.id, &seen, 4, &mesh).unwrap();
    import(&o.state, o.id, &seen, 7, &[new], &[], None).unwrap();
    delete(&o.state, o.id, &seen, &[2], &[]).unwrap();
    assert!(save(&o.state, o.id, &seen, AT).unwrap().saved);
}

#[test]
fn a_patch_holds_the_saved_changes_since_the_first_save_and_names_what_it_cannot_hold() {
    let o = Opened::new(false);
    std::fs::write(o.sah.with_file_name("Version.ini"), VERSION_INI).unwrap();
    changed_and_saved(&o);
    rename(&o.state, o.id, &o.seen(), Target::File(0), "readme2.txt").unwrap();

    let plan = patch::plan(&o.state, o.id).unwrap();
    assert_eq!(
        (plan.number, plan.version_ini, plan.last),
        (56, Some(55), None)
    );
    assert!(
        plan.since
            .as_deref()
            .unwrap()
            .contains("data.sah.before-2026-12-11 14.05.33"),
        "{plan:?}"
    );
    assert_eq!(plan.count, 2, "{plan:?}");
    assert_eq!(plan.bytes, 23);
    assert_eq!(plan.files[0], "Data\\Empty\\new.txt");
    assert_eq!(plan.deleted, ["Data\\Effect\\DDS\\b.dds"]);
    assert_eq!(
        (plan.unsaved, plan.index_sha256.as_str()),
        (1, o.seen().as_str())
    );

    let out = o.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let client = listing(o.sah.parent().unwrap());
    let words = made(&o, &client_from(&o), &out, 56).unwrap();
    assert_eq!(
        listing(o.sah.parent().unwrap()),
        client,
        "nothing written into the client's folder"
    );
    assert!(words.starts_with("ps0056.patch made in"), "{words}");
    assert!(
        words.contains("2 files") && words.contains("Stored, read back whole"),
        "{words}"
    );
    assert!(
        words.contains("A patch cannot delete: 1 files deleted or renamed")
            && words.contains("b.dds"),
        "{words}"
    );
    assert!(
        words.contains("1 changes in the change list are not saved"),
        "{words}"
    );
    assert!(
        words.contains("No Version.ini or UpdateVersion.ini was written"),
        "{words}"
    );
    let held = contents(&out.join("ps0056.patch"));
    assert_eq!(
        held[0],
        (b"Empty\\new.txt".to_vec(), b"a new file".to_vec())
    );
    assert_eq!(
        held[1],
        (
            b"Item\\3DO\\10051\xbf\xf8.3do".to_vec(),
            b"A BIGGER MESH".to_vec()
        )
    );
    assert_eq!(held.len(), 2);

    // The next is counted from this one.
    let plan = patch::plan(&o.state, o.id).unwrap();
    assert_eq!((plan.number, plan.last, plan.count), (57, Some(56), 0));
    let e = refusal(made(&o, &client_from(&o), &out, 57));
    assert!(
        e.contains("Nothing changed since the last patch made here, ps0056.patch"),
        "{e}"
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);

    // A record that does not read counts from further back: more files, never fewer.
    let archive = o.state.archive(o.id).unwrap();
    let work = changes::work_of(&o.state, &archive).unwrap();
    std::fs::write(work.join("patch.json"), b"{").unwrap();
    let plan = patch::plan(&o.state, o.id).unwrap();
    assert!(
        plan.since
            .as_deref()
            .unwrap()
            .contains("the record of the last patch did not read"),
        "{plan:?}"
    );
    assert_eq!((plan.count, plan.number), (2, 56));
}

#[test]
fn a_client_with_nothing_to_count_from_is_refused_in_words() {
    let o = Opened::new(false);
    let plan = patch::plan(&o.state, o.id).unwrap();
    assert_eq!((plan.since, plan.count, plan.number), (None, 0, 1));
    let out = o.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let e = refusal(made(&o, &client_from(&o), &out, 1));
    assert!(
        e.contains("cannot tell what changed") && e.contains("from a folder"),
        "{e}"
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
}

#[test]
fn a_patch_of_a_folder_holds_its_files_and_is_never_made_inside_it() {
    let o = Opened::new(false);
    let input = o.dir.path().join("files");
    super::changes_tests::write(&input.join("a.txt"), b"A");
    super::changes_tests::write(&input.join("sub").join("b.dds"), b"BB");
    let from = PatchFrom::Folder {
        folder: input.clone(),
    };
    let e = refusal(patch::checked(&o.state, &from, &input.join("o"), 7));
    assert!(
        e.contains("inside the folder the patch is made from"),
        "{e}"
    );
    let out = o.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let words = made(&o, &from, &out, 7).unwrap();
    assert!(
        words.starts_with("ps0007.patch made in") && words.contains("2 files"),
        "{words}"
    );
    let held = contents(&out.join("ps0007.patch"));
    assert_eq!(
        held,
        [
            (b"a.txt".to_vec(), b"A".to_vec()),
            (b"sub\\b.dds".to_vec(), b"BB".to_vec())
        ]
    );
}

#[test]
fn a_patch_of_an_earlier_patch_holds_it_with_the_newer_changes_over_it() {
    let o = Opened::new(false);
    changed_and_saved(&o);
    let out = o.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    made(&o, &client_from(&o), &out, 56).unwrap();
    let seen = o.seen();
    let mesh = o.file("mesh3.3do", b"MESH 3");
    let readme = o.file("readme.txt", b"README 2");
    replace(
        &o.state,
        o.id,
        &seen,
        entry_of(&o.sah, b"Item\\3DO\\10051\xbf\xf8.3do"),
        &mesh,
    )
    .unwrap();
    replace(
        &o.state,
        o.id,
        &seen,
        entry_of(&o.sah, b"readme.txt"),
        &readme,
    )
    .unwrap();
    assert!(save(&o.state, o.id, &seen, LATER).unwrap().saved);

    let earlier = out.join("ps0056.patch");
    let view = patch_apply::open(&o.state, &earlier, None).unwrap();
    let mut from = PatchFrom::Patch {
        id: o.id,
        seen: o.seen(),
        patch: earlier.clone(),
        token: "00".repeat(32),
    };
    assert!(refusal(made(&o, &from, &out, 57)).contains("has changed since it was shown"));
    if let PatchFrom::Patch { token, .. } = &mut from {
        *token = view.token;
    }
    let words = made(&o, &from, &out, 57).unwrap();
    assert!(
        words.contains("2 of its files are saved changes of the client"),
        "{words}"
    );
    let held = contents(&out.join("ps0057.patch"));
    let want: [(&[u8], &[u8]); 3] = [
        (b"Empty\\new.txt", b"a new file"),
        (b"Item\\3DO\\10051\xbf\xf8.3do", b"MESH 3"),
        (b"readme.txt", b"README 2"),
    ];
    assert_eq!(held, want.map(|(p, b)| (p.to_vec(), b.to_vec())));
}

/// Made of one client, opened read only and applied to another (EP4's layout and EP8's): only its change list changes;
/// saved, the files are the patch's.
#[test]
fn a_patch_applied_goes_into_the_change_list_alone_and_saves_as_its_bytes() {
    for ep8 in [false, true] {
        let a = Opened::new(ep8);
        changed_and_saved(&a);
        let out = a.dir.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        made(&a, &client_from(&a), &out, 1).unwrap();
        let path = out.join("ps0001.patch");
        assert!(
            contents(&path)
                .iter()
                .all(|(p, _)| !p.starts_with(b"data\\")),
            "EP4's form: no top folder"
        );

        let b = Opened::new(ep8);
        let client = listing(b.sah.parent().unwrap());
        let view = patch_apply::open(&b.state, &path, Some(b.id)).unwrap();
        assert_eq!(
            (view.number, view.deflated, view.bytes),
            (Some(1), false, 23)
        );
        let replaces: Vec<Option<bool>> = view.files.iter().map(|f| f.replaces).collect();
        assert_eq!(replaces.len(), 2, "{view:?}");
        assert!(
            replaces.contains(&Some(false)) && replaces.contains(&Some(true)),
            "{view:?}"
        );
        assert_eq!(view.index_sha256.as_deref(), Some(b.seen().as_str()));
        let shown = Shown {
            path: path.clone(),
            token: view.token,
        };
        let changes = patch_apply::apply(&b.state, b.id, &b.seen(), &[shown]).unwrap();
        assert_eq!(changes.rows.len(), 2, "{:?}", changes.rows);
        assert!(
            changes
                .note
                .unwrap()
                .contains("2 files of ps0001.patch are in the change list")
        );
        assert_eq!(
            listing(b.sah.parent().unwrap()),
            client,
            "the client is not written"
        );

        assert!(save(&b.state, b.id, &b.seen(), AT).unwrap().saved);
        let root: &[u8] = if ep8 { b"data\\" } else { b"" };
        let full = |p: &[u8]| [root, p].concat();
        assert_eq!(
            file_of(&b.sah, &full(b"Item\\3DO\\10051\xbf\xf8.3do")).unwrap(),
            b"A BIGGER MESH"
        );
        assert_eq!(
            file_of(&b.sah, &full(b"Empty\\new.txt")).unwrap(),
            b"a new file"
        );
        assert_eq!(
            file_of(&b.sah, &full(b"Effect\\DDS\\b.dds")).unwrap(),
            b"B",
            "a patch deletes nothing"
        );
    }
}

#[test]
fn patches_apply_in_number_order() {
    let o = Opened::new(false);
    let dir = o.dir.path().join("patches");
    let one = patch_of(
        &dir,
        1,
        &[(b"readme.txt", b"ONE"), (b"Effect\\one.dds", b"1")],
    );
    let two = patch_of(&dir, 2, &[(b"readme.txt", b"TWO")]);
    let changes = patch_apply::apply(&o.state, o.id, &o.seen(), &[two, one]).unwrap();
    let note = changes.note.unwrap();
    assert!(
        note.contains("3 files of ps0001.patch, ps0002.patch"),
        "{note}"
    );
    assert!(
        note.contains("takes the place of the earlier one"),
        "{note}"
    );
    assert!(save(&o.state, o.id, &o.seen(), AT).unwrap().saved);
    assert_eq!(file_of(&o.sah, b"readme.txt").unwrap(), b"TWO");
    assert_eq!(file_of(&o.sah, b"Effect\\one.dds").unwrap(), b"1");
}

/// A patch that is refused (changed since it was shown, broken, key material, no number, the same number twice, into a
/// folder the list deletes) changes nothing: the list is as it was and no copy is left.
#[test]
fn a_refused_or_broken_patch_changes_nothing() {
    let o = Opened::new(false);
    delete(&o.state, o.id, &o.seen(), &[], &[1]).unwrap();
    let before = kept(&o.state, o.id);
    let dir = o.dir.path().join("patches");
    let one = patch_of(&dir, 1, &[(b"readme.txt", b"ONE")]);
    let apply = |shown: &[Shown]| refusal(patch_apply::apply(&o.state, o.id, &o.seen(), shown));
    let stale = Shown {
        token: "00".repeat(32),
        ..one.clone()
    };
    assert!(apply(&[stale]).contains("has changed since it was shown"));
    let broken = dir.join("ps0003.patch");
    std::fs::write(&broken, b"PK\x03\x04 not a patch").unwrap();
    let e = refusal(patch_apply::open(&o.state, &broken, Some(o.id)));
    assert!(
        e.contains("ps0003.patch is not a patch the studio reads") && e.contains("not a ZIP file"),
        "{e}"
    );
    let shown = |path: PathBuf| Shown {
        path,
        token: one.token.clone(),
    };
    assert!(apply(&[one.clone(), shown(broken)]).contains("not a patch the studio reads"));
    let key = apply(&[shown(dir.join("signing.key"))]);
    assert!(
        key.contains("key material") && !key.contains("signing"),
        "{key}"
    );
    let unnamed = dir.join("update.patch");
    std::fs::copy(&one.path, &unnamed).unwrap();
    assert!(apply(&[shown(unnamed)]).contains("not named ps and a number"));
    let again = dir.join("ps1.patch");
    std::fs::copy(&one.path, &again).unwrap();
    assert!(apply(&[one.clone(), shown(again)]).contains("are both patch 1"));
    let into_deleted = patch_of(&dir, 4, &[(b"Effect\\new.dds", b"N")]);
    assert!(!apply(&[into_deleted]).is_empty());
    assert_eq!(kept(&o.state, o.id), before);
    assert!(
        copies(&o.state, o.id).is_empty(),
        "{:?}",
        copies(&o.state, o.id)
    );
}

// ---- a file lands on the copy the game reads ---------------------------------------------------------------

/// Each file of `sah`'s `world\dungeon` folding alike to `name`, in index order: its name and bytes.
fn twins(sah: &Path, name: &[u8]) -> Vec<(String, Vec<u8>)> {
    let index = studio_formats::sah::Sah::read(sah).unwrap();
    let saf = std::fs::read(sah.with_extension("saf")).unwrap();
    let path = [b"world\\dungeon\\".as_slice(), name].concat();
    (index.files().into_iter())
        .filter(|(n, _)| n.eq_ignore_ascii_case(&path))
        .map(|(n, f)| {
            let at = usize::try_from(f.offset).unwrap();
            let text = String::from_utf8_lossy(&n[path.len() - name.len()..]).into_owned();
            (text, saf[at..at + f.size as usize].to_vec())
        })
        .collect()
}

/// Patch 1 of `world\dungeon\<name>` applied to `o`, then an import of `<name>` into `world\dungeon` (folder 6) on a
/// second client, both saved: the twins of each after.
fn patched_and_imported(name: &str) -> [Vec<(String, Vec<u8>)>; 2] {
    let o = Opened::new(false);
    let dir = o.dir.path().join("patches");
    let path = format!("world\\dungeon\\{name}");
    let one = patch_of(&dir, 1, &[(path.as_bytes(), b"PATCHED")]);
    patch_apply::apply(&o.state, o.id, &o.seen(), &[one]).unwrap();
    assert!(save(&o.state, o.id, &o.seen(), AT).unwrap().saved);

    let i = Opened::new(false);
    let seen = i.seen();
    import(
        &i.state,
        i.id,
        &seen,
        6,
        &[i.file(name, b"PATCHED")],
        &[],
        None,
    )
    .unwrap();
    assert!(save(&i.state, i.id, &i.seen(), AT).unwrap().saved);
    [
        twins(&o.sah, name.as_bytes()),
        twins(&i.sah, name.as_bytes()),
    ]
}

/// `A.dg` (bytes `OLD`) comes before `a.dg` (`NEW`); the game folds the name and keeps the later copy,
/// so a patch or an import spelling the earlier `A.dg` replaces `a.dg`, as Make counts it.
#[test]
fn the_earlier_spelling_of_case_twins_lands_on_the_copy_the_game_reads() {
    let want = vec![
        ("A.dg".to_owned(), b"OLD".to_vec()),
        ("a.dg".to_owned(), b"PATCHED".to_vec()),
    ];
    // The patch's twins, then the import's.
    assert_eq!(patched_and_imported("A.dg"), [want.clone(), want]);
}

/// Twins spelled exactly alike (`B.dg`: `DEAD`, then `LIVE`) still go to the later copy.
#[test]
fn exact_spelled_twins_still_go_to_the_later_copy() {
    let want = vec![
        ("B.dg".to_owned(), b"DEAD".to_vec()),
        ("B.dg".to_owned(), b"PATCHED".to_vec()),
    ];
    assert_eq!(patched_and_imported("B.dg"), [want.clone(), want]);
}

/// Open and the import plan name the copy that a patch or an import spelling `A.dg` replaces, `a.dg`, as the
/// client spells it, not as it was given.
#[test]
fn open_and_the_import_plan_name_the_copy_replaced() {
    let o = Opened::new(false);
    let dir = o.dir.path().join("patches");
    let one = patch_of(&dir, 1, &[(b"world\\dungeon\\A.dg", b"PATCHED")]);
    let view = patch_apply::open(&o.state, &one.path, Some(o.id)).unwrap();
    assert_eq!(view.files[0].path, r"Data\world\dungeon\a.dg");
    assert_eq!(view.files[0].replaces, Some(true));
    let plan = super::import::import_plan(&o.state, o.id, &o.seen(), 6, &[o.file("A.dg", b"X")]);
    let plan = plan.unwrap();
    assert_eq!(plan.files[0].path, r"Data\world\dungeon\a.dg");
    assert!(plan.files[0].replaces);
}

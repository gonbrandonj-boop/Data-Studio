//! "Save a changed copy" of a `data.spk` ([`super::spk_copy`]): a folder compared with it, and the copy that holds
//! what differs. The `data.spk` here is made in a real one's layout, with keys of the test's own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::archive::ClientArchive;
use studio_formats::archive::spk::SpkKeys;
use studio_formats::archive::spk::test_support::{keys, noise, real_like};

use super::spk_copy::{Compared, compare, save, words};
use super::tests::refusal;

const ITEMS: &[u8] = br"data\Item\Item.SData";
const SKILLS: &[u8] = br"data\Character\Skill.SData";
const MOBS: &[u8] = br"data\Monster\Monster.SData";

fn known() -> Vec<(Vec<u8>, u32)> {
    [ITEMS, SKILLS, MOBS, br"data\Item\New.SData"]
        .iter()
        .map(|n| (n.to_vec(), 1))
        .collect()
}

/// A client folder with a `data.spk` of three tables, and beside it a `Data` folder of the same files as an
/// extraction leaves them.
fn client(dir: &Path, keys: &SpkKeys) -> (PathBuf, PathBuf) {
    let spk = dir.join("data.spk");
    let files: [(&[u8], &[u8]); 3] = [
        (ITEMS, b"the items"),
        (SKILLS, b"the skills"),
        (MOBS, b"the monsters"),
    ];
    std::fs::write(&spk, real_like(keys, &files)).unwrap();
    let data = dir.join("Data");
    for (name, bytes) in files {
        let below = String::from_utf8_lossy(&name[5..]).replace('\\', "/");
        let path = data.join(below);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    (spk, data)
}

fn compared(spk: &Path, keys: &SpkKeys, folder: &Path) -> Compared {
    let pack = ClientArchive::from_spk(spk, keys, &known()).unwrap();
    compare(&pack, folder, &AtomicBool::new(false), |_, _| ())
        .unwrap()
        .unwrap()
}

fn names(found: &[super::spk_copy::Found]) -> Vec<String> {
    found
        .iter()
        .map(|f| String::from_utf8_lossy(&f.name).into_owned())
        .collect()
}

fn read(spk: &Path, keys: &SpkKeys, name: &[u8]) -> Option<Vec<u8>> {
    let pack = ClientArchive::from_spk(spk, keys, &known()).unwrap();
    let at = pack
        .entries()
        .iter()
        .position(|e| e.name.eq_ignore_ascii_case(name))?;
    Some(pack.read_entry(at).unwrap())
}

#[test]
fn a_folder_is_compared_with_the_data_spk_file_by_file() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(21);
    let (spk, data) = client(dir.path(), &k);
    // As extracted: nothing differs.
    let found = compared(&spk, &k, &data);
    assert_eq!(
        (
            found.changed.len(),
            found.added.len(),
            found.same,
            found.absent
        ),
        (0, 0, 3, 0)
    );

    // One table changed to another length, one to the same length, one deleted from the folder, one file new.
    std::fs::write(data.join("Item/Item.SData"), b"the items, changed").unwrap();
    std::fs::write(data.join("Character/Skill.SData"), b"THE skills").unwrap();
    std::fs::remove_file(data.join("Monster/Monster.SData")).unwrap();
    std::fs::write(data.join("Item/New.SData"), b"a new table").unwrap();
    let found = compared(&spk, &k, &data);
    assert_eq!(
        names(&found.changed),
        [r"Character\Skill.SData", r"Item\Item.SData"]
    );
    assert_eq!(names(&found.added), [r"Item\New.SData"]);
    assert_eq!((found.same, found.absent), (0, 1));
    assert_eq!(found.changed[1].was, Some(9));
    let review = found.review();
    assert_eq!(
        (
            review.changed,
            review.added,
            review.changed_bytes,
            review.piece_size
        ),
        (2, 1, 28, 64)
    );
    assert_eq!(review.changed_shown[1].name, r"Item\Item.SData");

    // The folder above it, where the data.spk lies: the same files under `Data\`, and the data.spk is not one of them.
    let found = compared(&spk, &k, dir.path());
    assert_eq!(
        names(&found.changed),
        [r"Data\Character\Skill.SData", r"Data\Item\Item.SData"]
    );
    assert_eq!(names(&found.added), [r"Data\Item\New.SData"]);

    // A file the studio knows no name for (it lists it by its hash) is found by the name it has in the folder.
    std::fs::create_dir_all(data.join("Studio")).unwrap();
    std::fs::write(
        data.join("Studio/Added.txt"),
        b"a file with a name of its own",
    )
    .unwrap();
    let out = dir.path().join("with a new file.spk");
    let found = compared(&spk, &k, &data);
    let go = AtomicBool::new(false);
    save(
        &spk,
        std::slice::from_ref(&k),
        &found,
        &out,
        (true, false),
        &go,
        |_, _, _| (),
    )
    .unwrap()
    .unwrap();
    let again = compared(&out, &k, &data);
    assert_eq!(
        (
            again.changed.len(),
            again.added.len(),
            again.same,
            again.absent
        ),
        (0, 0, 4, 1)
    );
    std::fs::remove_file(&out).unwrap();
    std::fs::remove_dir_all(data.join("Studio")).unwrap();

    // Stopped, and what is no folder.
    let pack = ClientArchive::from_spk(&spk, &k, &known()).unwrap();
    assert!(
        compare(&pack, &data, &AtomicBool::new(true), |_, _| ())
            .unwrap()
            .is_none()
    );
    let why = refusal(compare(&pack, &spk, &AtomicBool::new(false), |_, _| ()));
    assert!(why.contains("is not a folder"), "{why}");
}

#[test]
fn a_copy_holds_what_differs_and_new_files_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(22);
    let (spk, data) = client(dir.path(), &k);
    let before = std::fs::read(&spk).unwrap();
    std::fs::write(data.join("Item/Item.SData"), b"the items, changed").unwrap();
    std::fs::write(data.join("Item/New.SData"), b"a new table").unwrap();
    std::fs::remove_file(data.join("Monster/Monster.SData")).unwrap();
    let found = compared(&spk, &k, &data);
    let sets = std::slice::from_ref(&k);
    let go = AtomicBool::new(false);

    let dest = dir.path().join("out.spk");
    let saved = save(&spk, sets, &found, &dest, (false, false), &go, |_, _, _| ())
        .unwrap()
        .unwrap();
    assert_eq!((saved.replaced, saved.added, saved.files), (1, 0, 3));
    assert_eq!(read(&dest, &k, ITEMS).unwrap(), b"the items, changed");
    // A file the folder lacks stays; a file the data.spk lacks is not taken unasked.
    assert_eq!(read(&dest, &k, MOBS).unwrap(), b"the monsters");
    assert_eq!(read(&dest, &k, br"data\Item\New.SData"), None);
    let said = words(&saved, &dest);
    assert!(
        said.contains("1 file replaced, 0 added, 3 files in all"),
        "{said}"
    );
    assert!(
        said.contains("is unchanged") && said.contains("has not been tried in the game yet"),
        "{said}"
    );

    let saved = save(&spk, sets, &found, &dest, (true, false), &go, |_, _, _| ())
        .unwrap()
        .unwrap();
    assert_eq!((saved.replaced, saved.added, saved.files), (1, 1, 4));
    assert_eq!(
        read(&dest, &k, br"data\Item\New.SData").unwrap(),
        b"a new table"
    );
    assert_eq!(
        std::fs::read(&spk).unwrap(),
        before,
        "the data.spk is only read"
    );
}

#[test]
fn a_save_is_refused_when_it_would_not_be_what_was_reviewed() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(23);
    let (spk, data) = client(dir.path(), &k);
    let sets = std::slice::from_ref(&k);
    let go = AtomicBool::new(false);
    let dest = dir.path().join("out.spk");
    let said = |found: &Compared, dest: &Path, whole: bool| {
        refusal(save(
            &spk,
            sets,
            found,
            dest,
            (false, whole),
            &go,
            |_, _, _| (),
        ))
    };

    // Nothing differs.
    let why = said(&compared(&spk, &k, &data), &dest, false);
    assert!(why.contains("No file of the folder differs"), "{why}");

    // A file that packs above the piece size: refused unless asked for, then said in the result.
    std::fs::write(data.join("Item/Item.SData"), noise(400)).unwrap();
    let found = compared(&spk, &k, &data);
    assert_eq!(found.review().changed_large, 1);
    let why = said(&found, &dest, false);
    assert!(
        why.contains("pack to more than 64 bytes") && why.contains("nothing was saved"),
        "{why}"
    );
    assert!(!dest.exists());
    let saved = save(&spk, sets, &found, &dest, (false, true), &go, |_, _, _| ())
        .unwrap()
        .unwrap();
    assert!(words(&saved, &dest).contains("1 file is kept in one piece above the piece size"));
    assert_eq!(read(&dest, &k, ITEMS).unwrap(), noise(400));

    // Changed after it was compared.
    std::fs::write(data.join("Item/Item.SData"), b"changed once more").unwrap();
    let why = said(&found, &dest, true);
    assert!(
        why.contains(r"Item\Item.SData changed after the folder was compared"),
        "{why}"
    );

    // Onto itself, onto a folder, and stopped.
    let found = compared(&spk, &k, &data);
    assert!(said(&found, &spk, true).contains("never changed in place"));
    assert!(said(&found, dir.path(), true).contains("is a folder"));
    let stopped = save(
        &spk,
        sets,
        &found,
        &dir.path().join("x.spk"),
        (false, true),
        &AtomicBool::new(true),
        |_, _, _| (),
    );
    assert!(stopped.unwrap().is_none() && !dir.path().join("x.spk").exists());
}

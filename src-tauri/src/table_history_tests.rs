//! The History of a table ([`super`]): a snapshot kept on the disk is there for a studio started again and puts the
//! table back as one change; what is not a whole snapshot of this table in this table's own folder changes nothing.

use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Session, Step};

use super::*;
use crate::checks::graph_fixture::{ITEMS, MONSTERS, fixture};

/// The made-up client's table `title` as it is on the disk, open: every call is a studio started again.
fn opened(title: &str) -> TableDoc {
    let made = fixture(7, 8);
    let (_, doc) = (made.read.into_iter())
        .find(|(place, _)| place.title == title)
        .unwrap();
    TableDoc {
        older: None,
        session: Session::of(doc.unwrap(), CodePage::default()),
        archive_id: 0,
        entry: 0,
        title: title.to_owned(),
        from_staged: false,
        on_disk: None,
        read_as: None,
        file: None,
        database: Default::default(),
        page_told: Default::default(),
    }
}

fn items() -> Vec<Step> {
    vec![Step::Field("items".to_owned())]
}

fn files(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

#[test]
fn a_snapshot_is_there_for_a_studio_started_again_and_goes_back_as_one_change() {
    let profile = tempfile::tempdir().unwrap();
    let dir = dir_in(profile.path(), Path::new(r"C:\made up\data.sah"), ITEMS);
    assert!(list_in(&dir).unwrap().is_empty(), "no folder yet: none");
    let then = {
        let mut doc = opened(ITEMS);
        doc.session.remove_rows(&items(), &[0, 3]).unwrap();
        let kept = keep_in(&dir, &doc, "  Before the event  ", false).unwrap();
        assert_eq!(
            (kept.name.as_str(), kept.auto, kept.unsaved),
            ("Before the event", false, 1)
        );
        assert!(kept.problem.is_none() && kept.size > 0 && kept.at > 0);
        assert_eq!(
            doc.session.unsaved(),
            1,
            "keeping a snapshot changes nothing of the table"
        );
        doc.session.doc.root.clone()
    };
    // The studio is started again: the table is as it is on the disk, and the snapshot is listed.
    let mut doc = opened(ITEMS);
    assert!(doc.session.doc.root != then);
    let listed = list_in(&dir).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Before the event");
    let look = look_in(&dir, &doc, &listed[0].file).unwrap();
    assert_eq!(look.differs.len(), 1);
    assert_eq!(look.differs[0].field, "items");
    assert_eq!(
        look.differs[0].now.unwrap(),
        look.differs[0].then.unwrap() + 2
    );
    assert!(!doc.session.dirty(), "looking changes nothing");

    let done = restore_in(&dir, &mut doc, &listed[0].file, look.revision).unwrap();
    assert_eq!(done.changed, 1);
    assert!(
        doc.session.doc.root == then,
        "the table as it was when the snapshot was taken"
    );
    assert!(
        done.state.dirty && done.state.can_undo,
        "put back, not saved"
    );
    // The table as it was before is kept too, as the studio's own.
    let before = done.before.unwrap();
    assert!(before.auto && before.name.contains("Before the event"));
    assert_eq!(list_in(&dir).unwrap().len(), 2);
    assert!(doc.session.undo().unwrap());
    assert!(
        !doc.session.dirty(),
        "one Undo: the table as it is on the disk"
    );
    // Put back a second time onto a table that holds it already: nothing is done, and nothing more is kept.
    doc.session.redo().unwrap();
    let revision = doc.session.revision();
    let again = restore_in(&dir, &mut doc, &listed[0].file, revision).unwrap();
    assert_eq!((again.changed, again.before), (0, None));
    assert_eq!(list_in(&dir).unwrap().len(), 2);
}

#[test]
fn what_is_not_a_whole_snapshot_of_this_table_in_its_own_folder_changes_nothing() {
    let profile = tempfile::tempdir().unwrap();
    let dir = dir_in(profile.path(), Path::new(r"C:\made up\data.sah"), ITEMS);
    let mut doc = opened(ITEMS);
    let kept = keep_in(&dir, &doc, "Whole", false).unwrap();
    doc.session.remove_rows(&items(), &[1]).unwrap();
    let (root, revision) = (doc.session.doc.root.clone(), doc.session.revision());
    let refused = |doc: &mut TableDoc, what: &str, file: &str, revision: u64| {
        let before = files(&dir);
        let why = restore_in(&dir, doc, file, revision).unwrap_err().message;
        assert!(
            doc.session.doc.root == root,
            "{what}: nothing changed ({why})"
        );
        assert_eq!(
            doc.session.revision(),
            revision.max(doc.session.revision()),
            "{what}"
        );
        assert_eq!(files(&dir), before, "{what}: nothing was kept or removed");
        why
    };
    // The table changed since it was looked at.
    let why = refused(&mut doc, "an older look", &kept.file, revision - 1);
    assert!(why.contains("changed since you looked"), "{why}");
    // A file name that leaves the folder, or is no snapshot's.
    for file in [
        r"..\..\other.snap",
        "../x.snap",
        r"C:\x.snap",
        "notes.txt",
        ".snap",
        "1-0.snap.tmp",
    ] {
        let why = refused(&mut doc, file, file, revision);
        assert!(
            why.contains("not a snapshot of this table"),
            "{file}: {why}"
        );
        assert!(look_in(&dir, &doc, file).is_err(), "{file}: not looked at");
        assert!(remove_in(&dir, file).is_err(), "{file}: not removed");
    }
    // A snapshot whose values went bad on the disk: never put back, and not looked at. The list reads no values.
    let bad = "0000000000001-0.snap";
    let whole = std::fs::read(dir.join(&kept.file)).unwrap();
    let mut bytes = whole.clone();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x10;
    std::fs::write(dir.join(bad), &bytes).unwrap();
    let why = refused(&mut doc, "bytes gone bad", bad, revision);
    assert!(why.contains("does not read"), "{why}");
    assert!(look_in(&dir, &doc, bad).is_err());
    // One cut short, one with bytes after its end and one whose head went bad: each is listed with why.
    let (short, long, head) = (
        "0000000000003-0.snap",
        "0000000000004-0.snap",
        "0000000000005-0.snap",
    );
    std::fs::write(dir.join(short), &whole[..whole.len() - 9]).unwrap();
    std::fs::write(dir.join(long), [&whole[..], b"more"].concat()).unwrap();
    let mut bytes = whole.clone();
    bytes[24] ^= 0x10;
    std::fs::write(dir.join(head), &bytes).unwrap();
    let listed = list_in(&dir).unwrap();
    for file in [short, long, head] {
        let said = listed.iter().find(|k| k.file == file).unwrap();
        assert!(said.problem.is_some(), "{file}");
        refused(&mut doc, file, file, revision);
        remove_in(&dir, file).unwrap();
    }
    assert!(
        listed
            .iter()
            .any(|k| k.file == kept.file && k.problem.is_none())
    );
    // A snapshot the table then refuses to take: the table as it was is not kept for nothing, and no older one of
    // the studio's own goes for it.
    let before = files(&dir);
    let no = |_: &mut Session, _: &[u8], _: Option<&[u8; 32]>| Err(refuse("refused at the last"));
    let why = restore_with(&dir, &mut doc, &kept.file, revision, no).unwrap_err();
    assert_eq!(why.message, "refused at the last");
    assert_eq!(files(&dir), before);
    assert!(doc.session.doc.root == root);
    // Another table's snapshot, copied into this table's folder.
    let other = dir_in(profile.path(), Path::new(r"C:\made up\data.sah"), MONSTERS);
    assert_ne!(other, dir, "each table has its own folder");
    let monsters = keep_in(&other, &opened(MONSTERS), "Monsters", false).unwrap();
    let copied = "0000000000002-0.snap";
    std::fs::copy(other.join(&monsters.file), dir.join(copied)).unwrap();
    let why = refused(&mut doc, "another table's", copied, revision);
    assert!(why.contains("is of a"), "{why}");
    // A read-only table takes none back.
    doc.older = Some("It is an older release's copy.".to_owned());
    let why = refused(&mut doc, "read only", &kept.file, revision);
    assert!(why.contains("older release"), "{why}");
    doc.older = None;
    // The whole one still goes back, and removing takes that one file and no other.
    assert_eq!(
        restore_in(&dir, &mut doc, &kept.file, revision)
            .unwrap()
            .changed,
        1
    );
    remove_in(&dir, bad).unwrap();
    assert!(!dir.join(bad).exists() && dir.join(&kept.file).exists());
    assert!(remove_in(&dir, bad).is_err(), "gone already");
}

#[test]
fn a_name_is_one_line_and_the_snapshots_of_a_table_have_a_limit() {
    let profile = tempfile::tempdir().unwrap();
    let dir = dir_in(profile.path(), Path::new(r"C:\made up\data.sah"), ITEMS);
    let mut doc = opened(ITEMS);
    for bad in ["", "   ", "two\nlines", &"x".repeat(81)] {
        assert!(keep_in(&dir, &doc, bad, false).is_err(), "{bad:?}");
    }
    assert!(
        list_in(&dir).unwrap().is_empty(),
        "a refused name keeps nothing"
    );
    for n in 0..MOST {
        keep_in(&dir, &doc, &format!("Snapshot {n}"), false).unwrap();
    }
    let why = keep_in(&dir, &doc, "One more", false).unwrap_err().message;
    assert!(why.contains("remove one first"), "{why}");
    // The studio's own are not counted against the user's, and only the last few of them are kept.
    for n in 0..MOST_AUTO + 3 {
        doc.session.remove_rows(&items(), &[0]).unwrap();
        let kept = keep_in(&dir, &doc, &format!("Auto {n}"), true).unwrap();
        let_go_of_old(&dir, &kept.file);
    }
    let listed = list_in(&dir).unwrap();
    assert_eq!(listed.iter().filter(|k| k.auto).count(), MOST_AUTO);
    assert_eq!(
        listed.iter().filter(|k| !k.auto).count(),
        MOST,
        "none of the user's went"
    );
    assert!(
        listed
            .iter()
            .any(|k| k.name == format!("Auto {}", MOST_AUTO + 2)),
        "the newest stays"
    );
    assert!(
        files(&dir).iter().all(|f| f.ends_with(".snap")),
        "no half-written file is left"
    );
    // The one just taken stays also when the clock was set back and every other one looks newer.
    let oldest = listed.iter().rfind(|k| k.auto).unwrap();
    let_go_of_old(&dir, &oldest.file);
    let now = list_in(&dir).unwrap();
    assert_eq!(now.iter().filter(|k| k.auto).count(), MOST_AUTO);
    assert!(now.iter().any(|k| k.file == oldest.file));
}

/// Two clients that hold a table of the same name, in folders named alike, keep their snapshots apart: one kept
/// for the first is not listed for the second, and its file name is no snapshot of the second's. The same client
/// reached by another spelling of its path is the same client.
#[test]
fn a_snapshot_of_one_client_is_not_another_clients() {
    let profile = tempfile::tempdir().unwrap();
    let one = dir_in(
        profile.path(),
        Path::new(r"C:\made up\one\Twin\data.sah"),
        ITEMS,
    );
    let two = dir_in(
        profile.path(),
        Path::new(r"C:\made up\two\Twin\data.sah"),
        ITEMS,
    );
    assert_ne!(one, two);
    let mut first = opened(ITEMS);
    first.session.remove_rows(&items(), &[1]).unwrap();
    let kept = keep_in(&one, &first, "Of the first client", false).unwrap();
    assert_eq!(list_in(&one).unwrap().len(), 1);
    assert!(list_in(&two).unwrap().is_empty());
    // Asked for by its name under the second client: it is not there, and nothing is changed.
    let mut second = opened(ITEMS);
    let revision = second.session.revision();
    assert!(look_in(&two, &second, &kept.file).is_err());
    assert!(restore_in(&two, &mut second, &kept.file, revision).is_err());
    assert!(!second.session.dirty() && !second.session.can_undo());
    assert!(
        list_in(&two).unwrap().is_empty(),
        "nothing kept for a refusal"
    );
    // Another table of the same client is another folder too.
    assert_ne!(
        one,
        dir_in(
            profile.path(),
            Path::new(r"C:\made up\one\Twin\data.sah"),
            "Monster.SData"
        )
    );
}

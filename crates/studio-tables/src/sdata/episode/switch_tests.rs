//! An open table's format changed in place. The frame names the form a file is in (the bytes a row,
//! and the targets that are that form already); the session takes the table read again from its converted file as one
//! edit, whose Undo gives back the exact table, edits included, and the file its save starts from, and whose Redo takes
//! the change again.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use super::{Form, change, form};
use crate::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};
use crate::sdata::{Kind, envelope, file};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;
use crate::tables::{Base, Session, Step, TableDocument};

/// Two items of group 1 in records of `len` bytes; the second one's byte 84 (`record5c`) is 7 in a 134.
fn items(len: usize) -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; len];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, 10 + id, 1, 1);
        if len == EP64_RECORD && id == 2 {
            fixed[84] = 7;
        }
        ItemRecord {
            texts: [[name, b"\0"].concat(), vec![0]],
            fixed,
        }
    };
    ItemFile {
        record: len,
        groups: vec![vec![item(b"Sword", 1), item(b"Axe", 2)]],
    }
    .write()
}

fn named(bytes: &[u8]) -> [(String, Vec<u8>); 1] {
    [("Item.SData".to_owned(), bytes.to_vec())]
}

#[test]
fn the_form_of_a_file_is_its_row_and_the_targets_it_is_already() {
    let wide = items(EP64_RECORD);
    let both = Form {
        row: Some(EP64_RECORD),
        levels: None,
        targets: vec!["ep6", "ep8"],
    };
    assert_eq!(form(Kind::Item, &named(&wide)), Some(both.clone()));
    // The envelope is no part of the form: only the rows are.
    let sealed = envelope::seal(&wide).unwrap();
    assert_eq!(form(Kind::Item, &named(&sealed)), Some(both));
    let old = envelope::seal(&items(EP54_RECORD)).unwrap();
    let old = form(Kind::Item, &named(&old)).unwrap();
    assert_eq!(
        (old.row, old.targets),
        (Some(EP54_RECORD), vec!["ep4", "ep5"])
    );
    let studio = change(Kind::Item, &named(&wide), "ep6-132", Some(false), &[]).unwrap();
    let studio = form(Kind::Item, &named(&studio.outputs[0].bytes)).unwrap();
    assert_eq!((studio.row, studio.targets), (Some(132), vec!["ep6-132"]));
    // A kind no target changes has no form here; a file that is no table of its kind neither.
    assert_eq!(form(Kind::PriestTalk, &named(&wide)), None);
    assert_eq!(form(Kind::Item, &named(b"no table")), None);
    // The row a target's file has: what a client of that episode reads (m-2).
    let row = |target| super::row_of(Kind::Item, target);
    assert_eq!(
        [row("ep4"), row("ep6-132"), row("ep8"), row("ep8-db")],
        [Some(EP54_RECORD), Some(132), Some(EP64_RECORD), None]
    );
}

/// One item.sdata cannot hold 2 formats: the Format menu's formats join the targets whose
/// files are the same bytes, one file of one name, form and envelope: Episode 6's and Episode 8's legacy Item.SData (134
/// bytes a record, sealed in both clients), named with both episodes. Every kind's, and no label says
/// "encrypted" of one of two sealed forms of its kind.
#[test]
fn targets_of_the_same_bytes_are_one_format_named_with_both_episodes() {
    use super::{formats, label_of, sealed};
    let ids = |kind| -> Vec<Vec<&str>> {
        let formats = formats(kind);
        formats
            .iter()
            .map(|f| f.iter().map(|t| t.id).collect())
            .collect()
    };
    let labels: Vec<String> = formats(Kind::Item).iter().map(|f| label_of(f)).collect();
    assert_eq!(
        labels,
        [
            "Episode 4 (Item.SData, 81 bytes a record)",
            "Episode 5 (Item.SData, 81 bytes a record, as Episode 4's)",
            "Episode 6 (Item.SData, 132 bytes a record)",
            "Episode 6 and Episode 8's legacy file (Item.SData, 134 bytes a record)",
            "Episode 8, BinarySData (DBItemData with its six text files)",
        ]
    );
    let (one, two, three) = (|a| vec![a], |a, b| vec![a, b], |a, b, c| vec![a, b, c]);
    let rows = [
        (
            Kind::Item,
            vec![
                one("ep4"),
                one("ep5"),
                one("ep6-132"),
                two("ep6", "ep8"),
                one("ep8-db"),
            ],
        ),
        (
            Kind::Skill,
            vec![one("ep4"), one("ep5"), two("ep6", "ep8"), one("ep8-db")],
        ),
        (
            Kind::NpcSkill,
            vec![one("ep4"), one("ep5"), two("ep6", "ep8"), one("ep8-db")],
        ),
        (
            Kind::Monster,
            vec![one("ep4"), two("ep5", "ep6"), one("ep8"), one("ep8-db")],
        ),
        (
            Kind::NpcQuest,
            vec![one("ep4"), one("ep5"), one("ep6"), one("ep8")],
        ),
        (
            Kind::Cash,
            vec![one("ep4"), three("ep5", "ep6", "ep8"), one("ep8-db")],
        ),
        (
            Kind::KillStatus,
            vec![vec!["ep4", "ep5", "ep6", "ep8", "ep8-db"]],
        ),
        (
            Kind::GuildHouse,
            vec![one("ep4"), three("ep5", "ep6", "ep8")],
        ),
        (
            Kind::SetItem,
            vec![one("ep4"), one("ep5"), two("ep6", "ep8"), one("ep8-db")],
        ),
        (
            Kind::DualLayerClothes,
            vec![one("ep4"), one("ep5"), two("ep6", "ep8"), one("ep8-db")],
        ),
        (Kind::PriestTalk, vec![vec!["ep4", "ep5", "ep6", "ep8"]]),
        (Kind::MonsterEx, vec![one("ex"), one("ex-colour")]),
    ];
    assert_eq!(rows.len(), Kind::ALL.len());
    for (kind, want) in rows {
        assert_eq!(ids(kind), want, "{kind:?}");
        let enveloped: Vec<String> = (formats(kind).iter())
            .filter(|f| sealed(f[0].episode, f[0].file))
            .map(|f| label_of(f))
            .collect();
        let said = enveloped.iter().filter(|l| l.contains("encrypted")).count();
        assert!(
            said == 0 || said == enveloped.len(),
            "{kind:?}: {enveloped:?}"
        );
    }
    let named = |kind| -> Vec<String> { formats(kind).iter().map(|f| label_of(f)).collect() };
    assert_eq!(
        named(Kind::Monster)[1],
        "Episode 5 and Episode 6 (Monster.SData, 31 bytes a record, as Episode 4's)"
    );
    assert_eq!(
        named(Kind::Cash)[1],
        "Episode 5, Episode 6 and Episode 8's legacy file (Cash.SData, as Episode 4's, encrypted)"
    );
    assert_eq!(
        named(Kind::KillStatus)[0],
        "Episode 4, Episode 5, Episode 6, Episode 8's legacy file and Episode 8's BinarySData (KillStatus.SData)"
    );
}

/// The 134-byte file `bytes` opened as a table, and the format it is saved in.
fn opened(bytes: &[u8]) -> (Session, file::SDataFormat) {
    let layouts = store().unwrap();
    let (table, format) =
        file::open("Item.SData", bytes, LAYOUT, &layouts, CodePage::default()).unwrap();
    (
        Session::open(&table, &layouts, CodePage::default()).unwrap(),
        format,
    )
}

fn decoded(bytes: &[u8]) -> TableDocument {
    let layouts = store().unwrap();
    let (table, _) =
        file::open("Item.SData", bytes, LAYOUT, &layouts, CodePage::default()).unwrap();
    TableDocument::decode(&table, &layouts).unwrap()
}

/// `file` as the file a save starts from, with the format it opens in.
fn base(file: &Arc<[u8]>) -> Base {
    let layouts = store().unwrap();
    let (_, format) =
        file::open("Item.SData", file, LAYOUT, &layouts, CodePage::default()).unwrap();
    Base {
        file: file.clone(),
        format: Some(format),
    }
}

fn on(session: &Session) -> Option<&Arc<[u8]>> {
    session.base().map(|b| &b.file)
}

#[test]
fn a_table_read_again_in_another_form_is_one_edit_that_undo_takes_back_exactly() {
    let layouts = store().unwrap();
    let wide = items(EP64_RECORD);
    let (mut session, format) = opened(&wide);
    let at_open = session.save_bytes(&layouts).unwrap();
    // An edit made before the change of form goes with the table; Undo of the change keeps it.
    let level = [
        Step::Field("items".to_owned()),
        Step::Index(0),
        Step::Field("required_level".to_owned()),
    ];
    session.set(&level, "70").unwrap();
    let edited = session.save_bytes(&layouts).unwrap();
    let doc = TableDocument::decode(&edited, &layouts).unwrap();
    let own = format
        .write(&doc, &wide, &layouts, &mut Vec::new())
        .unwrap();
    let narrow = change(Kind::Item, &named(&own), "ep5", Some(false), &[]).unwrap();
    let lost: Vec<String> = narrow.lost.iter().map(super::Lost::line).collect();
    assert_eq!(lost, ["record5c: 1 item (1:2)"]);
    let out: Arc<[u8]> = narrow.outputs[0].bytes.clone().into();

    session
        .reread(decoded(&out), Some(base(&out)), None)
        .unwrap();
    let now = TableDocument::decode(&session.save_bytes(&layouts).unwrap(), &layouts).unwrap();
    assert!(
        now.root == decoded(&out).root,
        "the table as its new file reads"
    );
    assert!(on(&session).is_some_and(|b| Arc::ptr_eq(b, &out)));
    assert!(
        session
            .base()
            .is_some_and(|b| b.format.is_some_and(|f| f.ep54 && !f.sealed))
    );
    assert!(session.dirty() && session.can_undo());

    // One Undo: the exact table with its edit, and the file it was opened from.
    assert!(session.undo().unwrap());
    assert_eq!(session.save_bytes(&layouts).unwrap(), edited);
    assert!(session.base().is_none());
    assert!(
        session.dirty(),
        "the edit before the change is still unsaved"
    );

    // Redo takes the change again.
    assert!(session.redo().unwrap());
    let again = TableDocument::decode(&session.save_bytes(&layouts).unwrap(), &layouts).unwrap();
    assert!(again.root == now.root);
    assert!(on(&session).is_some_and(|b| Arc::ptr_eq(b, &out)));

    // Back past the edit: the table as it was opened, nothing unsaved.
    session.undo().unwrap();
    session.undo().unwrap();
    assert_eq!(session.save_bytes(&layouts).unwrap(), at_open);
    assert!(!session.dirty());

    // A second change starts from the file the first one gave: its Undo gives that one back.
    session.redo().unwrap();
    session.redo().unwrap();
    let wider = change(Kind::Item, &named(&out), "ep6", Some(false), &[]).unwrap();
    let wider: Arc<[u8]> = wider.outputs[0].bytes.clone().into();
    // The file it was opened from is not taken over the earlier change's.
    let was = base(&wide.clone().into());
    session
        .reread(decoded(&wider), Some(base(&wider)), Some(was))
        .unwrap();
    session.undo().unwrap();
    assert!(on(&session).is_some_and(|b| Arc::ptr_eq(b, &out)));
    // Undo of a first change gives back the file named as the one it was opened from.
    let mut first = Session::of(decoded(&wide), CodePage::default());
    let was: Arc<[u8]> = wide.clone().into();
    first
        .reread(decoded(&out), Some(base(&out)), Some(base(&was)))
        .unwrap();
    first.undo().unwrap();
    assert!(on(&first).is_some_and(|b| Arc::ptr_eq(b, &was)));
}

#[test]
fn a_table_of_another_kind_is_not_taken_and_nothing_changes() {
    let layouts = store().unwrap();
    let wide = items(EP64_RECORD);
    let (mut session, _) = opened(&wide);
    let before = session.save_bytes(&layouts).unwrap();
    let other = Session::new_empty(*b"MONS", LAYOUT, &layouts, CodePage::default()).unwrap();
    let was: Arc<[u8]> = wide.clone().into();
    assert!(session.reread(other.doc, Some(base(&was)), None).is_err());
    assert_eq!(session.save_bytes(&layouts).unwrap(), before);
    assert!(!session.dirty() && !session.can_undo() && session.base().is_none());
}

/// An item the server has keeps its row: a file read again without it is refused, nothing changed.
#[test]
fn a_change_of_form_that_drops_an_item_the_server_has_is_refused() {
    let layouts = store().unwrap();
    let wide = items(EP64_RECORD);
    let (mut session, _) = opened(&wide);
    let before = session.save_bytes(&layouts).unwrap();
    let mut file = ItemFile::parse(&wide).unwrap();
    file.groups[0].truncate(1);
    let fewer: Arc<[u8]> = file.write().into();
    session.kept_keys.insert((1 << 8) | 2);
    let why = session
        .reread(decoded(&fewer), Some(base(&fewer)), None)
        .unwrap_err()
        .to_string();
    assert!(why.contains("the server has item 1002"), "{why}");
    assert_eq!(session.save_bytes(&layouts).unwrap(), before);
    assert!(!session.can_undo() && session.base().is_none());
    session.kept_keys.clear();
    session
        .reread(decoded(&fewer), Some(base(&fewer)), None)
        .unwrap();
}

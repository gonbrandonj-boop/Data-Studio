//! Changing an item table's format over synthetic files: 81 -> 134 -> 81 byte for byte, what 134
//! -> 81 cannot hold listed by field and item, shStudio's 132 both ways and in the editor, and the envelope.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{Change, Fate, change, targets};
use crate::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};
use crate::sdata::{Kind, envelope, file};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;
use crate::tables::{Session, TableDocument};

/// A record of `len` bytes for type `t` and id `id`: byte k is k * 7 + 5 + id, never 0, so every place is seen; bytes 0,
/// 14 and 15 are the type and byte 1 the id, as in every item of the clients.
fn record(len: usize, t: u8, id: u8) -> Vec<u8> {
    let mut r: Vec<u8> = (0..len)
        .map(|k| ((k * 7 + 5) as u8).wrapping_add(id) | 1)
        .collect();
    (r[0], r[1], r[14], r[15]) = (t, id, t, t);
    r
}

fn item(name: &[u8], fixed: Vec<u8>) -> ItemRecord {
    ItemRecord {
        texts: [[name, &[0]].concat(), vec![0]],
        fixed,
    }
}

/// Two items in group 1, one in group 2, of `len` bytes each, made by `fixed`.
fn items(len: usize, fixed: impl Fn(u8, u8) -> Vec<u8>) -> Vec<u8> {
    ItemFile {
        record: len,
        groups: vec![
            vec![item(b"Sword", fixed(1, 1)), item(b"Axe", fixed(1, 2))],
            vec![item(b"Bow", fixed(2, 1))],
        ],
    }
    .write()
}

/// A 134-byte record whose bytes with no place in 81 (28-29, 35, 84-133) are 0, so it fits Episode 4's.
fn fits_81(t: u8, id: u8) -> Vec<u8> {
    let mut r = record(EP64_RECORD, t, id);
    for at in [28, 29, 35].into_iter().chain(84..EP64_RECORD) {
        r[at] = 0;
    }
    r
}

fn to(source: &[u8], target: &str) -> Change {
    let source = [("Item.SData".to_owned(), source.to_vec())];
    change(Kind::Item, &source, target, None, &[]).unwrap()
}

fn one(change: &Change) -> &[u8] {
    assert_eq!(change.outputs.len(), 1);
    assert_eq!(change.outputs[0].name, "Item.SData");
    &change.outputs[0].bytes
}

#[test]
fn an_81_record_table_becomes_134_and_back_byte_for_byte() {
    let ep4 = items(EP54_RECORD, |t, id| record(EP54_RECORD, t, id));
    let wide = to(&ep4, "ep6");
    assert!(wide.lost.is_empty(), "{:?}", wide.lost);
    assert!(!wide.same);
    // Episode 6's client keeps Item.SData in the envelope; the 81 bytes moved to their places in 134.
    let body = envelope::open(one(&wide)).unwrap();
    let file = ItemFile::parse(&body).unwrap();
    assert_eq!(file.record, EP64_RECORD);
    assert_eq!(
        file.groups[0][1].fixed[30..35],
        record(EP54_RECORD, 1, 2)[28..33]
    );
    let filled = wide.filled.join("; ");
    assert!(
        filled.contains("record5c") && !filled.contains("word24"),
        "{filled}"
    );
    let back = to(one(&wide), "ep4");
    assert!(back.lost.is_empty(), "{:?}", back.lost);
    assert_eq!(one(&back), ep4, "Episode 4's file is plain, as it was");
}

#[test]
fn a_134_table_into_81_lists_what_it_cannot_hold_by_field_and_item() {
    let ep6 = items(EP64_RECORD, |t, id| match (t, id) {
        (1, 2) => record(EP64_RECORD, t, id),
        _ => fits_81(t, id),
    });
    let old = to(&ep6, "ep5");
    let record5c = old.lost.iter().find(|l| l.what == "record5c").unwrap();
    assert_eq!(record5c.rows, ["1:2"]);
    assert_eq!(record5c.line(), "record5c: 1 item (1:2)");
    assert!(old.lost.iter().any(|l| l.what == "record20"));
    assert!(old.lost.iter().any(|l| l.what == "attack_range"));
    // The items that fit come back byte for byte.
    let back = ItemFile::parse(&envelope::open(&to(one(&old), "ep6").outputs[0].bytes).unwrap());
    let back = back.unwrap();
    assert_eq!(back.groups[0][0].fixed, fits_81(1, 1));
    assert_eq!(back.groups[1][0].fixed, fits_81(2, 1));
}

/// The fields of `change` with `fate`, by name.
fn with(change: &Change, fate: Fate) -> Vec<&str> {
    let fields = change.fields.iter().filter(|f| f.fate == fate);
    fields.map(|f| f.what.as_str()).collect()
}

#[test]
fn every_field_of_a_record_is_accounted_for_with_the_lists_own_counts() {
    let ep6 = items(EP64_RECORD, |t, id| match (t, id) {
        (1, 2) => record(EP64_RECORD, t, id),
        _ => fits_81(t, id),
    });
    let old = to(&ep6, "ep5");
    // Each line of "Not kept" that names a field is that field's count, and no other field loses a value.
    for f in &old.fields {
        let listed = old.lost.iter().find(|l| l.what == f.what);
        assert_eq!(f.changed, listed.map_or(0, |l| l.count), "{}", f.what);
        assert_eq!((f.rows, f.unit), (3, "item"), "{}", f.what);
        let loses = matches!(f.fate, Fate::Dropped | Fate::Cut);
        assert!(loses || f.changed == 0, "{} keeps every value", f.what);
    }
    let dropped = with(&old, Fate::Dropped);
    assert!(dropped.contains(&"record5c") && dropped.contains(&"record69"));
    // 81 holds one byte of the reach and of record20, which are words in 134: cut short, and only the item that
    // needs both bytes is counted.
    assert_eq!(with(&old, Fate::Cut), ["record20", "attack_range"]);
    assert!(with(&old, Fate::Filled).is_empty() && with(&old, Fate::Mapped).is_empty());
    // The first fields are at the same places in both records; those after the bytes 81 lacks are not.
    let copied = with(&old, Fate::Copied);
    assert!(copied.contains(&"model") && copied.contains(&"required_level"));
    assert!(with(&old, Fate::Moved).contains(&"stack_maximum"));
    let all = old.fields.len();
    let mut names: Vec<&str> = old.fields.iter().map(|f| f.what.as_str()).collect();
    names.dedup();
    assert_eq!(names.len(), all, "a field is listed once");

    // The other way nothing is lost: what 81 lacks is filled in, the rest is moved or copied.
    let ep4 = items(EP54_RECORD, |t, id| record(EP54_RECORD, t, id));
    let wide = to(&ep4, "ep6");
    assert!(wide.fields.iter().all(|f| f.changed == 0));
    let filled = with(&wide, Fate::Filled);
    assert!(
        filled.contains(&"record5c") && filled.contains(&"record69"),
        "{filled:?}"
    );
    assert!(with(&wide, Fate::Dropped).is_empty() && with(&wide, Fate::Cut).is_empty());
    // 81's one byte of the reach is 134's low byte: nothing of the source's is cut.
    let reach = wide.fields.iter().find(|f| f.what == "attack_range");
    assert!(matches!(reach.unwrap().fate, Fate::Moved | Fate::Copied));
    // The same form in another episode: every field copied where it is.
    let same = to(&ep4, "ep5");
    assert!(same.fields.iter().all(|f| f.fate == Fate::Copied) && !same.fields.is_empty());
}

#[test]
fn the_same_format_of_another_episode_changes_only_the_envelope() {
    let ep4 = items(EP54_RECORD, |t, id| record(EP54_RECORD, t, id));
    let ep5 = to(&ep4, "ep5");
    assert!(ep5.same && ep5.lost.is_empty() && ep5.filled.is_empty());
    assert!(envelope::is_enveloped(one(&ep5)));
    assert_eq!(envelope::open(one(&ep5)).unwrap(), ep4);
    // A Replace keeps the entry's own state.
    let source = [("Item.SData".to_owned(), ep4.clone())];
    let kept = change(Kind::Item, &source, "ep5", Some(false), &[]).unwrap();
    assert_eq!(one(&kept), ep4);
}

#[test]
fn shstudio_132_byte_items_round_trip_and_list_word24() {
    let ep6 = items(EP64_RECORD, |t, id| {
        let mut r = record(EP64_RECORD, t, id);
        r[30..32].fill(0);
        r
    });
    let studio = to(&ep6, "ep6-132");
    assert!(studio.lost.is_empty(), "{:?}", studio.lost);
    let body = envelope::open(one(&studio)).unwrap();
    // Episode 6.4's 134 without bytes 30-31: two items of 132 and one more.
    assert_eq!(body.len(), ep6.len() - 3 * 2);
    let back = to(one(&studio), "ep6");
    assert!(back.filled.join(" ").contains("word24"));
    assert_eq!(envelope::open(one(&back)).unwrap(), ep6);

    let with_word = items(EP64_RECORD, |t, id| record(EP64_RECORD, t, id));
    let lost = to(&with_word, "ep6-132").lost;
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert_eq!((lost[0].what.as_str(), lost[0].rows.len()), ("word24", 3));
}

#[test]
fn a_132_byte_file_opens_with_episode_6s_fields_and_saves_back_as_it_was() {
    let ep6 = items(EP64_RECORD, |t, id| {
        let mut r = record(EP64_RECORD, t, id);
        r[30..32].fill(0);
        r
    });
    let studio = envelope::open(one(&to(&ep6, "ep6-132"))).unwrap();
    let (layouts, page) = (store().unwrap(), CodePage::default());
    let (table, format) = file::open("Item.SData", &studio, LAYOUT, &layouts, page).unwrap();
    let session = Session::open(&table, &layouts, page).unwrap();
    let doc = TableDocument::decode(&session.save_bytes(&layouts).unwrap(), &layouts).unwrap();
    let saved = format
        .write(&doc, &studio, &layouts, &mut Vec::new())
        .unwrap();
    assert_eq!(saved, studio);
}

#[test]
fn an_unknown_target_or_table_is_refused() {
    let ep4 = items(EP54_RECORD, |t, id| record(EP54_RECORD, t, id));
    let source = [("Item.SData".to_owned(), ep4)];
    assert!(change(Kind::Item, &source, "ep7", None, &[]).is_err());
    assert!(change(Kind::Monster, &source, "ep6", None, &[]).is_err());
    let ids: Vec<&str> = targets(Kind::Item).iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6-132", "ep6", "ep8", "ep8-db"]);
    assert!(targets(Kind::Item)[2].note.is_some());
}

//! A server's NPC table gives each NPC row what the hide rule reads, as the server keeps its
//! records. Made-up tables only, in temporary folders.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::envelope;
use studio_formats::sdata::npc_quest::{Gate, NpcQuestFile, NpcRecord};

use super::hidden::{NpcRecords, SHOWN, read, reads};

/// An NPC whose byte 0 is `first` and fourth byte `merchant` (only a merchant stores it); `map`: a gatekeeper's three
/// gates, the first to that map, none for `None` (only a gatekeeper stores gates).
fn npc(first: u8, merchant: u8, map: Option<u8>) -> NpcRecord {
    let mut fixed = [0; 20];
    fixed[0] = first;
    fixed[3] = merchant;
    let gate = |map: u8| Gate {
        fixed: std::array::from_fn(|i| if i == 0 { map } else { 0 }),
        label: b"Gate".to_vec(),
    };
    NpcRecord {
        fixed,
        texts: [b"Ann".to_vec(), b"Hello.".to_vec()],
        shop: Vec::new(),
        gates: map.map_or_else(Vec::new, |map| vec![gate(map), gate(0), gate(0)]),
        links: Default::default(),
    }
}

/// A made-up table: type 1 a merchant (byte 0 1, +0x124 7); type 2 a gatekeeper (byte 0 1, its first gate's map 8,
/// whose high byte the rule does not read); type 3 three short records (1, then 7, then 1: the last); type 4 a short
/// record whose byte 0 is 2, then one starting with 8.
pub(crate) fn table() -> NpcQuestFile {
    let mut groups = vec![Vec::new(); 13];
    groups[0] = vec![npc(1, 7, None)];
    let mut gatekeeper = npc(1, 0, Some(8));
    gatekeeper.gates[0].fixed[1] = 1;
    groups[1] = vec![gatekeeper];
    groups[2] = vec![npc(1, 0, None), npc(7, 0, None), npc(1, 0, None)];
    groups[3] = vec![npc(2, 0, None), npc(8, 0, None)];
    NpcQuestFile {
        groups,
        items: vec![Default::default(); 256 * 256],
        quests: Vec::new(),
    }
}

/// Each record gives byte 0, its own byte +0x124 when it is longer (types 1 and 2), and the next record's byte 0 in its
/// type's list (none for the last); an NPC the table does not hold gives none.
#[test]
fn each_record_gives_what_the_rule_reads() {
    let records = NpcRecords::of(&table());
    assert_eq!(
        records.get(1, 1),
        Some((1, Some(7), None)),
        "a merchant's byte +0x124"
    );
    assert_eq!(
        records.get(2, 1),
        Some((1, Some(8), None)),
        "a gatekeeper's first gate's map, low byte"
    );
    assert_eq!(
        records.get(3, 1),
        Some((1, None, Some(7))),
        "a short record: the next one's byte 0"
    );
    assert_eq!(records.get(3, 2), Some((7, None, Some(1))));
    assert_eq!(
        records.get(3, 3),
        Some((1, None, None)),
        "the type's last record: no next"
    );
    assert_eq!(records.get(4, 1), Some((2, None, Some(8))));
    assert_eq!(records.get(3, 4), None, "not in the table");
    assert_eq!(records.get(14, 1), None);
}

/// The file is read plain or enveloped; one that is missing, a folder or not a table is refused in words.
#[test]
fn the_table_file_is_read_plain_or_enveloped_and_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let plain = table().write();
    for (name, bytes) in [
        ("plain.SData", plain.clone()),
        ("sealed.SData", envelope::seal(&plain).unwrap()),
    ] {
        std::fs::write(dir.path().join(name), bytes).unwrap();
        let records = read(&dir.path().join(name)).unwrap();
        assert_eq!(records.get(3, 1), Some((1, None, Some(7))), "{name}");
    }
    std::fs::write(dir.path().join("junk.SData"), b"junk").unwrap();
    for name in ["missing.SData", "junk.SData", ""] {
        let words = read(&dir.path().join(name)).unwrap_err();
        assert!(words.ends_with(&format!("{SHOWN}.")), "{name}: {words}");
    }
}

/// The Server maps page reads its view again on every edit and drag, so an unchanged table is parsed once
/// and kept (by its path, length and time).
#[test]
fn a_second_view_reads_an_unchanged_table_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("NpcQuest.SData");
    std::fs::write(&path, table().write()).unwrap();
    let first = read(&path).unwrap();
    let second = read(&path).unwrap();
    assert_eq!(reads(&path), 1, "the file is read once");
    assert_eq!(second.get(3, 1), first.get(3, 1));
}

/// A table changed on the disk is read again.
#[test]
fn a_changed_table_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("NpcQuest.SData");
    std::fs::write(&path, table().write()).unwrap();
    assert_eq!(read(&path).unwrap().get(1, 1), Some((1, Some(7), None)));
    let mut changed = table();
    changed.groups[0].push(npc(2, 8, None));
    std::fs::write(&path, changed.write()).unwrap();
    let records = read(&path).unwrap();
    assert_eq!(reads(&path), 2, "read again");
    assert_eq!(records.get(1, 1), Some((1, Some(7), Some(2))));
    assert_eq!(records.get(1, 2), Some((2, Some(8), None)));
}

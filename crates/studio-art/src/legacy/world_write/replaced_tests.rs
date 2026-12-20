//! The file rows name, replaced: only the rows' file cells and one new name change, the new file is found by its name
//! in this map's own names, and a refused edit changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::tests::field;
use super::*;
use crate::legacy::world::read_wld;

/// Names as texts, to compare them.
fn texts(names: &[Vec<u8>]) -> Vec<String> {
    (names.iter())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .collect()
}

#[test]
fn rows_take_a_file_the_list_holds_by_its_name_and_nothing_else_changes() {
    for episode8 in [false, true] {
        let before = field(episode8);
        let mut bytes = before.clone();
        // Rows 0 and 2 name house.smod (index 0); the list holds tower.smod at index 1, whatever the case of letters.
        assert_eq!(
            replace_file(
                episode8,
                &mut bytes,
                "place0",
                &[2, 0, 2],
                b"House.smod",
                b"TOWER.SMOD"
            )
            .unwrap(),
            (1, false)
        );
        assert_eq!(bytes.len(), before.len());
        let (was, now) = (
            read_wld(&before, episode8).unwrap(),
            read_wld(&bytes, episode8).unwrap(),
        );
        assert_eq!(now.placements[0].names, was.placements[0].names);
        let files: Vec<u32> = now.placements[0].rows.iter().map(|r| r.index).collect();
        assert_eq!(files, [1, 1, 1]);
        for (a, b) in was.placements[0].rows.iter().zip(&now.placements[0].rows) {
            assert_eq!(a.placement.position.x, b.placement.position.x);
        }
        // Only the two rows' four-byte file cells differ.
        let changed = before.iter().zip(&bytes).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 2);
        // Put back, the file is the same byte for byte.
        replace_file(
            episode8,
            &mut bytes,
            "place0",
            &[0, 2],
            b"tower.smod",
            b"house.smod",
        )
        .unwrap();
        assert_eq!(bytes, before);
    }
}

#[test]
fn a_file_the_map_does_not_hold_gets_a_name_after_the_last_and_no_other_index_moves() {
    let before = field(false);
    let mut bytes = before.clone();
    assert_eq!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[1],
            b"tower.smod",
            b"Town\\gate.smod"
        )
        .unwrap(),
        (2, true)
    );
    assert_eq!(bytes.len(), before.len() + 256);
    let now = read_wld(&bytes, false).unwrap();
    assert_eq!(
        texts(&now.placements[0].names),
        ["house.smod", "tower.smod", "Town\\gate.smod"]
    );
    let files: Vec<u32> = now.placements[0].rows.iter().map(|r| r.index).collect();
    assert_eq!(files, [0, 2, 0]);
    // The other lists are as they were.
    let was = read_wld(&before, false).unwrap();
    assert_eq!(now.placements[2].names, was.placements[2].names);
    assert_eq!(now.objects.len(), was.objects.len());
    assert_eq!(now.music_assets, was.music_assets);
    // Asked for again, the name is found, not added twice.
    assert_eq!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0],
            b"house.smod",
            b"town\\GATE.smod"
        )
        .unwrap(),
        (2, false)
    );
    assert_eq!(
        read_wld(&bytes, false).unwrap().placements[0].names.len(),
        3
    );
}

#[test]
fn objects_music_sounds_and_effects_are_replaced_each_in_its_own_names() {
    let before = field(false);
    let mut bytes = before.clone();
    assert_eq!(
        replace_file(
            false,
            &mut bytes,
            "objects",
            &[0],
            b"ladder.smod",
            b"rope.smod"
        )
        .unwrap(),
        (1, true)
    );
    assert_eq!(
        replace_file(false, &mut bytes, "music", &[0], b"field.wav", b"night.wav").unwrap(),
        (1, true)
    );
    assert_eq!(
        replace_file(false, &mut bytes, "sounds", &[0], b"bird.wav", b"wind.wav").unwrap(),
        (1, true)
    );
    assert_eq!(
        replace_file(false, &mut bytes, "effects", &[0], b"3", b"5").unwrap(),
        (5, false)
    );
    let now = read_wld(&bytes, false).unwrap();
    assert_eq!(now.objects[0].model, b"rope.smod");
    assert_eq!(texts(&now.music_assets), ["field.wav", "night.wav"]);
    assert_eq!(now.music_zones[0].asset, 1);
    assert_eq!(texts(&now.sound_assets), ["bird.wav", "wind.wav"]);
    assert_eq!(now.sounds[0].asset, 1);
    assert_eq!(now.effects[0].sequence, 5);
    // The placements were not touched.
    assert_eq!(
        now.placements[0].names,
        read_wld(&before, false).unwrap().placements[0].names
    );
}

#[test]
fn what_cannot_be_replaced_is_refused_and_changes_nothing() {
    let before = field(false);
    let mut bytes = before.clone();
    // No row; a row the list does not have; a list that names no file; a name that is none; a path out of the folder;
    // an effect by a name.
    assert!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[],
            b"house.smod",
            b"tower.smod"
        )
        .is_err()
    );
    assert!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0, 3],
            b"house.smod",
            b"tower.smod"
        )
        .is_err()
    );
    assert!(
        replace_file(
            false,
            &mut bytes,
            "portals",
            &[0],
            b"house.smod",
            b"tower.smod"
        )
        .is_err()
    );
    assert!(
        replace_file(
            false,
            &mut bytes,
            "mani",
            &[0],
            b"house.smod",
            b"tower.smod"
        )
        .is_err()
    );
    assert!(replace_file(false, &mut bytes, "place0", &[0], b"house.smod", b"").is_err());
    assert!(replace_file(false, &mut bytes, "music", &[0], b"field.wav", b"").is_err());
    assert!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0],
            b"house.smod",
            b"..\\..\\x.smod"
        )
        .is_err()
    );
    assert!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0],
            b"house.smod",
            &[b'a'; 256]
        )
        .is_err()
    );
    assert!(replace_file(false, &mut bytes, "effects", &[0], b"3", b"fire").is_err());
    assert!(replace_file(false, &mut bytes, "effects", &[0], b"3", b"-1").is_err());
    // A row that names another file than the edit was made for: rows moved since, and none of them is replaced.
    assert!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0, 1],
            b"house.smod",
            b"tower.smod"
        )
        .is_err()
    );
    assert!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0],
            b"gone.smod",
            b"tower.smod"
        )
        .is_err()
    );
    assert!(replace_file(false, &mut bytes, "effects", &[0], b"4", b"5").is_err());
    assert!(replace_file(false, &mut bytes, "sounds", &[0], b"field.wav", b"wind.wav").is_err());
    assert_eq!(bytes, before);
    // The file a row names already: nothing changes, and nothing is refused.
    assert_eq!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0],
            b"house.smod",
            b"house.smod"
        )
        .unwrap(),
        (0, false)
    );
    assert_eq!(bytes, before);
}

#[test]
fn a_name_the_list_holds_in_two_spellings_is_one_file_and_rows_of_either_number_are_replaced() {
    let before = field(false);
    let mut bytes = before.clone();
    // Row 0 gets a new name after the last, which is then spelt as the first one is but for its case.
    assert_eq!(
        replace_file(
            false,
            &mut bytes,
            "place0",
            &[0],
            b"house.smod",
            b"xOUSE.SMOD"
        )
        .unwrap(),
        (2, true)
    );
    let at = (bytes.windows(10))
        .position(|w| w == b"xOUSE.SMOD")
        .unwrap();
    bytes[at] = b'H';
    let two = read_wld(&bytes, false).unwrap();
    assert_eq!(
        texts(&two.placements[0].names),
        ["house.smod", "tower.smod", "HOUSE.SMOD"]
    );
    let files: Vec<u32> = two.placements[0].rows.iter().map(|r| r.index).collect();
    assert_eq!(files, [2, 1, 0]);
    // Rows 0 and 2 name the same file by two numbers: both are the file asked for.
    replace_file(
        false,
        &mut bytes,
        "place0",
        &[0, 2],
        b"House.smod",
        b"tower.smod",
    )
    .unwrap();
    let now = read_wld(&bytes, false).unwrap();
    let files: Vec<u32> = now.placements[0].rows.iter().map(|r| r.index).collect();
    assert_eq!(files, [1, 1, 1]);
}

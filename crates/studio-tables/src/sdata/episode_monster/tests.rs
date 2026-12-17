//! Changing a monster table's format over synthetic files: 31 -> 36 gives the colour the game draws
//! without one, 36 -> 31 lists another colour by monster, the round trips byte for byte, Episodes 4, 5 and 6 one body.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::episode::{Change, base_of, change, form, row_of, targets};
use crate::sdata::fields::put_text;
use crate::sdata::monster::{MonsterFile, NEW_COLOUR, TAIL};
use crate::sdata::{Kind, envelope};

/// A Monster.SData body of three monsters (ids 0, 1, 2) whose records are `width` bytes: the 31 numbered from the id,
/// then (36) the colour `colour(id)`.
fn body(width: usize, colour: impl Fn(u8) -> [u8; 5]) -> Vec<u8> {
    let mut out = 3u32.to_le_bytes().to_vec();
    for (id, name) in [&b"Wolf\0"[..], b"Orc\0", b"\0"].into_iter().enumerate() {
        let id = id as u8;
        put_text(&mut out, name);
        out.extend((0..TAIL as u8).map(|b| b.wrapping_mul(3).wrapping_add(id + 1)));
        if width == 36 {
            out.extend_from_slice(&colour(id));
        }
    }
    out
}

fn drawn(_: u8) -> [u8; 5] {
    NEW_COLOUR
}

fn to(source: &[u8], target: &str, sealed: Option<bool>) -> Change {
    let source = [("Monster.SData".to_owned(), source.to_vec())];
    change(Kind::Monster, &source, target, sealed, &[]).unwrap()
}

/// The one file a change made, its body opened.
fn one(change: &Change) -> Vec<u8> {
    assert_eq!(change.outputs.len(), 1);
    assert_eq!(change.outputs[0].name, "Monster.SData");
    envelope::open(&change.outputs[0].bytes).unwrap().to_vec()
}

fn lines(change: &Change) -> Vec<String> {
    change.lost.iter().map(|l| l.line()).collect()
}

#[test]
fn the_targets_are_the_four_episodes_and_episode_8s_binarysdata() {
    let ids: Vec<&str> = targets(Kind::Monster).iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6", "ep8", "ep8-db"]);
    let base = base_of(Kind::Monster, "ep8-db");
    assert_eq!(base.len(), 7);
    assert_eq!(base[0], "DBMonsterData.SData");
    assert_eq!(base[6], "DBMonsterText_USA.SData");
    assert!(base_of(Kind::Monster, "ep8").is_empty());
}

#[test]
fn a_31_byte_table_becomes_36_with_the_colour_1_0_50_0() {
    let source = body(31, drawn);
    let made = to(&source, "ep8", None);
    assert!(made.lost.is_empty(), "{:?}", lines(&made));
    assert!(!made.same);
    // Episode 8's client keeps its Monster.SData in the envelope.
    assert!(envelope::is_enveloped(&made.outputs[0].bytes));
    let file = MonsterFile::parse(&one(&made)).unwrap();
    let was = MonsterFile::parse(&source).unwrap();
    assert_eq!(file.monsters, was.monsters);
    assert_eq!(file.colours, [NEW_COLOUR; 3]);
    assert_eq!(made.filled.len(), 1);
    assert!(made.filled[0].contains("1, 0, 50, 0"), "{:?}", made.filled);
}

#[test]
fn a_36_byte_table_into_31_lists_a_hue_of_7_by_monster() {
    let colour = |id: u8| match id {
        1 => [1, 7, 0, 50, 0],
        2 => [1, 0, 0, 50, 3],
        _ => NEW_COLOUR,
    };
    let source = body(36, colour);
    for target in ["ep4", "ep5", "ep6"] {
        let made = to(&source, target, Some(false));
        let lost = lines(&made);
        assert_eq!(lost.len(), 2, "{lost:?}");
        assert!(lost[0].starts_with("colorhue"), "{lost:?}");
        assert!(lost[0].ends_with(": 1 monster (1)"), "{lost:?}");
        assert!(lost[1].starts_with("colorlight"), "{lost:?}");
        assert!(lost[1].ends_with(": 1 monster (2)"), "{lost:?}");
        assert!(made.filled.is_empty());
        let file = MonsterFile::parse(&one(&made)).unwrap();
        assert!(file.colours.is_empty());
        assert_eq!(file.monsters, MonsterFile::parse(&source).unwrap().monsters);
    }
}

#[test]
fn round_trips_are_byte_for_byte() {
    // 31 -> 36 -> 31.
    let narrow = body(31, drawn);
    let wide = one(&to(&narrow, "ep8", Some(false)));
    let back = to(&wide, "ep6", Some(false));
    assert!(back.lost.is_empty());
    assert!(one(&back) == narrow);
    // 36 -> 31 -> 36, where every colour is the drawn one.
    let wide = body(36, drawn);
    let narrow = one(&to(&wide, "ep4", Some(false)));
    assert!(narrow.len() == wide.len() - 3 * 5);
    let back = to(&narrow, "ep8", Some(false));
    assert!(one(&back) == wide);
}

#[test]
fn episodes_4_5_and_6_are_one_body_and_only_the_envelope_changes() {
    let plain = body(31, drawn);
    let sealed = envelope::seal(&plain).unwrap();
    for (source, target, enveloped) in [
        (&sealed, "ep4", false),
        (&plain, "ep5", true),
        (&plain, "ep6", true),
        (&sealed, "ep6", true),
    ] {
        let made = to(source, target, None);
        assert!(made.same, "{target}");
        assert!(made.lost.is_empty() && made.filled.is_empty(), "{target}");
        assert_eq!(
            envelope::is_enveloped(&made.outputs[0].bytes),
            enveloped,
            "{target}"
        );
        assert!(one(&made) == plain, "{target}");
    }
    // Episode 8's legacy file into Episode 8's: the same body.
    let wide = body(36, |id| [1, id, 1, 40, id]);
    let made = to(&wide, "ep8", Some(false));
    assert!(made.same && made.lost.is_empty());
    assert!(made.outputs[0].bytes == wide);
}

#[test]
fn a_replace_keeps_the_entrys_envelope() {
    let plain = body(31, drawn);
    let made = to(&plain, "ep8", Some(false));
    assert!(!envelope::is_enveloped(&made.outputs[0].bytes));
    let made = to(&plain, "ep4", Some(true));
    assert!(envelope::is_enveloped(&made.outputs[0].bytes));
}

#[test]
fn bytes_after_the_last_record_stay_in_31_and_are_listed_for_36() {
    let mut plain = body(31, drawn);
    plain.extend_from_slice(&[9, 9, 9]);
    let made = to(&plain, "ep6", Some(false));
    assert!(made.lost.is_empty());
    assert!(one(&made) == plain);
    let made = to(&plain, "ep8", Some(false));
    let lost = lines(&made);
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(
        lost[0].starts_with("3 bytes after the last monster"),
        "{lost:?}"
    );
    assert!(one(&made) == one(&to(&body(31, drawn), "ep8", Some(false))));
}

#[test]
fn an_unknown_target_or_a_second_file_is_refused() {
    let source = [("Monster.SData".to_owned(), body(31, drawn))];
    let e = change(Kind::Monster, &source, "ep7", None, &[]).unwrap_err();
    assert!(e.to_string().contains("cannot be changed"), "{e}");
    let two = [source[0].clone(), source[0].clone()];
    let e = change(Kind::Monster, &two, "ep4", None, &[]).unwrap_err();
    assert!(e.to_string().contains("one file"), "{e}");
}

/// The form of a monster table: 31 bytes a record is Episodes 4, 5 and 6's, 36 Episode 8's legacy file; Episode
/// 8's BinarySData has no one row (the client warning and auto-save's hold read it).
#[test]
fn the_form_is_31_or_36_bytes_a_record() {
    let file = |bytes: Vec<u8>| [("Monster.SData".to_owned(), bytes)];
    let narrow = form(Kind::Monster, &file(body(31, drawn))).unwrap();
    assert_eq!((narrow.row, narrow.levels), (Some(31), None));
    assert_eq!(narrow.targets, ["ep4", "ep5", "ep6"]);
    let wide = form(
        Kind::Monster,
        &file(envelope::seal(&body(36, drawn)).unwrap()),
    )
    .unwrap();
    assert_eq!((wide.row, wide.targets), (Some(36), vec!["ep8"]));
    let rows: Vec<Option<usize>> = ["ep4", "ep5", "ep6", "ep8", "ep8-db", "ep9"]
        .iter()
        .map(|t| row_of(Kind::Monster, t))
        .collect();
    assert_eq!(rows, [Some(31), Some(31), Some(31), Some(36), None, None]);
}

/// The record count's high word, which the game does not read, stays in the same form and is listed
/// in another, where the new file has 0 there.
#[test]
fn the_record_counts_high_word_stays_in_its_form_and_is_listed_in_another() {
    let mut source = body(31, drawn);
    source[2] = 1;
    let same = to(&source, "ep6", Some(false));
    assert!(same.same && same.lost.is_empty(), "{:?}", lines(&same));
    assert_eq!(same.outputs[0].bytes, source);
    let wide = to(&source, "ep8", Some(false));
    assert_eq!(lines(&wide).len(), 1, "{:?}", lines(&wide));
    assert!(lines(&wide)[0].starts_with("the high word of the record count, 1 "));
    assert_eq!(wide.outputs[0].bytes[..4], 3u32.to_le_bytes());
}

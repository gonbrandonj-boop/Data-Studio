//! One language of an Episode 8 table beside another ([`Ep8Format::translations`]): what each lacks, counted and
//! listed.

use super::super::ep8_file::Ep8Format;
use super::super::ep8_translations::{Gap, GapRow, LanguageGaps};
use super::more_tables::{ep8, ep8_texts};
use super::*;

fn format(name: &str) -> Ep8Format {
    Ep8Format::of_name(name, CodePage::default()).unwrap().0
}

/// `DBMonsterData.SData` with a monster of each id of `ids`.
fn monsters(ids: &[i64]) -> Vec<u8> {
    let rows: Vec<[i64; 2]> = ids.iter().map(|&id| [id, 100]).collect();
    let rows: Vec<&[i64]> = rows.iter().map(|r| r.as_slice()).collect();
    ep8(&["id", "hp"], &rows)
}

/// Five monsters. English names them all; German has its columns in another order, no row for 3, an empty name for 2,
/// English's own texts for 1, a row no monster has (9), and 0 twice.
fn files() -> [Vec<u8>; 3] {
    let usa = ep8_texts(
        &["id", "name", "other"],
        &[
            (0, &[b"Wolf", b"a"]),
            (1, &[b"Bear", b"b"]),
            (2, &[b"Fox", b""]),
            (3, &[b"Owl", b"d"]),
            (4, &[b"", b""]),
        ],
    );
    let ger = ep8_texts(
        &["id", "other", "name"],
        &[
            (9, &[b"z", b"Niemand"]),
            (0, &[b"a de", b"Wolf de"]),
            (1, &[b"b", b"Bear"]),
            (2, &[b"", b""]),
            (4, &[b"", b""]),
            (0, &[b"later", b"Later"]),
        ],
    );
    [monsters(&[0, 1, 2, 3, 4]), usa, ger]
}

#[test]
fn each_language_is_counted_beside_the_compared_one() {
    let [data, usa, ger] = files();
    let monsters = format("DBMonsterData.SData");
    let found = monsters
        .translations(&data, &usa, &[&ger, &usa])
        .unwrap()
        .unwrap();
    assert_eq!(
        (found.records, found.columns.as_slice()),
        (5, &["name".to_owned(), "other".to_owned()][..])
    );
    // The compared language: only what it lacks, holds unused or twice.
    assert_eq!(
        found.base,
        LanguageGaps {
            rows: 5,
            fine: 5,
            ..LanguageGaps::default()
        }
    );
    // German: no row for 3; an empty name for 2; English's texts for 1; its own for 0; nothing to translate of 4.
    assert_eq!(
        found.others[0],
        LanguageGaps {
            rows: 6,
            missing: 1,
            empty: 1,
            same: 1,
            fine: 2,
            unused: 1,
            doubled: 1,
        }
    );
    // A language beside itself: every row that holds a text is the same, the one without is nothing to translate.
    assert_eq!(
        (
            found.others[1].same,
            found.others[1].fine,
            found.others[1].missing
        ),
        (4, 1, 0)
    );
    let gaps = &found.others[0];
    assert_eq!(
        gaps.missing + gaps.empty + gaps.same + gaps.fine,
        found.records
    );
}

#[test]
fn the_rows_of_a_gap_are_listed_by_key_with_both_languages_texts() {
    let [data, usa, ger] = files();
    let monsters = format("DBMonsterData.SData");
    let rows = |gap, page| {
        monsters
            .translation_rows(&data, (&usa, &ger), gap, page)
            .unwrap()
            .unwrap()
    };
    let text = |texts: &[&str]| texts.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        rows(Gap::Missing, (0, 10)),
        (
            1,
            vec![GapRow {
                key: vec![3],
                base: text(&["Owl", "d"]),
                here: vec![]
            }]
        )
    );
    // Under the compared language's columns, whatever order the language's own file has them in.
    assert_eq!(
        rows(Gap::Same, (0, 10)).1,
        vec![GapRow {
            key: vec![1],
            base: text(&["Bear", "b"]),
            here: text(&["Bear", "b"])
        }]
    );
    assert_eq!(rows(Gap::Empty, (0, 10)).1[0].here, text(&["", ""]));
    // A page past the end is empty, and the count stays whole.
    assert_eq!(rows(Gap::Empty, (5, 10)), (1, vec![]));
    assert_eq!(rows(Gap::Missing, (0, 0)), (1, vec![]));
}

#[test]
fn a_language_the_compared_one_has_no_row_for_is_not_called_untranslated() {
    let data = monsters(&[0, 1]);
    let usa = ep8_texts(&["id", "name"], &[(0, &[b"Wolf"])]);
    let ger = ep8_texts(&["id", "name"], &[(0, &[b"Wolf de"]), (1, &[b"Bear de"])]);
    let found = format("DBMonsterData.SData")
        .translations(&data, &usa, &[&ger])
        .unwrap()
        .unwrap();
    assert_eq!((found.base.missing, found.base.fine), (1, 1));
    assert_eq!(
        (
            found.others[0].fine,
            found.others[0].same,
            found.others[0].empty
        ),
        (2, 0, 0)
    );
}

#[test]
fn tables_without_keyed_texts_and_files_that_do_not_read_are_said() {
    let [data, usa, ger] = files();
    // Quests are matched by their place: there is nothing to compare by key.
    let quests = format("NpcQuest.SData");
    assert_eq!(quests.translations(&data, &usa, &[&ger]).unwrap(), None);
    assert_eq!(
        quests
            .translation_rows(&data, (&usa, &ger), Gap::Missing, (0, 10))
            .unwrap(),
        None
    );
    // A text file cut short is refused, not counted as empty.
    let cut = &ger[..ger.len() - 3];
    assert!(
        format("DBMonsterData.SData")
            .translations(&data, &usa, &[cut])
            .is_err()
    );
}

#[test]
fn of_a_key_listed_twice_the_last_row_is_compared_as_the_table_reads_it() {
    let usa = ep8_texts(&["id", "name"], &[(0, &[b"Wolf"])]);
    // The first row holds English's own name; the last one, which the table shows, is translated.
    let ger = ep8_texts(&["id", "name"], &[(0, &[b"Wolf"]), (0, &[b"Wolf de"])]);
    let monsters_file = monsters(&[0]);
    let found = format("DBMonsterData.SData")
        .translations(&monsters_file, &usa, &[&ger])
        .unwrap()
        .unwrap();
    let german = &found.others[0];
    assert_eq!((german.same, german.fine, german.doubled), (0, 1, 1));
}

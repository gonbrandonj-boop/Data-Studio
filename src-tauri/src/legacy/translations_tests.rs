//! A table's languages compared in an open client ([`super::translations`]): the files as they are now, with what the
//! change list holds, and never written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::ep8_translations::Gap;

use super::changes_tests::kept;
use super::route::tests::entry;
use super::tables_languages_tests::add;
use super::tables_tests::{DATA, ep8_client, opened, replaces};
use super::translations::{report, rows};

#[test]
fn a_tables_languages_are_compared_as_they_are_now_with_what_is_staged() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let at = entry(&state, id, DATA);
    // One monster, named in both languages: English is what the table opens with, so the others are compared with it.
    let found = report(&state, id, at, None).unwrap().unwrap();
    assert_eq!((found.records, found.base.language.as_str()), (1, "USA"));
    assert_eq!(found.others.len(), 1);
    let ger = &found.others[0];
    assert_eq!(
        (
            ger.language.as_str(),
            ger.gaps.fine,
            ger.gaps.same,
            ger.gaps.missing
        ),
        ("GER", 1, 0, 0)
    );
    assert!(
        ger.file.ends_with("DBMonsterText_GER.SData"),
        "{}",
        ger.file
    );

    // A monster added in English gets English's texts in German until someone translates it: staged, not saved, and
    // the comparison already counts it.
    add(&state, id, DATA, "monsters", None, "Bear");
    let found = report(&state, id, at, None).unwrap().unwrap();
    assert_eq!(found.records, 2);
    assert_eq!(
        (found.others[0].gaps.same, found.others[0].gaps.fine),
        (1, 1)
    );
    let page = rows(&state, id, at, ("USA", "GER"), Gap::Same, (0, 10)).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].base[0], "Bear");
    assert_eq!(page.rows[0].here, page.rows[0].base);
    // Any language can be the one the others are compared with, by its file's ending, whatever its case.
    let found = report(&state, id, at, Some("ger")).unwrap().unwrap();
    assert_eq!(
        (
            found.base.language.as_str(),
            found.others[0].language.as_str(),
            found.others[0].gaps.same
        ),
        ("GER", "USA", 1)
    );
    // Looking changed nothing: the change list holds what the add staged and no more.
    let staged = replaces(&kept(&state, id)).len();
    report(&state, id, at, None).unwrap();
    rows(&state, id, at, ("USA", "GER"), Gap::Missing, (0, 10)).unwrap();
    assert_eq!(replaces(&kept(&state, id)).len(), staged);
}

#[test]
fn what_cannot_be_compared_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let at = entry(&state, id, DATA);
    // A language the table has no file in.
    let refused = report(&state, id, at, Some("FRC")).unwrap_err();
    assert!(
        refused.message.contains("no text file in FRC"),
        "{}",
        refused.message
    );
    let refused = rows(&state, id, at, ("USA", "ITA"), Gap::Missing, (0, 10)).unwrap_err();
    assert!(
        refused.message.contains("no such languages now"),
        "{}",
        refused.message
    );
    // The quests' texts are matched by their place; a model list is no table of texts; a text file is not its table.
    for path in [
        r"Npc\NpcQuest.SData",
        r"Monster\Monster.MON",
        r"BinarySData\DBMonsterText_USA.SData",
    ] {
        let none = report(&state, id, entry(&state, id, path), None).unwrap();
        assert!(none.is_none(), "{path}");
    }
    // A page asked for longer than the most is cut to it, not refused.
    assert!(rows(&state, id, at, ("USA", "GER"), Gap::Same, (0, usize::MAX)).is_ok());
}

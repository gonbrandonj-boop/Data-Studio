//! A monster's window: where the values the client's own file lacks come from ([`crate::legacy::monster_ex`]
//! `from_server`), in which order, what is kept, and what is said without one.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use studio_formats::sdata::envelope;
use studio_formats::sdata::monster::{MonsterFile, MonsterRecord, TAIL};
use studio_formats::sdata::monster_ex::{ExRecord, LIST, MonsterExFile};
use studio_formats::tables::Step;

use super::fake_db::{Fixture, drops, fixture_of, mobs, one};
use crate::commands::table_files::open_file;
use crate::commands::tables::with_edit;
use crate::error::CommandResult;
use crate::legacy::monster_ex::{self, FromServer, To, make, number_in};
use crate::legacy::route::tests::state;
use crate::legacy::setup::MonsterSource as Source;
use crate::state::AppState;

/// [`monster_ex::from_server`] with the source `from` chosen just now, where there is one.
pub(super) fn from_server(
    state: &AppState,
    table: u64,
    row: usize,
    from: Option<Source>,
) -> CommandResult<FromServer> {
    monster_ex::from_server(state, table, row, from, true)
}

/// The empty monster 0, then "Wolf", "Bear" and "Fox": level 1, HP 100, AI 1, skill of attack 1 44.
fn list() -> Vec<u8> {
    named(&["", "Wolf", "Bear", "Fox"])
}

fn named(names: &[&str]) -> Vec<u8> {
    let record = |name: &str| {
        let mut tail = [0; TAIL];
        if !name.is_empty() {
            (tail[2], tail[4], tail[5], tail[22]) = (1, 1, 100, 44);
        }
        let name = [name.as_bytes(), b"\0"].concat();
        MonsterRecord { name, tail }
    };
    let file = MonsterFile {
        monsters: names.iter().map(|n| record(n)).collect(),
        colours: Vec::new(),
    };
    envelope::seal(&file.write()).unwrap()
}

/// Monster 1 "Wolf" with HP 250, EXP 60000 and skill 300, whose low byte is 44, and 2 under another name.
fn server_file(dir: &Path) -> PathBuf {
    server_file_of(dir, b"Old Bear")
}

fn server_file_of(dir: &Path, second: &[u8]) -> PathBuf {
    let mut wolf = ExRecord::new(1, b"Wolf");
    for (column, value) in [
        ("level", 1),
        ("hp", 250),
        ("exp", 60_000),
        ("attacktype1", 300),
        ("grade2", 5),
        ("rate2", 70),
    ] {
        assert!(wolf.set(column, value));
    }
    let file = MonsterExFile {
        monsters: vec![wolf, ExRecord::new(2, second)],
        colours: None,
    };
    let path = dir.join("MonsterEx.SData");
    std::fs::write(&path, file.write()).unwrap();
    path
}

fn client() -> Fixture {
    client_of(list())
}

fn client_of(list: Vec<u8>) -> Fixture {
    let tables = vec![mobs(), drops()];
    fixture_of("Monster", "Monster.SData", list, LIST, tables)
}

fn value<'a>(from: &'a FromServer, column: &str) -> Option<&'a str> {
    from.values.get(column)?.as_deref()
}

/// What the client's own `column` is beside: the value there, and whether it is the same.
fn beside<'a>(from: &'a FromServer, column: &str) -> (&'a str, bool) {
    let held = from.held.iter().find(|h| h.grid == column).unwrap();
    (&held.text, held.agrees)
}

#[test]
fn an_open_database_comes_first_and_gives_its_stats_and_nine_places() {
    let _one = one();
    let f = client();
    let of = |row| from_server(&f.state, f.table, row, None).unwrap();
    let wolf = of(1);
    assert_eq!((wolf.sources.len(), wolf.chosen, wolf.mob), (1, Some(0), 1));
    assert!(matches!(wolf.sources[0].source, Source::Database { .. }));
    assert_eq!((&wolf.problem, &wolf.named), (&None, &None));
    assert_eq!(value(&wolf, "exp"), Some("5"));
    assert_eq!(beside(&wolf, "hp"), ("100", true));
    assert_eq!(beside(&wolf, "display_name"), ("Wolf", true));
    assert_eq!(beside(&of(2), "level"), ("3", false));
    assert_eq!(value(&wolf, "defense"), None, "no such column there");
    assert_eq!(
        (value(&wolf, "grade2"), value(&wolf, "rate2")),
        (Some("6"), Some("50"))
    );
    assert_eq!(value(&of(2), "grade9"), Some("0"), "a place without a row");
    // A monster the database lacks is said, with no value taken for 0.
    let fox = of(3);
    assert!(fox.problem.unwrap().contains("MobID 3") && fox.values.is_empty());
    assert!(f.writes().0.is_empty() && f.writes().1.is_empty());

    super::disconnect(&f.state, f.id).unwrap();
    let none = of(1);
    assert_eq!((none.sources.len(), none.chosen), (0, None));
    assert!(none.values.is_empty() && none.problem.is_none());
}

/// A list without the empty monster 0: row 0 is monster 1 in the database as in a file, also for the editor the number
/// opens.
#[test]
fn a_list_without_monster_0_is_counted_from_1_in_both_sources() {
    let _one = one();
    let f = client_of(named(&["Wolf", "Bear", "Fox"]));
    let dir = tempfile::tempdir().unwrap();
    let file = Source::File {
        path: server_file_of(dir.path(), b"Bear"),
    };
    let wolf = from_server(&f.state, f.table, 0, None).unwrap();
    assert!(matches!(wolf.sources[0].source, Source::Database { .. }));
    assert_eq!((wolf.mob, &wolf.named, &wolf.problem), (1, &None, &None));
    assert_eq!(
        (beside(&wolf, "hp"), value(&wolf, "exp")),
        (("100", true), Some("5"))
    );
    let bear = from_server(&f.state, f.table, 1, None).unwrap();
    assert_eq!((bear.mob, value(&bear, "mobname")), (2, Some("Bear")));
    assert!(
        from_server(&f.state, f.table, 2, None)
            .unwrap()
            .problem
            .unwrap()
            .contains("MobID 3")
    );
    let wolf = from_server(&f.state, f.table, 0, Some(file)).unwrap();
    assert_eq!((wolf.mob, value(&wolf, "exp")), (1, Some("60000")));
}

/// How often the numbers and names of all of `Mobs` were read.
fn reads_of_all(f: &Fixture) -> usize {
    let db = f.db.lock().unwrap();
    let all = |s: &str| s.contains("[Mobs]") && s.contains("[MobName]") && !s.contains("WHERE");
    db.sent.iter().filter(|(s, _)| all(s)).count()
}

/// The numbers are matched once per connection and edit of the list, not for every monster.
#[test]
fn the_whole_table_is_read_once_until_the_list_changes() {
    let _one = one();
    let f = client_of(named(&["Wolf", "Bear", "Fox"]));
    let of = |row| from_server(&f.state, f.table, row, None).unwrap().mob;
    assert_eq!((of(0), of(1), of(0)), (1, 2, 1));
    assert_eq!(
        number_in(&f.state, f.table, 0, 1).unwrap(),
        2,
        "for its drops"
    );
    assert_eq!(reads_of_all(&f), 1);
    f.set(0, "hp", "7");
    assert_eq!((of(0), of(1)), (1, 2));
    assert_eq!(reads_of_all(&f), 2);
}

/// A list neither names nor values place: no value of another monster is shown, and the window says why.
#[test]
fn monsters_that_cannot_be_matched_have_no_source() {
    let _one = one();
    let f = client_of(named(&["Wilk", "Niedzwiedz", "Lis"]));
    let dir = tempfile::tempdir().unwrap();
    let file = Source::File {
        path: server_file(dir.path()),
    };
    for from in [None, Some(file)] {
        let wilk = from_server(&f.state, f.table, 0, from).unwrap();
        let why = wilk.problem.unwrap();
        assert!(why.contains("numbers could not be matched with"), "{why}");
        assert!(wilk.values.is_empty() && wilk.held.is_empty() && wilk.row.is_none());
    }
    // Nor are the drops of another monster opened.
    let drops = number_in(&f.state, f.table, 0, 0).unwrap_err().message;
    assert!(
        drops.contains("numbers could not be matched with"),
        "{drops}"
    );
}

/// A NULL of the database is said to be nothing there, and -1 is not the byte 255.
#[test]
fn a_null_and_a_number_below_0_do_not_agree() {
    let _one = one();
    let f = client();
    f.db.lock().unwrap().tables[0].rows[0][4] = None;
    let wolf = from_server(&f.state, f.table, 1, None).unwrap();
    assert_eq!(
        (value(&wolf, "hp"), beside(&wolf, "hp")),
        (None, ("", false))
    );
    f.set(1, "hp", "0");
    let wolf = from_server(&f.state, f.table, 1, None).unwrap();
    assert_eq!(beside(&wolf, "hp"), ("", false));
}

/// The open table is the chosen file however its path is written: the studio keeps it with Windows' `\\?\` prefix.
#[cfg(windows)]
#[test]
fn an_open_file_is_the_chosen_one_whatever_its_path_looks_like() {
    let _one = one();
    let f = client();
    let dir = tempfile::tempdir().unwrap();
    let path = server_file(dir.path());
    let open = open_file(&f.state, &path).unwrap().table_id;
    let kept = f.state.tables()[&open]
        .file
        .as_ref()
        .unwrap()
        .data
        .path
        .clone();
    assert!(
        kept.to_string_lossy().starts_with(r"\\?\"),
        "{}",
        kept.display()
    );
    let exp = [
        Step::Field(LIST.into()),
        Step::Index(0),
        Step::Field("exp".into()),
    ];
    with_edit(&f.state, open, |doc| Ok(doc.session.set(&exp, "7")?)).unwrap();
    let upper = PathBuf::from(path.to_string_lossy().to_uppercase());
    for path in [path, kept, upper] {
        let chosen = Source::File { path: path.clone() };
        let wolf = from_server(&f.state, f.table, 1, Some(chosen)).unwrap();
        assert_eq!(value(&wolf, "exp"), Some("7"), "{}", path.display());
        assert_eq!(wolf.sources.len(), 2, "{:?}", wolf.sources);
    }
}

#[test]
fn a_chosen_file_is_kept_with_the_client_and_its_open_table_counts() {
    let _one = one();
    let f = client();
    let dir = tempfile::tempdir().unwrap();
    let path = server_file(dir.path());
    let chosen = Source::File { path: path.clone() };
    let of = |row, from| from_server(&f.state, f.table, row, from).unwrap();
    let wolf = of(1, Some(chosen.clone()));
    assert_eq!(wolf.sources[wolf.chosen.unwrap()].source, chosen);
    assert_eq!(value(&wolf, "exp"), Some("60000"));
    assert_eq!((value(&wolf, "rate2"), wolf.row), (Some("70"), Some(0)));
    assert_eq!(beside(&wolf, "hp"), ("250", false));
    assert_eq!(beside(&wolf, "level"), ("1", true));
    assert_eq!(beside(&wolf, "attacktype1"), ("300", true), "its low byte");

    // A source asked for again, as the window does for the next monster, is not kept in place of it.
    let beside = tempfile::tempdir().unwrap();
    let asked = Source::File {
        path: server_file(beside.path()),
    };
    let other = monster_ex::from_server(&f.state, f.table, 1, Some(asked.clone()), false).unwrap();
    assert_eq!(other.sources[other.chosen.unwrap()].source, asked);

    // Kept, and the name that is another is told.
    let bear = of(2, None);
    assert_eq!(bear.sources[bear.chosen.unwrap()].source, chosen);
    assert_eq!(bear.named.as_deref(), Some("Old Bear"));
    assert!(of(3, None).problem.unwrap().contains("no monster 3"));

    // Open in the studio, with a value typed in it that is not saved.
    let open = open_file(&f.state, &path).unwrap().table_id;
    let exp = [
        Step::Field(LIST.into()),
        Step::Index(0),
        Step::Field("exp".into()),
    ];
    with_edit(&f.state, open, |doc| Ok(doc.session.set(&exp, "7")?)).unwrap();
    let wolf = of(1, None);
    assert_eq!((value(&wolf, "exp"), wolf.sources.len()), (Some("7"), 2));
    f.state.tables().remove(&open);

    // A file too large for a monsters' is refused before it is read.
    let large = std::fs::File::create(&path).unwrap();
    large.set_len((64 << 20) + 1).unwrap();
    drop(large);
    let why = of(1, None).problem.unwrap();
    assert!(why.contains("larger than 64 MB"), "{why}");

    // Gone: said, and the first there is stands in.
    std::fs::remove_file(&path).unwrap();
    let wolf = of(1, None);
    assert!(wolf.waits.unwrap().contains("MonsterEx.SData is not there"));
    assert_eq!((wolf.chosen, wolf.sources.len()), (Some(0), 1));
}

#[test]
fn a_file_the_client_is_given_counts_before_it_is_saved() {
    let _one = one();
    let f = client();
    make(&f.state, f.table, 0, &To::Client { replace: false }, None).unwrap();
    super::disconnect(&f.state, f.id).unwrap();
    let wolf = from_server(&f.state, f.table, 1, None).unwrap();
    assert_eq!(wolf.sources.len(), 1, "{:?}", wolf.sources);
    assert!(wolf.sources[0].label.ends_with(r"Monster\MonsterEx.SData"));
    assert_eq!((value(&wolf, "exp"), wolf.entry), (Some("5"), None));
}

#[test]
fn a_list_opened_from_the_disk_takes_the_file_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let path = dir.path().join("Monster.SData");
    std::fs::write(&path, list()).unwrap();
    let table = open_file(&state, &path).unwrap().table_id;
    assert_eq!(from_server(&state, table, 1, None).unwrap().chosen, None);
    server_file(dir.path());
    let wolf = from_server(&state, table, 1, None).unwrap();
    assert_eq!((wolf.sources.len(), value(&wolf, "hp")), (1, Some("250")));
}

/// Two real pairs, read in place: every monster of the list has its values in the file beside it.
#[test]
fn both_sample_pairs_show_every_monster() {
    let Some(samples) = std::env::var_os("STUDIO_MONSTER_EX").map(PathBuf::from) else {
        return println!("STUDIO_MONSTER_EX is not set: the sample pairs are skipped");
    };
    for (list, server) in [
        ("Monster - edited ep5.SData", "MonsterEx - ep5.sdata"),
        ("DBMonsterData.SData", "DBMonsterDataEx.sdata"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let path = dir.path().join("Monster.SData");
        std::fs::copy(samples.join(list), &path).unwrap();
        std::fs::copy(samples.join(server), dir.path().join("monsterEx.SData")).unwrap();
        let table = open_file(&state, &path).unwrap().table_id;
        let (mut read, mut named, mut differ, mut drops, mut exp) = (0, 0, 0, 0, 0);
        let mut slowest = Duration::ZERO;
        for row in (1..5000).step_by(50) {
            let start = Instant::now();
            let from = from_server(&state, table, row, None).unwrap();
            slowest = slowest.max(start.elapsed());
            assert_eq!(from.problem, None, "{list} row {row}");
            read += 1;
            named += usize::from(from.named.is_some());
            differ += from.held.iter().filter(|h| !h.agrees).count();
            drops += usize::from((1..=9).any(|p| value(&from, &format!("grade{p}")) != Some("0")));
            exp += usize::from(value(&from, "exp") != Some("0"));
        }
        println!(
            "{list} with {server}: {read} monsters read, {named} under another name, {differ} values differ, {drops} \
             with drops, {exp} with EXP; the slowest took {slowest:?}"
        );
        assert_eq!((named, differ), (0, 0));
        assert!(drops > 0 && exp > 0);
    }
}

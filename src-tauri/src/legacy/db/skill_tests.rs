//! The damage and heal of a skill level on the fake database ([`super::fake_db`]; `sqlite_tests` has a real one): the
//! one row of its SkillID and SkillLevel, only the changed columns written, through the monster editor's save (the plan's
//! token, Writing on, one transaction, the row read back, a difference rolled back, the script kept).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::fake_db::{Fixture, Table, drops, ep5_items, fixture_of, items, mobs, one};
use super::skill::{self, Change};
use super::{READ_ONLY, Txn};
use crate::legacy::setup::Engine;

/// Skill 7 at levels 1 and 2 and as a monster's (level 100), whose heal is NULL; skill 8 twice at level 100.
fn skills() -> Table {
    let mut table = Table::new(
        "Skills",
        &[
            ("RowID", "int"),
            ("SkillID", "smallint"),
            ("SkillLevel", "tinyint"),
            ("SkillName", "varchar"),
            ("SP", "smallint"),
            ("DamageType", "tinyint"),
            ("DamageHP", "smallint"),
            ("TimeDamageHP", "smallint"),
            ("HealHP1", "smallint"),
        ],
        &[
            &["1", "7", "1", "Bite", "5", "1", "10", "0", "0"],
            &["2", "7", "2", "Bite", "6", "1", "20", "0", "0"],
            &["3", "7", "100", "Wolf bite", "0", "1", "300", "4", "0"],
            &["4", "8", "100", "Twice", "0", "1", "1", "0", "0"],
            &["5", "8", "100", "Twice", "0", "1", "2", "0", "0"],
        ],
    );
    table.rows[2][8] = None;
    table
}

fn old_client() -> Fixture {
    fixture_of(
        "Item",
        "Item.SData",
        ep5_items(),
        "items",
        vec![items(), mobs(), drops(), skills()],
    )
}

fn change(column: &str, value: &str) -> Change {
    Change {
        column: column.into(),
        value: value.into(),
    }
}

fn damage(f: &Fixture, row: usize) -> Option<String> {
    f.db.lock().unwrap().table("Skills").rows[row][6].clone()
}

#[test]
fn a_skill_level_shows_its_damage_and_heal_alone() {
    let _one = one();
    let f = old_client();
    let shown = skill::skill(&f.state, f.id, 0, 7, 100).unwrap();
    assert_eq!(
        (shown.skill, shown.level, shown.name.as_deref()),
        (7, 100, Some("Wolf bite"))
    );
    let names: Vec<&str> = shown.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["DamageHP", "TimeDamageHP", "HealHP1"],
        "no DamageType"
    );
    let values: Vec<Option<&str>> = shown.values.iter().map(Option::as_deref).collect();
    assert_eq!(values, [Some("300"), Some("4"), None]);
    for (id, level, words) in [
        (7, 3, "0 rows of Skills have SkillID 7 and SkillLevel 3"),
        (8, 100, "2 rows of Skills have SkillID 8 and SkillLevel 100"),
    ] {
        let refused = skill::skill(&f.state, f.id, 0, id, level).unwrap_err();
        assert!(refused.message.contains(words), "{}", refused.message);
    }
}

#[test]
fn a_skill_change_that_cannot_be_written_is_refused_before_the_plan() {
    let _one = one();
    let f = old_client();
    for (changes, words) in [
        (
            vec![change("DamageHP", "40000")],
            "40000 is outside -32768 to 32767",
        ),
        (vec![change("DamageHP", "lots")], "not a whole number"),
        (
            vec![change("SP", "1")],
            "SP is neither damage nor heal of Skills",
        ),
        (vec![change("SkillLevel", "1")], "neither damage nor heal"),
        (
            vec![change("DamageType", "2")],
            "DamageType is neither damage nor heal of Skills",
        ),
        (vec![change("DamageX", "1")], "has no column DamageX"),
        (
            vec![change("DamageHP", "1"), change("damagehp", "2")],
            "changed twice",
        ),
        (Vec::new(), "Change a value first"),
    ] {
        let refused = skill::plan(&f.state, f.id, 0, (7, 100), &changes, None).unwrap_err();
        assert!(refused.message.contains(words), "{}", refused.message);
    }
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));
}

#[test]
fn only_the_changed_columns_of_the_one_level_are_written() {
    let _one = one();
    let f = old_client();
    let changes = [change("DamageHP", "350"), change("HealHP1", "25")];
    let plan = skill::plan(&f.state, f.id, 0, (7, 100), &changes, None).unwrap();
    assert_eq!(
        plan.statements,
        [
            "UPDATE [dbo].[Skills] SET [DamageHP] = @P1, [HealHP1] = @P2 WHERE [SkillID] = @P3 AND [SkillLevel] = @P4 \
             AND CAST([DamageHP] AS nvarchar(max)) = @P5 AND [HealHP1] IS NULL   -- @P1 = 350, @P2 = 25, @P3 = 7, @P4 \
             = 100, @P5 = N'300'"
        ]
    );
    let other = |d| skill::plan(&f.state, f.id, 0, (7, 100), &changes, Some(d)).unwrap();
    assert_eq!(
        other(Engine::Postgres).statements,
        [
            "UPDATE \"ps_gamedefs\".\"skills\" SET \"damagehp\" = $1, \"healhp1\" = $2 WHERE \"skillid\" = $3 AND \
             \"skilllevel\" = $4 AND \"damagehp\"::text = $5::text AND \"healhp1\" IS NULL   -- $1 = 350, $2 = 25, $3 = 7, $4 = 100, $5 = '300'"
        ]
    );
    let refused = skill::save(&f.state, f.id, 0, (7, 100), &changes, &plan.token).unwrap_err();
    assert_eq!((refused.code, &*refused.message), ("read_only", READ_ONLY));

    f.writing(true);
    f.db.lock().unwrap().trigger = Some(("DamageHP", "349"));
    let refused = skill::save(&f.state, f.id, 0, (7, 100), &changes, &plan.token).unwrap_err();
    assert!(
        (refused.message).contains("DamageHP holds 349 where 350 was written"),
        "{}",
        refused.message
    );
    assert_eq!(damage(&f, 2).as_deref(), Some("300"), "rolled back");
    assert!(f.scripts().is_empty());

    f.db.lock().unwrap().trigger = None;
    let saved = skill::save(&f.state, f.id, 0, (7, 100), &changes, &plan.token).unwrap();
    assert_eq!((saved.rows, saved.staged), (1, false));
    assert!(saved.script.unwrap().starts_with(f.work().join("database")));
    assert_eq!(f.writes().1[2..], [Txn::Begin, Txn::Commit]);
    assert_eq!(damage(&f, 2).as_deref(), Some("350"));
    let db = f.db.lock().unwrap();
    let mut wanted = skills().rows;
    (wanted[2][6], wanted[2][8]) = (Some("350".into()), Some("25".into()));
    assert_eq!(db.table("Skills").rows, wanted, "nothing else changed");
}

#[test]
fn a_skill_level_changed_meanwhile_is_refused() {
    let _one = one();
    let f = old_client();
    f.writing(true);
    let changes = [change("DamageHP", "350")];
    let plan = skill::plan(&f.state, f.id, 0, (7, 100), &changes, None).unwrap();
    // Another writer's commit after the check, before this save's UPDATE: it matches no row.
    f.db.lock().unwrap().at_begin = Some(("Skills", 2, "DamageHP", "310"));
    let save = || skill::save(&f.state, f.id, 0, (7, 100), &changes, &plan.token);
    let refused = save().unwrap_err().message;
    assert!(refused.contains("changed 0 rows"), "{refused}");
    // And one before the check: the plan shown is no longer what the save would send.
    let stale = save().unwrap_err().message;
    assert!(
        stale.contains("changed since this save was shown"),
        "{stale}"
    );
    assert!(f.scripts().is_empty());
}

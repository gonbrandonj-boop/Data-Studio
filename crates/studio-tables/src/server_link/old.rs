//! An old client's table beside its old server's database: the studio's own pairing ([`Link::of`]) and the numbers
//! such a client's monster and skill files hold too (HP, attacks, damage, heal), which the studio's own tables have
//! no place for.

use std::borrow::Cow;

use serde::Serialize;

use super::{Column, Link, RECORD, Rows, SEPARATOR, SKILL_OWN, SKILL_RENAMES, record_columns};
use crate::error::Result;
use crate::fb::{Schema, Table};
use crate::sdata::ep8_tables::{monster_fields, skill_fields};
use crate::sdata::fields::Slot;
use crate::sdata::monster_ex::{Known, TOLD_BY, client_rows, first_number};
use crate::sdata::{monster, skill};
use crate::server_tables::{MOBS, SKILLS};
use crate::tables::text::CodePage;
use crate::tables::{Step, TableDocument};

/// The database's names of these numbers where they differ from the file's (`RENAMES` of `v68_gamedefs.py`).
const MOB_RENAMES: &[(&str, &str)] = &[("questitem", "QuestItemID")];
const DAMAGE_RENAMES: &[(&str, &str)] = &[
    ("damage1", "DamageHP"),
    ("damage2", "DamageSP"),
    ("damage3", "DamageMP"),
    ("timedamage1", "TimeDamageHP"),
    ("timedamage2", "TimeDamageSP"),
    ("timedamage3", "TimeDamageMP"),
    ("adddamage1", "AddDamageHP"),
    ("adddamage2", "AddDamageSP"),
    ("adddamage3", "AddDamageMP"),
    ("heal1", "HealHP"),
    ("heal2", "HealSP"),
    ("heal3", "HealMP"),
    ("timeheal1", "TimeHealHP"),
    ("timeheal2", "TimeHealSP"),
    ("timeheal3", "TimeHealMP"),
];

/// A grid cell beside the database: the same there, or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beside {
    /// The grid's column.
    pub column: &'static str,
    pub agrees: bool,
    /// The database's value, when it is not the cell's.
    pub text: Option<String>,
    /// `text` can be typed into the cell.
    pub whole: bool,
}

/// A value the database has for a row, with where the client's row holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub grid: Cow<'static, str>,
    /// Its place in a list column (`jobs`, a product's `items`).
    pub part: Option<usize>,
    /// Its first byte in an item's record, and how many.
    pub at: Option<(usize, usize)>,
    /// The database's value.
    pub text: String,
    pub agrees: bool,
    /// The file holds only the low byte of `text`.
    pub low: bool,
}

/// Whether a value says the same on both sides; `low`: the client holds only the low byte of the database's. A NULL is an
/// empty text, and agrees with no number.
pub fn agrees(low: bool, client: &str, database: &str) -> bool {
    client == database
        || low && (database.parse::<u32>()).is_ok_and(|n| (n & 0xFF).to_string() == client)
}

impl Link {
    /// [`Self::of`] for an old client's own table, with the numbers of [`monster::SERVER_SLOTS`] and
    /// [`skill::SERVER_SLOTS`].
    pub fn of_old_client(schema: &[u8; 4]) -> Option<Self> {
        let mut link = Self::of(schema)?;
        let joined = |slots: &[&[(&'static str, Slot)]]| slots.concat();
        if link.table == &MOBS {
            link.more = monster::SERVER_SLOTS;
            link.columns = record_columns(
                ("MobName", "display_name"),
                monster_fields(),
                &joined(&[monster::SLOTS, link.more]),
                MOB_RENAMES,
            );
        } else if link.table == &SKILLS {
            link.more = skill::SERVER_SLOTS;
            let fields = skill_fields().into_iter();
            link.columns = record_columns(
                ("SkillName", "name"),
                fields
                    .filter(|f| !SKILL_OWN.contains(&f.0.as_str()))
                    .collect(),
                &joined(&[skill::SLOTS, link.more]),
                &[SKILL_RENAMES, DAMAGE_RENAMES].concat(),
            );
        }
        Some(link)
    }

    /// Whether the client's file holds one byte of a number the database keeps in more (a monster's skill of attack 1).
    pub fn low(&self, column: &Column) -> bool {
        let one =
            |s: &(&str, Slot)| s.0 == column.grid && matches!(s.1, Slot::Int { width: 1, .. });
        self.more.iter().any(one) && self.whole.iter().all(|w| w != column.grid)
    }

    /// Whether a value says the same on both sides.
    pub fn agrees(&self, column: &Column, client: &str, database: &str) -> bool {
        agrees(self.low(column), client, database)
    }

    /// The number the first row of an old client's list has in the database: 1 in a monster list without the empty
    /// monster 0, else 0; `None` when nothing proves which ([`first_number`]): no row is paired then.
    pub fn first_row(&self, doc: &TableDocument, database: &Rows) -> Result<Option<usize>> {
        if self.table != &MOBS {
            return Ok(Some(0));
        }
        let told = TOLD_BY.map(|(server, _)| {
            let mut columns = self.columns.iter();
            columns.position(|c| c.server.eq_ignore_ascii_case(server))
        });
        let known = (database.rows.iter()).filter_map(|(key, row)| {
            let values: Vec<&str> = row.split(SEPARATOR).collect();
            Some(Known {
                id: key.parse().ok()?,
                name: values.first()?.as_bytes(),
                told: told.map(|at| values.get(at?)?.parse().ok()),
            })
        });
        let known: Vec<Known> = known.collect();
        Ok(first_number(&known, &client_rows(doc)?))
    }

    /// Both sides of the row `row`, numbered `place` from [`Self::first_row`]; `None`: the database has no such row.
    fn both<'a>(
        &self,
        schema: &Schema,
        place: usize,
        row: &Table,
        page: CodePage,
        database: &'a Rows,
    ) -> Option<(Vec<String>, Vec<&'a str>)> {
        let (key, client) = self.values(schema, place, row, page).ok()?;
        let theirs: Vec<&str> = database.row(&key)?.split(SEPARATOR).collect();
        (theirs.len() == client.len()).then_some((client, theirs))
    }

    /// The cells of a client row beside the database's. `has`: which of [`Link::columns`] the database has; a cell with
    /// a part it lacks is never said to agree.
    pub fn beside(
        &self,
        schema: &Schema,
        place: usize,
        row: &Table,
        page: CodePage,
        database: &Rows,
        has: &[bool],
    ) -> Vec<Beside> {
        let Some((client, theirs)) = self.both(schema, place, row, page, database) else {
            return Vec::new();
        };
        let mut out: Vec<Beside> = Vec::new();
        for column in &self.columns {
            if out.iter().any(|b| b.column == column.grid) {
                continue;
            }
            let same: Vec<usize> = (0..self.columns.len())
                .filter(|&k| self.columns[k].grid == column.grid)
                .collect();
            let held: Vec<usize> = same.iter().copied().filter(|&k| has[k]).collect();
            let differ: Vec<usize> = (held.iter().copied())
                .filter(|&k| !self.agrees(&self.columns[k], &client[k], theirs[k]))
                .collect();
            let all = held.len() == same.len();
            if differ.is_empty() && !all {
                continue;
            }
            let parts = !all || [RECORD, "items"].contains(&column.grid);
            let text = if parts {
                let named = differ
                    .iter()
                    .map(|&k| format!("{} {}", self.columns[k].server, theirs[k]));
                named.collect::<Vec<_>>().join(", ")
            } else {
                let all = same.iter().map(|&k| theirs[k]);
                all.collect::<Vec<_>>().join(" ")
            };
            let exact = same.iter().all(|&k| client[k] == theirs[k]);
            out.push(Beside {
                column: column.grid,
                agrees: differ.is_empty(),
                text: (!exact && !text.is_empty() || !differ.is_empty()).then_some(text),
                whole: !parts && !self.low(column),
            });
        }
        out
    }

    /// What the database has for a client row, value by value.
    pub fn held(
        &self,
        schema: &Schema,
        place: usize,
        row: &Table,
        page: CodePage,
        database: &Rows,
        has: &[bool],
    ) -> Vec<Held> {
        let Some((client, theirs)) = self.both(schema, place, row, page, database) else {
            return Vec::new();
        };
        let columns = self.columns.iter().enumerate().filter(|(k, _)| has[*k]);
        columns
            .map(|(k, c)| {
                let same = || self.columns.iter().filter(|o| o.grid == c.grid);
                let part = same().count() > 1 && c.grid != RECORD;
                let before = self.columns[..k].iter().filter(|o| o.grid == c.grid);
                Held {
                    grid: c.grid.into(),
                    part: part.then(|| before.count()),
                    at: c.at,
                    text: theirs[k].to_owned(),
                    agrees: self.agrees(c, &client[k], theirs[k]),
                    low: self.low(c),
                }
            })
            .collect()
    }

    /// The values of the client's rows that differ, and the rows the database lacks.
    pub fn tally(&self, client: &Rows, database: &Rows, has: &[bool]) -> (usize, usize) {
        let (mut differ, mut missing) = (0, 0);
        for (key, ours) in &client.rows {
            let Some(theirs) = database.row(key) else {
                missing += 1;
                continue;
            };
            if **ours == *theirs {
                continue;
            }
            let both = ours.split(SEPARATOR).zip(theirs.split(SEPARATOR));
            differ += (self.columns.iter().zip(has).zip(both))
                .filter(|((column, has), (a, b))| **has && !self.agrees(column, a, b))
                .count();
        }
        (differ, missing)
    }

    /// Whether only the first row at `path` counts (an NPC skill's levels).
    pub fn first_only(&self, path: &[Step]) -> bool {
        matches!(path, [Step::Field(name), _, _] if name != self.list)
    }
}

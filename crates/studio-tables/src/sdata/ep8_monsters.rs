//! Episode 8's monsters with every column of their `DBMonsterData.SData`: the legacy list the studio opens of that file
//! holds 31 bytes of each (`ep8_tables.rs` `monsters`), and the file also has what else a server keeps in `Mobs` and
//! `MobItems`. Read only. A column goes by its name in the server's tables where it is one of theirs, `grade<n>` and
//! `rate<n>` being drop place n as in a monsterEx.SData; any other keeps its own name, as its meaning is not known.

use std::collections::{HashMap, HashSet};

use super::ep8::{Data, Held, texts_of};
use super::ep8_tables;
use super::fields::cut;
use super::monster::COLOUR_SLOTS;
use super::monster_ex::{CLIENT, COLUMNS, Known, TOLD_BY};
use crate::error::{FormatError, Result};
use crate::tables::text::CodePage;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod real_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(super) mod tests;

/// The most drop places read as such: the files have 9 and 24.
const MOST_PLACES: usize = 99;

pub struct Ep8Monsters {
    /// The server's name of each column ([`server_column`]), in the file's order.
    columns: Vec<String>,
    rows: Vec<Vec<i64>>,
    /// The row of each id: the last one counts, as in the game.
    by_id: HashMap<i64, usize>,
    id: usize,
    names: HashMap<i64, Vec<u8>>,
}

/// The number at the end of `name` after `word`: a drop place's, a condition's.
fn numbered(name: &str, word: &str) -> Option<usize> {
    let digits = name.strip_prefix(word)?;
    let n = digits.parse().ok()?;
    ((1..=MOST_PLACES).contains(&n) && n.to_string() == digits).then_some(n)
}

/// The server's name of the file's column `name`, in lower case.
fn server_column(name: &str) -> String {
    if name == "questitem" || name == "questitem1" {
        return "questitemid".to_owned();
    }
    let words = [
        ("itemdroprate", "rate"),
        ("item", "grade"),
        ("state", "resiststate"),
        ("skill", "resistskill"),
    ];
    let named = words
        .iter()
        .find_map(|(theirs, ours)| Some(format!("{ours}{}", numbered(name, theirs)?)));
    named.unwrap_or_else(|| name.to_owned())
}

/// The name each of the file's columns `own` goes by ([`server_column`]), each once: the script and the window take a
/// column by its name. One the file itself calls so comes before one that is only the same by its meaning; of two of one
/// name the first has it, and the other its own with its number in the file.
pub(super) fn names_of(own: &[String]) -> Vec<String> {
    let own: Vec<String> = own.iter().map(|c| c.to_ascii_lowercase()).collect();
    let mut taken: HashSet<String> = own.iter().cloned().collect();
    let mut seen = HashSet::new();
    let name = |(at, own): (usize, &String)| {
        let server = server_column(own);
        // `questitem1` beside a `questitem` is a column of its own.
        let other = own == "questitem1" && taken.contains("questitem");
        if !other && server != *own && taken.insert(server.clone()) {
            return server;
        }
        let mut name = own.clone();
        while !seen.insert(name.clone()) {
            name = format!("{name} (column {})", at + 1);
        }
        name
    };
    own.iter().enumerate().map(name).collect()
}

/// Those of `columns`, by [`names_of`]'s names, that are neither the server's nor the client's list's.
pub fn others(columns: &[String]) -> impl Iterator<Item = &str> {
    columns.iter().map(String::as_str).filter(|c| {
        // The list's name of the server's `questitemid`.
        !["id", "questitem"].contains(c)
            && !COLUMNS.iter().any(|(known, ..)| known == c)
            && !CLIENT.iter().any(|(known, _)| known == c)
            && !COLOUR_SLOTS.iter().any(|(known, _)| known == c)
            && numbered(c, "grade").is_none()
            && numbered(c, "rate").is_none()
    })
}

impl Ep8Monsters {
    /// Whether the file `name` is an Episode 8 client's monsters by its name, and not its texts.
    pub fn is_named(name: &str) -> bool {
        let word = name.split(|c: char| !c.is_ascii_alphanumeric()).next();
        word.is_some_and(|w| w.eq_ignore_ascii_case("DBMonsterData"))
    }

    /// Reads the data file `data` and, for the names, one language's text file.
    pub fn read(data: &[u8], texts: Option<&[u8]>) -> Result<Self> {
        let file = Held::read("DBMonsterData.SData".to_owned(), data);
        let data = Data::parse(&file.body).map_err(|e| {
            FormatError::invalid(format!("it is not Episode 8's DBMonsterData.SData ({e})"))
        })?;
        let columns = names_of(&data.columns);
        let id = (columns.iter().position(|c| c == "id"))
            .ok_or_else(|| FormatError::invalid("DBMonsterData.SData has no id"))?;
        let rows: Vec<Vec<i64>> = data.rows.into_iter().map(|r| r.cells).collect();
        let by_id = rows.iter().enumerate().map(|(i, r)| (r[id], i)).collect();
        let names = match texts {
            None => HashMap::new(),
            Some(texts) => {
                let file = Held::read("DBMonsterText.SData".to_owned(), texts);
                let rows = texts_of(&file, &ep8_tables::monsters())?.into_iter();
                rows.filter_map(|(key, texts)| {
                    Some((*key.first()?, texts.into_iter().next().unwrap_or_default()))
                })
                .collect()
            }
        };
        Ok(Self {
            columns,
            rows,
            by_id,
            id,
            names,
        })
    }

    /// The ids of the monsters, each once, in the file's order.
    pub fn ids(&self) -> impl Iterator<Item = i64> + '_ {
        let rows = self.rows.iter().enumerate();
        rows.filter(|(i, r)| self.by_id.get(&r[self.id]) == Some(i))
            .map(|(_, r)| r[self.id])
    }

    /// The rows an id listed again takes the place of.
    pub fn earlier(&self) -> usize {
        self.rows.len() - self.by_id.len()
    }

    /// The values of monster `id` by the server's columns and the file's own ones.
    pub fn values(&self, id: i64) -> Option<impl Iterator<Item = (&str, i64)>> {
        let row = self.row(id)?;
        Some(
            self.columns
                .iter()
                .map(String::as_str)
                .zip(row.iter().copied()),
        )
    }

    /// The place of the server's column `column` in [`Self::row`]; `None` where the file has none.
    pub(super) fn at(&self, column: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == column)
    }

    /// The cells of monster `id`.
    pub(super) fn row(&self, id: i64) -> Option<&[i64]> {
        Some(&self.rows[*self.by_id.get(&id)?])
    }

    /// The names the text file has, read in `page`.
    pub fn names(&self, page: CodePage) -> HashMap<i64, String> {
        let read = |(id, name): (&i64, &Vec<u8>)| (*id, page.decode_lossy(cut(name)));
        self.names.iter().map(read).collect()
    }

    /// How many drop places the file has columns for: 9, or 24 in the Chinese one.
    pub fn places(&self) -> usize {
        let places = self.columns.iter().filter_map(|c| numbered(c, "grade"));
        places.max().unwrap_or(0)
    }

    /// The columns that are neither the server's nor the client's list's.
    pub fn others(&self) -> impl Iterator<Item = &str> {
        others(&self.columns)
    }

    /// What an old client's list is matched by ([`super::monster_ex::first_number`]), with the names of [`Self::names`].
    pub fn known<'a>(&self, names: &'a HashMap<i64, String>) -> Vec<Known<'a>> {
        let told = TOLD_BY.map(|(column, _)| self.at(column));
        let known = |id: i64| {
            let row = self.row(id)?;
            Some(Known {
                id: u32::try_from(id).ok()?,
                name: names.get(&id).map_or(&[], |n| n.as_bytes()),
                told: told.map(|at| at.map(|at| row[at])),
            })
        };
        self.ids().filter_map(known).collect()
    }
}

//! The client's items, item mall, monsters and skills beside the server's: which server column each client value is, and what an edit of
//! the client's table changes on the server.
//!
//! Both sides hold the same source columns: the server's CSVs are filled from the Episode 8
//! data files (`RENAMES`, `products`), and the client reads the same columns from them ([`crate::sdata`]). So the
//! server's side of an edit is worked out here and never typed twice.

mod old;

pub use old::{Beside, Held, agrees};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};
use crate::sdata::cash;
use crate::sdata::ep8_tables::{item_fields, monster_fields, skill_fields};
use crate::sdata::fields::{
    Slot, bytes_of, int_of, read_int, signed_of, store, structs_of, tables_of,
};
use crate::sdata::item::EP64_SLOTS;
use crate::sdata::{monster, skill};
use crate::server_quests::{self, QUESTS};
use crate::server_tables::{Csv, ITEMS, MOBS, PRODUCTS, SKILLS, ServerTable};
use crate::tables::item_record::{RECORD, STATS};
use crate::tables::text::{CodePage, show_codepage, show_utf8};
use crate::tables::{Step, TableDocument};

/// `RENAMES['Items']` of `v68_gamedefs.py`; every other column has the same name on both sides.
const ITEM_RENAMES: &[(&str, &str)] = &[
    ("level", "Reqlevel"),
    ("str", "ReqStr"),
    ("dex", "ReqDex"),
    ("rec", "ReqRec"),
    ("int", "ReqInt"),
    ("wis", "ReqWis"),
    ("luc", "Reqluc"),
    ("vg", "ReqVg"),
    ("og", "ReqOg"),
    ("ig", "ReqIg"),
];
const CAST_TIME: &str = "casttime";

/// `RENAMES['Skills']`.
const SKILL_RENAMES: &[(&str, &str)] = &[
    ("level", "ReqLevel"),
    ("point", "SkillPoint"),
    ("prevskill", "PrevSkillID"),
    ("attribtype", "AttrType"),
];
/// Not linked: the level's own number, and a value the client cuts to a byte (the server's reach 900).
const SKILL_OWN: &[&str] = &["skilllevel", "weaponvalue"];
const LEVELS: &str = "levels";
const NPC_SKILLS: &str = "npc_skills";

/// Between the values of a row.
const SEPARATOR: char = '\u{1f}';

/// A client value the server has too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The server's name of it.
    pub server: String,
    /// The grid's column that holds it.
    pub grid: &'static str,
    /// Its place in the record, for a number.
    pub(crate) at: Option<(usize, usize)>,
}

/// A client table that has a server table.
#[derive(Debug)]
pub struct Link {
    pub table: &'static ServerTable,
    /// The list of the client's rows.
    pub list: &'static str,
    pub columns: Vec<Column>,
    /// The numbers an old client's record has beside the studio's own ([`Link::of_old_client`]).
    more: &'static [(&'static str, Slot)],
    /// The columns of the client's list that hold their number whole, not as the record does
    /// ([`crate::fb::Schema::columns`]).
    pub whole: Vec<String>,
}

/// One side's rows by key, each row its values in [`Link::columns`]' order.
#[derive(Debug, Default)]
pub struct Rows {
    rows: Vec<(String, Box<str>)>,
    by_key: HashMap<String, usize>,
    /// The row of each in the table's main list, when it is there.
    places: Vec<Option<usize>>,
    /// The server's key of the row a copied one comes from ([`Table::copied_from`]); of a skill's level, the skill's.
    sources: HashMap<String, Box<str>>,
    /// Rows left out, and why.
    pub problems: Vec<String>,
}

impl Rows {
    pub(crate) fn push(&mut self, place: Option<usize>, key: String, values: &[String]) {
        let values: Vec<String> = values.iter().map(|v| v.replace(SEPARATOR, " ")).collect();
        self.by_key.insert(key.clone(), self.rows.len());
        let values = values.join(SEPARATOR.encode_utf8(&mut [0; 4]));
        self.rows.push((key, values.into_boxed_str()));
        self.places.push(place);
    }

    pub fn has(&self, key: &str) -> bool {
        self.by_key.contains_key(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().map(|r| r.0.as_str())
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    fn row(&self, key: &str) -> Option<&str> {
        self.by_key.get(key).map(|&i| &*self.rows[i].1)
    }

    /// The server's key of the row the client's row `key` was copied from, when it is a copy made since the table was
    /// opened; of a skill's level, the skill's id.
    pub fn source_of(&self, key: &str) -> Option<&str> {
        self.sources.get(key).map(|s| &**s)
    }

    /// The row of `key`: its place in the table's main list, and its values in [`Link::columns`]' order.
    pub fn get(&self, key: &str) -> Option<(Option<usize>, Vec<&str>)> {
        let &at = self.by_key.get(key)?;
        Some((self.places[at], self.rows[at].1.split(SEPARATOR).collect()))
    }
}

fn holds(slot: &Slot, at: usize, width: usize) -> bool {
    match *slot {
        Slot::Int { at: a, width: w } => (a, w) == (at, width),
        Slot::List {
            at: a,
            stride,
            count,
            width: w,
        } => w == width && (0..count).any(|i| a + i * stride == at),
    }
}

/// The name and the record's numbers the client's table keeps (`slots`).
fn record_columns(
    name: (&str, &'static str),
    fields: Vec<(String, usize, usize)>,
    slots: &[(&'static str, Slot)],
    renames: &[(&str, &str)],
) -> Vec<Column> {
    let name = Column {
        server: name.0.to_owned(),
        grid: name.1,
        at: None,
    };
    let numbers = fields.into_iter().filter_map(|(field, at, width)| {
        let slot = slots.iter().find(|(_, slot)| holds(slot, at, width))?;
        let renamed = renames.iter().find(|r| r.0 == field);
        Some(Column {
            server: renamed.map_or(field.clone(), |r| r.1.to_owned()),
            grid: slot.0,
            at: Some((at, width)),
        })
    });
    std::iter::once(name).chain(numbers).collect()
}

fn item_columns() -> Vec<Column> {
    let name = Column {
        server: "ItemName".to_owned(),
        grid: "name",
        at: None,
    };
    let grid = |at: usize, width: usize| {
        let column = EP64_SLOTS.iter().find(|(_, slot)| holds(slot, at, width));
        let stat = STATS.iter().find(|s| s.range() == (at..at + width));
        column
            .map(|c| c.0)
            .or(stat.map(|s| s.name))
            .unwrap_or(RECORD)
    };
    let numbers = item_fields().into_iter();
    let numbers = numbers.filter(|f| !f.0.starts_with("itemtype"));
    let numbers = numbers.map(|(field, at, width)| {
        let renamed = ITEM_RENAMES.iter().find(|r| r.0 == field);
        Column {
            server: renamed.map_or(field.clone(), |r| r.1.to_owned()),
            grid: if field == CAST_TIME {
                "cast_time"
            } else {
                grid(at, width)
            },
            at: (field != CAST_TIME).then_some((at, width)),
        }
    });
    std::iter::once(name).chain(numbers).collect()
}

/// `productlist` as migration 0129 has it; nothing on the server reads `buycost2`, and the client has no such value.
fn product_columns() -> Vec<Column> {
    let column = |server: &str, grid| Column {
        server: server.to_owned(),
        grid,
        at: None,
    };
    let mut out = vec![
        column("productname", "name"),
        column("buycost", "price"),
        column("goodsid", "unknown08"),
        column("type", "category"),
        column("icon", "icon"),
    ];
    for k in 1..=cash::ITEMS {
        out.push(column(&format!("itemid{k}"), "items"));
        out.push(column(&format!("itemcount{k}"), "items"));
    }
    out
}

impl Link {
    /// The server side of the table with schema id `schema`, when it has one.
    pub fn of(schema: &[u8; 4]) -> Option<Self> {
        match schema {
            b"ITEM" => Some(Self {
                table: &ITEMS,
                list: "items",
                columns: item_columns(),
                more: &[],
                whole: Vec::new(),
            }),
            b"CASH" => Some(Self {
                table: &PRODUCTS,
                list: "products",
                columns: product_columns(),
                more: &[],
                whole: Vec::new(),
            }),
            b"MONS" => Some(Self {
                table: &MOBS,
                list: "monsters",
                columns: record_columns(
                    ("MobName", "display_name"),
                    monster_fields(),
                    monster::SLOTS,
                    &[],
                ),
                more: &[],
                whole: Vec::new(),
            }),
            b"SKIL" => {
                let fields = skill_fields().into_iter();
                let fields = fields.filter(|f| !SKILL_OWN.contains(&f.0.as_str()));
                Some(Self {
                    table: &SKILLS,
                    list: "skills",
                    columns: record_columns(
                        ("SkillName", "name"),
                        fields.collect(),
                        skill::SLOTS,
                        SKILL_RENAMES,
                    ),
                    more: &[],
                    whole: Vec::new(),
                })
            }
            _ => None,
        }
    }

    fn columns_of(&self, key: &str) -> &[Column] {
        if self.table == &QUESTS {
            server_quests::columns(key)
        } else {
            &self.columns
        }
    }

    /// Whether the rows at `path` are the ones compared.
    pub fn shows(&self, path: &[Step]) -> bool {
        match path {
            [Step::Field(list)] => {
                list == self.list && self.table != &SKILLS && self.table != &QUESTS
            }
            [Step::Field(list), Step::Index(_), Step::Field(levels)] => {
                self.table == &SKILLS
                    && levels == LEVELS
                    && (list == self.list || list == NPC_SKILLS)
            }
            _ => false,
        }
    }

    /// The client's rows with their place in the main list. A skill's are its levels that exist; of an NPC skill only the
    /// first counts (level 100, `DecodeNpcSkillData`). Monster 0 is the table's blank first row (`accepted.tsv`).
    #[allow(clippy::type_complexity)]
    /// `first`: the number of the list's first row ([`Link::first_row`]); a list that starts at 1 has no blank one.
    fn rows<'a>(
        &self,
        doc: &'a TableDocument,
        first: usize,
    ) -> Result<Vec<(Option<usize>, &'a Table, Option<&'a Box<str>>)>> {
        let schema = &doc.schema;
        let list = tables_of(schema, &doc.root, self.list)?.iter().enumerate();
        if self.table != &SKILLS {
            let blank = usize::from(self.table == &MOBS && first == 0);
            let rows = list.skip(blank);
            return Ok(rows
                .map(|(i, row)| (Some(i), row, row.copied_from.as_ref()))
                .collect());
        }
        let mut out = Vec::new();
        let npc = tables_of(schema, &doc.root, NPC_SKILLS)?.iter();
        let groups = list.map(|(i, g)| (Some(i), usize::MAX, g));
        for (place, levels, group) in groups.chain(npc.map(|g| (None, 1, g))) {
            for level in tables_of(schema, group, LEVELS)?.iter().take(levels) {
                if int_of(schema, level, "record_level")? != 0 {
                    out.push((place, level, group.copied_from.as_ref()));
                }
            }
        }
        Ok(out)
    }

    /// The key and the values of a client row, `place` its place in its list; an error says why the row has none.
    fn values(
        &self,
        schema: &Schema,
        place: usize,
        row: &Table,
        page: CodePage,
    ) -> Result<(String, Vec<String>)> {
        if self.table == &MOBS || self.table == &SKILLS {
            let mob = self.table == &MOBS;
            let mut raw = [0; skill::TAIL];
            let slots = if mob { monster::SLOTS } else { skill::SLOTS };
            store(schema, row, &mut raw, slots)?;
            store(schema, row, &mut raw, self.more)?;
            let name = bytes_of(schema, row, self.columns[0].grid)?;
            let name = if mob {
                show_utf8(&name)
            } else {
                show_codepage(&name, page)
            };
            let number = |c: &Column| {
                let (at, width) = c.at?;
                Some(match self.whole.iter().any(|w| w == c.grid) {
                    true => signed_of(schema, row, c.grid).map(|v| v.to_string()),
                    false => Ok(read_int(&raw, at, width).to_string()),
                })
            };
            let numbers = self.columns.iter().filter_map(number);
            let key = if mob {
                place.to_string()
            } else {
                let of = |name| int_of(schema, row, name);
                format!("{}/{}", of("id")?, of("level")?)
            };
            let all = std::iter::once(Ok(name)).chain(numbers);
            return Ok((key, all.collect::<Result<_>>()?));
        }
        if self.table == &PRODUCTS {
            let text =
                |name| Ok::<_, FormatError>(show_codepage(&bytes_of(schema, row, name)?, page));
            let mut out = vec![text("name")?];
            for name in ["price", "unknown08", "category", "icon"] {
                out.push(int_of(schema, row, name)?.to_string());
            }
            let mut items = structs_of(schema, row, "items", ["item_id", "count"])?;
            items.resize(cash::ITEMS, [0, 0]);
            out.extend(items.iter().flatten().map(u64::to_string));
            return Ok((text("code")?, out));
        }
        let key = int_of(schema, row, "key")?;
        let key = (key >> 8 & 0xFF) * 1000 + (key & 0xFF);
        let record = bytes_of(schema, row, RECORD)?;
        let short = |_| FormatError::invalid(format!("item {key} has no full record"));
        let value = |c: &Column| match c.at {
            Some((at, width)) if at + width <= record.len() => {
                Ok(read_int(&record, at, width).to_string())
            }
            Some(_) => Err(short(())),
            None if c.grid == "name" => Ok(show_utf8(&bytes_of(schema, row, "name")?)),
            None => Ok(int_of(schema, row, c.grid)?.to_string()),
        };
        let values = self.columns.iter().map(value).collect::<Result<_>>()?;
        Ok((key.to_string(), values))
    }

    /// The client's rows. A row without a key, or with one an earlier row has, is left out and reported.
    pub fn client(&self, doc: &TableDocument, page: CodePage) -> Result<Rows> {
        self.client_from(doc, page, 0)
    }

    /// [`Self::client`] of a list whose first row has the number `first`.
    pub fn client_from(&self, doc: &TableDocument, page: CodePage, first: usize) -> Result<Rows> {
        if self.table == &QUESTS {
            return server_quests::rows(&doc.schema, &doc.root);
        }
        let mut out = Rows::default();
        self.client_part(doc, page, first, 0..usize::MAX, &mut out)?;
        Ok(out)
    }

    /// Adds the rows `part` of those [`Self::client_from`] reads to `out`; whether there are more after them.
    pub fn client_part(
        &self,
        doc: &TableDocument,
        page: CodePage,
        first: usize,
        part: Range<usize>,
        out: &mut Rows,
    ) -> Result<bool> {
        let rows = self.rows(doc, first)?;
        let more = rows.len() > part.end;
        for (place, row, source) in rows.into_iter().take(part.end).skip(part.start) {
            let i = place.unwrap_or_default();
            match self.values(&doc.schema, i + first, row, page) {
                Ok((key, _)) if key.is_empty() => {
                    out.problems.push(format!("row {i} has no code"));
                }
                Ok((key, _)) if out.has(&key) => out.problems.push(format!(
                    "row {i} repeats {key}: only the first row of a key is compared"
                )),
                Ok((key, values)) => {
                    if let Some(source) = source {
                        out.sources.insert(key.clone(), source.clone());
                    }
                    out.push(place, key, &values);
                }
                Err(e) => out.problems.push(e.to_string()),
            }
        }
        Ok(more)
    }

    /// The server's rows, from its CSV; [`server_quests::server`] reads the quest file.
    pub fn server(&self, text: &str) -> Result<Rows> {
        let csv = Csv::parse(text)?;
        let columns = self.columns.iter().map(|c| csv.column(&c.server));
        let columns = columns.collect::<Result<Vec<_>>>()?;
        let mut by_row: Vec<(String, usize)> = csv.by_key(self.table)?.into_iter().collect();
        by_row.sort_unstable_by_key(|r| r.1);
        let mut out = Rows::default();
        for (key, row) in by_row {
            let values: Vec<String> = columns.iter().map(|&c| csv.value(row, c)).collect();
            out.push(Some(row), key, &values);
        }
        Ok(out)
    }
}

/// What the studio wrote to the server's files: by key and server column, the value and what the client's pack had
/// then. It tells the studio's own values from the server's. Column "" stands for the whole row: "added" or "removed".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Written {
    rows: BTreeMap<String, BTreeMap<String, WrittenValue>>,
    /// The rows that only a migration which can still change adds: no server has them, so they go with the client's.
    #[serde(skip)]
    pub open: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenValue {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub value: String,
    /// The studio did not write it, or the client may not have it: the client's change may go without the server's, so
    /// this counts only while the table as it is saved has the value too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub agreed: bool,
}

const ROW: &str = "";
const ADDED: &str = "added";
const REMOVED: &str = "removed";

impl Written {
    fn get(
        &self,
        key: &str,
        column: &str,
        base: Option<&str>,
        value: &str,
    ) -> Option<&WrittenValue> {
        let found = self.rows.get(key).and_then(|c| c.get(column));
        found.filter(|w| w.base.as_deref() == base && w.value == value)
    }

    /// `saved`: whether the table as it is saved has it.
    fn is(&self, key: &str, column: &str, base: Option<&str>, value: &str, saved: bool) -> bool {
        let found = self.get(key, column, base, value);
        found.is_some_and(|w| saved || !w.agreed)
    }
}

/// A difference between the client and the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub key: String,
    /// The row's name.
    pub name: String,
    /// The client table's row, when it has one.
    pub row: Option<usize>,
    /// What a check calls it ([`findings`]), when it sees it; [`compare`] leaves it out.
    pub field: Option<&'static str>,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum What {
    Value {
        column: String,
        grid: &'static str,
        client: String,
        server: String,
    },
    /// The client has the row, the server does not.
    Add,
    /// The server has the row, the client no longer does.
    Remove,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// What the client's edits change on the server.
    pub write: Vec<Difference>,
    /// What was different before any edit, or was changed on both sides.
    pub differ: Vec<Difference>,
    pub problems: Vec<String>,
}

/// Compares the client's table as it is (`now`) and as the pack has it (`base`) with the server's. `saved`: the table as it
/// was saved last, `now` when it has no unsaved edits.
pub fn compare(
    link: &Link,
    now: &Rows,
    saved: &Rows,
    base: &Rows,
    server: &Rows,
    written: &Written,
) -> Comparison {
    let mut out = Comparison {
        problems: now.problems.clone(),
        ..Comparison::default()
    };
    for (i, (key, values)) in now.rows.iter().enumerate() {
        let difference = |what| Difference {
            key: key.clone(),
            name: values
                .split(SEPARATOR)
                .next()
                .unwrap_or_default()
                .to_owned(),
            row: now.places[i],
            field: None,
            what,
        };
        let was = base.row(key);
        let Some(there) = server.row(key) else {
            let edited = was.is_none() || written.is(key, ROW, None, REMOVED, !saved.has(key));
            let list = if edited {
                &mut out.write
            } else {
                &mut out.differ
            };
            list.push(difference(What::Add));
            continue;
        };
        if there == &**values {
            continue;
        }
        let mut was = was.map(|w| w.split(SEPARATOR));
        let mut saved = saved.row(key).map(|s| s.split(SEPARATOR));
        for ((column, client), server) in link
            .columns_of(key)
            .iter()
            .zip(values.split(SEPARATOR))
            .zip(there.split(SEPARATOR))
        {
            let was = was.as_mut().and_then(Iterator::next);
            let saved = saved.as_mut().and_then(Iterator::next) == Some(server);
            if client == server {
                continue;
            }
            let ours = was == Some(server) || written.is(key, &column.server, was, server, saved);
            let list = if ours {
                &mut out.write
            } else {
                &mut out.differ
            };
            list.push(difference(What::Value {
                column: column.server.clone(),
                grid: column.grid,
                client: client.to_owned(),
                server: server.to_owned(),
            }));
        }
    }
    let gone = server.rows.iter().filter(|(key, _)| {
        let ours = written.open.contains(key) || written.is(key, ROW, None, ADDED, saved.has(key));
        !now.has(key) && (base.has(key) || ours)
    });
    let gone: Vec<Difference> = gone
        .map(|(key, values)| Difference {
            key: key.clone(),
            name: values
                .split(SEPARATOR)
                .next()
                .unwrap_or_default()
                .to_owned(),
            row: None,
            field: None,
            what: What::Remove,
        })
        .collect();
    if link.table == &PRODUCTS && now.problems.is_empty() {
        out.write.extend(gone);
    } else if link.table == &PRODUCTS {
        // One of the rows left out may be the one that looks removed.
        out.differ.extend(gone);
    } else {
        let (open, gone): (Vec<_>, Vec<_>) = gone
            .into_iter()
            .partition(|d| written.open.contains(&d.key));
        out.write.extend(open);
        if gone.is_empty() {
            return out;
        }
        // Players may hold them (server rows are never deleted).
        out.problems.push(format!(
            "{} rows are gone from the client and stay on the server: {}",
            gone.len(),
            gone.iter()
                .take(5)
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out
}

/// What the server goes by for row `at` of `list`, for a copy of it to remember ([`Table::copied_from`]): its key, or of
/// a skill its id.
pub(crate) fn source_key(
    doc: &TableDocument,
    list: &[Step],
    at: usize,
    page: CodePage,
) -> Option<Box<str>> {
    let link = Link::of(&doc.schema_id)?;
    let [Step::Field(list)] = list else {
        return None;
    };
    let row = tables_of(&doc.schema, &doc.root, list).ok()?.get(at)?;
    let key = if link.table == &SKILLS {
        int_of(&doc.schema, row, "id").ok()?.to_string()
    } else if list == link.list {
        link.values(&doc.schema, at, row, page).ok()?.0
    } else {
        return None;
    };
    Some(key.into())
}

//! The client's NPCs and quests (NPCQ) beside the server's `NpcQuest.SData`, for [`crate::server_link::compare`]. The
//! server reads the file itself: it has no table in the database.
//!
//! The server's file is read as it is stored, and both sides then give their rows in the same way. An NPC goes by its
//! group and its place there (`npc type:id`), a quest by its id, and each of the 65,536 items has a row
//! (`item type:id`), as the client's table has none for an item without quests.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::error::{FormatError, Result};
use crate::fb::{Scalar, Schema, Table, Value, Vector};
use crate::sdata::fields::{Slot, bytes_of, field, get, int_of, list_of, structs_of, tables_of};
use crate::sdata::npc_quest::{
    GATE_SLOTS, GATES, ITEM, ITEM_CELLS, NPC_SLOTS, NPC_TEXTS, QUEST_ITEMS, QUEST_SLOTS,
    RESULT_SLOTS, RESULTS, REWARDS, SHOP,
};
use crate::server_link::{Column, Rows};
use crate::server_tables::ServerTable;
use crate::tables::cells::show_scalar;
use crate::tables::text::show_utf8;

/// The server's file.
pub static QUESTS: ServerTable = ServerTable {
    file: "NpcQuest.SData",
    table: "",
    keys: &[],
    texts: &[],
};

const MAXIMUM_LEVEL: &str = "maximum_level";

/// A field of a row.
struct Part {
    name: &'static str,
    holds: Holds,
}

enum Holds {
    /// No value: [`crate::server_link::compare`] shows a row's first value as its name, and an item's links have none.
    NoName,
    Text,
    Number,
    Numbers,
    Items,
    Shop,
    /// A list of this many: its length, then each text or row as values of their own.
    Texts(usize),
    Rows(usize, Vec<Part>),
}

impl Holds {
    fn of(self, name: &'static str) -> Part {
        Part { name, holds: self }
    }
}

fn numbers(slots: &'static [(&'static str, Slot)]) -> impl Iterator<Item = Part> {
    slots.iter().map(|&(name, slot)| match slot {
        Slot::Int { .. } => Holds::Number.of(name),
        Slot::List { .. } => Holds::Numbers.of(name),
    })
}

fn links() -> [Part; 2] {
    ["start_quests", "end_quests"].map(|name| Holds::Numbers.of(name))
}

/// What a kind of row holds, and the same as columns.
struct Kind {
    parts: Vec<Part>,
    columns: Vec<Column>,
}

impl Kind {
    fn new(parts: Vec<Part>) -> Self {
        let mut columns = Vec::new();
        name_parts(&parts, None, &mut columns);
        Self { parts, columns }
    }
}

static NPC: LazyLock<Kind> = LazyLock::new(|| {
    let gate = numbers(GATE_SLOTS).chain([Holds::Text.of("label")]);
    let mut parts = vec![Holds::Text.of("name"), Holds::Text.of("greeting")];
    parts.extend(numbers(NPC_SLOTS));
    parts.push(Holds::Shop.of("shop_items"));
    parts.push(Holds::Rows(GATES, gate.collect()).of("gates"));
    parts.extend(links());
    Kind::new(parts)
});
static ITEM_LINKS: LazyLock<Kind> = LazyLock::new(|| {
    let mut parts = vec![Holds::NoName.of("name")];
    parts.extend(links());
    Kind::new(parts)
});
static QUEST: LazyLock<Kind> = LazyLock::new(|| {
    let more = [Holds::Items.of(REWARDS.0), Holds::Text.of("response")];
    let result = numbers(RESULT_SLOTS).chain(more);
    let mut parts = vec![Holds::Text.of("name"), Holds::Text.of("description")];
    parts.extend(numbers(QUEST_SLOTS));
    parts.extend(QUEST_ITEMS.map(|(name, _)| Holds::Items.of(name)));
    parts.push(Holds::Rows(RESULTS, result.collect()).of("results"));
    parts.push(Holds::Texts(NPC_TEXTS).of("npc_texts"));
    Kind::new(parts)
});

/// The columns of row `key`.
pub(crate) fn columns(key: &str) -> &'static [Column] {
    match key.split(' ').next() {
        Some("npc") => &NPC.columns,
        Some("item") => &ITEM_LINKS.columns,
        _ => &QUEST.columns,
    }
}

/// The columns of `parts` in [`show`]'s order; `row` is the list they are rows of, and which row.
fn name_parts(parts: &[Part], row: Option<(&'static str, usize)>, out: &mut Vec<Column>) {
    let column = |name: &'static str, own: String| Column {
        server: row.map_or(own.clone(), |(list, at)| format!("{list}.{at}.{own}")),
        grid: row.map_or(name, |(list, _)| list),
        at: None,
    };
    for Part { name, holds } in parts {
        out.push(column(name, (*name).to_owned()));
        match holds {
            Holds::Texts(count) => {
                out.extend((0..*count).map(|at| column(name, format!("{name}.{at}"))));
            }
            Holds::Rows(count, parts) => {
                (0..*count).for_each(|at| name_parts(parts, Some((name, at)), out));
            }
            _ => {}
        }
    }
}

/// The values of `parts` of `row`; of a row its list does not have, empty ones.
fn show(schema: &Schema, row: Option<&Table>, parts: &[Part], out: &mut Vec<String>) -> Result<()> {
    for Part { name, holds } in parts {
        let Some(row) = row else {
            // A row in a list has no list of its own ([`Kind`]).
            out.push(String::new());
            continue;
        };
        let text = match holds {
            Holds::NoName => String::new(),
            Holds::Text => show_utf8(&bytes_of(schema, row, name)?),
            Holds::Number => {
                let base = field(schema, row, name)?.1.ty.base;
                let stored = int_of(schema, row, name)?;
                // No server plays 60, so a client's 60 is as near as the two come.
                let shown = match *name == MAXIMUM_LEVEL {
                    true => server_maximum(stored),
                    false => stored,
                };
                show_scalar(Scalar::new(base, shown))
            }
            Holds::Numbers => join(&list_of(schema, row, name)?, " "),
            Holds::Items => sets(&structs_of(schema, row, name, ITEM)?),
            Holds::Shop => sets(&structs_of(schema, row, name, SHOP)?),
            Holds::Texts(count) => {
                let texts = match get(schema, row, name)? {
                    Some(Value::Vector(Vector::Strings { items, .. })) => items.as_slice(),
                    _ => &[],
                };
                out.push(texts.len().to_string());
                let one = |at: usize| texts.get(at).map(|t| show_utf8(t)).unwrap_or_default();
                out.extend((0..*count).map(one));
                continue;
            }
            Holds::Rows(count, parts) => {
                let rows = tables_of(schema, row, name)?;
                out.push(rows.len().to_string());
                for at in 0..*count {
                    show(schema, rows.get(at), parts, out)?;
                }
                continue;
            }
        };
        out.push(text);
    }
    Ok(())
}

fn join(values: &[u64], between: &str) -> String {
    let values: Vec<String> = values.iter().map(u64::to_string).collect();
    values.join(between)
}

fn sets<const N: usize>(values: &[[u64; N]]) -> String {
    let values: Vec<String> = values.iter().map(|v| join(v, ":")).collect();
    values.join(" ")
}

/// The rows of an NPCQ table. One that cannot be told apart, or is not where the game looks for it, is left out and
/// reported.
pub(crate) fn rows(schema: &Schema, root: &Table) -> Result<Rows> {
    let mut out = Rows::default();
    let mut add = |place: Option<usize>, key: String, row: Option<&Table>, kind: &Kind| {
        if out.has(&key) {
            let why = format!("{key} is there twice: only the first is compared");
            out.problems.push(why);
            return Ok(());
        }
        let mut values = Vec::with_capacity(kind.columns.len());
        show(schema, row, &kind.parts, &mut values)?;
        out.push(place, key, &values);
        Ok::<_, FormatError>(())
    };
    for (i, row) in tables_of(schema, root, "npcs")?.iter().enumerate() {
        let key = int_of(schema, row, "key")?;
        add(
            Some(i),
            format!("npc {}:{}", key >> 16, key & 0xFFFF),
            Some(row),
            &NPC,
        )?;
    }
    let mut linked = HashMap::new();
    for (i, row) in tables_of(schema, root, "item_links")?.iter().enumerate() {
        linked
            .entry(int_of(schema, row, "key")?)
            .or_insert((i, row));
    }
    for item in 0..ITEM_CELLS as u64 {
        let (place, row) = linked.get(&item).copied().unzip();
        add(
            place,
            format!("item {}:{}", item >> 8, item & 0xFF),
            row,
            &ITEM_LINKS,
        )?;
    }
    let mut moved = Vec::new();
    for (i, row) in tables_of(schema, root, "quests")?.iter().enumerate() {
        let id = int_of(schema, row, "id")?;
        if id == i as u64 + 1 {
            add(Some(i), format!("quest {id}"), Some(row), &QUEST)?;
        } else {
            moved.push(format!(
                "the quest in row {i} has id {id}, but the game finds quest {} there: it is not compared",
                i + 1
            ));
        }
    }
    out.problems.extend(moved);
    Ok(out)
}

/// The maximum level the server plays for a stored one. The client plays the one of its table.
fn server_maximum(stored: u64) -> u64 {
    if stored == 60 { 70 } else { stored }
}

//! What a quest of NpcQuest.SData is tied to, as the table is now: the NPCs it names and the ones whose lists hold it,
//! the items that start or end it, the quests before and after it. Read only: the quest form's flow draws it, and says
//! what does not meet.
//!
//! A quest is found by its place (rules.rs: FindQuest resolves id N to row N - 1), so every quest number here is a
//! place plus one, and the stored id is given beside it. An NPC is found by its key, type << 16 | id (npcs.rs).

use serde::Serialize;

use super::npc_numbers::npc_number;
use super::{Result, Session, Step, refuse};
use crate::fb::Table;
use crate::sdata::fields::{int_of, list_of, tables_of};

const QUESTS: &str = "quests";
const NPCS: &str = "npcs";
const ITEM_LINKS: &str = "item_links";
/// The quests of which one done is enough, in the form's order (quest.ts `requires`).
const REQUIRES: [&str; 3] = ["previous_quest_id", "hg", "vg"];
/// The most NPCs, items or quests named for one link: the count is given beside them.
const NAMED: usize = 24;

/// A quest by its number; `row` is `None` when the table has no such quest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestRef {
    pub id: u64,
    pub row: Option<usize>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NpcRef {
    pub row: usize,
    /// `1:538`: its type and its id in the type.
    pub number: String,
    pub name: Option<String>,
}

/// One end of a quest: the NPC it names there, and everything whose list of quests holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestSide {
    pub kind: u64,
    pub id: u64,
    /// The NPC of that type and id; `None` when no NPC has the number.
    pub npc: Option<NpcRef>,
    /// Whether that NPC's list holds the quest.
    pub listed: bool,
    /// The other NPCs whose list holds it, the first ones, and how many there are.
    pub others: Vec<NpcRef>,
    pub others_found: usize,
    /// The keys of the items whose list holds it, the first ones, and how many there are.
    pub items: Vec<u64>,
    pub items_found: usize,
}

/// A quest named in one of the three places of "Requires".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Required {
    pub slot: usize,
    pub quest: QuestRef,
}

/// The quest a reward opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlock {
    pub reward: usize,
    pub quest: QuestRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestLinks {
    /// The number the client finds it by: its place plus one.
    pub id: u64,
    pub stored_id: u64,
    /// How many quests the table has.
    pub quests: usize,
    pub start: QuestSide,
    pub end: QuestSide,
    pub requires: Vec<Required>,
    pub unlocks: Vec<Unlock>,
    /// The quests that name this one in "Requires", the first ones, and how many there are.
    pub required_by: Vec<QuestRef>,
    pub required_by_found: usize,
    /// The quests with a reward that opens this one, the first ones, and how many there are.
    pub unlocked_by: Vec<QuestRef>,
    pub unlocked_by_found: usize,
}

impl Session {
    /// What the quest in row `row` is tied to. Refused for a table that is not NpcQuest's, and for a row it has not.
    pub fn quest_links(&self, row: usize) -> Result<QuestLinks> {
        if !self.rules.is_some_and(|r| r.schema_id == "NPCQ") {
            return Err(refuse("this table has no quests: NpcQuest.SData has"));
        }
        let schema = self.schema();
        let list = [Step::Field(QUESTS.to_owned())];
        let quests = self.rows_of(&list)?;
        let quest = (quests.get(row)).ok_or_else(|| refuse(format!("no quest in row {row}")))?;
        let id = row as u64 + 1;
        // A value the layout does not have is 0, which names nothing.
        let number = |t: &Table, field: &str| int_of(schema, t, field).unwrap_or(0);
        let named = |id: u64| {
            let row = usize::try_from(id).ok().and_then(|n| n.checked_sub(1));
            let found = row.and_then(|r| quests.get(r).map(|q| (r, q)));
            QuestRef {
                id,
                row: found.map(|(r, _)| r),
                name: found.and_then(|(_, q)| self.name_of(&list, q)),
            }
        };
        let rewards = |q: &Table| -> Vec<u64> {
            let results = tables_of(schema, q, "results").unwrap_or(&[]);
            (results.iter().map(|r| number(r, "next_quest_id"))).collect()
        };
        let others = |pick: &dyn Fn(&Table) -> bool| -> (Vec<QuestRef>, usize) {
            let all = (quests.iter().enumerate()).filter(|(r, q)| *r != row && pick(q));
            let found: Vec<u64> = all.map(|(r, _)| r as u64 + 1).collect();
            let first = found.iter().take(NAMED).map(|&id| named(id)).collect();
            (first, found.len())
        };
        let (required_by, required_by_found) =
            others(&|q| REQUIRES.iter().any(|f| number(q, f) == id));
        let (unlocked_by, unlocked_by_found) = others(&|q| rewards(q).contains(&id));
        // The items that start it and the ones that end it, in one pass over the item links.
        let links = [Step::Field(ITEM_LINKS.to_owned())];
        let (mut starts, mut ends) = (Vec::new(), Vec::new());
        for item in self.rows_of(&links).unwrap_or(&[]) {
            for (side, keys) in [("start_quests", &mut starts), ("end_quests", &mut ends)] {
                if (list_of(schema, item, side).unwrap_or_default()).contains(&id) {
                    keys.push(number(item, "key"));
                }
            }
        }
        Ok(QuestLinks {
            id,
            stored_id: number(quest, "id"),
            quests: quests.len(),
            start: self.quest_side(quest, id, "start", starts)?,
            end: self.quest_side(quest, id, "end", ends)?,
            requires: (REQUIRES.iter().enumerate())
                .map(|(slot, field)| (slot, number(quest, field)))
                .filter(|(_, id)| *id != 0)
                .map(|(slot, id)| Required {
                    slot,
                    quest: named(id),
                })
                .collect(),
            unlocks: (rewards(quest).into_iter().enumerate())
                .filter(|(_, id)| *id != 0)
                .map(|(reward, id)| Unlock {
                    reward,
                    quest: named(id),
                })
                .collect(),
            required_by,
            required_by_found,
            unlocked_by,
            unlocked_by_found,
        })
    }

    /// The `side` ("start" or "end") of `quest`, whose number is `id`; `items`: the keys of the items whose list of
    /// that side holds it.
    fn quest_side(&self, quest: &Table, id: u64, side: &str, items: Vec<u64>) -> Result<QuestSide> {
        let schema = self.schema();
        let number = |t: &Table, field: &str| int_of(schema, t, field).unwrap_or(0);
        let holds = |t: &Table| {
            let list = list_of(schema, t, &format!("{side}_quests")).unwrap_or_default();
            list.contains(&id)
        };
        let kind = number(quest, &format!("{side}_npc_type"));
        let npc_id = number(quest, &format!("{side}_npc_template_id"));
        let key = kind << 16 | npc_id;
        let npcs = [Step::Field(NPCS.to_owned())];
        let rows = self.rows_of(&npcs)?;
        let npc = |(row, t): (usize, &Table)| NpcRef {
            row,
            number: npc_number(number(t, "key")),
            name: self.name_of(&npcs, t),
        };
        // The client takes the first NPC of a key.
        let own = (rows.iter().enumerate()).find(|(_, t)| key != 0 && number(t, "key") == key);
        let listing: Vec<(usize, &Table)> = (rows.iter().enumerate())
            .filter(|(row, t)| Some(*row) != own.map(|(r, _)| r) && holds(t))
            .collect();
        Ok(QuestSide {
            kind,
            id: npc_id,
            npc: own.map(npc),
            listed: own.is_some_and(|(_, t)| holds(t)),
            others_found: listing.len(),
            others: listing.into_iter().take(NAMED).map(npc).collect(),
            items_found: items.len(),
            items: items.into_iter().take(NAMED).collect(),
        })
    }
}

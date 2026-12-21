//! The other languages of an Episode 8 table whose save added or removed rows: every language's text file
//! repeats the table's rows, so a row that comes or goes comes or goes in each of them. A row a language had keeps its
//! texts there; a new one gets the saved language's until someone translates it. NpcQuest's files are matched by
//! position, and the client refuses to start when one holds another number of NPCs or quests;
//! the `DB*` text files are found by their key.

use std::collections::{HashMap, HashSet, VecDeque};

use super::ep8::{CODE, Db, Held, Key, Record, Spec, Text, Texts, once};
use super::ep8_file::Ep8Format;
use super::ep8_tables;
use super::fields::cut;
use super::npc_quest::{NpcQuestFile, NpcRecord, QuestRecord};
use crate::error::{FormatError, Result};

impl Ep8Format {
    /// The text file `other`, of another language, made to fit the save that turned `before` (the data file and the
    /// saved language's texts) into `after`: rows the save added get the saved language's texts, rows it removed go, and
    /// every other row keeps `other`'s. `None` when the save added and removed no row, so `other` stays as it is.
    /// Refused when `other` does not fit the table as it was.
    pub fn other_language(
        self,
        before: (&[u8], &[u8]),
        after: (&[u8], &[u8]),
        other: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        let Some(texts) = self.texts else {
            return Ok(None);
        };
        let held = |name: &str, bytes: &[u8]| Held::read(format!("{name}.SData"), bytes);
        let (was, now) = (held(texts, before.1), held(texts, after.1));
        let other = held(texts, other);
        let (data, data2) = (held(self.data, before.0), held(self.data, after.0));
        if self.data == "NpcQuest" {
            return quests((&data, &was), (&data2, &now), &other);
        }
        let Some(spec) = spec_of(self.data) else {
            return Ok(None);
        };
        keyed(&spec, (&data, &was), (&data2, &now), &other)
    }

    /// Of the rows of the data file `data` that are the table's records, how many each text file of `texts` has no row
    /// for (a language's gap, as the samples' GER lacks 9 items); `None` for a table whose texts are found by their place
    /// (NpcQuest's languages hold one count, or the set is damaged).
    pub fn rows_without_texts(self, data: &[u8], texts: &[&[u8]]) -> Result<Option<Vec<usize>>> {
        let (Some(name), Some(spec)) = (self.texts, spec_of(self.data)) else {
            return Ok(None);
        };
        let data = Held::read(format!("{}.SData", self.data), data);
        let records = Db::open(spec(), std::slice::from_ref(&data))?.held()?;
        let missing = |texts: &&[u8]| -> Result<usize> {
            let held = Held::read(format!("{name}.SData"), texts);
            let own: HashSet<Key> = (Texts::parse(&held.body, spec().keys)?.rows.into_iter())
                .map(|r| r.0)
                .collect();
            Ok(records.iter().filter(|r| !own.contains(&r.key)).count())
        };
        texts.iter().map(missing).collect::<Result<_>>().map(Some)
    }
}

/// The spec of the `DB*` table `data`, whose texts are found by their key.
pub(super) fn spec_of(data: &str) -> Option<fn() -> Spec> {
    Some(match data {
        "DBItemData" => ep8_tables::items,
        "DBMonsterData" => ep8_tables::monsters,
        "DBSkillData" => || ep8_tables::skills(false),
        "DBNpcSkillData" => || ep8_tables::skills(true),
        "DBSetItemData" => ep8_tables::sets,
        "DBItemSellData" => ep8_tables::products,
        _ => return None,
    })
}

/// Of the quests `before` became `after` (each its data file and the saved language's texts), `other`'s texts.
fn quests(before: (&Held, &Held), after: (&Held, &Held), other: &Held) -> Result<Option<Vec<u8>>> {
    let was = NpcQuestFile::parse_ep8(before.0.legacy(), &before.1.body)?.0;
    let now = NpcQuestFile::parse_ep8(after.0.legacy(), &after.1.body)?.0;
    if was.places() == now.places() {
        return Ok(None);
    }
    let (theirs, rest) = NpcQuestFile::parse_ep8(before.0.legacy(), &other.body).map_err(|e| {
        FormatError::invalid(format!("it does not fit the quests as they were: {e}"))
    })?;
    let made = with_texts_of(now, &theirs);
    let (_, mut strings) = made.write_ep8();
    strings.extend_from_slice(rest);
    if NpcQuestFile::parse_ep8(after.0.legacy(), &strings)?.0 != made {
        return Err(FormatError::invalid(
            "the texts do not read back as written",
        ));
    }
    Ok(Some(other.with_legacy(&strings)?.bytes))
}

/// `now` with the texts of each NPC and quest `theirs` has too: an NPC by its group, type and id, a quest by its id; of
/// those listed twice, in their order.
fn with_texts_of(mut now: NpcQuestFile, theirs: &NpcQuestFile) -> NpcQuestFile {
    let id = |n: &NpcRecord| [n.fixed[0], n.fixed[1], n.fixed[2]];
    for (npcs, had) in now.groups.iter_mut().zip(&theirs.groups) {
        let mut found: HashMap<[u8; 3], VecDeque<&NpcRecord>> = HashMap::new();
        had.iter()
            .for_each(|n| found.entry(id(n)).or_default().push_back(n));
        for npc in npcs {
            let Some(was) = found.get_mut(&id(npc)).and_then(VecDeque::pop_front) else {
                continue;
            };
            npc.texts.clone_from(&was.texts);
            for (gate, label) in npc.gates.iter_mut().zip(&was.gates) {
                gate.label.clone_from(&label.label);
            }
        }
    }
    let mut found: HashMap<u16, VecDeque<&QuestRecord>> = HashMap::new();
    (theirs.quests.iter()).for_each(|q| found.entry(q.id).or_default().push_back(q));
    for quest in &mut now.quests {
        let Some(was) = found.get_mut(&quest.id).and_then(VecDeque::pop_front) else {
            continue;
        };
        quest.texts.clone_from(&was.texts);
        for (result, response) in quest.results.iter_mut().zip(&was.results) {
            result.response.clone_from(&response.response);
        }
        for (text, own) in quest.npc_texts.iter_mut().zip(&was.npc_texts) {
            text.clone_from(own);
        }
    }
    now
}

/// The products with another key than before, found by their code when one product alone has it: they swapped places, or
/// took a removed one's.
#[derive(Default)]
struct Moved {
    to: HashMap<Key, Vec<Key>>,
    /// The keys whose own texts do not stay there.
    gone: HashSet<Key>,
}

impl Moved {
    fn between(spec: &Spec, before: &[Record], after: &[Record]) -> Self {
        let Some(c) = spec.texts.iter().position(|t| t == CODE) else {
            return Self::default();
        };
        let had: Vec<&[u8]> = before.iter().map(|r| cut(&r.texts[c])).collect();
        let has: Vec<&[u8]> = after.iter().map(|r| cut(&r.texts[c])).collect();
        let now = once(&has);
        let (mut to, mut gone, mut stay) = (HashMap::new(), HashSet::new(), HashSet::new());
        for (code, i) in once(&had) {
            let Some(&n) = now.get(code) else { continue };
            let (old, new) = (&before[i].key, &after[n].key);
            if old == new {
                stay.insert(old);
            } else {
                gone.extend([old.clone(), new.clone()]);
                let keys: &mut Vec<Key> = to.entry(old.clone()).or_default();
                keys.push(new.clone());
            }
        }
        gone.retain(|key| !stay.contains(key));
        Self { to, gone }
    }

    /// The keys the texts at `key` have now.
    fn keys(&self, key: &Key) -> Vec<Key> {
        let own = (!self.gone.contains(key)).then(|| key.clone());
        let moved = self.to.get(key).into_iter().flatten().cloned();
        own.into_iter().chain(moved).collect()
    }

    fn rows(&self, rows: &[(Key, Vec<Text>)]) -> Vec<(Key, Vec<Text>)> {
        let mut seen = HashSet::new();
        let now = rows.iter().flat_map(|(key, texts)| {
            let keys = self.keys(key).into_iter();
            keys.map(move |key| (key, texts.clone()))
        });
        now.filter(|(key, _)| seen.insert(key.clone())).collect()
    }
}

/// Of the table `spec` (its texts found by their key) that `before` became `after` (each its data file and the saved
/// language's texts), `other` without the rows the save removed from the data file or the saved language's texts
/// (a row a language lacked leaves the others too), and with those the saved language's texts gained, each after
/// the row it follows there.
fn keyed(
    spec: &dyn Fn() -> Spec,
    before: (&Held, &Held),
    after: (&Held, &Held),
    other: &Held,
) -> Result<Option<Vec<u8>>> {
    let keys = spec().keys;
    let (was, now) = (
        Texts::parse(&before.1.body, keys)?,
        Texts::parse(&after.1.body, keys)?,
    );
    let keys_of = |t: &Texts| t.rows.iter().map(|r| r.0.clone()).collect::<HashSet<Key>>();
    let records_of =
        |data: &Held| -> Result<_> { Db::open(spec(), std::slice::from_ref(data))?.records() };
    let (before, after) = (records_of(before.0)?, records_of(after.0)?);
    let rows_of = |records: &[Record]| {
        records
            .iter()
            .map(|r| r.key.clone())
            .collect::<HashSet<_>>()
    };
    let (held, holds) = (rows_of(&before), rows_of(&after));
    let moved = Moved::between(&spec(), &before, &after);
    if moved.to.is_empty() && keys_of(&was) == keys_of(&now) && held == holds {
        return Ok(None);
    }
    // From here every row that was there has the key it has now.
    let had: HashSet<Key> = moved.rows(&was.rows).into_iter().map(|r| r.0).collect();
    let held: HashSet<Key> = held.iter().flat_map(|key| moved.keys(key)).collect();
    let theirs = Texts::parse(&other.body, keys)?;
    let rows = moved.rows(&theirs.rows);
    let theirs = Texts { rows, ..theirs };
    let has = keys_of(&now);
    let own = keys_of(&theirs);
    // The saved language's texts of a new row, in `other`'s columns.
    let columns: Vec<Option<usize>> = (theirs.columns.iter())
        .map(|c| now.columns.iter().position(|n| n == c))
        .collect();
    let (mut first, mut after): (Vec<_>, HashMap<&Key, Vec<_>>) = (Vec::new(), HashMap::new());
    let mut last = None;
    for (key, texts) in &now.rows {
        if own.contains(key) {
            last = Some(key);
        } else if !had.contains(key) {
            let texts = columns
                .iter()
                .map(|c| c.map_or_else(Vec::new, |c| texts[c].clone()));
            let row = (key.clone(), texts.collect());
            match last {
                Some(at) => after.entry(at).or_default().push(row),
                None => first.push(row),
            }
        }
    }
    let gone: HashSet<&Key> = had
        .difference(&has)
        .chain(held.difference(&holds))
        .collect();
    let mut rows = first;
    for row in theirs.rows.iter().filter(|r| !gone.contains(&r.0)) {
        rows.push(row.clone());
        rows.extend(after.remove(&row.0).unwrap_or_default());
    }
    let made = Texts { rows, ..theirs };
    let body = made.write();
    if Texts::parse(&body, keys)?.rows != made.rows {
        return Err(FormatError::invalid(
            "the texts do not read back as written",
        ));
    }
    Ok(Some(other.with_table(body)?.bytes))
}

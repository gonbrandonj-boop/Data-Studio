//! Quests between the episodes' forms: Episode 4's and 5's `NpcQuest.SData` of 3 results a
//! quest (`npc_quest_old.rs`), Episode 6's of 6 (`npc_quest.rs`), and
//! Episode 8's pair the client opens from `data\Npc`: the
//! body without its texts, and six `NpcQuestTrans_<language>` files whose section counts must all be the body's, or the
//! client does not start.
//!
//! 3 to 6: each result's bytes 0..24 and its next quest go where Episode 6's are (`npc_quest_old::RESULT_MAP`); the first
//! reward's count, which the client reads at 24, is 1 when that reward's type or id is
//! set, else 0; the second and third rewards (25..31) are 0; results 4-6 are empty as Episode 6's own file
//! stores them, every byte 0 and a text of no bytes. 6 to 3 drops a count equal to that rule's without a word and lists,
//! by quest, any other count, any second or third reward and any result after the third that is not empty.
//!
//! A text is kept as its file stores it. Episode 6's file and Episode 8's text files store a text without a NUL (all
//! 40,628 in a real EP6 NpcQuest.SData; Episode 8's files are read so too); the client reads up to the first NUL
//! either way.
//!
//! Into Episode 8 the table is written over Episode 8's own files, which the user chooses: the body is the
//! table's; each language keeps its own texts for an NPC or quest its files have, found as `Ep8Format::other_language`
//! finds them, and a new one gets the table's texts in all six. A language that does not fit its body refuses
//! the change.

use std::collections::HashSet;

use self::pair::{as_stored, into_ep8};
use super::ep8::{Held, without_nul};
use super::episode::{Change, Episode, Form, Lost, Target, promised};
use super::fields::cut;
use super::item::sample;
use super::npc_quest::{NpcQuestFile, QuestResult, RESULTS};
use super::{Kind, Output, envelope, npc_quest_old, plain};
use crate::error::{FormatError, Result};

const FILE: &str = "NpcQuest.SData";
const TRANS: &str = "NpcQuestTrans";
/// Episode 8's languages, as the sample client's text files name them.
const LANGUAGES: [&str; 6] = ["BRAZIL", "FRANCE", "GERMANY", "ITALY", "SPAIN", "USA"];
const OLD_RESULTS: usize = 3;
/// Episode 6's result bytes: the first reward's type and id, its count, the second and
/// third rewards.
const REWARD: [usize; 2] = [22, 23];
const COUNT: usize = 24;
const OTHER_REWARDS: std::ops::Range<usize> = 25..31;
/// Where a quest's maximum level is, and the values Episode 6's client reads as 80.
const MAXIMUM: usize = 2;
const RAISED: [u16; 2] = [60, 70];
const OVER: Option<&str> = Some("written over Episode 8's own files, which you choose");
const NOT_WRITTEN: &str = "NpcQuest.SData does not read back as written, so nothing was made";

pub(super) const TARGETS: &[Target] = &[
    Target {
        id: "ep4",
        label: "Episode 4 (NpcQuest.SData, 3 results a quest)",
        episode: Episode::Ep4,
        file: FILE,
        note: None,
    },
    Target {
        id: "ep5",
        label: "Episode 5 (NpcQuest.SData, 3 results a quest)",
        episode: Episode::Ep5,
        file: FILE,
        note: None,
    },
    Target {
        id: "ep6",
        label: "Episode 6 (NpcQuest.SData, 6 results a quest)",
        episode: Episode::Ep6,
        file: FILE,
        note: None,
    },
    Target {
        id: "ep8",
        label: "Episode 8 (NpcQuest.SData without its texts, and its six NpcQuestTrans files)",
        episode: Episode::Ep8,
        file: FILE,
        note: OVER,
    },
];

/// The form a quest file is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Episode 4's and 5's, 3 results a quest.
    Old,
    /// Episode 6's, 6 results a quest.
    Wide,
    /// Episode 8's body and one language's texts.
    Ep8,
}

impl Shape {
    fn of(target: &str) -> Self {
        match target {
            "ep4" | "ep5" => Self::Old,
            "ep8" => Self::Ep8,
            _ => Self::Wide,
        }
    }
}

/// A table's quests as read from its files.
struct Source {
    file: NpcQuestFile,
    shape: Shape,
    /// The plain file of an old or Episode 6 table.
    plain: Vec<u8>,
    /// The bytes after the last quest, or after the last text of Episode 8's text file; the client ignores them.
    rest: usize,
    /// The language of Episode 8's text file.
    language: Option<String>,
}

fn invalid(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message.into())
}

fn trans(language: &str) -> String {
    format!("{TRANS}_{language}.SData")
}

fn is_text(name: &str) -> bool {
    name.to_ascii_lowercase()
        .starts_with(&TRANS.to_ascii_lowercase())
}

/// The table in `source`: one `NpcQuest.SData` of 3 or 6 results, or Episode 8's body with one text file.
fn read(source: &[(String, Vec<u8>)]) -> Result<Source> {
    match source {
        [(_, bytes)] => one(plain(Kind::NpcQuest, bytes)?),
        [a, b] => pair(a, b),
        _ => Err(invalid(
            "NpcQuest.SData is one file, or Episode 8's with one NpcQuestTrans file",
        )),
    }
}

fn one(plain: Vec<u8>) -> Result<Source> {
    if let Some(file) = npc_quest_old::read(&plain) {
        return Ok(Source {
            file,
            shape: Shape::Old,
            plain,
            rest: 0,
            language: None,
        });
    }
    let file = NpcQuestFile::parse(&plain)?;
    let written = file.write();
    if !plain.starts_with(&written) {
        return Err(invalid(
            "NpcQuest.SData does not write back as it was read, so nothing was made",
        ));
    }
    Ok(Source {
        rest: plain.len() - written.len(),
        file,
        shape: Shape::Wide,
        plain,
        language: None,
    })
}

fn pair(a: &(String, Vec<u8>), b: &(String, Vec<u8>)) -> Result<Source> {
    let (body, texts) = match (is_text(&a.0), is_text(&b.0)) {
        (false, true) => (a, b),
        (true, false) => (b, a),
        _ => {
            return Err(invalid(
                "Episode 8's quests are NpcQuest.SData and one NpcQuestTrans file",
            ));
        }
    };
    let data = Held::read(body.0.clone(), &body.1);
    let words = Held::read(texts.0.clone(), &texts.1);
    let (file, rest) = NpcQuestFile::parse_ep8(data.legacy(), &words.body)?;
    let file = as_stored(file, without_nul);
    // A copy's name (`NpcQuestTrans_USA (2).SData`) still names its language: the letters after the underscore.
    let stem = texts.0.get(TRANS.len()..).unwrap_or_default();
    let language: String = (stem.trim_start_matches('_').chars())
        .take_while(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    Ok(Source {
        rest: rest.len(),
        file,
        shape: Shape::Ep8,
        plain: Vec::new(),
        language: LANGUAGES.contains(&language.as_str()).then_some(language),
    })
}

/// The first reward's count: 1 when its type or id is set.
fn rule(fixed: &[u8; 33]) -> u8 {
    u8::from(REWARD.iter().any(|&at| fixed[at] != 0))
}

/// An empty result as Episode 6's own file stores one: 33 zero bytes and a text of no bytes (the real EP6 sample: every
/// result 4-6 of its 3,051 quests).
fn empty() -> QuestResult {
    QuestResult {
        fixed: [0; 33],
        response: Vec::new(),
    }
}

fn is_empty(result: &QuestResult) -> bool {
    result.fixed == [0; 33] && cut(&result.response).is_empty()
}

/// An old file's quests with 6 results: each result's first reward counted, three empty results after them.
fn widened(mut file: NpcQuestFile) -> NpcQuestFile {
    for quest in &mut file.quests {
        for result in &mut quest.results {
            result.fixed[COUNT] = rule(&result.fixed);
        }
        quest.results.resize(RESULTS, empty());
    }
    file
}

/// What an old file has no place for, by quest (rows `quest` or `quest:result`), and the places of [`differences`]
/// those allow.
fn narrow_lost(file: &NpcQuestFile) -> (Vec<Lost>, HashSet<String>) {
    let (mut later, mut counts, mut rewards) = (Vec::new(), Vec::new(), Vec::new());
    for quest in &file.quests {
        if quest.results.iter().skip(OLD_RESULTS).any(|r| !is_empty(r)) {
            later.push(quest.id.to_string());
        }
        for (i, result) in quest.results.iter().take(OLD_RESULTS).enumerate() {
            let row = format!("{}:{}", quest.id, i + 1);
            if result.fixed[COUNT] != rule(&result.fixed) {
                counts.push(row.clone());
            }
            if result.fixed[OTHER_REWARDS].iter().any(|&b| b != 0) {
                rewards.push(row);
            }
        }
    }
    let lists = [
        (
            later,
            "results 4-6",
            "results 4-6 (Episode 4's and 5's file has 3 results a quest)",
            "quest",
        ),
        (
            counts,
            "reward 1 count",
            "reward 1 count (Episode 4's and 5's file keeps none: it reads back as 1 when the reward's type or id is \
             set, else 0)",
            "quest result",
        ),
        (
            rewards,
            "rewards 2 and 3",
            "rewards 2 and 3 (Episode 4's and 5's file has a place for one reward a result)",
            "quest result",
        ),
    ];
    let mut allowed = HashSet::new();
    let mut lost = Vec::new();
    for (rows, place, what, unit) in lists {
        allowed.extend(rows.iter().map(|row| format!("quest {row} {place}")));
        if !rows.is_empty() {
            lost.push(Lost {
                what: what.to_owned(),
                count: rows.len(),
                rows,
                unit,
            });
        }
    }
    (lost, allowed)
}

/// What 3 results to 6 fills in.
fn widen_filled(file: &NpcQuestFile) -> Vec<String> {
    let quests = file.quests.len();
    if quests == 0 {
        return Vec::new();
    }
    let results: Vec<&QuestResult> = file.quests.iter().flat_map(|q| &q.results).collect();
    let ones = results.iter().filter(|r| rule(&r.fixed) == 1).count();
    vec![
        format!(
            "reward 1 count: 1 in {ones} of {} quest results, where the reward's type or id is set, else 0; \
             Episode 4's and 5's file keeps no count",
            results.len()
        ),
        "rewards 2 and 3: 0 in every result; Episode 4's and 5's file has a place for one reward a result"
            .to_owned(),
        format!(
            "results 4-6: empty in all {quests} quests (every value 0, an empty response), as Episode 6's own file \
             stores an empty result"
        ),
    ]
}

/// The quests whose stored maximum level the other form's clients read otherwise, said when the form changes.
fn levels(file: &NpcQuestFile, into_old: bool) -> Option<String> {
    let maximum = |f: &[u8; 87]| u16::from_le_bytes([f[MAXIMUM], f[MAXIMUM + 1]]);
    let raised: Vec<String> = (file.quests.iter())
        .filter(|q| RAISED.contains(&maximum(&q.fixed)))
        .map(|q| q.id.to_string())
        .collect();
    let reads = match into_old {
        true => {
            "Episode 6's and 8's clients read it as 80; how Episode 4's and 5's read it is not known"
        }
        false => "Episode 6's and 8's clients read it as 80",
    };
    (!raised.is_empty()).then(|| {
        format!(
            "maximum level: 60 or 70 kept as stored in {} quest{} ({}); {reads}",
            raised.len(),
            if raised.len() == 1 { "" } else { "s" },
            sample(&raised)
        )
    })
}

/// The places `a` and `b` differ: `quest q results 4-6`, `quest q:r reward 1 count`, `quest q:r rewards 2 and 3`, any
/// other value of a result as `quest q:r`. A result a quest lacks counts as empty; results 4-6 compare their response by
/// its value.
fn differences(a: &NpcQuestFile, b: &NpcQuestFile) -> Vec<String> {
    let mut out = Vec::new();
    if a.groups != b.groups {
        out.push("the NPCs".to_owned());
    }
    if a.items != b.items {
        out.push("the items' quests".to_owned());
    }
    if a.quests.len() != b.quests.len() {
        out.push(format!(
            "{} quests, the file {}",
            a.quests.len(),
            b.quests.len()
        ));
    }
    let none = empty();
    for (x, y) in a.quests.iter().zip(&b.quests) {
        if (x.id, &x.texts, &x.fixed, &x.npc_texts) != (y.id, &y.texts, &y.fixed, &y.npc_texts) {
            out.push(format!("quest {}", x.id));
        }
        for r in 0..x.results.len().max(y.results.len()) {
            let (p, q) = (
                x.results.get(r).unwrap_or(&none),
                y.results.get(r).unwrap_or(&none),
            );
            if r >= OLD_RESULTS {
                if p.fixed != q.fixed || cut(&p.response) != cut(&q.response) {
                    out.push(format!("quest {} results 4-6", x.id));
                }
                continue;
            }
            let (f, g, row) = (&p.fixed, &q.fixed, format!("quest {}:{}", x.id, r + 1));
            let end = OTHER_REWARDS.end;
            if f[..COUNT] != g[..COUNT] || f[end..] != g[end..] || p.response != q.response {
                out.push(row.clone());
            }
            if f[COUNT] != g[COUNT] {
                out.push(format!("{row} reward 1 count"));
            }
            if f[OTHER_REWARDS] != g[OTHER_REWARDS] {
                out.push(format!("{row} rewards 2 and 3"));
            }
        }
    }
    out.dedup();
    out
}

/// The same form in another episode: the body as it is, only the envelope changes.
fn same_form(from: &Source, sealed: bool) -> Result<Change> {
    if from.shape == Shape::Old && npc_quest_old::write(from.file.clone()) != from.plain {
        return Err(invalid(
            "NpcQuest.SData does not write back as it was read, so nothing was made",
        ));
    }
    let bytes = match sealed {
        true => envelope::seal(&from.plain)?,
        false => from.plain.clone(),
    };
    if plain(Kind::NpcQuest, &bytes)? != from.plain {
        return Err(invalid(NOT_WRITTEN));
    }
    Ok(Change {
        outputs: vec![Output {
            name: FILE.to_owned(),
            bytes,
        }],
        same: true,
        fields: Vec::new(),
        ..Change::default()
    })
}

/// What the source has that a target of another form does not hold: the bytes after its last quest or text, and
/// Episode 8's other five languages.
fn source_lost(from: &Source, into: &str) -> Vec<Lost> {
    let note = |what: String| Lost {
        what,
        count: 0,
        rows: Vec::new(),
        unit: "quest",
    };
    let mut lost = Vec::new();
    if from.rest > 0 {
        let after = match from.shape {
            Shape::Ep8 => "the last text of the NpcQuestTrans file",
            _ => "the last quest",
        };
        lost.push(note(format!(
            "{} bytes after {after} (the client ignores them)",
            from.rest
        )));
    }
    if from.shape == Shape::Ep8 {
        let own = from.language.as_deref().unwrap_or_default();
        let one = match own {
            "" => "one language".to_owned(),
            own => format!("one language: {own}'s"),
        };
        let others = LANGUAGES.iter().filter(|l| **l != own);
        lost.extend(others.map(|l| note(format!("texts in {} ({into} holds {one})", trans(l)))));
    }
    lost
}

/// The quests `file` (6 results a quest) in Episode 4's and 5's form, read again and compared with the promise.
fn into_old(file: &NpcQuestFile) -> Result<(Vec<u8>, Vec<Lost>)> {
    let (lost, allowed) = narrow_lost(file);
    let mut made = file.clone();
    (made.quests.iter_mut()).for_each(|q| q.results.truncate(OLD_RESULTS));
    let out = npc_quest_old::write(made);
    let again = npc_quest_old::read(&out).map(widened);
    let again = again.ok_or_else(|| invalid(NOT_WRITTEN))?;
    promised(FILE, &differences(file, &again), |d| allowed.contains(d))?;
    Ok((out, lost))
}

/// The table `source` in the format `target`; `sealed`: whether an old or Episode 6 file is in the envelope.
/// Into Episode 8, the envelope of the body in `base`.
pub(super) fn change(
    source: &[(String, Vec<u8>)],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    let from = read(source)?;
    let to = Shape::of(target.id);
    if from.shape == to {
        if to == Shape::Ep8 {
            return Err(invalid(
                "these are Episode 8's quests already: Episode 8's files take no other copy of them here",
            ));
        }
        return same_form(&from, sealed);
    }
    let into = match target.episode {
        Episode::Ep4 => "Episode 4's NpcQuest.SData",
        Episode::Ep5 => "Episode 5's NpcQuest.SData",
        _ => "Episode 6's NpcQuest.SData",
    };
    let mut lost = source_lost(&from, into);
    let mut filled = Vec::new();
    let file = match from.shape {
        Shape::Old => {
            filled.extend(widen_filled(&from.file));
            filled.extend(levels(&from.file, false));
            widened(from.file)
        }
        _ => from.file,
    };
    let out = match to {
        Shape::Ep8 => {
            let made = into_ep8(&file, base)?;
            // What Episode 8's files lose opens the list (the scale first), then what the source had.
            let mut all = made.lost;
            all.extend(lost);
            filled.extend(made.filled);
            return Ok(Change {
                lost: all,
                filled,
                ..made
            });
        }
        Shape::Old => {
            let (out, narrow) = into_old(&file)?;
            lost.extend(narrow);
            filled.extend(levels(&file, true));
            out
        }
        Shape::Wide => {
            let out = file.write();
            if NpcQuestFile::parse(&out)? != file || npc_quest_old::is_old(&out) {
                return Err(invalid(NOT_WRITTEN));
            }
            out
        }
    };
    let bytes = if sealed {
        envelope::seal(&out)?
    } else {
        out.clone()
    };
    if plain(Kind::NpcQuest, &bytes)? != out {
        return Err(invalid(NOT_WRITTEN));
    }
    Ok(Change {
        outputs: vec![Output {
            name: FILE.to_owned(),
            bytes,
        }],
        lost,
        filled,
        same: false,
        fields: Vec::new(),
    })
}

/// The files a change into `target` is written over: Episode 8's body and its six text files.
pub(super) fn base_of(target: &str) -> Vec<String> {
    match Shape::of(target) {
        Shape::Ep8 => std::iter::once(FILE.to_owned())
            .chain(LANGUAGES.iter().map(|l| trans(l)))
            .collect(),
        _ => Vec::new(),
    }
}

/// The form of the quest table `source`: the targets of its results a quest, or Episode 8's. A quest's row has
/// no one length (its texts), so none is given.
pub(super) fn form(source: &[(String, Vec<u8>)]) -> Option<Form> {
    let targets = match read(source).ok()?.shape {
        Shape::Old => vec!["ep4", "ep5"],
        Shape::Wide => vec!["ep6"],
        Shape::Ep8 => vec!["ep8"],
    };
    Some(Form {
        row: None,
        levels: None,
        targets,
    })
}

/// Whether the targets `a` and `b` are one form, which [`form`] ticks together.
pub(super) fn one_form(a: &str, b: &str) -> bool {
    Shape::of(a) == Shape::of(b)
}

/// Whether the target `target` opens under its form's own rules (Episode 4's and 5's quests).
pub(super) fn old_rules(target: &str) -> bool {
    Shape::of(target) == Shape::Old
}

mod pair;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;

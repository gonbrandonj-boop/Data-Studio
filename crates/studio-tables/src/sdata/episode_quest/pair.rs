//! Episode 6's quests into Episode 8's seven files over Episode 8's own: the body is the table's;
//! each language keeps its own texts for an NPC or quest the files have, found as `Ep8Format::other_language` finds
//! them, and a new one gets the table's texts in all six. Each language's file is read again with the body, as the
//! client merges them, and compared with that promise.

use std::collections::{HashMap, HashSet, VecDeque};

use super::{FILE, LANGUAGES, TRANS, invalid, trans};
use crate::error::Result;
use crate::sdata::Output;
use crate::sdata::ep8::{Held, with_nul, without_nul};
use crate::sdata::ep8_file::Ep8Format;
use crate::sdata::episode::{Change, Lost};
use crate::sdata::fields::cut;
use crate::sdata::item::sample;
use crate::sdata::npc_quest::{NpcQuestFile, NpcRecord};
use crate::tables::text::CodePage;

/// The NPCs and quests of a table that Episode 8's files have too, by their place there: an NPC by its group, type and
/// id, a quest by its id, those listed twice in their order (as `ep8_languages.rs` `with_texts_of` finds them).
struct Matches {
    npcs: Vec<Vec<Option<usize>>>,
    quests: Vec<Option<usize>>,
}

fn npc_id(n: &NpcRecord) -> [u8; 3] {
    [n.fixed[0], n.fixed[1], n.fixed[2]]
}

/// An NPC as the lists name it: its type and template id.
fn npc_row(n: &NpcRecord) -> String {
    format!(
        "{}:{}",
        n.fixed[0],
        u16::from_le_bytes([n.fixed[1], n.fixed[2]])
    )
}

fn matches(now: &NpcQuestFile, base: &NpcQuestFile) -> Matches {
    let npcs = now.groups.iter().zip(&base.groups).map(|(npcs, had)| {
        let mut found: HashMap<[u8; 3], VecDeque<usize>> = HashMap::new();
        (had.iter().enumerate())
            .for_each(|(i, n)| found.entry(npc_id(n)).or_default().push_back(i));
        (npcs.iter())
            .map(|n| found.get_mut(&npc_id(n)).and_then(VecDeque::pop_front))
            .collect()
    });
    let mut found: HashMap<u16, VecDeque<usize>> = HashMap::new();
    (base.quests.iter().enumerate()).for_each(|(i, q)| found.entry(q.id).or_default().push_back(i));
    Matches {
        npcs: npcs.collect(),
        quests: (now.quests.iter())
            .map(|q| found.get_mut(&q.id).and_then(VecDeque::pop_front))
            .collect(),
    }
}

/// `file` with each text `text` of it: as the text file stores it (`ep8::without_nul` of what `parse_ep8` gives), or as
/// `parse_ep8` gives back what `write_ep8` stores.
pub(super) fn as_stored(mut file: NpcQuestFile, text: impl Fn(&[u8]) -> Vec<u8>) -> NpcQuestFile {
    let again = |t: &mut Vec<u8>| *t = text(t);
    for npc in file.groups.iter_mut().flatten() {
        npc.texts.iter_mut().for_each(again);
        npc.gates.iter_mut().for_each(|g| again(&mut g.label));
    }
    for quest in &mut file.quests {
        quest.texts.iter_mut().for_each(again);
        quest
            .results
            .iter_mut()
            .for_each(|r| again(&mut r.response));
        quest.npc_texts.iter_mut().for_each(again);
    }
    file
}

/// `file` with the texts of each row `theirs` has (by `found`): what one language's file must read back as.
fn with_texts(mut file: NpcQuestFile, theirs: &NpcQuestFile, found: &Matches) -> NpcQuestFile {
    for ((npcs, had), at) in file.groups.iter_mut().zip(&theirs.groups).zip(&found.npcs) {
        for (npc, m) in npcs.iter_mut().zip(at) {
            let Some(was) = m.map(|m| &had[m]) else {
                continue;
            };
            npc.texts.clone_from(&was.texts);
            for (gate, own) in npc.gates.iter_mut().zip(&was.gates) {
                gate.label.clone_from(&own.label);
            }
        }
    }
    for (quest, m) in file.quests.iter_mut().zip(&found.quests) {
        let Some(was) = m.map(|m| &theirs.quests[m]) else {
            continue;
        };
        quest.texts.clone_from(&was.texts);
        for (result, own) in quest.results.iter_mut().zip(&was.results) {
            result.response.clone_from(&own.response);
        }
        for (text, own) in quest.npc_texts.iter_mut().zip(&was.npc_texts) {
            text.clone_from(own);
        }
    }
    file
}

/// Each language of Episode 8's files: its file's name, its bytes, and its quests.
type Languages = Vec<(String, Vec<u8>, NpcQuestFile)>;

/// Episode 8's body in `base` and its six languages; refused when one is missing or does not fit the body.
fn ep8_base(base: &[(String, Vec<u8>)]) -> Result<(Vec<u8>, Languages)> {
    let find = |name: &str| {
        let found = base.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
        found.map(|(_, b)| b.clone()).ok_or_else(|| {
            invalid(format!(
                "{name} is not among Episode 8's files chosen: its client needs all seven, so nothing was made"
            ))
        })
    };
    let body = find(FILE)?;
    let held = Held::read(FILE.to_owned(), &body);
    let mut languages = Vec::new();
    for language in LANGUAGES {
        let name = trans(language);
        let bytes = find(&name)?;
        let texts = Held::read(name.clone(), &bytes);
        let file = NpcQuestFile::parse_ep8(held.legacy(), &texts.body).map(|(f, _)| f);
        languages.push((name, bytes, file));
    }
    // A body none of its six text files reads with is the body's fault (bytes after its last quest, say), not theirs.
    if let Some(e) = (languages.iter().map(|(.., f)| f.as_ref().err()))
        .collect::<Option<Vec<_>>>()
        .and_then(|all| all.first().copied())
    {
        return Err(invalid(format!(
            "Episode 8's NpcQuest.SData chosen reads with none of its six text files ({e}), so nothing was made"
        )));
    }
    (languages.into_iter())
        .map(|(name, bytes, file)| match file {
            Ok(file) => Ok((name, bytes, file)),
            Err(e) => Err(invalid(format!(
                "{name} does not fit Episode 8's NpcQuest.SData beside it ({e}): it cannot give its texts, so \
                 nothing was made"
            ))),
        })
        .collect::<Result<Languages>>()
        .map(|languages| (body, languages))
}

/// The language the studio reads Episode 8's files back in (`table_files.rs` `ep8_files`: `NpcQuestTrans_USA` first).
const READ_BACK: &str = "USA";

/// `n` `unit`s, or nothing for none.
fn counted(n: usize, unit: &str) -> Option<String> {
    (n > 0).then(|| format!("{n} {unit}{}", if n == 1 { "" } else { "s" }))
}

/// Every row of `rows` (a quest `7`, an NPC `1:7` by its type), runs of ids collapsed: `1:3-7, 2:1, 3052-3060`.
fn all_rows(mut rows: Vec<(Option<u8>, u16)>) -> String {
    rows.sort_unstable();
    let mut out = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        let (kind, start) = rows[at];
        let next = |i: usize| {
            rows[i + 1].0 == kind && u32::from(rows[i + 1].1) == u32::from(rows[i].1) + 1
        };
        while at + 1 < rows.len() && next(at) {
            at += 1;
        }
        let prefix = kind.map_or(String::new(), |k| format!("{k}:"));
        out.push(match rows[at].1 {
            end if end == start => format!("{prefix}{start}"),
            end => format!("{prefix}{start}-{end}"),
        });
        at += 1;
    }
    out.join(", ")
}

/// The NPCs and quests Episode 8's files have too whose text in `read_back` (the language the studio reads back) is not
/// the table's, an empty one included: each language keeps its own. Every row is named, not the first ten.
fn not_kept(file: &NpcQuestFile, read_back: &NpcQuestFile, found: &Matches) -> Vec<Lost> {
    let differs = |mine: &[u8], theirs: Option<&[u8]>| cut(mine) != cut(theirs.unwrap_or_default());
    let mut rows: [Vec<(Option<u8>, u16)>; 7] = Default::default();
    for ((npcs, had), at) in file.groups.iter().zip(&read_back.groups).zip(&found.npcs) {
        for (npc, m) in npcs.iter().zip(at) {
            let Some(own) = m.map(|m| &had[m]) else {
                continue;
            };
            let gates = (npc.gates.iter().enumerate())
                .any(|(k, g)| differs(&g.label, own.gates.get(k).map(|o| o.label.as_slice())));
            let unequal = [
                differs(&npc.texts[0], Some(&own.texts[0])),
                differs(&npc.texts[1], Some(&own.texts[1])),
                gates,
            ];
            let row = (
                Some(npc.fixed[0]),
                u16::from_le_bytes([npc.fixed[1], npc.fixed[2]]),
            );
            for (f, _) in unequal.iter().enumerate().filter(|(_, u)| **u) {
                rows[f].push(row);
            }
        }
    }
    for (quest, m) in file.quests.iter().zip(&found.quests) {
        let Some(own) = m.map(|m| &read_back.quests[m]) else {
            continue;
        };
        let responses = (quest.results.iter().enumerate()).any(|(r, res)| {
            differs(
                &res.response,
                own.results.get(r).map(|o| o.response.as_slice()),
            )
        });
        let texts = (quest.npc_texts.iter().enumerate())
            .any(|(k, t)| differs(t, own.npc_texts.get(k).map(Vec::as_slice)));
        let unequal = [
            differs(&quest.texts[0], Some(&own.texts[0])),
            differs(&quest.texts[1], Some(&own.texts[1])),
            responses,
            texts,
        ];
        for (f, _) in unequal.iter().enumerate().filter(|(_, u)| **u) {
            rows[3 + f].push((None, quest.id));
        }
    }
    let fields = [
        ("NPC name", "NPC"),
        ("NPC greeting", "NPC"),
        ("gate labels", "NPC"),
        ("quest name", "quest"),
        ("quest description", "quest"),
        ("quest responses", "quest"),
        ("quest NPC texts", "quest"),
    ];
    (fields.into_iter().zip(rows))
        .filter_map(|((field, unit), rows)| {
            let n = counted(rows.len(), unit)?;
            let verb = if rows.len() == 1 { "keeps" } else { "keep" };
            // Every row is in the line (`Lost::line` shows ten), so no count follows it.
            Some(Lost {
                what: format!(
                    "{field}: {n} {verb} Episode 8's {READ_BACK} text, not the table's ({})",
                    all_rows(rows)
                ),
                count: 0,
                rows: Vec::new(),
                unit,
            })
        })
        .collect()
}

/// The rows of Episode 8's files `base` the table does not have, removed from them; the table's rows they lack, which
/// get its own texts in all six languages.
fn rows_changed(
    file: &NpcQuestFile,
    base: &NpcQuestFile,
    found: &Matches,
) -> (Vec<Lost>, Vec<String>) {
    let kept: Vec<HashSet<usize>> = (found.npcs.iter())
        .map(|g| g.iter().flatten().copied().collect())
        .collect();
    let removed: Vec<String> = (base.groups.iter().zip(&kept))
        .flat_map(|(had, kept)| {
            (had.iter().enumerate())
                .filter(|(i, _)| !kept.contains(i))
                .map(|(_, n)| npc_row(n))
        })
        .collect();
    let kept: HashSet<usize> = found.quests.iter().flatten().copied().collect();
    let gone: Vec<String> = (base.quests.iter().enumerate())
        .filter(|(i, _)| !kept.contains(i))
        .map(|(_, q)| q.id.to_string())
        .collect();
    let said = [counted(removed.len(), "NPC"), counted(gone.len(), "quest")];
    let said: Vec<String> = said.into_iter().flatten().collect();
    let mut lost: Vec<Lost> = Vec::new();
    if !said.is_empty() {
        lost.push(Lost {
            what: format!(
                "{} that Episode 8's files have are removed: the table does not have them (the files chosen keep \
                 them)",
                said.join(" and ")
            ),
            count: 0,
            rows: Vec::new(),
            unit: "quest",
        });
    }
    lost.extend(
        [(removed, "NPC"), (gone, "quest")]
            .into_iter()
            .filter(|(rows, _)| !rows.is_empty())
            .map(|(rows, unit)| Lost {
                what: format!("removed {unit}s"),
                count: rows.len(),
                rows,
                unit,
            }),
    );
    let new_npcs: Vec<String> = (file.groups.iter().zip(&found.npcs))
        .flat_map(|(npcs, at)| {
            (npcs.iter().zip(at))
                .filter(|(_, m)| m.is_none())
                .map(|(n, _)| npc_row(n))
        })
        .collect();
    let new_quests: Vec<String> = (file.quests.iter().zip(&found.quests))
        .filter(|(_, m)| m.is_none())
        .map(|(q, _)| q.id.to_string())
        .collect();
    let filled = [(new_npcs, "NPC"), (new_quests, "quest")]
        .into_iter()
        .filter(|(rows, _)| !rows.is_empty())
        .map(|(rows, unit)| {
            format!(
                "texts of {} new {unit}{} ({}): the table's own, in all six languages; Episode 8's files have no row \
                 for them",
                rows.len(),
                if rows.len() == 1 { "" } else { "s" },
                sample(&rows)
            )
        })
        .collect();
    (lost, filled)
}

/// Episode 6's `file` as Episode 8's seven files over `base`, and what that does not keep and fills in.
pub(super) fn into_ep8(file: &NpcQuestFile, base: &[(String, Vec<u8>)]) -> Result<Change> {
    let (body, languages) = ep8_base(base)?;
    let found = matches(file, &languages[0].2);
    let (mut lost, filled) = rows_changed(file, &languages[0].2, &found);
    let both = [
        counted(found.npcs.iter().flatten().flatten().count(), "NPC"),
        counted(found.quests.iter().flatten().count(), "quest"),
    ];
    let both: Vec<String> = both.into_iter().flatten().collect();
    if !both.is_empty() {
        lost.push(Lost {
            what: format!(
                "texts of the {} that Episode 8's files have too: each language keeps its own, not the table's",
                both.join(" and ")
            ),
            count: 0,
            rows: Vec::new(),
            unit: "quest",
        });
    }
    let read_back = (languages
        .iter()
        .find(|(name, ..)| *name == trans(READ_BACK)))
    .map_or(&languages[0].2, |(_, _, f)| f);
    lost.extend(not_kept(file, read_back, &found));
    let (data, texts) = file.write_ep8();
    let data = Held::read(FILE.to_owned(), &body).with_legacy(&data)?.bytes;
    let format = Ep8Format {
        data: "NpcQuest",
        texts: Some(TRANS),
        page: CodePage::default(),
    };
    let made = Held::read(FILE.to_owned(), &data);
    let shown = as_stored(file.clone(), |t| with_nul(&without_nul(t)));
    let mut outputs = vec![Output {
        name: FILE.to_owned(),
        bytes: data.clone(),
    }];
    for (name, bytes, theirs) in &languages {
        let own = format
            .other_language((&body, bytes), (&data, &texts), bytes)
            .map_err(|e| invalid(format!("{name}: {e}, so nothing was made")))?
            .unwrap_or_else(|| bytes.clone());
        // Read as the client reads the pair: each section's count is the body's.
        let words = Held::read(name.clone(), &own);
        let again = NpcQuestFile::parse_ep8(made.legacy(), &words.body).map_err(|e| {
            invalid(format!(
                "{name} would not fit the body written ({e}), so nothing was made"
            ))
        })?;
        if again.0 != with_texts(shown.clone(), theirs, &found) {
            return Err(invalid(format!(
                "{name} would not read back as promised, so nothing was made"
            )));
        }
        outputs.push(Output {
            name: name.clone(),
            bytes: own,
        });
    }
    Ok(Change {
        outputs,
        lost,
        filled,
        same: false,
        fields: Vec::new(),
    })
}

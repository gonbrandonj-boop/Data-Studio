//! Quests between the episodes' forms, synthetic: 3 results to 6 and back byte for byte; the first
//! reward's count both ways; 6 to 3 lists result 4 by quest; Episode 6 into Episode 8 writes six NpcQuestTrans
//! files whose section counts are the body's, keeps the rows Episode 8 has in its own texts, and refuses a base language
//! that cannot give its texts; Episode 8 into Episode 6 lists the other five languages.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::envelope;
use crate::sdata::ep8::without_nul;
use crate::sdata::episode::{Change, change, form, targets};
use crate::sdata::npc_quest::{Gate, Links, NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use crate::sdata::{Kind, Output};

const LANGUAGES: [&str; 6] = ["BRAZIL", "FRANCE", "GERMANY", "ITALY", "SPAIN", "USA"];

fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text);
}

/// A text as Episode 6's file and Episode 8's text files store it: its bytes, no NUL (all 40,628 of a real
/// EP6 NpcQuest.SData).
fn text(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

/// An NPC of `group` with the template id `id`, named `name`.
fn npc(group: u8, id: u16, name: &str) -> NpcRecord {
    let [lo, hi] = id.to_le_bytes();
    NpcRecord {
        fixed: core::array::from_fn(|i| match i {
            0 => group,
            1 => lo,
            2 => hi,
            3 if group != 1 => 0,
            _ => i as u8 + 1,
        }),
        texts: [text(name), text("Hello.")],
        shop: if group == 1 { vec![[1, 2]] } else { Vec::new() },
        gates: if group == 2 {
            (0..3)
                .map(|g| Gate {
                    fixed: [g + 5; 18],
                    label: text("Town"),
                })
                .collect()
        } else {
            Vec::new()
        },
        links: [vec![1], Vec::new()],
    }
}

/// Result `r` of quest `q`: every byte set but the first reward's count and the second and third rewards, which an old
/// file has no place for; the first reward's type and id as given.
fn result(q: usize, r: usize, reward: (u8, u8)) -> QuestResult {
    let mut fixed: [u8; 33] = core::array::from_fn(|i| (i * 3 + q * 7 + r * 5 + 1) as u8);
    (fixed[22], fixed[23]) = reward;
    fixed[24..31].fill(0);
    QuestResult {
        fixed,
        response: text(&format!("Done {q} {r}")),
    }
}

/// Quest `id` named `name` with `results` results, the first rewarding item 3:4, the second item 0:9, the third none.
fn quest(id: u16, name: &str, results: usize) -> QuestRecord {
    let q = id as usize;
    let rewards = [(3, 4), (0, 9), (0, 0)];
    let mut list: Vec<QuestResult> = (0..3).map(|r| result(q, r, rewards[r])).collect();
    list.resize(
        results,
        QuestResult {
            fixed: [0; 33],
            response: Vec::new(),
        },
    );
    QuestRecord {
        id,
        texts: [text(name), text("Go there.")],
        fixed: core::array::from_fn(|i| (i * 5 + q * 11 + 1) as u8),
        results: list,
        npc_texts: (0..4).map(|k| text(&format!("Talk {q} {k}"))).collect(),
    }
}

/// A merchant, a gatekeeper, an item that starts quest 1, and `quests`.
fn quests(quests: Vec<QuestRecord>) -> NpcQuestFile {
    let mut groups = vec![Vec::new(); 13];
    groups[0].push(npc(1, 1, "Ann"));
    groups[1].push(npc(2, 1, "Gus"));
    let mut items = vec![Links::default(); 256 * 256];
    items[0x0101] = [vec![1], Vec::new()];
    NpcQuestFile {
        groups,
        items,
        quests,
    }
}

/// Episode 4's and 5's file of `file` (3 results a quest), written here as `npc_quest_old.rs` reads it: each result's
/// bytes 0-23 and 31-32, then the three responses, then the four NPC texts.
fn old(file: &NpcQuestFile) -> Vec<u8> {
    let mut out = NpcQuestFile {
        quests: Vec::new(),
        ..file.clone()
    }
    .write();
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(file.quests.len() as u32).to_le_bytes());
    for q in &file.quests {
        out.extend_from_slice(&q.id.to_le_bytes());
        q.texts.iter().for_each(|t| put_text(&mut out, t));
        out.extend_from_slice(&q.fixed);
        for r in &q.results[..3] {
            out.extend_from_slice(&r.fixed[..24]);
            out.extend_from_slice(&r.fixed[31..]);
        }
        q.results[..3]
            .iter()
            .for_each(|r| put_text(&mut out, &r.response));
        q.npc_texts.iter().for_each(|t| put_text(&mut out, t));
    }
    out
}

fn to(source: &[u8], target: &str) -> Change {
    let source = [("NpcQuest.SData".to_owned(), source.to_vec())];
    change(Kind::NpcQuest, &source, target, None, &[]).unwrap()
}

fn one(change: &Change) -> &[u8] {
    let [Output { name, bytes }] = &change.outputs[..] else {
        panic!("{} outputs", change.outputs.len())
    };
    assert_eq!(name, "NpcQuest.SData");
    bytes
}

/// Episode 6's file read again.
fn wide(bytes: &[u8]) -> NpcQuestFile {
    NpcQuestFile::parse(&envelope::open(bytes).unwrap()).unwrap()
}

#[test]
fn three_results_become_six_and_back_byte_for_byte() {
    let file = quests(vec![quest(1, "First", 3), quest(2, "Second", 3)]);
    let source = old(&file);
    let six = to(&source, "ep6");
    assert!(six.lost.is_empty(), "{:?}", six.lost);
    assert!(!six.same);
    let read = wide(one(&six));
    assert_eq!(read.quests.len(), 2);
    for (q, was) in read.quests.iter().zip(&file.quests) {
        assert_eq!((q.id, &q.texts, &q.fixed), (was.id, &was.texts, &was.fixed));
        assert_eq!(q.results.len(), 6);
        for (r, w) in q.results.iter().zip(&was.results) {
            assert_eq!(
                (&r.fixed[..24], &r.fixed[25..]),
                (&w.fixed[..24], &w.fixed[25..])
            );
            assert_eq!(r.response, w.response);
        }
        // Results 4-6 are empty as Episode 6's own are: every byte 0, a text of no bytes.
        for r in &q.results[3..] {
            assert_eq!((r.fixed, r.response.as_slice()), ([0; 33], &[][..]));
        }
        assert_eq!(q.npc_texts, was.npc_texts);
    }
    assert_eq!(read.groups, file.groups);
    assert_eq!(read.items, file.items);
    let said = six.filled.join("\n");
    for word in ["reward 1 count", "results 4-6", "rewards 2 and 3"] {
        assert!(said.contains(word), "{word}: {said}");
    }

    let back = to(one(&six), "ep4");
    assert!(back.lost.is_empty(), "{:?}", back.lost);
    assert_eq!(one(&back), source.as_slice(), "3 to 6 to 3 byte for byte");
}

#[test]
fn the_first_rewards_count_is_1_when_its_item_is_set_and_comes_back_by_that_rule() {
    let source = old(&quests(vec![quest(1, "First", 3)]));
    let six = wide(one(&to(&source, "ep6")));
    let counts: Vec<u8> = six.quests[0].results.iter().map(|r| r.fixed[24]).collect();
    // Item 3:4 and item 0:9 are set (type or id not 0); the third result has none.
    assert_eq!(counts, [1, 1, 0, 0, 0, 0]);

    // Back: a count equal to the rule's goes without a word; any other is listed by quest and result.
    let mut file = six.clone();
    file.quests[0].results[0].fixed[24] = 2;
    file.quests[0].results[1].fixed[24] = 0;
    file.quests[0].results[2].fixed[24] = 1;
    let back = to(&file.write(), "ep4");
    let lines: Vec<String> = back.lost.iter().map(|l| l.line()).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("reward 1 count")
            && lines[0].ends_with("3 quest results (1:1, 1:2, 1:3)"),
        "{lines:?}"
    );
}

#[test]
fn six_results_into_three_list_result_4_and_the_other_rewards_by_quest() {
    let mut file = quests(vec![
        quest(1, "First", 6),
        quest(2, "Second", 6),
        quest(3, "Third", 6),
    ]);
    for q in &mut file.quests {
        for r in &mut q.results[..3] {
            r.fixed[24] = u8::from(r.fixed[22] != 0 || r.fixed[23] != 0);
        }
    }
    file.quests[1].results[3].fixed[14] = 50;
    file.quests[2].results[5].response = text("Later.");
    file.quests[0].results[1].fixed[25..28].copy_from_slice(&[1, 2, 3]);
    let source = file.write();
    let made = to(&source, "ep5");
    let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("results 4-6") && l.ends_with("2 quests (2, 3)")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("rewards 2 and 3") && l.ends_with("1 quest result (1:2)")),
        "{lines:?}"
    );
    // Episode 5's client keeps its quests in the envelope; Episode 4's does not.
    assert!(envelope::is_enveloped(one(&made)));
    assert!(!envelope::is_enveloped(one(&to(&source, "ep4"))));

    // A quest that fits comes back byte for byte; the others lose exactly what was listed.
    let again = wide(one(&to(one(&made), "ep6")));
    assert_eq!(again.quests[0].results[0], file.quests[0].results[0]);
    assert_eq!(again.quests[1].results[3].fixed, [0; 33]);
}

#[test]
fn episode_6s_quests_have_their_own_form_and_targets() {
    let ids: Vec<&str> = targets(Kind::NpcQuest).iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6", "ep8"]);
    let file = quests(vec![quest(1, "First", 6)]);
    let named = |bytes: Vec<u8>| [("NpcQuest.SData".to_owned(), bytes)];
    let six = form(Kind::NpcQuest, &named(file.write())).unwrap();
    assert_eq!(six.targets, ["ep6"]);
    let three = form(Kind::NpcQuest, &named(old(&file))).unwrap();
    assert_eq!(three.targets, ["ep4", "ep5"]);
    // A quest's row has no one length.
    assert_eq!((six.row, three.row), (None, None));
}

/// Episode 8's pair of `file` with each language's texts named `<text> <language>`, the body in the envelope.
fn episode_8(file: &NpcQuestFile) -> Vec<(String, Vec<u8>)> {
    let (body, _) = file.write_ep8();
    let mut out = vec![("NpcQuest.SData".to_owned(), envelope::seal(&body).unwrap())];
    for lang in LANGUAGES {
        let mut named = file.clone();
        let rename = |t: &mut Vec<u8>| {
            if !t.is_empty() {
                *t = text(&format!("{} {lang}", String::from_utf8_lossy(t)));
            }
        };
        for n in named.groups.iter_mut().flatten() {
            n.texts.iter_mut().for_each(rename);
        }
        for q in &mut named.quests {
            q.texts.iter_mut().for_each(rename);
        }
        out.push((format!("NpcQuestTrans_{lang}.SData"), named.write_ep8().1));
    }
    out
}

/// Language `lang`'s quests of the change into Episode 8, read with the body as the client does, each text as stored.
fn language(made: &Change, lang: &str) -> NpcQuestFile {
    let find = |name: &str| {
        let found = made.outputs.iter().find(|o| o.name == name);
        found.unwrap_or_else(|| panic!("no {name}")).bytes.clone()
    };
    let body = envelope::open(&find("NpcQuest.SData")).unwrap();
    let texts = find(&format!("NpcQuestTrans_{lang}.SData"));
    let mut file = NpcQuestFile::parse_ep8(&body, &texts).unwrap().0;
    let stored = |t: &mut Vec<u8>| *t = without_nul(t);
    for n in file.groups.iter_mut().flatten() {
        n.texts.iter_mut().for_each(stored);
        n.gates.iter_mut().for_each(|g| stored(&mut g.label));
    }
    for q in &mut file.quests {
        q.texts.iter_mut().for_each(stored);
        q.results.iter_mut().for_each(|r| stored(&mut r.response));
        q.npc_texts.iter_mut().for_each(stored);
    }
    file
}

#[test]
fn episode_6_into_episode_8_writes_six_text_files_that_fit_its_body() {
    // Episode 8 has quest 1 and the gatekeeper; Episode 6's table renames quest 1 and adds quest 2 and an NPC.
    let mut ep8 = quests(vec![quest(1, "First", 6)]);
    ep8.groups[0].clear();
    let base = episode_8(&ep8);
    let mut ep6 = quests(vec![quest(1, "Renamed", 6), quest(2, "Second", 6)]);
    ep6.groups[4].push(npc(5, 1, "Eve"));
    let source = [(
        "NpcQuest.SData".to_owned(),
        envelope::seal(&ep6.write()).unwrap(),
    )];
    let made = change(Kind::NpcQuest, &source, "ep8", None, &base).unwrap();
    let names: Vec<&str> = made.outputs.iter().map(|o| o.name.as_str()).collect();
    let mut want = vec!["NpcQuest.SData".to_owned()];
    want.extend(LANGUAGES.map(|l| format!("NpcQuestTrans_{l}.SData")));
    assert_eq!(names, want);
    assert!(envelope::is_enveloped(&made.outputs[0].bytes));
    for lang in LANGUAGES {
        // The client's merge checks each section's count against the body's.
        let read = language(&made, lang);
        assert_eq!(read.quests.len(), 2);
        // A row Episode 8 has keeps its own texts in each language; a new one gets the table's in all six.
        assert_eq!(
            read.quests[0].texts[0],
            text(&format!("First {lang}")),
            "{lang}"
        );
        assert_eq!(read.quests[1].texts[0], text("Second"), "{lang}");
        assert_eq!(
            read.groups[1][0].texts[0],
            text(&format!("Gus {lang}")),
            "{lang}"
        );
        assert_eq!(read.groups[0][0].texts[0], text("Ann"), "{lang}");
        assert_eq!(read.groups[4][0].texts[0], text("Eve"), "{lang}");
        // Every value but the texts is the table's.
        let blank = |f: &NpcQuestFile| {
            let mut f = f.clone();
            for n in f.groups.iter_mut().flatten() {
                n.texts = Default::default();
                n.gates.iter_mut().for_each(|g| g.label.clear());
            }
            for q in &mut f.quests {
                q.texts = Default::default();
                q.results.iter_mut().for_each(|r| r.response.clear());
                q.npc_texts.iter_mut().for_each(Vec::clear);
            }
            f
        };
        assert_eq!(blank(&read), blank(&ep6));
    }
    let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
    assert!(
        lines.contains(
            &"quest name: 1 quest keeps Episode 8's USA text, not the table's (1)".to_owned()
        ),
        "{lines:?}"
    );
    assert!(
        made.filled.iter().any(|f| f.contains("all six languages")),
        "{:?}",
        made.filled
    );
}

#[test]
fn a_base_language_that_cannot_give_its_texts_refuses_the_whole_change() {
    let ep8 = quests(vec![quest(1, "First", 6)]);
    let mut base = episode_8(&ep8);
    // GERMANY's file has one quest less than the body: the client would not start with it.
    let short = NpcQuestFile {
        quests: Vec::new(),
        ..ep8.clone()
    };
    base[3].1 = short.write_ep8().1;
    let source = [("NpcQuest.SData".to_owned(), ep8.write())];
    let why = change(Kind::NpcQuest, &source, "ep8", None, &base).unwrap_err();
    assert!(
        why.to_string().contains("NpcQuestTrans_GERMANY.SData"),
        "{why}"
    );
    // A body none of its six text files reads with is named itself (here: bytes after its last quest).
    let mut base = episode_8(&ep8);
    let mut body = ep8.write_ep8().0;
    body.push(0);
    base[0].1 = envelope::seal(&body).unwrap();
    let why = change(Kind::NpcQuest, &source, "ep8", None, &base).unwrap_err();
    assert!(
        why.to_string()
            .contains("NpcQuest.SData chosen reads with none of its six text files"),
        "{why}"
    );
    // A missing language, or no base at all, refuses too.
    let base = episode_8(&ep8);
    let why = change(Kind::NpcQuest, &source, "ep8", None, &base[..6]).unwrap_err();
    assert!(why.to_string().contains("NpcQuestTrans_USA.SData"), "{why}");
    assert!(change(Kind::NpcQuest, &source, "ep8", None, &[]).is_err());
}

#[test]
fn episode_8_into_episode_6_lists_the_other_five_languages_and_comes_back() {
    let file = quests(vec![quest(1, "First", 6), quest(2, "Second", 6)]);
    let base = episode_8(&file);
    // A copy's name still names its language.
    let copy = ("NpcQuestTrans_USA (2).SData".to_owned(), base[6].1.clone());
    let source = [base[0].clone(), copy];
    let six = change(Kind::NpcQuest, &source, "ep6", None, &[]).unwrap();
    let lines: Vec<String> = six.lost.iter().map(|l| l.line()).collect();
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("_USA")), "{lines:?}");
    for lang in &LANGUAGES[..5] {
        assert!(
            lines
                .iter()
                .any(|l| l.contains(&format!("NpcQuestTrans_{lang}.SData"))),
            "{lang}: {lines:?}"
        );
    }
    let read = wide(one(&six));
    assert_eq!(read.quests[1].texts[0], text("Second USA"));
    // Into Episode 8 again over the files it came from: all seven byte for byte.
    let back = [("NpcQuest.SData".to_owned(), one(&six).to_vec())];
    let again = change(Kind::NpcQuest, &back, "ep8", None, &base).unwrap();
    let lines: Vec<String> = again.lost.iter().map(|l| l.line()).collect();
    // Only one line: every text is USA's own already.
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("texts of the 2 NPCs and 2 quests that Episode 8's files have too"),
        "{lines:?}"
    );
    for (o, (name, bytes)) in again.outputs.iter().zip(&base) {
        assert_eq!((&o.name, &o.bytes), (name, bytes), "{name}");
    }
    // Episode 8's pair is already Episode 8's.
    assert!(change(Kind::NpcQuest, &source, "ep8", None, &base).is_err());
}

#[test]
fn episode_6_into_episode_8_and_back_is_byte_for_byte_with_rows_episode_8_lacks() {
    // Over Episode 8's files with no NPC and no quest, every row is new: each language gets the table's texts.
    let empty = NpcQuestFile {
        groups: vec![Vec::new(); 13],
        items: vec![Links::default(); 256 * 256],
        quests: Vec::new(),
    };
    let base = episode_8(&empty);
    let file = quests(vec![quest(1, "First", 6), quest(2, "Second", 6)]);
    let source = envelope::seal(&file.write()).unwrap();
    let eight = change(
        Kind::NpcQuest,
        &[("NpcQuest.SData".to_owned(), source.clone())],
        "ep8",
        None,
        &base,
    )
    .unwrap();
    assert!(eight.lost.is_empty(), "{:?}", eight.lost);
    let pair = [eight.outputs[0].clone(), eight.outputs[3].clone()];
    let pair: Vec<(String, Vec<u8>)> = pair.into_iter().map(|o| (o.name, o.bytes)).collect();
    let back = change(Kind::NpcQuest, &pair, "ep6", None, &[]).unwrap();
    assert_eq!(one(&back), source.as_slice(), "6 to 8 to 6 byte for byte");
}

#[test]
fn the_same_form_in_another_episode_changes_only_the_envelope_and_levels_60_or_70_are_said() {
    let mut first = quest(1, "First", 3);
    first.fixed[2..4].copy_from_slice(&60u16.to_le_bytes());
    let source = old(&quests(vec![first, quest(2, "Second", 3)]));
    let five = to(&source, "ep5");
    assert!(five.same && five.lost.is_empty() && five.filled.is_empty());
    assert_eq!(envelope::open(one(&five)).unwrap(), source.as_slice());
    // Episode 6's client reads a stored 60 or 70 as 80; the value is kept as stored.
    let six = to(&source, "ep6");
    let said = six.filled.join("\n");
    assert!(
        said.contains("maximum level: 60 or 70 kept as stored in 1 quest (1)"),
        "{said}"
    );
    assert_eq!(wide(one(&six)).quests[0].fixed[2..4], 60u16.to_le_bytes());
}

#[test]
fn three_results_go_into_episode_8_through_six() {
    let empty = NpcQuestFile {
        groups: vec![Vec::new(); 13],
        items: vec![Links::default(); 256 * 256],
        quests: Vec::new(),
    };
    let file = quests(vec![quest(1, "First", 3)]);
    let source = [("NpcQuest.SData".to_owned(), old(&file))];
    let eight = change(Kind::NpcQuest, &source, "ep8", None, &episode_8(&empty)).unwrap();
    assert!(eight.lost.is_empty(), "{:?}", eight.lost);
    let said = eight.filled.join("\n");
    assert!(
        said.contains("reward 1 count") && said.contains("all six languages"),
        "{said}"
    );
    let read = language(&eight, "SPAIN");
    assert_eq!(read.quests[0].results.len(), 6);
    assert_eq!(read.quests[0].results[0].fixed[24], 1);
}

#[test]
fn into_episode_8_the_removals_come_first_and_every_row_keeping_episode_8s_text_is_named() {
    // Episode 8 has the merchant, the gatekeeper and quests 1-14; the table lacks the merchant and quest 14 and adds 20.
    let ep8 = quests((1..=14).map(|q| quest(q, &format!("Q{q}"), 6)).collect());
    let base = episode_8(&ep8);
    let mut table: Vec<QuestRecord> = (1..=13).map(|q| quest(q, &format!("Q{q}"), 6)).collect();
    // Quest 3's name is USA's own (kept, not listed); quest 4's is France's and quest 5's empty: USA keeps its own.
    table[2].texts[0] = text("Q3 USA");
    table[3].texts[0] = text("Q4 FRANCE");
    table[4].texts[0] = Vec::new();
    table.push(quest(20, "New", 6));
    let mut file = quests(table);
    file.groups[0].clear();
    let source = [(
        "NpcQuest.SData".to_owned(),
        envelope::seal(&file.write()).unwrap(),
    )];
    let made = change(Kind::NpcQuest, &source, "ep8", None, &base).unwrap();
    let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
    assert!(
        lines[0].starts_with("1 NPC and 1 quest that Episode 8's files have are removed"),
        "{lines:?}"
    );
    assert_eq!(
        lines[1..3],
        ["removed NPCs: 1 NPC (1:1)", "removed quests: 1 quest (14)"]
    );
    assert!(
        lines[3].starts_with("texts of the 1 NPC and 13 quests that Episode 8's files have too"),
        "{lines:?}"
    );
    // Every row is named, more than ten too.
    for line in [
        "NPC name: 1 NPC keeps Episode 8's USA text, not the table's (2:1)",
        "quest name: 12 quests keep Episode 8's USA text, not the table's (1-2, 4-13)",
    ] {
        assert!(lines.contains(&line.to_owned()), "{line}: {lines:?}");
    }
    let usa = language(&made, "USA");
    assert_eq!(usa.quests[3].texts[0], text("Q4 USA"));
    assert_eq!(usa.quests[13].texts[0], text("New"));
}

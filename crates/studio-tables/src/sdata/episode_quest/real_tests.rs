//! Quest formats on the sample clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for with
//! `--ignored`; unset, they fail), read only from their data.sah/data.saf into memory.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, VecDeque};

use super::{LANGUAGES, rule, trans};
use crate::sdata::envelope;
use crate::sdata::episode::{Change, change};
use crate::sdata::fields::cut;
use crate::sdata::npc_quest::NpcQuestFile;
use crate::sdata::tests::real_files;
use crate::sdata::{Kind, npc_quest_old};

type Files = Vec<(String, Vec<u8>)>;

/// Each client's `NpcQuest.SData` (Episode 8's: the one in `data\Npc`).
fn quests() -> Option<Vec<(&'static str, Vec<u8>)>> {
    real_files(b"\\npc\\npcquest.sdata")
}

/// Episode 8's seven quest files in its folder `folder` (`npc`, `binarysdata`), by the names a base has.
fn ep8(folder: &str) -> Option<Files> {
    let one = |name: &str| {
        let suffix = format!("\\{folder}\\{name}").to_ascii_lowercase();
        let found = real_files(suffix.as_bytes())?.into_iter();
        found
            .filter(|(c, _)| *c == "EP8")
            .map(|(_, b)| (name.to_owned(), b))
            .next()
    };
    let mut files = vec![one("NpcQuest.SData")?];
    for language in LANGUAGES {
        files.push(one(&trans(language))?);
    }
    Some(files)
}

fn named(bytes: &[u8]) -> Files {
    vec![("NpcQuest.SData".to_owned(), bytes.to_vec())]
}

fn to(source: &[(String, Vec<u8>)], target: &str, base: &[(String, Vec<u8>)]) -> Change {
    change(Kind::NpcQuest, source, target, None, base).unwrap()
}

fn wide(bytes: &[u8]) -> NpcQuestFile {
    NpcQuestFile::parse(&envelope::open(bytes).unwrap()).unwrap()
}

fn lines(change: &Change) -> Vec<String> {
    change.lost.iter().map(|l| l.line()).collect()
}

/// What decides whether an imported plain file gets the envelope: every client's own file does, cut short it does not.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_clients_quest_file_is_known_by_its_content() {
    let Some(files) = quests() else {
        return;
    };
    assert_eq!(files.len(), 4);
    for (client, bytes) in files {
        let plain = envelope::open(&bytes).unwrap();
        assert!(crate::sdata::file::is_npc_quest(&plain), "{client}");
        let cut = &plain[..plain.len() - 1];
        assert!(!crate::sdata::file::is_npc_quest(cut), "{client}, cut");
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn step_0_the_quest_files_and_how_episode_6_stores_its_texts() {
    let Some(all) = real_files(b"npcquest.sdata") else {
        return;
    };
    for (client, bytes) in &all {
        let sealed = envelope::is_enveloped(bytes);
        eprintln!(
            "{client} NpcQuest.SData: {} bytes, sealed {sealed}",
            bytes.len()
        );
    }
    for folder in ["npc", "binarysdata"] {
        let files = ep8(folder).unwrap();
        let names: Vec<String> = (files.iter())
            .map(|(n, b)| format!("{n} {} sealed {}", b.len(), envelope::is_enveloped(b)))
            .collect();
        eprintln!("EP8 {folder}: {}", names.join("; "));
    }
    let ep6 = quests()
        .unwrap()
        .into_iter()
        .find(|(c, _)| *c == "EP6")
        .unwrap();
    let file = wide(&ep6.1);
    let mut texts: Vec<&Vec<u8>> = Vec::new();
    for npc in file.groups.iter().flatten() {
        texts.extend(&npc.texts);
        texts.extend(npc.gates.iter().map(|g| &g.label));
    }
    for quest in &file.quests {
        texts.extend(&quest.texts);
        texts.extend(quest.results.iter().map(|r| &r.response));
        texts.extend(&quest.npc_texts);
    }
    let no_nul = texts.iter().filter(|t| t.last() != Some(&0)).count();
    let after_nul = texts.iter().filter(|t| cut(t).len() + 1 < t.len()).count();
    let results: Vec<_> = file.quests.iter().flat_map(|q| &q.results[3..]).collect();
    let used = (results.iter())
        .filter(|r| r.fixed != [0; 33] || !cut(&r.response).is_empty())
        .count();
    let later = (results.iter())
        .filter(|r| r.fixed == [0; 33] && cut(&r.response).is_empty() && !r.response.is_empty())
        .count();
    eprintln!(
        "EP6: {} quests, {} texts, {no_nul} without a NUL at the end, {after_nul} with bytes after the first NUL; \
         results 4-6: {} , {used} in use, of the empty ones {later} not stored as 33 zero bytes and a text of no bytes",
        file.quests.len(),
        texts.len(),
        results.len()
    );
    // Episode 6's own form, which a change into it keeps: texts without a NUL, results 4-6 empty so.
    assert_eq!((no_nul, after_nul, later), (texts.len(), 0, 0));
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_4_and_5_quests_become_6_results_and_back_byte_for_byte() {
    let Some(all) = quests() else {
        return;
    };
    for (client, target) in [("EP4", "ep4"), ("EP5", "ep5")] {
        let bytes = &all.iter().find(|(c, _)| *c == client).unwrap().1;
        let six = to(&named(bytes), "ep6", &[]);
        assert!(six.lost.is_empty(), "{client}: {:?}", lines(&six));
        let read = wide(&six.outputs[0].bytes);
        let back = to(&named(&six.outputs[0].bytes), target, &[]);
        assert!(back.lost.is_empty(), "{client}: {:?}", lines(&back));
        assert!(
            back.outputs[0].bytes == *bytes,
            "{client}: 3 to 6 to 3 byte for byte"
        );
        eprintln!(
            "{client}: {} quests to 6 results and back byte for byte; filled: {}",
            read.quests.len(),
            six.filled.join(" | ")
        );
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_4_to_6_agrees_with_episode_6s_own_quests_of_the_same_name() {
    let Some(all) = quests() else {
        return;
    };
    let of = |client: &str| all.iter().find(|(c, _)| *c == client).unwrap().1.clone();
    let four = wide(&to(&named(&of("EP4")), "ep6", &[]).outputs[0].bytes);
    let six = wide(&of("EP6"));
    let old = npc_quest_old::read(&envelope::open(&of("EP4")).unwrap()).unwrap();
    // A name both have: each of Episode 4's quests takes the first of Episode 6's of that name not taken.
    let mut by_name: HashMap<&[u8], VecDeque<usize>> = HashMap::new();
    (six.quests.iter().enumerate())
        .for_each(|(i, q)| by_name.entry(cut(&q.texts[0])).or_default().push_back(i));
    let pairs: Vec<(usize, usize)> = (four.quests.iter().enumerate())
        .filter_map(|(i, q)| Some((i, by_name.get_mut(cut(&q.texts[0]))?.pop_front()?)))
        .collect();
    // The same quest in both: the same id and the same name.
    let by_id: HashMap<u16, usize> = (six.quests.iter().enumerate())
        .map(|(j, q)| (q.id, j))
        .collect();
    let same: Vec<(usize, usize)> = (old.quests.iter().enumerate())
        .filter_map(|(i, q)| Some((i, *by_id.get(&q.id)?)))
        .filter(|&(i, j)| cut(&four.quests[i].texts[0]) == cut(&six.quests[j].texts[0]))
        .collect();
    for (way, pairs) in [("name", &pairs), ("id and name", &same)] {
        let (mut set, mut one, mut zero, mut item) = (0, 0, 0, 0);
        for &(i, j) in pairs {
            for r in 0..3 {
                let (x, y) = (
                    &four.quests[i].results[r].fixed,
                    &six.quests[j].results[r].fixed,
                );
                set += usize::from(rule(x) == 1);
                one += usize::from(rule(x) == 1 && y[24] == 1);
                zero += usize::from(rule(x) == 1 && y[24] == 0);
                item += usize::from(rule(x) == 1 && x[22..24] == y[22..24] && y[24] == 1);
            }
        }
        eprintln!(
            "matched by {way}: {} quests; Episode 4's first reward set in {set} results; Episode 6 counts 1 in {one} \
             ({item} the same item), 0 in {zero}",
            pairs.len()
        );
        if way == "id and name" {
            assert_eq!(zero, 0, "against Episode 6's own count");
        }
    }
    let (mut fixed, mut results, mut set, mut ones, mut later) = (0, 0, 0, 0, 0);
    let mut counts = Vec::new();
    for &(i, j) in &pairs {
        let (a, b) = (&four.quests[i], &six.quests[j]);
        fixed += usize::from(a.fixed == b.fixed);
        later += usize::from(b.results[3..].iter().all(|r| r.fixed == [0; 33]));
        for r in 0..3 {
            let (x, y) = (&a.results[r].fixed, &b.results[r].fixed);
            results += usize::from(x[..24] == y[..24] && x[25..] == y[25..]);
            set += usize::from(rule(y) == 1);
            ones += usize::from(rule(y) == 1 && y[24] == 1);
            if x[24] != y[24] {
                let id = old.quests[i].id;
                counts.push(format!(
                    "{id}:{} (reward {}:{}, EP6 {})",
                    r + 1,
                    y[22],
                    y[23],
                    y[24]
                ));
            }
        }
    }
    eprintln!(
        "{} quests of the same name: 87 bytes equal in {fixed}; results 1-3 equal but the count in {results} of {}; \
         Episode 6's results 4-6 all 0 in {later}; a reward set in {set} results, Episode 6 counts 1 in {ones}",
        pairs.len(),
        pairs.len() * 3
    );
    eprintln!(
        "{} reward counts differ: {}",
        counts.len(),
        counts.join(", ")
    );
    assert_eq!(pairs.len(), 1428);
    // Each where Episode 6's quest of that name has no first reward at all (another quest of the same name).
    assert_eq!(counts.len(), 23);
    assert!(
        counts.iter().all(|c| c.ends_with("(reward 0:0, EP6 0)")),
        "{counts:?}"
    );
}

/// `file` without its texts.
fn blank(mut file: NpcQuestFile) -> NpcQuestFile {
    for n in file.groups.iter_mut().flatten() {
        n.texts = Default::default();
        n.gates.iter_mut().for_each(|g| g.label.clear());
    }
    for q in &mut file.quests {
        q.texts = Default::default();
        q.results.iter_mut().for_each(|r| r.response.clear());
        q.npc_texts.clear();
    }
    file
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_6_into_episode_8_over_its_npc_files_and_back() {
    let (Some(all), Some(base)) = (quests(), ep8("npc")) else {
        return;
    };
    let ep6 = all.iter().find(|(c, _)| *c == "EP6").unwrap().1.clone();
    let eight = to(&named(&ep6), "ep8", &base);
    eprintln!(
        "EP6 into EP8: not kept: {:#?}\nfilled: {:#?}",
        lines(&eight),
        eight.filled
    );
    assert_eq!(eight.outputs.len(), 7);
    let body = envelope::open(&eight.outputs[0].bytes).unwrap();
    let mut counts = Vec::new();
    for output in &eight.outputs[1..] {
        let (file, _) = NpcQuestFile::parse_ep8(&body, &output.bytes).unwrap();
        counts.push(file.quests.len());
    }
    assert!(counts.iter().all(|&c| c == counts[0]), "{counts:?}");
    // Back through one language: every value but the texts Episode 8's rows keep is Episode 6's.
    let usa = [eight.outputs[0].clone(), eight.outputs[6].clone()].map(|o| (o.name, o.bytes));
    let back = to(&usa, "ep6", &[]);
    assert_eq!(lines(&back).len(), 5, "{:?}", lines(&back));
    let (was, now) = (wide(&ep6), wide(&back.outputs[0].bytes));
    let names = (now.quests.iter().zip(&was.quests))
        .filter(|(a, b)| a.texts[0] != b.texts[0])
        .count();
    eprintln!(
        "EP6 to EP8 to EP6 (USA): {} quests, {names} names are Episode 8's own; every other value the same",
        now.quests.len()
    );
    // The scale first: the removals, then the rows that keep their own texts, then each of those names.
    let said = lines(&eight);
    assert!(
        said[0].starts_with("625 NPCs and 1131 quests that Episode 8's files have are removed"),
        "{said:?}"
    );
    assert!(
        said[3]
            .starts_with("texts of the 1849 NPCs and 3051 quests that Episode 8's files have too"),
        "{said:?}"
    );
    let named = format!("quest name: {names} quests keep Episode 8's USA text, not the table's (");
    assert!(
        said.iter().any(|l| l.starts_with(&named)),
        "{named}: {said:?}"
    );
    assert!(
        blank(now) == blank(was),
        "EP6 to EP8 to EP6: a value other than a text changed"
    );
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_npc_quests_into_episode_6_list_five_languages_and_come_back_byte_for_byte() {
    let Some(base) = ep8("npc") else {
        return;
    };
    let source = [base[0].clone(), base[6].clone()];
    let six = to(&source, "ep6", &[]);
    eprintln!("EP8 Npc into EP6: {:#?}", lines(&six));
    assert_eq!(six.lost.len(), 5);
    let back = to(&named(&six.outputs[0].bytes), "ep8", &base);
    // Only one line: the table's texts are USA's own already.
    assert_eq!(lines(&back).len(), 1, "{:?}", lines(&back));
    for (made, (name, bytes)) in back.outputs.iter().zip(&base) {
        assert!(
            made.name == *name && made.bytes == *bytes,
            "{name} not byte for byte"
        );
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_damaged_binarysdata_set_cannot_be_a_base() {
    let (Some(all), Some(base)) = (quests(), ep8("binarysdata")) else {
        return;
    };
    let ep6 = all.iter().find(|(c, _)| *c == "EP6").unwrap().1.clone();
    let why = change(Kind::NpcQuest, &named(&ep6), "ep8", None, &base).unwrap_err();
    eprintln!("BinarySData as a base: {why}");
    assert!(why.to_string().contains("cannot give its texts"), "{why}");
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_6_into_episode_8_files_without_its_rows_and_back_byte_for_byte() {
    let Some(all) = quests() else {
        return;
    };
    let ep6 = all.iter().find(|(c, _)| *c == "EP6").unwrap().1.clone();
    // Episode 8's seven files with no NPC and no quest: every row of the table is new to them.
    let none = NpcQuestFile {
        groups: vec![Vec::new(); 13],
        items: vec![Default::default(); 256 * 256],
        quests: Vec::new(),
    };
    let (body, texts) = none.write_ep8();
    let mut base = vec![("NpcQuest.SData".to_owned(), envelope::seal(&body).unwrap())];
    base.extend(LANGUAGES.map(|l| (trans(l), texts.clone())));
    let eight = to(&named(&ep6), "ep8", &base);
    assert!(eight.lost.is_empty(), "{:?}", lines(&eight));
    for language in [1, 6] {
        let pair =
            [eight.outputs[0].clone(), eight.outputs[language].clone()].map(|o| (o.name, o.bytes));
        let back = to(&pair, "ep6", &[]);
        assert!(
            back.outputs[0].bytes == ep6,
            "{}: EP6 to EP8 to EP6 byte for byte",
            pair[1].0
        );
    }
    eprintln!(
        "EP6 to EP8 (over files without its rows) to EP6, through BRAZIL and USA: byte for byte"
    );
}

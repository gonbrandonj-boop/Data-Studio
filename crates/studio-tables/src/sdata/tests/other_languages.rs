//! The other languages of an Episode 8 table whose save added or removed rows ([`Ep8Format::other_language`]):
//! the rows that came or went come or go in each language, and every other row keeps that language's texts.

use super::super::ep8_file::Ep8Format;
use super::super::npc_quest::NpcQuestFile;
use super::more_tables::{ep8, ep8_texts, npc, npc_quests};
use super::*;

fn format(name: &str) -> Ep8Format {
    Ep8Format::of_name(name, CodePage::default()).unwrap().0
}

/// `DBMonsterData.SData` with a monster of each id of `ids`.
fn monsters(ids: &[i64]) -> Vec<u8> {
    let rows: Vec<[i64; 2]> = ids.iter().map(|&id| [id, 100]).collect();
    let rows: Vec<&[i64]> = rows.iter().map(|r| r.as_slice()).collect();
    ep8(&["id", "hp"], &rows)
}

/// `file` with every text in "German": `de ` before it.
fn german(file: &NpcQuestFile) -> NpcQuestFile {
    let de = |t: &mut Vec<u8>| *t = [b"de ", t.as_slice()].concat();
    let mut file = file.clone();
    for npc in file.groups.iter_mut().flatten() {
        npc.texts.iter_mut().for_each(de);
        npc.gates.iter_mut().for_each(|g| de(&mut g.label));
    }
    for quest in &mut file.quests {
        quest.texts.iter_mut().for_each(de);
        quest.results.iter_mut().for_each(|r| de(&mut r.response));
        quest.npc_texts.iter_mut().for_each(de);
    }
    file
}

/// The quests of [`npc_quests`] after a save in English: quest 2 and the last group's NPC removed, quest 4 and a merchant
/// added, quest 1 renamed.
fn edited() -> NpcQuestFile {
    let mut now = npc_quests();
    now.quests.remove(1);
    let mut four = now.quests[1].clone();
    (four.id, four.texts[0]) = (4, b"Quest 4\0".to_vec());
    now.quests.push(four);
    now.quests[0].texts[0] = b"Renamed\0".to_vec();
    now.groups[0].push(npc(50, 1));
    now.groups[12].clear();
    now
}

#[test]
fn quests_added_and_removed_reach_another_language_whose_other_texts_stay() {
    let was = npc_quests();
    let (data, usa) = was.write_ep8();
    let ger = [german(&was).write_ep8().1, b"tail".to_vec()].concat();
    let now = edited();
    let (data2, usa2) = now.write_ep8();

    let made = format("NpcQuest.SData").other_language((&data, &usa), (&data2, &usa2), &ger);
    let made = made.unwrap().expect("the German file changes");
    let (read, rest) = NpcQuestFile::parse_ep8(&data2, &made).expect("it fits the new quests");
    assert_eq!(rest, b"tail", "what follows the last text stays");
    let names: Vec<&[u8]> = read.quests.iter().map(|q| q.texts[0].as_slice()).collect();
    assert_eq!(names, [&b"de Quest 1\0"[..], b"de Quest 3\0", b"Quest 4\0"]);
    let de = german(&was);
    let mut expected = now.clone();
    expected.quests[0] = de.quests[0].clone();
    expected.quests[1] = de.quests[2].clone();
    expected.groups[0][..2].clone_from_slice(&de.groups[0]);
    expected.groups[1] = de.groups[1].clone();
    // As the files hold them: a text ends at its first NUL.
    let (data3, texts3) = expected.write_ep8();
    let expected = NpcQuestFile::parse_ep8(&data3, &texts3).unwrap().0;
    assert!(data3 == data2 && read.places() == now.places() && read == expected);
}

#[test]
fn a_save_that_adds_and_removes_no_row_leaves_the_other_languages() {
    let was = npc_quests();
    let (data, usa) = was.write_ep8();
    let ger = german(&was).write_ep8().1;
    let mut now = was.clone();
    now.quests[0].texts[0] = b"Renamed\0".to_vec();
    let (data2, usa2) = now.write_ep8();
    let quests = format("NpcQuest.SData");
    assert!(
        quests
            .other_language((&data, &usa), (&data2, &usa2), &ger)
            .unwrap()
            .is_none()
    );

    let columns = ["id", "name"];
    let usa = ep8_texts(&columns, &[(0, &[b"A"]), (1, &[b"B"])]);
    let usa2 = ep8_texts(&columns, &[(0, &[b"A2"]), (1, &[b"B"])]);
    let ger = ep8_texts(&columns, &[(0, &[b"A de"])]);
    let monsters = format("DBMonsterData.SData");
    let data = self::monsters(&[0, 1]);
    assert!(
        monsters
            .other_language((&data, &usa), (&data, &usa2), &ger)
            .unwrap()
            .is_none()
    );
}

#[test]
fn another_language_that_does_not_fit_the_quests_is_refused() {
    let was = npc_quests();
    let (data, usa) = was.write_ep8();
    let now = edited();
    let (data2, usa2) = now.write_ep8();
    // Already the new quests' texts, not the old ones'.
    let ger = german(&now).write_ep8().1;
    let refused = format("NpcQuest.SData").other_language((&data, &usa), (&data2, &usa2), &ger);
    let refused = refused.unwrap_err().to_string();
    assert!(
        refused.contains("does not fit the quests as they were"),
        "{refused}"
    );
}

#[test]
fn monsters_added_and_removed_reach_another_language_by_their_key() {
    let columns = ["id", "name", "other"];
    let usa = ep8_texts(
        &columns,
        &[(0, &[b"A", b"a"]), (1, &[b"B", b"b"]), (2, &[b"C", b"c"])],
    );
    let usa2 = ep8_texts(
        &columns,
        &[(0, &[b"A", b"a"]), (2, &[b"C2", b"c"]), (3, &[b"D", b"d"])],
    );
    // Another order of columns and rows, and a row the table does not hold.
    let theirs = ["id", "other", "name"];
    let ger = ep8_texts(
        &theirs,
        &[
            (9, &[b"z", b"Z de"]),
            (0, &[b"a", b"A de"]),
            (1, &[b"b", b"B de"]),
            (2, &[b"c", b"C de"]),
        ],
    );
    let monsters = format("DBMonsterData.SData");
    let (data, data2) = (self::monsters(&[0, 1, 2]), self::monsters(&[0, 2, 3]));
    let made = monsters
        .other_language((&data, &usa), (&data2, &usa2), &ger)
        .unwrap();
    let expected = ep8_texts(
        &theirs,
        &[
            (9, &[b"z", b"Z de"]),
            (0, &[b"a", b"A de"]),
            (2, &[b"c", b"C de"]),
            (3, &[b"d", b"D"]),
        ],
    );
    assert!(made.as_deref() == Some(&expected[..]));

    // A language that has the new key already keeps its own text for it.
    let own = ep8_texts(&theirs, &[(1, &[b"b", b"B de"]), (3, &[b"d", b"D de"])]);
    let made = monsters
        .other_language((&data, &usa), (&data2, &usa2), &own)
        .unwrap();
    assert!(made.as_deref() == Some(&ep8_texts(&theirs, &[(3, &[b"d", b"D de"])])[..]));
}

/// A monster removed in a language that has no text row for it (a gap, as GER's 9 items) leaves the other
/// languages too, found by the data file's rows; and each language's gap is counted.
#[test]
fn a_monster_removed_where_its_language_has_no_row_leaves_the_others() {
    let columns = ["id", "name"];
    let ger = ep8_texts(&columns, &[(0, &[b"A de"])]);
    let usa = ep8_texts(&columns, &[(0, &[b"A"]), (1, &[b"B"])]);
    let monsters = format("DBMonsterData.SData");
    let (data, data2) = (self::monsters(&[0, 1]), self::monsters(&[0]));
    let made = monsters
        .other_language((&data, &ger), (&data2, &ger), &usa)
        .unwrap();
    assert!(made.as_deref() == Some(&ep8_texts(&columns, &[(0, &[b"A"])])[..]));
    let gaps = monsters.rows_without_texts(&data, &[&usa, &ger]).unwrap();
    assert_eq!(gaps, Some(vec![0, 1]));
    let quests = format("NpcQuest.SData");
    assert_eq!(quests.rows_without_texts(&data, &[&usa]).unwrap(), None);
}

/// As it was before, and still is for a file opened alone on the disk (`table_files.rs` `save_file`): quests
/// removed from an Episode 8 NpcQuest are saved, its one text file with them, and the save warns that a text file of
/// another language still has the old ones.
#[test]
fn a_file_saved_alone_keeps_its_rows_and_warns_about_the_other_languages() {
    let (data, usa) = npc_quests().write_ep8();
    let quests = format("NpcQuest.SData");
    let table = quests.open(&data, Some(&usa), LAYOUT, &layouts()).unwrap();
    let mut doc = TableDocument::decode(&table, &layouts()).unwrap();
    rows_mut(&mut doc, "quests").pop();
    let mut notes = Vec::new();
    let (data2, usa2) = quests
        .write(&doc, &data, Some(&usa), &layouts(), &mut notes)
        .unwrap();
    let read = NpcQuestFile::parse_ep8(&data2, &usa2.unwrap()).unwrap().0;
    assert_eq!(read.quests.len(), 2);
    let warned = notes
        .iter()
        .any(|n| n.contains(super::super::file::OTHER_TEXTS) && super::super::file::on_save(n));
    assert!(warned, "{notes:?}");
}

/// Whether quests' texts fit is told without making the table ([`Ep8Format::quest_texts_fit`]): the same answer, in the
/// same words, as opening them, for texts cut short and with bytes changed.
#[test]
fn quest_texts_fit_when_they_open() {
    let (data, usa) = npc_quests().write_ep8();
    let (quests, layouts) = (format("NpcQuest.SData"), layouts());
    let cut = (0..=usa.len()).step_by(5).map(|n| usa[..n].to_vec());
    let changed = (0..usa.len()).step_by(11).flat_map(|at| {
        [0, 0xFF, usa[at] ^ 1].map(|byte| {
            let mut texts = usa.clone();
            texts[at] = byte;
            texts
        })
    });
    let (mut fitting, mut not) = (0, 0);
    for texts in cut.chain(changed) {
        let fits = quests
            .quest_texts_fit(&data, &texts, LAYOUT, &layouts)
            .map_err(|e| e.to_string());
        let opens = quests.open(&data, Some(&texts), LAYOUT, &layouts);
        assert_eq!(fits, opens.map(drop).map_err(|e| e.to_string()));
        match fits {
            Ok(()) => fitting += 1,
            Err(_) => not += 1,
        }
    }
    assert!(fitting > 10 && not > 10, "{fitting} {not}");
}

/// Texts that fit their quests but make them larger than a file may be are refused, as opening them is.
#[test]
fn quest_texts_too_large_do_not_fit() {
    let mut file = npc_quests();
    let quest = file.quests[0].clone();
    let data = |f: &NpcQuestFile| f.write_ep8().0;
    file.quests = vec![quest; 300];
    let small = file.write_ep8().1;
    for quest in &mut file.quests {
        quest.texts[0] = [vec![b'x'; 60_000], vec![0]].concat();
    }
    let large = file.write_ep8().1;
    let (quests, layouts) = (format("NpcQuest.SData"), layouts());
    let fits = |texts: &[u8]| quests.quest_texts_fit(&data(&file), texts, LAYOUT, &layouts);
    assert!(fits(&small).is_ok());
    let why = fits(&large).unwrap_err().to_string();
    assert!(why.contains("16 MiB"), "{why}");
}

/// A list over the game's 100 places is refused, in Episode 8's files and in a plain NpcQuest.SData; a file that has
/// more already is saved with another change, and only one more of them is refused.
#[test]
fn a_list_over_the_games_hundred_places_is_refused() {
    let over = |file: &mut NpcQuestFile, n: usize| {
        file.groups[0][1].shop = vec![[1, 2]; n];
        file.items[0x1905] = [vec![3; n], vec![]];
    };
    let save = |was: &NpcQuestFile, now: &NpcQuestFile| {
        let quests = format("NpcQuest.SData");
        let ((data, usa), (edited, texts)) = (was.write_ep8(), now.write_ep8());
        let table = quests.open(&edited, Some(&texts), LAYOUT, &layouts());
        let doc = TableDocument::decode(&table.unwrap(), &layouts()).unwrap();
        let made = quests.write(&doc, &data, Some(&usa), &layouts(), &mut Vec::new());
        let plain = super::super::envelope::seal(&was.write()).unwrap();
        let (_, format) = super::opened("NpcQuest.SData", &plain);
        let old = format.write(&doc, &plain, &layouts(), &mut Vec::new());
        let (made, old) = (made.map(drop), old.map(drop));
        assert_eq!(
            made.as_ref().map_err(ToString::to_string),
            old.as_ref().map_err(ToString::to_string)
        );
        made.map_err(|e| e.to_string())
    };
    let [was, mut full, mut more, mut renamed] = [0; 4].map(|_| npc_quests());
    over(&mut full, 100);
    assert_eq!(save(&was, &full), Ok(()));
    over(&mut more, 101);
    let refused = save(&full, &more).unwrap_err();
    assert!(
        refused.contains("NPC 1:2 would sell 101 goods") && refused.contains("Take out 1"),
        "{refused}"
    );
    more.groups[0][1].shop.truncate(100);
    let refused = save(&full, &more).unwrap_err();
    assert!(
        refused.contains("item 25:5 would start 101 quests"),
        "{refused}"
    );
    // Of a list that was too long already, only what came to it has to go.
    let mut longer = [0; 2].map(|_| npc_quests());
    over(&mut longer[0], 150);
    over(&mut longer[1], 151);
    let refused = save(&longer[0], &longer[1]).unwrap_err();
    assert!(refused.contains("Take out 1, "), "{refused}");
    // What the file had already never stops a save of something else.
    over(&mut more, 101);
    over(&mut renamed, 101);
    renamed.groups[0][0].fixed[4] ^= 1;
    assert_eq!(save(&more, &renamed), Ok(()));
    let mut moved = renamed.clone();
    moved.groups[0].remove(0);
    assert_eq!(save(&renamed, &moved), Ok(()));
}

/// An import tells a quest file by what it holds, Episode 8's without its texts too.
#[test]
fn a_quest_file_is_told_by_its_content() {
    let quests = npc_quests();
    let (ep8, texts) = quests.write_ep8();
    let is = super::super::file::is_npc_quest;
    assert!(is(&quests.write()) && is(&ep8));
    assert!(!is(&texts) && !is(b"QUESTS") && !is(&ep8[..ep8.len() - 1]));
}

/// A product that took a removed one's goods id, or swapped it with another, keeps its own texts in every language.
#[test]
fn a_products_texts_follow_it_to_its_new_goods_id() {
    let data = |products: &[(i64, &'static str)]| {
        let rows: Vec<_> = products
            .iter()
            .map(|&(id, code)| (id, code, 5, 5))
            .collect();
        super::more_tables::ep8_products(&rows)
    };
    let texts = |products: &[(i64, &str)], word: &str| {
        let words: Vec<_> = (products.iter())
            .map(|(_, code)| format!("{word} {code}").into_bytes())
            .collect();
        let cells: Vec<[&[u8]; 2]> = words.iter().map(|w| [&w[..], &b""[..]]).collect();
        let rows: Vec<(i64, &[&[u8]])> = (products.iter().zip(&cells))
            .map(|((id, _), c)| (*id, &c[..]))
            .collect();
        ep8_texts(&["ProductName", "text"], &rows)
    };
    let was = [(1, "A"), (2, "B"), (3, "C"), (4, "D")];
    for now in [
        &[(1, "A"), (2, "D"), (3, "C")][..],
        &[(1, "B"), (2, "A"), (3, "C"), (4, "D")],
        &[(1, "A"), (2, "C"), (3, "D")],
    ] {
        let made = format("DBItemSellData.SData")
            .other_language(
                (&data(&was), &texts(&was, "the")),
                (&data(now), &texts(now, "the")),
                &texts(&was, "der"),
            )
            .unwrap()
            .expect("its rows changed");
        let sorted = |bytes: &[u8]| {
            let mut rows = super::super::ep8::Texts::parse(bytes, &["goods_id"])
                .unwrap()
                .rows;
            rows.sort();
            rows
        };
        assert_eq!(sorted(&made), sorted(&texts(now, "der")), "{now:?}");
    }
    // A new product at a removed one's goods id cannot be told from one whose code was edited: the other languages keep
    // the old one's texts. Saved without the old one first, the new one gets the saved language's.
    let other = |was: &[(i64, &'static str)], now: &[(i64, &'static str)], theirs: &[u8]| {
        format("DBItemSellData.SData")
            .other_language(
                (&data(was), &texts(was, "the")),
                (&data(now), &texts(now, "the")),
                theirs,
            )
            .unwrap()
            .unwrap_or_else(|| theirs.to_vec())
    };
    let words = |bytes: &[u8], key: i64| {
        let rows = super::super::ep8::Texts::parse(bytes, &["goods_id"])
            .unwrap()
            .rows;
        let row = rows.into_iter().find(|r| r.0 == [key]).unwrap();
        String::from_utf8(row.1[0].clone()).unwrap()
    };
    let now = [(1, "A"), (2, "B"), (3, "N"), (4, "D")];
    let at_once = other(&was, &now, &texts(&was, "der"));
    assert_eq!(words(&at_once, 3), "der C");
    let gone = [(1, "A"), (2, "B"), (4, "D")];
    let twice = other(&gone, &now, &other(&was, &gone, &texts(&was, "der")));
    assert_eq!(words(&twice, 3), "the N");
    assert_eq!(words(&twice, 4), "der D");
}

/// A new row's texts reach a language that is read in another code page as the text that was typed, in that file's
/// page, and never as the saved language's bytes; a text that page has no letters for refuses, naming the row, the
/// column and both pages. Made-up names.
#[test]
fn a_new_rows_texts_reach_a_file_of_another_page_as_text_or_not_at_all() {
    let page = |label: &str| CodePage::from_label(label).unwrap();
    let (gbk, korean) = (page("GBK"), page("EUC-KR"));
    let columns = ["id", "name"];
    // 大王 is in both pages, with other bytes in each.
    let both = (
        gbk.encode_exact("大王").unwrap(),
        korean.encode_exact("大王").unwrap(),
    );
    assert_ne!(both.0, both.1);
    let usa = ep8_texts(&columns, &[(0, &[b"A"])]);
    let usa2 = ep8_texts(&columns, &[(0, &[b"A"]), (1, &[&both.0])]);
    let ger = ep8_texts(&columns, &[(0, &[b"A de"])]);
    let monsters = format("DBMonsterData.SData");
    let (data, data2) = (self::monsters(&[0]), self::monsters(&[0, 1]));
    let made = monsters
        .other_language_in((&data, &usa), (&data2, &usa2), &ger, (gbk, korean))
        .unwrap();
    let expected = ep8_texts(&columns, &[(0, &[b"A de"]), (1, &[&both.1])]);
    assert!(made.as_deref() == Some(&expected[..]));
    // Read in one page, the bytes go as they are, as they always did.
    let same = monsters
        .other_language_in((&data, &usa), (&data2, &usa2), &ger, (gbk, gbk))
        .unwrap();
    let expected = ep8_texts(&columns, &[(0, &[b"A de"]), (1, &[&both.0])]);
    assert!(same.as_deref() == Some(&expected[..]));

    // 骑 is a letter GBK has and EUC-KR has not.
    let only = gbk.encode_exact("骑士").unwrap();
    let usa3 = ep8_texts(&columns, &[(0, &[b"A"]), (1, &[&only])]);
    let why = monsters
        .other_language_in((&data, &usa), (&data2, &usa3), &ger, (gbk, korean))
        .unwrap_err()
        .to_string();
    for part in ["骑士", "GBK", "EUC-KR", "name", "1"] {
        assert!(why.contains(part), "{part}: {why}");
    }
}

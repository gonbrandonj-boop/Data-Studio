//! Monster formats on the sample clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for with
//! `--ignored`; unset, they fail), read only from their data.sah/data.saf into memory: the columns of
//! Episode 8's DBMonsterData, and each client's Monster.SData in the other episodes' forms.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;

use crate::sdata::ep8::{Db, Held, texts_of};
use crate::sdata::ep8_tables::{monster_fields, monsters};
use crate::sdata::episode::{Change, change};
use crate::sdata::monster::{COLOUR_SLOTS, MonsterFile, NEW_COLOUR, TAIL};
use crate::sdata::tests::real_files;
use crate::sdata::{Kind, envelope, episode_db::LANGUAGES};

/// Episode 8's file whose path ends in `suffix`.
fn ep8(suffix: &str) -> Option<Vec<u8>> {
    let files = real_files(suffix.to_ascii_lowercase().as_bytes())?;
    Some(files.into_iter().find(|(c, _)| *c == "EP8").unwrap().1)
}

/// Which of DBMonsterData's columns hold the 31 bytes, whether it has the four colour columns, and the
/// columns no legacy file holds; the text files' columns; Episode 8's legacy Monster.SData's colours and empty records.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn step_0_the_columns_of_episode_8s_db_monster_data() {
    let Some(data) = ep8("\\binarysdata\\dbmonsterdata.sdata") else {
        return;
    };
    let mut spec = monsters();
    let colour = [
        "colortype:1",
        "colorhue:2",
        "colorsaturation:1",
        "colorlight:1",
    ];
    let mut at = TAIL;
    for c in colour {
        let (name, width) = c.split_once(':').unwrap();
        let width: usize = width.parse().unwrap();
        spec.fields.push((name.to_owned(), at, width));
        at += width;
    }
    let files = [Held::read("DBMonsterData.SData".into(), &data)];
    let db = Db::open(spec, &files).unwrap();
    let missing: Vec<&str> = db.missing().iter().map(|m| m.0).collect();
    let fields: Vec<String> = monster_fields().into_iter().map(|f| f.0).collect();
    let unread = db.unread_columns();
    eprintln!("DBMonsterData: {} rows", db.records().unwrap().len());
    eprintln!("the 31 bytes' columns: {fields:?}; of those and the colour, missing: {missing:?}");
    eprintln!("{} columns no field reads: {unread:?}", unread.len());
    for (name, keys) in db.unread() {
        eprintln!("  {name}: not 0 in {} rows", keys.len());
    }
    for (name, width, keys) in db.cut_cells() {
        eprintln!("  {name}: {} rows too large for {width} bytes", keys.len());
    }
    for lang in LANGUAGES {
        let name = format!("DBMonsterText_{lang}.SData");
        let Some(text) = ep8(&format!("\\binarysdata\\{name}")) else {
            eprintln!("{name}: none");
            continue;
        };
        let held = Held::read(name.clone(), &text);
        let rows = texts_of(&held, &monsters()).unwrap();
        eprintln!("{name}: {} rows", rows.len());
    }
    let legacy = ep8("\\monster\\monster.sdata").unwrap();
    let file = MonsterFile::parse(&envelope::open(&legacy).unwrap()).unwrap();
    let default = file.colours.iter().filter(|c| **c == NEW_COLOUR).count();
    let empty: Vec<usize> = (0..file.monsters.len())
        .filter(|&i| {
            let m = &file.monsters[i];
            m.tail == [0; TAIL] && m.name.iter().all(|&b| b == 0)
        })
        .collect();
    let empty_colours: Vec<[u8; 5]> = empty.iter().map(|&i| file.colours[i]).collect();
    eprintln!(
        "EP8 Monster.SData: {} monsters, {} colours, {default} of them {NEW_COLOUR:?}; {} empty records, colours {:?}",
        file.monsters.len(),
        file.colours.len(),
        empty.len(),
        &empty_colours[..empty_colours.len().min(12)]
    );
    let names: Vec<&str> = COLOUR_SLOTS.iter().map(|(n, _)| *n).collect();
    eprintln!("colour fields: {names:?}");
    assert_eq!(file.colours.len(), 4774);
}

/// Each client's Monster.SData, as stored.
fn monster_sdata() -> Option<Vec<(&'static str, Vec<u8>)>> {
    let files = real_files(b"\\monster\\monster.sdata")?;
    assert_eq!(files.len(), 4);
    Some(files)
}

fn to(client: &str, bytes: &[u8], target: &str, sealed: Option<bool>) -> Change {
    let source = [("Monster.SData".to_owned(), bytes.to_vec())];
    let made = change(Kind::Monster, &source, target, sealed, &[]);
    made.unwrap_or_else(|e| panic!("{client} -> {target}: {e}"))
}

fn parsed(made: &Change) -> MonsterFile {
    MonsterFile::parse(&envelope::open(&made.outputs[0].bytes).unwrap()).unwrap()
}

/// Episode 6's 5,047 monsters as Episode 8's legacy file keep every 31-byte record (name and bytes as stored), each with
/// the colour the game draws without one, and come back byte for byte.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_6_into_36_keeps_every_31_byte_record() {
    let Some(files) = monster_sdata() else {
        return;
    };
    let (_, ep6) = files.iter().find(|(c, _)| *c == "EP6").unwrap();
    let was = MonsterFile::parse(&envelope::open(ep6).unwrap()).unwrap();
    let made = to("EP6", ep6, "ep8", None);
    assert!(made.lost.is_empty());
    let wide = parsed(&made);
    assert_eq!(wide.monsters.len(), 5047);
    assert_eq!(wide.monsters, was.monsters);
    assert!(wide.colours.iter().all(|c| *c == NEW_COLOUR));
    let back = to("EP6", &made.outputs[0].bytes, "ep6", None);
    assert!(back.lost.is_empty());
    assert!(
        back.outputs[0].bytes == *ep6,
        "EP6 -> 36 -> 31 is not EP6's file"
    );
    eprintln!(
        "EP6 -> 36: {} monsters, every 31-byte record kept; back to 31: byte for byte",
        wide.monsters.len()
    );
}

/// Episode 8's legacy file in 31 bytes lists, by colour field, the monsters whose colour is not 1, 0, 50, 0; the 31
/// bytes and names stay as stored.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8_into_31_lists_the_monsters_with_another_colour() {
    let Some(files) = monster_sdata() else {
        return;
    };
    let (_, ep8) = files.iter().find(|(c, _)| *c == "EP8").unwrap();
    let was = MonsterFile::parse(&envelope::open(ep8).unwrap()).unwrap();
    let other: Vec<usize> = (0..was.colours.len())
        .filter(|&i| was.colours[i] != NEW_COLOUR)
        .collect();
    for target in ["ep4", "ep5", "ep6"] {
        let made = to("EP8", ep8, target, None);
        let narrow = parsed(&made);
        assert!(narrow.colours.is_empty());
        assert_eq!(narrow.monsters, was.monsters);
        let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
        assert!(lines.iter().all(|l| l.starts_with("color")), "{lines:?}");
        if target == "ep6" {
            for l in &lines {
                eprintln!("EP8 -> 31, not kept: {l}");
            }
        }
    }
    // The monsters of the lines are exactly those with another colour, field by field.
    for (name, at, width) in super::colour_fields() {
        let drawn = crate::sdata::fields::read_int(&NEW_COLOUR, at, width);
        let n = (was.colours.iter())
            .filter(|c| crate::sdata::fields::read_int(&c[..], at, width) != drawn)
            .count();
        let lines = to("EP8", ep8, "ep6", None).lost;
        let line = lines.iter().map(|l| l.line()).find(|l| l.starts_with(name));
        match n {
            0 => assert!(line.is_none(), "{name}"),
            n => assert!(line.unwrap().contains(&format!(": {n} monster")), "{name}"),
        }
    }
    eprintln!(
        "EP8 Monster.SData: {} monsters, {} with another colour than 1, 0, 50, 0",
        was.monsters.len(),
        other.len()
    );
    assert_eq!(other.len(), 324);
}

/// Episodes 4, 5 and 6 change into their own and each other's 31-byte form and through Episode 8's 36 back, byte for
/// byte, nothing listed; Episode 8's into its own, the same.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episodes_4_5_and_6_convert_to_themselves_unchanged() {
    let Some(files) = monster_sdata() else {
        return;
    };
    for (client, bytes) in &files {
        let own = client.to_ascii_lowercase();
        let made = to(client, bytes, &own, None);
        assert!(
            made.same && made.lost.is_empty() && made.filled.is_empty(),
            "{client}"
        );
        assert!(
            made.outputs[0].bytes == *bytes,
            "{client} into its own form"
        );
        let body = envelope::open(bytes).unwrap();
        for target in ["ep4", "ep5", "ep6", "ep8"] {
            if *client == "EP8" && target != "ep8" {
                continue;
            }
            let there = to(client, bytes, target, None);
            assert!(there.lost.is_empty(), "{client} -> {target}");
            let back = to(client, &there.outputs[0].bytes, &own, None);
            assert!(back.lost.is_empty(), "{client} -> {target} -> back");
            assert!(
                back.outputs[0].bytes == *bytes,
                "{client} -> {target} -> back"
            );
            assert!(envelope::open(&back.outputs[0].bytes).unwrap() == body);
        }
        eprintln!("{client}: into its own form and through 31 and 36 back, byte for byte");
    }
}

/// The DB files and one text file, named as the change wants them.
fn binary_sdata() -> Option<Vec<(String, Vec<u8>)>> {
    let mut files = vec![(
        "DBMonsterData.SData".to_owned(),
        ep8("\\binarysdata\\dbmonsterdata.sdata")?,
    )];
    for lang in LANGUAGES {
        let name = format!("DBMonsterText_{lang}.SData");
        files.push((name.clone(), ep8(&format!("\\binarysdata\\{name}"))?));
    }
    Some(files)
}

/// Episode 8's DBMonsterData with its USA names as 36 bytes against its legacy Monster.SData on the ids both have (the
/// agreement printed; they are two revisions, 5,098 rows and 4,774 monsters); DB -> 36 -> DB over the same seven files
/// byte for byte.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_db_monsters_against_its_monster_sdata() {
    let (Some(files), Some(legacy)) = (binary_sdata(), ep8("\\monster\\monster.sdata")) else {
        return;
    };
    let usa = [files[0].clone(), files[6].clone()];
    let made = change(Kind::Monster, &usa, "ep8", Some(false), &[]).unwrap();
    for l in &made.lost {
        eprintln!("DB -> 36, not kept: {}", l.line());
    }
    let db = MonsterFile::parse(&made.outputs[0].bytes).unwrap();
    let old = MonsterFile::parse(&envelope::open(&legacy).unwrap()).unwrap();
    let shared = db.monsters.len().min(old.monsters.len());
    let (mut whole, mut tail, mut colour) = (0, 0, 0);
    for i in 0..shared {
        let same_tail = db.monsters[i].tail == old.monsters[i].tail;
        let same_colour = db.colours[i] == old.colours[i];
        tail += usize::from(same_tail);
        colour += usize::from(same_colour);
        whole += usize::from(same_tail && same_colour);
    }
    eprintln!(
        "DBMonsterData {} monsters, Monster.SData {}, {shared} ids in both: {whole} with the same 36 bytes, {tail} the same 31, {colour} the same colour",
        db.monsters.len(),
        old.monsters.len()
    );
    for (i, lang) in LANGUAGES.iter().enumerate() {
        let source = [files[0].clone(), files[i + 1].clone()];
        let named = change(Kind::Monster, &source, "ep8", Some(false), &[]).unwrap();
        let named = MonsterFile::parse(&named.outputs[0].bytes).unwrap();
        let same = (0..shared)
            .filter(|&i| named.monsters[i].name == old.monsters[i].name)
            .count();
        eprintln!("{lang} names the same as Monster.SData's: {same} of {shared}");
    }
    // Most of the ids both have hold the same record: a wrong place would make none agree.
    assert!(
        tail * 2 > shared && colour * 2 > shared,
        "{tail} {colour} of {shared}"
    );
    // DB -> 36 -> DB over the seven files: byte for byte, nothing more listed.
    let wide = [("Monster.SData".to_owned(), made.outputs[0].bytes.clone())];
    let back = change(Kind::Monster, &wide, "ep8-db", None, &files).unwrap();
    assert!(
        back.lost.is_empty(),
        "{:?}",
        back.lost.iter().map(|l| l.line()).collect::<Vec<_>>()
    );
    assert_eq!(back.outputs.len(), 7);
    for (out, (name, bytes)) in back.outputs.iter().zip(&files) {
        assert_eq!(&out.name, name);
        assert!(out.bytes == *bytes, "{name} is not byte for byte");
    }
    eprintln!("DB -> 36 -> DB: the seven files byte for byte");
}

/// Episode 8's legacy Monster.SData written over its own BinarySData: every monster's 36 bytes come back from the files,
/// and a name no language keeps is counted in the list, which is printed.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_36_into_its_db_lists_what_it_does_not_keep() {
    let (Some(files), Some(legacy)) = (binary_sdata(), ep8("\\monster\\monster.sdata")) else {
        return;
    };
    let source = [("Monster.SData".to_owned(), legacy.clone())];
    let made = change(Kind::Monster, &source, "ep8-db", None, &files).unwrap();
    let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
    for l in &lines {
        eprintln!(
            "36 -> DB, not kept: {}",
            l.chars().take(240).collect::<String>()
        );
    }
    for f in &made.filled {
        eprintln!(
            "36 -> DB, filled in: {}",
            f.chars().take(240).collect::<String>()
        );
    }
    // Rows that keep Episode 8's other columns under another model or level.
    let by_id = |made: &Change| {
        made.filled
            .iter()
            .find(|f| f.starts_with("exp, money"))
            .cloned()
    };
    assert!(by_id(&made).unwrap().contains(" of 385 monsters ("));
    let (_, ep6) = monster_sdata()
        .unwrap()
        .into_iter()
        .find(|(c, _)| *c == "EP6")
        .unwrap();
    let ep6 = change(
        Kind::Monster,
        &[("Monster.SData".to_owned(), ep6)],
        "ep8-db",
        None,
        &files,
    )
    .unwrap();
    let words = by_id(&ep6).unwrap();
    eprintln!(
        "EP6 -> DB, filled in: {}",
        words.chars().take(160).collect::<String>()
    );
    assert!(words.contains(" of 1146 monsters ("), "{words}");
    let old = MonsterFile::parse(&envelope::open(&legacy).unwrap()).unwrap();
    let mut kept: Vec<HashSet<Vec<u8>>> = vec![HashSet::new(); old.monsters.len()];
    for l in 0..LANGUAGES.len() {
        let pair =
            [&made.outputs[0], &made.outputs[l + 1]].map(|o| (o.name.clone(), o.bytes.clone()));
        let back = change(Kind::Monster, &pair, "ep8", Some(false), &[]).unwrap();
        let back = MonsterFile::parse(&back.outputs[0].bytes).unwrap();
        for (i, m) in old.monsters.iter().enumerate() {
            assert_eq!(back.monsters[i].tail, m.tail, "{i}");
            assert_eq!(back.colours[i], old.colours[i], "{i}");
            kept[i].insert(back.monsters[i].name.clone());
        }
    }
    let nowhere = (old.monsters.iter().enumerate())
        .filter(|(i, m)| !kept[*i].contains(&m.name))
        .count();
    let listed = lines.iter().find(|l| l.starts_with("name (not kept"));
    match nowhere {
        0 => assert!(listed.is_none()),
        n => assert!(listed.unwrap().contains(&format!(": {n} monster")), "{n}"),
    }
    eprintln!("36 -> DB: {nowhere} names no language keeps, each listed");
}

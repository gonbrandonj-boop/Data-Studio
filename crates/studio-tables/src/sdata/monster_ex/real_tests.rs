//! The real samples, read in place and never written: `STUDIO_MONSTER_EX` is their folder.

use super::*;
use crate::sdata::{Kind, file, monster::MonsterFile, plain};
use crate::tables::legacy_layout::{LAYOUT, store as layouts};
use crate::tables::{Session, TableDocument};

fn read(name: &str) -> Vec<u8> {
    let dir = std::env::var_os("STUDIO_MONSTER_EX").expect("STUDIO_MONSTER_EX is not set");
    std::fs::read(std::path::Path::new(&dir).join(name)).unwrap()
}

#[test]
#[ignore = "needs STUDIO_MONSTER_EX, the folder of the real samples"]
fn both_samples_save_unchanged_byte_for_byte() {
    let (store, page) = (layouts().unwrap(), CodePage::default());
    for (name, rows, wide) in [
        ("DBMonsterDataEx.sdata", 5055, true),
        ("MonsterEx - ep5.sdata", 5056, false),
    ] {
        let bytes = read(name);
        let parsed = MonsterExFile::parse(&bytes).unwrap();
        assert_eq!(
            (parsed.monsters.len(), parsed.colours.is_some()),
            (rows, wide)
        );
        let (table, format) = file::open(name, &bytes, LAYOUT, &store, page).unwrap();
        let session = Session::open(&table, &store, page).unwrap();
        let saved = session.save_bytes(&store).unwrap();
        let doc = TableDocument::decode(&saved, &store).unwrap();
        let saved = format.write(&doc, &bytes, &store, &mut Vec::new()).unwrap();
        assert!(saved == bytes, "{name} changed");
        // Written from its columns alone, with no original bytes to lean on.
        let mut notes = Vec::new();
        let made = from_doc(&doc.schema, &doc.root, Some(&parsed), page, &mut notes).unwrap();
        assert!(
            made.write() == bytes && notes.is_empty(),
            "{name}: {notes:?}"
        );
        eprintln!(
            "{name}: {rows} monsters, {} bytes, saved the same",
            bytes.len()
        );
    }
}

/// [`CLIENT`], the colours and the health are the same in every monster of both pairs.
#[test]
#[ignore = "needs STUDIO_MONSTER_EX, the folder of the real samples"]
fn the_fields_the_client_holds_too_are_the_same() {
    let (store, page) = (layouts().unwrap(), CodePage::default());
    // `DBMonsterData.SData` of the folder is a Monster.SData of 36 bytes a record under Episode 8's name, and its first
    // row is monster 1.
    for (server, client, first) in [
        ("DBMonsterDataEx.sdata", "DBMonsterData.SData", 1),
        ("MonsterEx - ep5.sdata", "Monster - edited ep5.SData", 0),
    ] {
        let ex = MonsterExFile::parse(&read(server)).unwrap();
        let bytes = read(client);
        let file = MonsterFile::parse(&plain(Kind::Monster, &bytes).unwrap()).unwrap();
        assert_eq!(file.monsters.len(), ex.monsters.len());
        let (table, _) = file::open("Monster.SData", &bytes, LAYOUT, &store, page).unwrap();
        let doc = TableDocument::decode(&table, &store).unwrap();
        let rows = tables_of(&doc.schema, &doc.root, "monsters").unwrap();
        for (i, m) in ex.monsters.iter().enumerate() {
            let at = m.id as usize - first;
            let was = &file.monsters[at];
            assert_eq!(cut(&was.name), cut(&m.name), "{server} {}", m.id);
            let hp = read_int(&was.tail, 5, 4) as i64;
            assert_eq!(m.value("hp"), Some(hp), "{server} {}", m.id);
            for (column, field) in &CLIENT[1..] {
                let held = int_of(&doc.schema, &rows[at], field).unwrap() as i64;
                assert_eq!(m.value(column), Some(held), "{server} {} {column}", m.id);
            }
            if let Some(colours) = &ex.colours {
                assert_eq!(colours[i], file.colours[at], "{server} {}", m.id);
            }
        }
        eprintln!(
            "{server} and {client}: {} monsters agree",
            ex.monsters.len()
        );
    }
}

#[test]
#[ignore = "needs STUDIO_MONSTER_EX, the folder of the real samples"]
fn the_script_is_shstudios_byte_for_byte() {
    let ex = MonsterExFile::parse(&read("DBMonsterDataEx.sdata")).unwrap();
    let none = script::Negatives::new();
    let over = script::too_large(&ex, &none);
    eprintln!(
        "too large for the server: {} {:?}",
        over.len(),
        over.first()
    );
    let (made, _) = script::write(script::Form::ShStudio, &ex, &ex, &none, "Test").unwrap();
    let want = read("monster.sql");
    let at = made.iter().zip(&want).position(|(a, b)| a != b);
    assert!(
        made == want,
        "{} bytes, want {}; first difference at {at:?}",
        made.len(),
        want.len()
    );
    eprintln!("monster.sql: {} bytes, the same", made.len());
    let (whole, counts) = script::write(script::Form::Everything, &ex, &ex, &none, "Test").unwrap();
    let rows = |sql: &[u8]| -> Vec<Vec<u8>> {
        let lines = sql
            .split(|b| *b == b'\n')
            .filter(|l| l.starts_with(b"INSERT"));
        lines.map(<[u8]>::to_vec).collect()
    };
    // The same but for the numbers shStudio writes below 0.
    let turned = script::turned(&ex);
    let monsters: std::collections::HashSet<&str> =
        turned.iter().filter_map(|t| t.split(',').next()).collect();
    let (ours, theirs) = (rows(&whole), rows(&want));
    let differ = ours.iter().zip(&theirs).filter(|(a, b)| a != b).count();
    assert_eq!((ours.len(), differ), (theirs.len(), monsters.len()));
    eprintln!(
        "below 0 in shStudio's: {} {:?}",
        turned.len(),
        script::first_of(&turned)
    );
    assert_eq!((counts.added, counts.places), (5055, 45495));
}

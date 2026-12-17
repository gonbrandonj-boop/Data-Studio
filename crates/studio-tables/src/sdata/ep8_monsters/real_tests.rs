//! The real samples of Episode 8: `STUDIO_EP8_MONSTERS` is a client's `BinarySData` folder, with the
//! `DBMonsterDataEx.sdata` shStudio made of the same monsters where there is one. Run for each client.

use super::*;
use crate::sdata::monster_ex::{self as ex, MonsterExFile, script};

fn read(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var("STUDIO_EP8_MONSTERS").expect("STUDIO_EP8_MONSTERS");
    std::fs::read(std::path::Path::new(&dir).join(name)).ok()
}

#[test]
#[ignore = "needs STUDIO_EP8_MONSTERS, the BinarySData folder of an Episode 8 client"]
fn a_clients_own_file_is_read_whole_and_written_as_a_script() {
    let data = read("DBMonsterData.SData").unwrap();
    let usa = read("DBMonsterText_USA.SData");
    let label = if usa.is_some() { "windows-1252" } else { "gbk" };
    let text = usa.or_else(|| read("DBMonsterText_CHN.SData")).unwrap();
    let page = CodePage::from_label(label).unwrap();
    let file = Ep8Monsters::read(&data, Some(&text)).unwrap();
    let lacks: Vec<&str> = (COLUMNS.iter().map(|c| c.0))
        .filter(|c| file.at(c).is_none())
        .collect();
    assert!(lacks.is_empty(), "{lacks:?}");
    let others: Vec<&str> = file.others().collect();
    eprintln!(
        "{} monsters, {} places, {others:?}",
        file.ids().count(),
        file.places()
    );
    let (bytes, counts, notes) = script::write_ep8(&file, page, "Test").unwrap();
    eprintln!("{} bytes, {counts:?}\n{}", bytes.len(), notes.join("\n"));
    assert_eq!(counts.added, file.ids().count());
    assert!(counts.places >= counts.added * ex::PLACES);
}

/// Of the columns both files have, what differs; shStudio's has two bytes of most numbers.
#[test]
#[ignore = "needs STUDIO_EP8_MONSTERS, the BinarySData folder of an Episode 8 client"]
fn shstudios_file_of_the_same_monsters_agrees() {
    let Some(theirs) = read("DBMonsterDataEx.sdata") else {
        return;
    };
    let theirs = MonsterExFile::parse(&theirs).unwrap();
    let file = Ep8Monsters::read(&read("DBMonsterData.SData").unwrap(), None).unwrap();
    let mut differ: HashMap<&str, (usize, String)> = HashMap::new();
    let (mut both, mut compared) = (0, 0);
    for monster in &theirs.monsters {
        let Some(values) = file.values(i64::from(monster.id)) else {
            continue;
        };
        both += 1;
        for (column, value) in values {
            let Some(theirs) = monster.value(column) else {
                continue;
            };
            compared += 1;
            let bits = COLUMNS
                .iter()
                .find(|c| c.0 == column)
                .map_or(32, |c| c.2 * 8);
            if (value ^ theirs) & ((1 << bits) - 1) != 0 {
                let first = || (0, format!("{}: {value} / {theirs}", monster.id));
                differ.entry(column).or_insert_with(first).0 += 1;
            }
        }
    }
    let total: usize = differ.values().map(|d| d.0).sum();
    eprintln!(
        "{} of theirs, {both} in both, {total} of {compared} values differ: {differ:#?}",
        theirs.monsters.len()
    );
    assert!(total * 100 < compared, "{total} of {compared}");
}

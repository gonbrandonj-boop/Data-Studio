//! The real samples of Episode 8 (`ep8_monsters/real_tests.rs`). Run for each client.

use super::tests::{cell, open, save};
use super::*;
use crate::tables::Step;

#[test]
#[ignore = "needs STUDIO_EP8_MONSTERS, the BinarySData folder of an Episode 8 client"]
fn a_clients_own_file_is_edited_and_saved_back() {
    let dir = std::env::var("STUDIO_EP8_MONSTERS").expect("STUDIO_EP8_MONSTERS");
    let read = |name: &str| std::fs::read(std::path::Path::new(&dir).join(name)).ok();
    let data = read("DBMonsterData.SData").unwrap();
    let text = read("DBMonsterText_USA.SData").or_else(|| read("DBMonsterText_CHN.SData"));
    let text = text.unwrap();
    let file = Data::parse(&Held::read("DBMonsterData.SData".to_owned(), &data).body).unwrap();
    // No field of the record but those read whole is wider in the file than in the record.
    let spec = crate::sdata::ep8_tables::monsters();
    for (name, _, width) in &spec.fields {
        let Some(at) = file.columns.iter().position(|c| c == name) else {
            continue;
        };
        let over = file
            .rows
            .iter()
            .filter(|r| r.cells[at] >> (8 * width) != 0)
            .count();
        assert!(
            over == 0 || MONSTER_WIDE.contains(&name.as_str()),
            "{name}: {over}"
        );
    }
    let mut s = open(&data, &text);
    let (made, texts, notes) = save(&s, &data, &text).unwrap();
    assert!(made == data && texts == text, "{notes:?}");

    // Every column takes what any monster of the file holds, and each edit goes into one cell.
    let own = own_columns(&file, &s.doc.schema).unwrap();
    let id = file.columns.iter().position(|c| c == "id").unwrap();
    let row = file.rows[file.rows.len() / 2].cells.clone();
    let mut want = file.rows.clone();
    for (at, name) in &own {
        let most = file.rows.iter().map(|r| r.cells[*at]).max().unwrap();
        let monster = usize::try_from(row[id]).unwrap();
        let path = [
            Step::Field(LIST.to_owned()),
            Step::Index(monster),
            Step::Field(name.clone()),
        ];
        s.set(&path, &most.to_string()).unwrap();
        assert_eq!(cell(&s, monster, name), most.to_string());
        want[file.rows.len() / 2].cells[*at] = most;
    }
    eprintln!(
        "{} monsters, {} columns: {own:?}",
        file.rows.len(),
        own.len()
    );
    let (made, texts, notes) = save(&s, &data, &text).unwrap();
    assert_eq!(notes, Vec::<String>::new());
    let again = Data::parse(&Held::read("DBMonsterData.SData".to_owned(), &made).body).unwrap();
    assert!(again.rows == want);
    assert!(texts == text);
}

//! The translator's sheet ([`text_sheet::cells`]) against the grid, for every table in every format: it has every
//! text the grid shows and no other cell, each under a name of its own, and a text typed at a cell's path is the
//! text the sheet then shows there and nowhere else.

use std::collections::BTreeMap;

use super::{RUNS, leaves};
use crate::tables::session::CellKind;
use crate::tables::text_sheet::{self, SheetCell};

/// What is wrong with the sheet of one table.
fn wrong_in(case: &super::cases::Case) -> Vec<String> {
    let mut wrong = Vec::new();
    let session = case.open(&case.files).unwrap();
    let sheet = text_sheet::cells(&session).unwrap();
    let texts: Vec<_> = (leaves(&session, true, &mut wrong).into_iter())
        .filter(|l| matches!(l.kind, CellKind::Utf8 | CellKind::CodePage))
        .collect();
    let by_path: BTreeMap<String, &SheetCell> =
        (sheet.iter().map(|c| (format!("{:?}", c.path), c))).collect();
    if by_path.len() != sheet.len() {
        wrong.push("two cells of the sheet are at one path".to_owned());
    }
    // A text under a second name (an item's name as the tooltip's bytes) is the one cell the sheet leaves out.
    let second = |name: &str| name.ends_with("_text");
    let (mut seen, mut left_out) = (0, 0);
    for leaf in &texts {
        match by_path.get(&format!("{:?}", leaf.path)) {
            Some(cell) if cell.text == leaf.text => seen += 1,
            Some(cell) => wrong.push(format!("{}: the sheet has {:?}", leaf.name, cell.text)),
            None if second(&leaf.name) => left_out += 1,
            None => wrong.push(format!("{}: not in the sheet", leaf.name)),
        }
        let locked = by_path
            .get(&format!("{:?}", leaf.path))
            .map(|c| c.locked.is_some());
        if locked.is_some_and(|locked| locked != leaf.shown_only.is_some()) {
            wrong.push(format!("{}: locked in one and not in the other", leaf.name));
        }
    }
    if seen + left_out != texts.len() || seen != sheet.len() {
        wrong.push(format!(
            "{} texts in the grid, {} in the sheet",
            texts.len(),
            sheet.len()
        ));
    }
    let mut ids: BTreeMap<&str, usize> = BTreeMap::new();
    for cell in &sheet {
        *ids.entry(&cell.id).or_default() += 1;
    }
    for cell in &sheet {
        if (ids[cell.id.as_str()] > 1) != cell.doubled {
            wrong.push(format!("{}: doubled is not said as it is", cell.id));
        }
    }
    // Typed at the path of the first cell that takes it, the text is there and no other cell changed.
    for (at, cell) in sheet.iter().enumerate().filter(|(_, c)| c.locked.is_none()) {
        let mut session = case.open(&case.files).unwrap();
        let typed = match cell.text.as_str() {
            "Qz" => "Zq",
            _ => "Qz",
        };
        if session.set(&cell.path, typed).is_err() {
            continue;
        }
        let after = text_sheet::cells(&session).unwrap();
        let others = (sheet.iter().zip(&after).enumerate())
            .filter(|(i, (was, is))| *i != at && (was.text != is.text || was.id != is.id))
            .count();
        if after.len() != sheet.len() || after[at].text != typed || others > 0 {
            wrong.push(format!("{}: typed, {others} other cells changed", cell.id));
        }
        break;
    }
    wrong
}

#[test]
fn the_sheet_has_every_text_of_every_table_under_its_own_name() {
    let wrong: Vec<String> = (RUNS.cases.iter())
        .flat_map(|(case, _)| {
            let said = move |w: String| format!("{}, {}: {w}", case.family, case.format);
            wrong_in(case).into_iter().map(said)
        })
        .collect();
    let first: Vec<&str> = wrong.iter().map(String::as_str).take(30).collect();
    assert!(
        wrong.is_empty(),
        "{} in all:\n{}",
        wrong.len(),
        first.join("\n")
    );
    // Texts were looked at: the made-up items, monsters, skills, quests, sets and products all have names.
    let with_texts = (RUNS.cases.iter())
        .filter(|(case, _)| {
            let session = case.open(&case.files).unwrap();
            !text_sheet::cells(&session).unwrap().is_empty()
        })
        .count();
    assert!(with_texts >= 25, "{with_texts}");
}

//! Undo, Redo, a text that is no value and a save that is refused, for every field of every table in every format.
//!
//! Each value the grid lets be typed into is typed, taken back and made again: the table is what it was, then what
//! it became, value for value, and taken back it saves as the file it was read from, byte for byte. A text that is
//! no value of the field's type is refused and leaves the table as it was, with no step to undo. Where a format has
//! no place for a value, the refused save writes nothing and keeps what was typed; taken back, the table saves again.

use super::cases::Case;
use super::{Fate, Held, ITEM_RECORD, Leaf, RUNS, Run, first_other, held, leaves, values};
use crate::tables::session::CellKind;

/// What is no value of a cell of `kind`: not a number, a number past every type, a word for a switch.
fn no_values(kind: CellKind) -> &'static [&'static str] {
    match kind {
        CellKind::Integer => &["12x", "", "340282366920938463463374607431768211456", "1.5"],
        CellKind::Float => &["1.2.3", "", "one"],
        CellKind::Bool => &["maybe", "2"],
        CellKind::Numbers => &["1 x", "1,2;3"],
        _ => &[],
    }
}

/// The first of `leaf`'s values the table takes, typed into `session`.
fn typed(session: &mut crate::tables::Session, leaf: &Leaf) -> Option<String> {
    let all = values(leaf).into_iter();
    (all.map(|(value, _)| value)).find(|value| session.set(&leaf.path, value).is_ok())
}

fn same(a: &Held, b: &Held) -> Option<String> {
    first_other(a, b, false)
}

/// What is wrong with the steps of `case`'s fields; `run` says which of them the format has no place for.
fn stepped(case: &Case, run: &Run) -> (usize, Vec<String>) {
    let (mut wrong, mut fields) = (Vec::new(), 0);
    let Ok(first) = case.open(&case.files) else {
        return (0, vec!["not opened".to_owned()]);
    };
    let before = held(&first, &mut wrong);
    for leaf in leaves(&first, false, &mut wrong) {
        if leaf.shown_only.is_some() || leaf.name == ITEM_RECORD {
            continue;
        }
        let said = |what: String| format!("{}: {what}", leaf.name);
        let mut session = case.open(&case.files).unwrap();
        for text in no_values(leaf.kind) {
            // An empty text is a value of some numbers (it means 0, or none): only a refusal is held to its word.
            if session.set(&leaf.path, text).is_ok() {
                if !text.is_empty() {
                    wrong.push(said(format!("{text:?} was taken as a value")));
                }
                session = case.open(&case.files).unwrap();
                continue;
            }
            if session.can_undo() || session.dirty() {
                wrong.push(said(format!("{text:?} was refused and left a step")));
            }
        }
        if let Some(other) = same(&before, &held(&session, &mut wrong)) {
            wrong.push(said(format!("refused values changed the table: {other}")));
        }
        let Some(value) = typed(&mut session, &leaf) else {
            continue;
        };
        fields += 1;
        let after = held(&session, &mut wrong);
        if !session.dirty() || !session.can_undo() {
            wrong.push(said(format!(
                "{value}: typed, the table does not say it changed"
            )));
        }
        let no_place =
            (run.fields.iter()).any(|f| f.name == leaf.name && matches!(f.fate, Fate::NoPlace(_)));
        if no_place {
            match case.save(&session) {
                Ok(_) => {}
                Err(_) => {
                    let other = same(&after, &held(&session, &mut wrong));
                    wrong.extend(
                        other.map(|o| said(format!("a refused save changed the table: {o}"))),
                    );
                }
            }
        }
        match session.undo() {
            Ok(true) => {}
            other => wrong.push(said(format!("{value}: not taken back: {other:?}"))),
        }
        let other = same(&before, &held(&session, &mut wrong));
        wrong.extend(other.map(|o| said(format!("{value}: taken back, {o}"))));
        match case.save(&session) {
            Ok(files) if files == case.files => {}
            Ok(_) => wrong.push(said(format!(
                "{value}: taken back, it saves as another file"
            ))),
            Err(e) => wrong.push(said(format!("{value}: taken back, it does not save: {e}"))),
        }
        match session.redo() {
            Ok(true) => {}
            other => wrong.push(said(format!("{value}: not made again: {other:?}"))),
        }
        let other = same(&after, &held(&session, &mut wrong));
        wrong.extend(other.map(|o| said(format!("{value}: made again, {o}"))));
    }
    (fields, wrong)
}

#[test]
fn every_value_is_taken_back_and_made_again_and_what_is_no_value_changes_nothing() {
    let all: Vec<(usize, Vec<String>)> = std::thread::scope(|scope| {
        let running: Vec<_> = (RUNS.cases.iter())
            .map(|(case, run)| scope.spawn(move || stepped(case, run)))
            .collect();
        (running.into_iter().map(|r| r.join().unwrap())).collect()
    });
    let wrong: Vec<String> = (RUNS.cases.iter().zip(&all))
        .flat_map(|((case, _), (_, wrong))| {
            let said = move |w: &String| format!("{}, {}: {w}", case.family, case.format);
            wrong.iter().map(said)
        })
        .collect();
    let first: Vec<&str> = wrong.iter().map(String::as_str).take(30).collect();
    assert!(
        wrong.is_empty(),
        "{} in all:\n{}",
        wrong.len(),
        first.join("\n")
    );
    // Every table had values to step through.
    for ((case, _), (fields, _)) in RUNS.cases.iter().zip(&all) {
        assert!(*fields > 0, "{}, {}", case.family, case.format);
    }
}

//! What is asked before a record is taken away ([`super`]): held to the made-up client whose every reference is known
//! ([`super::super::graph_fixture`]) for what is asked and what is not, and to a client on disk for the doors
//! themselves, from the refusal to the edit made with its answer.

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::labels::Target;
use studio_formats::tables::text::CodePage;
use tauri::async_runtime::block_on;

use super::super::graph::{State, one_language};
use super::super::graph_fixture::{Fixture, ITEMS, SETS, fixture};
use super::*;
use crate::commands::legacy_open::open;
use crate::commands::tables::{
    Seen as Shown, open_table, remove_rows_asked, set_asked, set_fields_asked,
};
use crate::legacy::route::tests::{client_of as client_on_disk, entry, state};

fn index_of(read: Vec<super::super::graph::Read>) -> Arc<Graph> {
    let built = Graph::of(
        read,
        CodePage::default(),
        &one_language,
        &|| false,
        &mut |_, _| {},
    );
    Arc::new(built.unwrap().unwrap())
}

fn doc_of(session: Session, title: &str, entry: usize) -> TableDoc {
    TableDoc {
        older: None,
        session,
        archive_id: 0,
        entry,
        title: title.to_owned(),
        from_staged: false,
        on_disk: None,
        read_as: None,
        file: None,
        database: Default::default(),
        page_told: Default::default(),
    }
}

/// The table `title` of the made-up client, open.
fn table(made: &Fixture, title: &str) -> TableDoc {
    let (place, doc) = (made.read.iter())
        .find(|(place, _)| place.title == title)
        .unwrap();
    let session = Session::of(doc.clone().unwrap(), CodePage::default());
    doc_of(session, title, place.entry)
}

fn list(name: &str) -> Vec<Step> {
    vec![Step::Field(name.to_owned())]
}

fn removal(graph: &Arc<Graph>, doc: &TableDoc, name: &str, rows: &[usize]) -> Option<Asked> {
    let kept = || Some((graph.clone(), 5));
    let list = list(name);
    let change = Change::Remove { list: &list, rows };
    look_in(0, &kept, doc, 1, &change).unwrap()
}

/// The records of `kind` that a planted reference names and finds, and those none names.
fn named(made: &Fixture, kind: Target) -> (Vec<u64>, Vec<u64>) {
    let is = |p: &&super::super::graph_fixture::Planted| p.to.0 == kind && p.state == State::Found;
    let named: HashSet<u64> = made.planted.iter().filter(is).map(|p| p.to.1).collect();
    let mut all: Vec<u64> = made.rows[&kind].iter().copied().collect();
    all.sort_unstable();
    all.into_iter().partition(|key| named.contains(key))
}

/// The removal of a row other rows name is asked about, with what names it; so is the removal of an item no row
/// names, because the monsters that drop an item are the server's and cannot be read in a client. The removal of
/// a set that no item names asks nothing: nothing that names a set by number is left unread. A record that another
/// row of the table still is afterwards is not gone, and is counted so.
#[test]
fn a_removal_is_asked_about_when_something_names_the_record_or_may() {
    let mut quiet = 0;
    for seed in [11, 23, 42] {
        let made = fixture(seed, 16);
        let graph = index_of(fixture(seed, 16).read);
        let row = |kind: Target, key: u64| graph.homes((kind, key))[0].row as usize;

        // An item other rows name.
        let items = table(&made, ITEMS);
        let (named_items, lone_items) = named(&made, Target::Item);
        let item = named_items[0];
        let asked = removal(&graph, &items, "items", &[row(Target::Item, item)]).unwrap();
        assert_eq!(
            (asked.op, asked.known, asked.gone_count, asked.kept),
            ("remove", true, 1, 0)
        );
        assert_eq!(
            (asked.gone[0].target, asked.gone[0].key),
            (Target::Item, item)
        );
        let impact = asked.impact.as_ref().unwrap();
        let planted = (made.planted.iter())
            .filter(|p| p.to == (Target::Item, item) && p.state == State::Found)
            .filter(|p| p.holder != Some((Target::Item, item)))
            .count();
        assert_eq!(
            impact.breaks, planted,
            "every reference to it, and no other"
        );
        assert!(asked.gaps.iter().any(|g| g.what.contains("drop it")));
        assert!(asked.gaps.iter().all(Gap::may_break), "{:?}", asked.gaps);

        // An item nothing names: asked about for what cannot be read alone.
        if let Some(&lone) = lone_items.first() {
            let asked = removal(&graph, &items, "items", &[row(Target::Item, lone)]).unwrap();
            let impact = asked.impact.as_ref().unwrap();
            assert_eq!((impact.breaks, impact.unread.len()), (0, 0));
            assert!(!asked.gaps.is_empty(), "the drops are not read: it is said");
        }

        // A set an item names: asked, and only for that; nothing that names a set by number is left unread.
        let sets = table(&made, SETS);
        let (named_sets, _) = named(&made, Target::Set);
        let set = named_sets[0];
        let asked = removal(&graph, &sets, "sets", &[row(Target::Set, set)]).unwrap();
        assert!(asked.impact.unwrap().breaks > 0 && asked.gaps.is_empty());
        // The same set once no item names it: nothing to ask. The items that name it are taken out of the client.
        let names_it = |p: &&super::super::graph_fixture::Planted| {
            p.table == ITEMS && p.to == (Target::Set, set)
        };
        let holders: Vec<usize> = (made.planted.iter().filter(names_it))
            .map(|p| p.path.split('/').nth(1).unwrap().parse().unwrap())
            .collect();
        assert!(!holders.is_empty());
        let mut fewer = table(&made, ITEMS);
        fewer.session.remove_rows(&list("items"), &holders).unwrap();
        let mut read = fixture(seed, 16).read;
        let at = read.iter().position(|(place, _)| place.title == ITEMS);
        read[at.unwrap()].1 = Ok(fewer.session.doc.clone());
        let without = index_of(read);
        let asked = removal(&without, &sets, "sets", &[row(Target::Set, set)]);
        assert!(asked.is_none(), "set {set}: {asked:?}");
        quiet += 1;

        // Several rows at once are one question, of all their records.
        let both = [
            row(Target::Item, named_items[0]),
            row(Target::Item, named_items[1]),
        ];
        let asked = removal(&graph, &items, "items", &both).unwrap();
        assert_eq!(asked.gone_count, 2);

        // The same question has the same token; another row, index or revision has another.
        let one = [row(Target::Item, item)];
        let again = removal(&graph, &items, "items", &one).unwrap();
        let first = removal(&graph, &items, "items", &one).unwrap();
        assert_eq!(first.token, again.token);
        assert_ne!(first.token, asked.token);
        let later = || Some((graph.clone(), 6));
        let path = list("items");
        let change = Change::Remove {
            list: &path,
            rows: &one,
        };
        let other = look_in(0, &later, &items, 1, &change).unwrap().unwrap();
        assert_ne!(first.token, other.token, "another index: another question");
        let mut edited = table(&made, ITEMS);
        let name = [
            list("items"),
            vec![Step::Index(0), Step::Field("name".into())],
        ]
        .concat();
        edited.session.set(&name, "Another Name").unwrap();
        let other = removal(&graph, &edited, "items", &one).unwrap();
        assert_ne!(
            first.token, other.token,
            "another revision: another question"
        );

        // No index, or one of the tables as they were: asked, and said to be unknown.
        let none = || None;
        let unknown = look_in(0, &none, &items, 1, &change).unwrap().unwrap();
        assert!(!unknown.known && unknown.impact.is_none());
        assert_eq!(unknown.gone_count, 1);
        assert_ne!(unknown.token, first.token);
    }
    assert!(quiet > 0, "no seed made a set that nothing names");
}

/// A row that is one of two with the same number: removing it leaves the record there, and what names the record
/// still finds a row. Removing both takes the record away.
#[test]
fn a_number_another_row_keeps_is_not_gone() {
    let made = fixture(11, 16);
    let plain = index_of(fixture(11, 16).read);
    let (named_items, _) = named(&made, Target::Item);
    let item = (Target::Item, named_items[0]);
    let row = plain.homes(item)[0].row as usize;
    // The same table with that row twice.
    let mut twice = table(&made, ITEMS);
    let path = list("items");
    let copy = twice.session.insert_row(&path, None, Some(row)).unwrap();
    let key = [
        path.clone(),
        vec![Step::Index(copy), Step::Field("key".into())],
    ]
    .concat();
    if rows_records(&twice.session.doc, "items", &[copy])
        .unwrap()
        .unwrap()[0]
        != item
    {
        twice.session.set(&key, &item.1.to_string()).unwrap();
    }
    let both = rows_records(&twice.session.doc, "items", &[row, copy])
        .unwrap()
        .unwrap();
    assert_eq!(
        both,
        [item, item],
        "the made-up table holds the number twice"
    );
    let mut read = fixture(11, 16).read;
    let at = read
        .iter()
        .position(|(place, _)| place.title == ITEMS)
        .unwrap();
    read[at].1 = Ok(twice.session.doc.clone());
    let graph = index_of(read);
    assert_eq!(graph.rows_in(item, graph.table_at(twice.entry).unwrap()), 2);

    let one = removal(&graph, &twice, "items", &[row]);
    assert!(one.is_none(), "the other row is still that record: {one:?}");
    let asked = removal(&graph, &twice, "items", &[row, copy]).unwrap();
    assert_eq!((asked.gone_count, asked.kept), (1, 0));
    assert!(asked.impact.unwrap().breaks > 0);
}

/// An Episode 5 `Item.SData`: items 1/1 "Sword", 1/2 "Axe", 1/3 "Bow".
fn items() -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; EP54_RECORD];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, 10 + id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), Vec::new()],
            fixed,
        }
    };
    let names: [&[u8]; 3] = [b"Sword", b"Axe", b"Bow"];
    let group = names.iter().zip(1..).map(|(name, id)| item(name, id));
    let file = ItemFile {
        record: EP54_RECORD,
        groups: vec![group.collect()],
    };
    envelope::seal(&file.write()).unwrap()
}

fn cell(row: usize, column: &str) -> Vec<Step> {
    vec![
        Step::Field("items".into()),
        Step::Index(row),
        Step::Field(column.into()),
    ]
}

/// The doors on a client on disk. An item's row is not removed, and not given another number, before the question
/// about it was answered: refused, nothing changed, no step, the table not dirty. The answer to one question does
/// not open another. A column that is no part of the number is written without a question.
#[test]
fn the_three_doors_refuse_until_their_own_question_is_answered() {
    let dir = tempfile::tempdir().unwrap();
    let sah = client_on_disk(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", items())])],
    );
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Item\Item.SData");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let seen = |state: &AppState| {
        let tables = state.tables();
        Shown::Revision(tables[&table].session.revision())
    };
    let untouched = |state: &AppState| {
        let tables = state.tables();
        let s = &tables[&table].session;
        assert!(!s.dirty() && !s.can_undo() && !s.can_redo());
        let rows = rows_records(&s.doc, "items", &[0, 1, 2]).unwrap().unwrap();
        assert_eq!(rows.len(), 3);
    };
    let rows = list("items");

    // No index yet: refused, and the question says nothing is known.
    let no = remove_rows_asked(&state, table, &rows, &[1], Some(&seen(&state)), None).unwrap_err();
    assert_eq!(no.code, IMPACT);
    let change = Change::Remove {
        list: &rows,
        rows: &[1],
    };
    let unknown = asked(&state, table, &change).unwrap().unwrap();
    assert!(!unknown.known);
    assert_eq!(no.token.as_deref(), Some(unknown.token.as_str()));
    untouched(&state);

    // Indexed: the question is of what is known, and has another token. The old answer is no answer to it.
    let cancel = AtomicBool::new(false);
    super::super::graph::build(&state, id, &cancel, &mut |_, _| {})
        .unwrap()
        .unwrap();
    let known = asked(&state, table, &change).unwrap().unwrap();
    assert!(known.known && known.gone_count == 1 && known.archive_id == id);
    assert_eq!(known.impact.as_ref().unwrap().breaks, 0);
    assert!(known.gaps.iter().any(|g| g.what.contains("drop it")));
    let stale = Some(unknown.token.as_str());
    let no = remove_rows_asked(&state, table, &rows, &[1], Some(&seen(&state)), stale).unwrap_err();
    assert_eq!(
        (no.code, no.token.as_deref()),
        (IMPACT, Some(known.token.as_str()))
    );
    // Nor is the answer about one row an answer about another.
    let no = remove_rows_asked(
        &state,
        table,
        &rows,
        &[2],
        Some(&seen(&state)),
        Some(&known.token),
    );
    assert_eq!(no.unwrap_err().code, IMPACT);
    untouched(&state);

    // Another number for a row: asked the same way, by the grid's cell and by the form.
    let id_cell = cell(0, "type_id");
    let no = set_asked(&state, table, &id_cell, "9", &seen(&state), None).unwrap_err();
    assert_eq!(no.code, IMPACT);
    let typed = Change::Set {
        path: &id_cell,
        text: "9",
    };
    let renumber = asked(&state, table, &typed).unwrap().unwrap();
    assert_eq!(
        (renumber.op, renumber.gone_count, renumber.taken),
        ("renumber", 1, false)
    );
    let (was, now) = (&renumber.gone[0], renumber.now.as_ref().unwrap());
    assert_eq!(
        (was.key, now.key, now.there),
        ((1 << 8) | 1, (1 << 8) | 9, false)
    );
    // The record form never writes a column that says which record the row is: refused by the table itself,
    // with its own reason, so there is nothing to ask.
    let edits = [FieldEdit {
        path: vec![Step::Field("type_id".into())],
        text: "9".into(),
    }];
    let row = &id_cell[..2];
    let no = set_fields_asked(&state, table, row, &edits, Some(&seen(&state)), None).unwrap_err();
    assert_ne!(no.code, IMPACT);
    let form = Change::SetFields { row, edits: &edits };
    assert!(asked(&state, table, &form).unwrap().is_none());
    untouched(&state);
    // The number another row has: said.
    let taken = Change::Set {
        path: &id_cell,
        text: "2",
    };
    if let Some(taken) = asked(&state, table, &taken).unwrap() {
        assert!(taken.taken);
    }
    // The same number typed again, and a column that is no part of it: nothing to ask.
    let same = Change::Set {
        path: &id_cell,
        text: "1",
    };
    assert!(asked(&state, table, &same).unwrap().is_none());
    let level = cell(0, "required_level");
    let plain = Change::Set {
        path: &level,
        text: "70",
    };
    assert!(asked(&state, table, &plain).unwrap().is_none());
    untouched(&state);

    // Answered: made, as one step each, and Undo gives the record back.
    set_asked(
        &state,
        table,
        &id_cell,
        "9",
        &seen(&state),
        Some(&renumber.token),
    )
    .unwrap();
    let now = |state: &AppState| {
        let tables = state.tables();
        rows_records(&tables[&table].session.doc, "items", &[0, 1, 2])
            .unwrap()
            .unwrap()
    };
    assert_eq!(now(&state)[0], (Target::Item, (1 << 8) | 9));
    // The table moved on: the removal's old answer is of another revision, and is none.
    let no = remove_rows_asked(
        &state,
        table,
        &rows,
        &[1],
        Some(&seen(&state)),
        Some(&known.token),
    );
    assert_eq!(no.unwrap_err().code, IMPACT);
    assert_eq!(now(&state).len(), 3);
    let again = asked(&state, table, &change).unwrap().unwrap();
    assert!(!again.known, "the index is of the table before the edit");
    remove_rows_asked(
        &state,
        table,
        &rows,
        &[1],
        Some(&seen(&state)),
        Some(&again.token),
    )
    .unwrap();
    assert_eq!(
        now(&state),
        [(Target::Item, (1 << 8) | 9), (Target::Item, (1 << 8) | 3)]
    );
    crate::commands::tables::undo(&state, table).unwrap();
    crate::commands::tables::undo(&state, table).unwrap();
    assert_eq!(now(&state)[0], (Target::Item, (1 << 8) | 1));
    assert_eq!(now(&state).len(), 3);

    // A column that is no part of the number is written with nothing asked.
    set_asked(&state, table, &level, "70", &seen(&state), None).unwrap();
}

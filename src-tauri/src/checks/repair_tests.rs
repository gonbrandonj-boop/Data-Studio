//! The repair of references ([`super`]), held to the made-up client whose every reference is known
//! ([`super::super::graph_fixture`]): every reference a rewrite takes names the other record afterwards, every one it
//! does not take says why and is left as it was, and a repair is all of its tables or none.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use studio_formats::tables::labels::Target;
use studio_formats::tables::links::edges;
use studio_formats::tables::session::Repoint;
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Session, Step, rules_for};

use super::super::graph::{Finds, Node, State, one_language};
use super::super::graph_fixture::{Fixture, ITEMS, MALL, Planted, fixture};
use super::super::links::Place;
use super::*;
use crate::state::TableDoc;

fn steps(path: &str) -> Vec<Step> {
    let step = |s: &str| match s.parse::<usize>() {
        Ok(i) => Step::Index(i),
        Err(_) => Step::Field(s.to_owned()),
    };
    path.split('/').map(step).collect()
}

fn text(path: &[Step]) -> String {
    let step = |s: &Step| match s {
        Step::Field(f) => f.clone(),
        Step::Index(i) => i.to_string(),
    };
    path.iter().map(step).collect::<Vec<_>>().join("/")
}

/// The made-up client's tables as open sessions, by their title.
fn sessions(made: &Fixture) -> BTreeMap<String, Session> {
    let open = |(place, doc): &super::super::graph::Read| {
        let doc = doc.as_ref().unwrap().clone();
        (place.title.clone(), Session::of(doc, CodePage::default()))
    };
    made.read.iter().map(open).collect()
}

/// Every reference a table holds now: its place, and what it names.
fn held(session: &Session) -> BTreeMap<String, Node> {
    let rules = rules_for(&session.doc.schema_id).unwrap();
    let all = edges(&session.doc, rules, &|| false).unwrap().unwrap();
    (all.into_iter())
        .map(|e| (text(&e.path), (e.target, e.key)))
        .collect()
}

/// The other records of the same kind that are there, the smallest key first.
fn others(made: &Fixture, from: Node) -> Vec<u64> {
    let rows = made.rows.get(&from.0);
    let mut all: Vec<u64> = rows.map_or_else(Vec::new, |rows| rows.iter().copied().collect());
    all.retain(|k| *k != from.1);
    all.sort_unstable();
    all
}

/// The reference `p` made to name another record that is there: the first one its rule can name (a sigil names
/// only items of its type, and no number names monster 0). Where its rule takes none, the first, for its reason.
fn change(made: &Fixture, session: &Session, p: &Planted) -> Option<Repoint> {
    let to = |to: u64| Repoint {
        path: steps(&p.path),
        target: p.to.0,
        from: p.to.1,
        to: Some(to),
    };
    let all = others(made, p.to);
    let plan = |c: &Repoint| session.repoint_plan(std::slice::from_ref(c)).remove(0);
    let taken = all.iter().map(|k| to(*k)).find(|c| plan(c).is_ok());
    // None taken: the reason that is the rule's own, not that of a record it cannot name.
    let cannot = |c: &Repoint| plan(c).is_err_and(|why| why.contains("cannot name"));
    let own = all.iter().map(|k| to(*k)).find(|c| !cannot(c));
    taken.or(own).or_else(|| all.first().map(|k| to(*k)))
}

/// The rules of the made-up client a rewrite does not take, with the reason each gives. Anything else is rewritten.
const NOT_REWRITTEN: &[(&str, &str, &str)] = &[
    // The row's own number: changing it is renumbering the row, not repairing a reference.
    (
        "ItemQuestLink",
        "key",
        "key identifies the row: it is never rewritten",
    ),
    (
        "Sigil",
        "sigil",
        "sigil identifies the row: it is never rewritten",
    ),
];

/// Every planted reference to a record whose kind has rows is rewritten to name another record, and names it
/// afterwards: 100% of those a rewrite takes. Those it does not take are the rules listed above, each with its
/// reason, and they hold what they held. Undo gives every table back as it was; Redo writes it again.
#[test]
fn every_reference_a_rewrite_takes_names_the_other_record_afterwards() {
    // Large enough that every item type has two items: a sigil names only an item of its type.
    for (seed, scale) in [(3, 30), (20_261_222, 60)] {
        let made = fixture(seed, scale);
        let mut open = sessions(&made);
        let mut refused: BTreeSet<(String, String, String)> = BTreeSet::new();
        let (mut asked, mut written) = (0, 0);
        for (title, session) in &mut open {
            let before = held(session);
            let of_table = made.planted.iter().filter(|p| p.table == title.as_str());
            let changes: Vec<(Planted, Repoint)> = of_table
                .filter(|p| p.state == State::Found || p.state == State::Missing)
                .filter_map(|p| Some((p.clone(), change(&made, session, p)?)))
                .collect();
            asked += changes.len();
            let all: Vec<Repoint> = changes.iter().map(|(_, c)| c.clone()).collect();
            let plan = session.repoint_plan(&all);
            assert_eq!(plan.len(), all.len());
            let mut taken = Vec::new();
            for ((planted, change), line) in changes.iter().zip(&plan) {
                match line {
                    Ok(would) => {
                        assert!(!would.fields.is_empty(), "{title} {}", planted.path);
                        taken.push(change.clone());
                    }
                    Err(why) => {
                        let (object, field) = planted.rule;
                        refused.insert((object.to_owned(), field.to_owned(), why.clone()));
                    }
                }
            }
            let revision = session.revision();
            assert_eq!(session.repoint(&taken).unwrap(), taken.len());
            written += taken.len();
            let after = held(session);
            // Each one taken names the other record now, at the place it was.
            for change in &taken {
                let path = text(&change.path);
                let to = (change.target, change.to.unwrap());
                assert_eq!(after.get(&path), Some(&to), "{title} {path}");
            }
            // Everything else holds what it held: nothing was written beside the plan.
            let rewritten: BTreeSet<String> = taken.iter().map(|c| text(&c.path)).collect();
            for (path, node) in &before {
                if !rewritten.contains(path) {
                    assert_eq!(
                        after.get(path),
                        Some(node),
                        "{title} {path} was not asked for"
                    );
                }
            }
            assert_eq!(
                after.len(),
                before.len(),
                "{title}: no reference came or went"
            );
            if taken.is_empty() {
                assert_eq!(session.revision(), revision);
                continue;
            }
            // One undo step, whatever the number of references.
            assert!(session.undo().unwrap());
            assert_eq!(
                held(session),
                before,
                "{title}: Undo gives every reference back"
            );
            assert!(!session.can_undo(), "{title}: it was one step");
            assert!(session.redo().unwrap());
            assert_eq!(held(session), after, "{title}: Redo writes them again");
        }
        let wanted: BTreeSet<(String, String, String)> = (NOT_REWRITTEN.iter())
            .map(|(o, f, why)| ((*o).to_owned(), (*f).to_owned(), (*why).to_owned()))
            .collect();
        assert_eq!(
            refused, wanted,
            "seed {seed}: what a rewrite does not take, and why"
        );
        assert!(
            written > 0 && asked >= written,
            "seed {seed}: {written} of {asked}"
        );
    }
}

/// A reference that names another record by now, a place named twice, and a record of the same key are each
/// refused in words; one refusal among the changes of a table writes none of them.
#[test]
fn a_reference_that_changed_since_the_plan_refuses_the_whole_table() {
    let made = fixture(7, 12);
    let mut open = sessions(&made);
    let planted: Vec<&Planted> = (made.planted.iter())
        .filter(|p| p.state == State::Found && p.to.0 == Target::Item)
        .collect();
    let table = planted[0].table;
    let session = open.get_mut(table).unwrap();
    let of_table: Vec<Repoint> = (planted.iter().filter(|p| p.table == table))
        .filter_map(|p| change(&made, session, p))
        .filter(|c| session.repoint_plan(std::slice::from_ref(c))[0].is_ok())
        .collect();
    assert!(
        of_table.len() >= 2,
        "the fixture has two item references in {table}"
    );
    let before = held(session);
    let mut stale = of_table.clone();
    stale[1].from = stale[1].from.wrapping_add(1);
    let plan = session.repoint_plan(&stale);
    assert!(plan[0].is_ok());
    let why = plan[1].as_ref().unwrap_err();
    assert!(
        why.contains("it names") && why.contains("now, not"),
        "{why}"
    );
    let refused = session.repoint(&stale).unwrap_err().to_string();
    assert!(refused.contains("Nothing was written"), "{refused}");
    assert_eq!(held(session), before);
    assert!(
        !session.can_undo() && session.revision() == 0,
        "a refused change changes nothing"
    );
    let twice = vec![of_table[0].clone(), of_table[0].clone()];
    assert!(
        session
            .repoint(&twice)
            .unwrap_err()
            .to_string()
            .contains("twice")
    );
    let mut same = of_table[0].clone();
    same.to = Some(same.from);
    assert!(
        session.repoint_plan(&[same])[0]
            .as_ref()
            .unwrap_err()
            .contains("already")
    );
    let mut nowhere = of_table[0].clone();
    nowhere.path = steps("items/999999/record20");
    assert!(session.repoint_plan(&[nowhere])[0].is_err());
    assert_eq!(held(session), before);
}

/// A reference set to nothing is no reference afterwards; where no value is known to mean nothing, it says so.
#[test]
fn a_cleared_reference_is_none_afterwards_or_says_why_not() {
    let made = fixture(5, 10);
    let mut open = sessions(&made);
    let (mut cleared, mut kept) = (0, BTreeSet::new());
    for (title, session) in &mut open {
        let before = held(session);
        let clear = |p: &Planted| Repoint {
            path: steps(&p.path),
            target: p.to.0,
            from: p.to.1,
            to: None,
        };
        let asked: Vec<(Planted, Repoint)> = (made.planted.iter())
            .filter(|p| p.table == title.as_str() && p.state == State::Missing)
            .map(|p| (p.clone(), clear(p)))
            .collect();
        let all: Vec<Repoint> = asked.iter().map(|(_, c)| c.clone()).collect();
        let plan = session.repoint_plan(&all);
        let mut taken = Vec::new();
        for ((planted, change), line) in asked.iter().zip(plan) {
            match line {
                Ok(_) => taken.push(change.clone()),
                Err(why) => {
                    kept.insert((planted.rule.0, planted.rule.1, why));
                }
            }
        }
        session.repoint(&taken).unwrap();
        let after = held(session);
        for change in &taken {
            assert_eq!(after.get(&text(&change.path)), None, "{title}: cleared");
        }
        assert_eq!(after.len(), before.len() - taken.len());
        cleared += taken.len();
    }
    assert!(cleared > 0, "the fixture has references that lead nowhere");
    for (object, field, why) in &kept {
        assert!(
            why.contains("mean nothing") || why.contains("identifies the row"),
            "{object}.{field}: {why}"
        );
    }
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

/// The made-up client's tables open in an app state, by title, and the references to items to rewrite in each.
fn opened(made: &Fixture) -> (AppState, HashMap<String, u64>, Vec<RepairTable>) {
    let state = AppState::default();
    let mut ids = HashMap::new();
    let mut tables = Vec::new();
    for (entry, (title, session)) in sessions(made).into_iter().enumerate() {
        let id = state.next_id();
        let changes: Vec<Repoint> = (made.planted.iter())
            .filter(|p| {
                p.table == title.as_str() && p.state == State::Found && p.to.0 == Target::Item
            })
            .filter_map(|p| change(made, &session, p))
            .collect();
        let taken: Vec<Repoint> = (changes.iter().zip(session.repoint_plan(&changes)))
            .filter_map(|(c, line)| line.is_ok().then(|| c.clone()))
            .collect();
        state.tables().insert(id, doc_of(session, &title, entry));
        ids.insert(title, id);
        if !taken.is_empty() {
            tables.push(RepairTable {
                table_id: id,
                revision: 0,
                changes: taken,
            });
        }
    }
    (state, ids, tables)
}

fn all_held(state: &AppState) -> BTreeMap<u64, BTreeMap<String, Node>> {
    let tables = state.tables();
    tables
        .iter()
        .map(|(id, doc)| (*id, held(&doc.session)))
        .collect()
}

/// A repair over several tables is one action: every table is written, and one Undo takes all of them back. A
/// table that changed since its dry run, one that is closed, and one that is read only each refuse every table.
#[test]
fn a_repair_is_all_of_its_tables_or_none_and_one_undo() {
    let made = fixture(11, 16);
    let (state, _, tables) = opened(&made);
    assert!(tables.len() >= 2, "items are named from several tables");
    let before = all_held(&state);
    // The dry run changes nothing and says the revision it looked at.
    let dry = dry_run(&state, tables[0].table_id, &tables[0].changes).unwrap();
    assert_eq!(dry.revision, 0);
    assert!(
        dry.lines
            .iter()
            .all(|l| l.would.is_some() && l.problem.is_none())
    );
    assert_eq!(all_held(&state), before);

    // One table moved on: nothing is written anywhere.
    let mut stale = tables.clone();
    stale[1].revision = 5;
    let why = many(&state, &stale).unwrap_err().to_string();
    assert!(
        why.contains("changed meanwhile") && why.contains("No table was changed"),
        "{why}"
    );
    assert_eq!(all_held(&state), before);
    // One table is read only: the same.
    let locked = tables[1].table_id;
    state.tables().get_mut(&locked).unwrap().older = Some("it is an older copy".to_owned());
    let why = many(&state, &tables).unwrap_err().to_string();
    assert!(
        why.contains("older copy") && why.contains("No table was changed"),
        "{why}"
    );
    let dry = dry_run(&state, locked, &tables[1].changes).unwrap();
    assert!(
        dry.lines
            .iter()
            .all(|l| l.would.is_none() && l.problem.is_some())
    );
    state.tables().get_mut(&locked).unwrap().older = None;
    // One table is gone: the same.
    let mut gone = tables.clone();
    gone[0].table_id = 999_999;
    assert!(
        many(&state, &gone)
            .unwrap_err()
            .to_string()
            .contains("closed meanwhile")
    );
    assert_eq!(all_held(&state), before);
    assert!(state.tables().values().all(|doc| !doc.session.can_undo()));

    let done = many(&state, &tables).unwrap();
    assert_eq!(done.len(), tables.len());
    let after = all_held(&state);
    for (table, done) in tables.iter().zip(&done) {
        assert_eq!(done.written, table.changes.len());
        for change in &table.changes {
            let to = (change.target, change.to.unwrap());
            assert_eq!(after[&table.table_id].get(&text(&change.path)), Some(&to));
        }
        let group = done.state.undo_group.as_ref().unwrap();
        assert_eq!(
            (group.name.as_str(), group.tables.len()),
            ("Repair references", tables.len())
        );
    }
    // One Undo, from any of its tables, takes every table back; Redo writes them all again.
    let last = tables.last().unwrap().table_id;
    crate::undo_group::step(&state, last, crate::undo_group::Way::Undo, None)
        .unwrap()
        .unwrap();
    assert_eq!(all_held(&state), before);
    crate::undo_group::step(
        &state,
        tables[0].table_id,
        crate::undo_group::Way::Redo,
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(all_held(&state), after);
}

/// The plan lists every reference to a moved record from the index, and refuses a move that cannot be: another
/// kind, a record that is not there, the same record, a record listed twice. The missing records are listed with
/// how often each is named.
#[test]
fn the_plan_lists_every_reference_and_says_which_moves_cannot_be() {
    let made = fixture(13, 14);
    let planted = made.planted.clone();
    let rows = made.rows.clone();
    let graph = super::super::graph::Graph::of(
        made.read,
        CodePage::default(),
        &super::super::graph::one_language,
        &|| false,
        &mut |_, _| {},
    )
    .unwrap()
    .unwrap();
    let named: Vec<Node> = (planted
        .iter()
        .filter(|p| p.state == State::Found && p.to.0 == Target::Item))
    .map(|p| p.to)
    .collect();
    let from = named[0];
    let to = (
        Target::Item,
        rows[&Target::Item]
            .iter()
            .copied()
            .find(|k| *k != from.1)
            .unwrap(),
    );
    let gone = (Target::Item, (200 << 8) | 200);
    let monster = (
        Target::Monster,
        *rows[&Target::Monster].iter().next().unwrap(),
    );
    let moves = [
        Move { from, to: Some(to) },
        Move {
            from: to,
            to: Some(monster),
        },
        Move {
            from: monster,
            to: Some(monster),
        },
        Move {
            from: gone,
            to: None,
        },
        Move { from, to: None },
        Move {
            from: (Target::Quest, 1),
            to: Some((Target::Quest, 60_000)),
        },
    ];
    let plan = plan(&graph, &moves);
    let wanted = planted.iter().filter(|p| p.to == from).count();
    assert_eq!(
        (plan.moves[0].found, plan.moves[0].lines.len()),
        (wanted, wanted)
    );
    assert!(plan.moves[0].refused.is_none() && !plan.cut);
    assert!(
        plan.moves[0]
            .lines
            .iter()
            .all(|l| (l.to.target, l.to.key) == from)
    );
    assert!(
        plan.moves[1]
            .refused
            .as_ref()
            .unwrap()
            .contains("another kind")
    );
    assert!(
        plan.moves[2]
            .refused
            .as_ref()
            .unwrap()
            .contains("same record")
    );
    assert!(
        plan.moves[3].refused.is_none(),
        "to nothing is no record to miss"
    );
    assert!(plan.moves[4].refused.as_ref().unwrap().contains("twice"));
    assert!(plan.moves[5].refused.as_ref().unwrap().contains("No row"));
    assert!(plan.moves[1].lines.is_empty() && plan.moves[1].found == 0);
    assert_eq!(
        plan.tables.iter().map(|t| t.found).sum::<usize>(),
        plan.moves.iter().map(|m| m.lines.len()).sum::<usize>()
    );

    let (missing, more) = graph.missing_records(1_000);
    let lost: Vec<&Planted> = planted
        .iter()
        .filter(|p| p.state == State::Missing)
        .collect();
    let distinct: BTreeSet<(String, u64)> = lost
        .iter()
        .map(|p| (format!("{:?}", p.to.0), p.to.1))
        .collect();
    assert!(!more && !lost.is_empty());
    assert_eq!(missing.len(), distinct.len());
    assert_eq!(
        missing.iter().map(|(_, refs, _)| refs).sum::<usize>(),
        lost.len(),
        "every one of them, once"
    );
    assert!(
        missing.windows(2).all(|w| w[0].1 >= w[1].1),
        "the most named first"
    );
    assert!(
        missing
            .iter()
            .all(|(seen, _, tables)| !seen.there && !tables.is_empty())
    );
    assert!(graph.missing_records(1).1 || missing.len() <= 1);
}

/// An item's set is two bytes of its record and a costume's model is the item's `model`: a rewrite writes those and
/// nothing else of the item, says what it wrote as the reference's own numbers, and refuses a number that the
/// place cannot hold before anything is written.
#[test]
fn a_reference_inside_another_value_changes_only_its_own_part() {
    let made = fixture(5, 20);
    let mut open = sessions(&made);
    let session = open.get_mut(ITEMS).unwrap();
    let of = |field: &str| {
        let is = |p: &&Planted| p.table == ITEMS && p.rule == ("Item", field);
        (made.planted.iter())
            .filter(is)
            .find(|p| p.state == State::Found)
            .unwrap()
            .clone()
    };
    for (field, wide) in [("fixed_record", 70_000), ("model", u64::MAX)] {
        let planted = of(field);
        let before = held(session);
        let change = change(&made, session, &planted).unwrap();
        let to = change.to.unwrap();
        let said = session
            .repoint_plan(std::slice::from_ref(&change))
            .remove(0)
            .unwrap();
        assert_eq!(said.fields.len(), 1, "{field}: one reference, one line");
        let line = &said.fields[0];
        assert_eq!(
            (line.before.as_str(), line.after.as_str()),
            (planted.to.1.to_string().as_str(), to.to_string().as_str())
        );
        assert!(line.field.starts_with(field), "{}", line.field);
        let mut too_wide = change.clone();
        too_wide.to = Some(wide);
        let why = session.repoint_plan(&[too_wide])[0].clone().unwrap_err();
        assert!(
            why.contains("cannot name") || why.contains("outside"),
            "{field}: {why}"
        );
        assert_eq!(session.repoint(std::slice::from_ref(&change)).unwrap(), 1);
        let after = held(session);
        // Every other reference of the table names what it named: the item's material, the other items' sets.
        let moved: Vec<&String> = (before.iter())
            .filter(|(path, node)| after.get(*path) != Some(node))
            .map(|(path, _)| path)
            .collect();
        assert_eq!(
            moved,
            vec![&planted.path],
            "{field}: only this reference changed"
        );
        assert_eq!(after[&planted.path], (planted.to.0, to));
        assert!(session.undo().unwrap());
        assert_eq!(held(session), before, "{field}: Undo gives it back");
    }
}

/// What the write refuses the dry run refuses too: a reference there twice. And a step taken back as a part of
/// something refused leaves nothing to make again.
#[test]
fn a_reference_named_twice_is_refused_by_the_dry_run_and_a_step_taken_back_leaves_no_redo() {
    let made = fixture(5, 20);
    let mut open = sessions(&made);
    let session = open.get_mut(ITEMS).unwrap();
    let is = |p: &&Planted| p.table == ITEMS && p.rule == ("Item", "model");
    let planted = (made.planted.iter())
        .filter(is)
        .find(|p| p.state == State::Found)
        .unwrap()
        .clone();
    let change = change(&made, session, &planted).unwrap();
    let twice = [change.clone(), change.clone()];
    let said = session.repoint_plan(&twice);
    assert!(said[0].is_ok());
    let why = said[1].clone().unwrap_err();
    assert!(why.contains("there twice"), "{why}");
    assert!(session.repoint(&twice).is_err());
    assert!(!session.dirty(), "refused: nothing written");

    // The table has a step to redo, and is as it was saved.
    session
        .set(&steps("items/0/name"), "A Name For A Moment")
        .unwrap();
    assert!(session.undo().unwrap());
    assert!(session.can_redo() && !session.dirty());
    let before = held(session);
    let mark = session.before_step();
    assert_eq!(session.repoint(std::slice::from_ref(&change)).unwrap(), 1);
    assert!(!session.can_redo(), "a new step takes the steps to redo");
    assert!(session.undo_for_good(mark).unwrap());
    assert_eq!(held(session), before);
    assert!(!session.dirty(), "as it was saved");
    assert!(
        session.can_redo(),
        "the step that was there to redo is there again"
    );
    assert!(session.redo().unwrap());
    assert_eq!(held(session), before, "and it is that step, not the repair");
    assert!(session.undo().unwrap());
    let none = session.before_step();
    assert!(session.undo().is_ok_and(|done| !done));
    assert!(
        !session.undo_for_good(none).unwrap(),
        "no step: nothing done"
    );
}

/// A table with as many Undo steps as it keeps, one of them unsaved: a step that is then taken back for good pushed
/// the oldest step off the list. The unsaved edit is still unsaved after it, and a table that was as saved still is.
#[test]
fn a_step_taken_back_from_a_full_list_of_undo_steps_leaves_what_is_unsaved_unsaved() {
    const FULL: usize = 500; // the session's MAX_UNDO
    let made = fixture(5, 20);
    let is = |p: &&Planted| p.table == ITEMS && p.rule == ("Item", "model");
    let planted = (made.planted.iter())
        .filter(is)
        .find(|p| p.state == State::Found)
        .unwrap()
        .clone();
    let name = |n: usize| format!("Name {n}");

    // All but the last step saved, the last one not: one unsaved edit under a full list.
    let mut open = sessions(&made);
    let session = open.get_mut(ITEMS).unwrap();
    for n in 0..FULL - 1 {
        session.set(&steps("items/0/name"), &name(n)).unwrap();
    }
    session.mark_saved();
    session.set(&steps("items/0/name"), "Not saved").unwrap();
    assert!(session.dirty());
    let before = held(session);
    let moved = change(&made, session, &planted).unwrap();
    let mark = session.before_step();
    assert_eq!(session.repoint(std::slice::from_ref(&moved)).unwrap(), 1);
    assert!(session.undo_for_good(mark).unwrap());
    assert_eq!(held(session), before, "the values are as before the step");
    assert!(
        session.dirty(),
        "the edit that was unsaved is still unsaved: closing asks"
    );
    assert!(session.undo().unwrap());
    assert!(!session.dirty(), "one Undo below it is the saved table");

    // The whole full list saved: the table is as saved after the step is taken back.
    let mut open = sessions(&made);
    let session = open.get_mut(ITEMS).unwrap();
    for n in 0..FULL {
        session.set(&steps("items/0/name"), &name(n)).unwrap();
    }
    session.mark_saved();
    let moved = change(&made, session, &planted).unwrap();
    let mark = session.before_step();
    assert_eq!(session.repoint(std::slice::from_ref(&moved)).unwrap(), 1);
    assert!(session.undo_for_good(mark).unwrap());
    assert!(!session.dirty(), "as it was saved");

    // Saved before any of the steps, the list full: every step is unsaved, and stays so.
    let mut open = sessions(&made);
    let session = open.get_mut(ITEMS).unwrap();
    for n in 0..FULL {
        session.set(&steps("items/0/name"), &name(n)).unwrap();
    }
    assert!(session.dirty());
    let moved = change(&made, session, &planted).unwrap();
    let mark = session.before_step();
    assert_eq!(session.repoint(std::slice::from_ref(&moved)).unwrap(), 1);
    assert!(session.undo_for_good(mark).unwrap());
    assert!(session.dirty(), "500 unsaved edits are still unsaved");
}

const MORE: &str = r"Item\ItemMore.SData";

/// A second item table beside the made-up client's: the item `x` is a row of it alone, or with `both` a row of
/// each. The tables open in an app state by title, and the index of what they hold.
struct TwoItemTables {
    state: AppState,
    ids: HashMap<String, u64>,
    graph: Arc<Graph>,
    /// The row taken out of the first item table: the rows after it are one place up.
    gone: Option<usize>,
}

impl TwoItemTables {
    /// A reference of the first item table, where it is now.
    fn here(&self, change: &Repoint) -> Repoint {
        let mut change = change.clone();
        if let (Some(gone), Step::Index(row)) = (self.gone, &mut change.path[1])
            && *row > gone
        {
            *row -= 1;
        }
        change
    }
}

fn index_of(read: Vec<super::super::graph::Read>) -> Graph {
    let built = Graph::of(
        read,
        CodePage::default(),
        &one_language,
        &|| false,
        &mut |_, _| {},
    );
    built.unwrap().unwrap()
}

fn two_item_tables(seed: u64, x: u64, both: bool) -> TwoItemTables {
    let home = index_of(fixture(seed, 16).read).homes((Target::Item, x));
    let (list, row) = (steps(&home[0].list), home[0].row as usize);
    let mut read = fixture(seed, 16).read;
    let items = read.iter().position(|(place, _)| place.title == ITEMS);
    let doc = read[items.unwrap()].1.clone().unwrap();
    // The first table without the row, unless it is to be in both.
    if !both {
        let mut first = Session::of(doc.clone(), CodePage::default());
        assert_eq!(first.remove_rows(&list, &[row]).unwrap(), 1);
        read[items.unwrap()].1 = Ok(first.doc);
    }
    // The second with that row alone.
    let mut more = Session::of(doc, CodePage::default());
    let count = more.view(&list, 0, 1, "", None, None).unwrap().count;
    let others: Vec<usize> = (0..count).filter(|at| *at != row).collect();
    assert_eq!(more.remove_rows(&list, &others).unwrap(), count - 1);
    let place = Place {
        title: MORE.to_owned(),
        entry: read.len(),
        ..Place::default()
    };
    read.push((place, Ok(more.doc)));

    let state = AppState::default();
    let mut ids = HashMap::new();
    for (place, doc) in &read {
        let id = state.next_id();
        let session = Session::of(doc.clone().unwrap(), CodePage::default());
        (state.tables()).insert(id, doc_of(session, &place.title, place.entry));
        ids.insert(place.title.clone(), id);
    }
    TwoItemTables {
        state,
        ids,
        graph: Arc::new(index_of(read)),
        gone: (!both).then_some(row),
    }
}

/// An item `x`, a reference of the item table to another item that can be made to name `x`, and one of the mall's.
fn two_references(seed: u64) -> (u64, Repoint, Repoint) {
    let made = fixture(seed, 16);
    let open = sessions(&made);
    let found = |table: &'static str| {
        (made.planted.iter())
            .filter(move |p| p.table == table && p.to.0 == Target::Item && p.state == State::Found)
    };
    let index = index_of(fixture(seed, 16).read);
    for own in found(ITEMS) {
        let Some(own) = change(&made, &open[ITEMS], own) else {
            continue;
        };
        if open[ITEMS].repoint_plan(std::slice::from_ref(&own))[0].is_err() {
            continue;
        }
        let x = own.to.unwrap();
        // Not the row of `x` itself: that row is taken out of the first table.
        let row = index.homes((Target::Item, x))[0].row as usize;
        if own.path[1] == Step::Index(row) {
            continue;
        }
        let to_x = |p: &Planted| Repoint {
            path: steps(&p.path),
            target: Target::Item,
            from: p.to.1,
            to: Some(x),
        };
        let taken = |c: &Repoint| open[MALL].repoint_plan(std::slice::from_ref(c))[0].is_ok();
        if let Some(other) = found(MALL).map(to_x).find(|c| c.from != x && taken(c)) {
            return (x, own, other);
        }
    }
    panic!("the made-up client holds no such pair of references");
}

fn one(t: &TwoItemTables, title: &str, change: &Repoint) -> Vec<RepairTable> {
    vec![RepairTable {
        table_id: t.ids[title],
        revision: 0,
        changes: vec![change.clone()],
    }]
}

fn refused(t: &TwoItemTables, of: &[RepairTable]) -> String {
    let before = all_held(&t.state);
    let mut tables = t.state.tables();
    let graph = Some((0, t.graph.clone()));
    let why = write_in(&t.state, &mut tables, graph, of)
        .unwrap_err()
        .message;
    assert!(tables.values().all(|doc| !doc.session.can_undo()), "{why}");
    drop(tables);
    assert_eq!(all_held(&t.state), before, "refused: nothing is written");
    assert!(why.contains("No table was changed"), "{why}");
    why
}

fn written(t: &TwoItemTables, title: &str, change: &Repoint) {
    let of = one(t, title, change);
    let mut tables = t.state.tables();
    let graph = Some((0, t.graph.clone()));
    let done = write_in(&t.state, &mut tables, graph, &of).unwrap();
    assert_eq!(done[0].written, 1);
    let now = held(&tables[&t.ids[title]].session);
    let to = (change.target, change.to.unwrap());
    assert_eq!(now.get(&text(&change.path)), Some(&to));
}

/// A reference is pointed only at a record it would find. A table that holds rows of the kind looks its own
/// references up in those rows: a record that is a row of another table alone is refused for it, in the plan and
/// again at the write, while a table with no such rows of its own finds that same record and is written. A number
/// two rows hold where the reference looks is refused, and so is a record no table holds, a table of another
/// client, and a table the index did not read.
#[test]
fn a_reference_is_pointed_only_at_a_record_it_would_find() {
    for seed in [11, 23, 42] {
        let (x, own, other) = two_references(seed);
        // The record is a row of the second item table alone.
        let t = two_item_tables(seed, x, false);
        let table = |title: &str| {
            t.graph
                .tables
                .iter()
                .position(|p| p.title == title)
                .unwrap()
        };
        let (items, mall) = (table(ITEMS), table(MALL));
        assert_eq!(
            t.graph.would_find(items, (Target::Item, x)),
            Finds::OnlyElsewhere
        );
        assert_eq!(t.graph.would_find(mall, (Target::Item, x)), Finds::One);
        // The plan says it of the item table's line and of no line of the mall's.
        let moves = [Move {
            from: (Target::Item, own.from),
            to: Some((Target::Item, x)),
        }];
        let planned = plan(&t.graph, &moves).moves.remove(0);
        assert!(planned.refused.is_none() && planned.lines.len() == planned.blocked.len());
        let mut in_items = 0;
        for (line, blocked) in planned.lines.iter().zip(&planned.blocked) {
            match line.at.table == items {
                true => {
                    in_items += 1;
                    assert!(
                        blocked.as_ref().unwrap().contains("its own rows"),
                        "{blocked:?}"
                    );
                }
                false => assert_eq!(*blocked, None, "{}", line.at.table),
            }
        }
        assert!(in_items > 0, "the item table's own reference is listed");
        // The write refuses the one and makes the other: its record is a row of a table that is not written.
        let why = refused(&t, &one(&t, ITEMS, &t.here(&own)));
        assert!(why.contains("its own rows") && why.contains(ITEMS), "{why}");
        written(&t, MALL, &other);

        // A record no table holds: the item table's own check does not know, the index does.
        let nowhere = Repoint {
            to: Some((12 << 8) | 1),
            ..other.clone()
        };
        let t = two_item_tables(seed, x, false);
        if (t.state.tables())[&t.ids[MALL]]
            .session
            .repoint_plan(std::slice::from_ref(&nowhere))[0]
            .is_ok()
        {
            let why = refused(&t, &one(&t, MALL, &nowhere));
            assert!(why.contains("no row of this client"), "{why}");
        }
        // A table of another client, and one the index did not read.
        (t.state.tables()).get_mut(&t.ids[MALL]).unwrap().archive_id = 7;
        let why = refused(&t, &one(&t, MALL, &other));
        assert!(why.contains("another client"), "{why}");
        let mut tables = t.state.tables();
        let doc = tables.get_mut(&t.ids[MALL]).unwrap();
        (doc.archive_id, doc.entry) = (0, 99);
        drop(tables);
        let why = refused(&t, &one(&t, MALL, &other));
        assert!(why.contains("none of the tables"), "{why}");

        // The record is a row of both item tables: the mall's reference would find two, the item table's its own.
        let t = two_item_tables(seed, x, true);
        assert_eq!(
            t.graph.would_find(mall, (Target::Item, x)),
            Finds::Several(2)
        );
        assert_eq!(t.graph.would_find(items, (Target::Item, x)), Finds::One);
        let why = refused(&t, &one(&t, MALL, &other));
        assert!(why.contains("2 rows hold that number"), "{why}");
        written(&t, ITEMS, &own);
    }
}

/// What a table's journal was told, by kind.
#[derive(Debug, Clone, Default)]
struct Told(Arc<std::sync::Mutex<Vec<Vec<u8>>>>);

impl studio_formats::tables::session::StepSink for Told {
    fn keep(&mut self, record: Vec<u8>) {
        self.0.lock().unwrap().push(record);
    }
}

impl Told {
    fn kinds(&self) -> Vec<u8> {
        self.0.lock().unwrap().iter().map(|r| r[0]).collect()
    }
}

/// A repair that fails after its first table was written leaves no table changed, no step to undo or redo, and
/// nothing in any table's journal: a studio started again has no part of it to bring back. One that is made tells
/// each journal its step, that the step is a part of an action over these tables, and that the action is whole.
#[test]
fn a_repair_that_fails_part_way_tells_no_journal_and_one_that_is_made_says_it_is_one_action() {
    use studio_formats::tables::session::{
        RECORD_PART, RECORD_STEP, RECORD_WHOLE, journal_part, journal_whole,
    };
    let made = fixture(11, 16);
    let (state, _, tables) = opened(&made);
    assert!(tables.len() >= 3, "items are named from several tables");
    let mut told = HashMap::new();
    for table in &tables {
        let sink = Told::default();
        let mut open = state.tables();
        let doc = open.get_mut(&table.table_id).unwrap();
        doc.session.keep_steps(Box::new(sink.clone()));
        told.insert(table.table_id, sink);
    }
    let before = all_held(&state);
    let mut tables = tables;
    for after in [1, 2] {
        // A table written and taken back is not at the revision of its dry run: looked at again, as a person would.
        for table in &mut tables {
            table.revision = (state.tables())[&table.table_id].session.revision();
        }
        FAIL_AFTER.with(|f| f.set(Some(after)));
        let why = many(&state, &tables).unwrap_err().message;
        FAIL_AFTER.with(|f| f.set(None));
        assert!(why.contains("made up for a test"), "{why}");
        assert_eq!(all_held(&state), before);
        for doc in state.tables().values() {
            let s = &doc.session;
            assert!(
                !s.can_undo() && !s.can_redo() && !s.dirty(),
                "{}",
                doc.title
            );
        }
        for (id, sink) in &told {
            assert_eq!(sink.kinds(), Vec::<u8>::new(), "table {id}");
            assert!(
                (state.tables())[id].session.keeps_steps(),
                "it is kept again"
            );
        }
    }
    for table in &mut tables {
        table.revision = (state.tables())[&table.table_id].session.revision();
    }
    many(&state, &tables).unwrap();
    let mut groups = Vec::new();
    for table in &tables {
        let sink = &told[&table.table_id];
        // The mark that a part follows is before the step, and again after it: no step of the action is ever in
        // a journal without the word that it is one.
        assert_eq!(
            sink.kinds(),
            [RECORD_PART, RECORD_STEP, RECORD_PART, RECORD_WHOLE]
        );
        let records = sink.0.lock().unwrap();
        assert_eq!(journal_part(&records[0]), journal_part(&records[2]));
        let part = journal_part(&records[0]).unwrap();
        assert_eq!(
            (part.name.as_str(), part.tables.len()),
            (NAME, tables.len())
        );
        assert_eq!(journal_whole(&records[3]), Some(part.group));
        groups.push(part.group);
    }
    groups.dedup();
    assert_eq!(groups.len(), 1, "one action");
}

/// A journal whose disk does not hold what it was told yet; `notice`: it also has something to say that stops no
/// step (the text typed and not entered could not be kept).
#[derive(Debug, Clone, Default)]
struct Shaky {
    told: Told,
    holds: Arc<std::sync::atomic::AtomicBool>,
    notice: bool,
}

impl studio_formats::tables::session::StepSink for Shaky {
    fn keep(&mut self, record: Vec<u8>) {
        self.told.0.lock().unwrap().push(record);
    }

    fn trouble(&self) -> Option<String> {
        self.notice.then(|| "typed text is not kept".to_owned())
    }

    fn holds(&mut self) -> bool {
        self.holds.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// The word that an action is whole goes to no journal while the disk does not hold every table's part, and to
/// every journal once it does: an action whose journal had trouble for a while is not one a later stop drops from
/// every table. A notice that stops no step holds no word back. Each table's step knows what its journal was told,
/// so a journal started again from the table says the same.
#[test]
fn an_action_is_said_to_be_whole_once_the_disk_holds_every_part_and_not_before() {
    use std::sync::atomic::Ordering;
    use studio_formats::tables::session::{
        RECORD_PART, RECORD_STEP, RECORD_WHOLE, journal_part, journal_whole,
    };
    const PART: [u8; 3] = [RECORD_PART, RECORD_STEP, RECORD_PART];
    const WHOLE: [u8; 4] = [RECORD_PART, RECORD_STEP, RECORD_PART, RECORD_WHOLE];
    let made = fixture(11, 16);
    let (state, _, tables) = opened(&made);
    let holds = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut told = Vec::new();
    for (at, table) in tables.iter().enumerate() {
        // The first table's disk does not hold its steps yet; the second has a notice and holds them.
        let sink = Shaky {
            told: Told::default(),
            holds: match at {
                0 => holds.clone(),
                _ => Arc::new(true.into()),
            },
            notice: at == 1,
        };
        let mut open = state.tables();
        let doc = open.get_mut(&table.table_id).unwrap();
        doc.session.keep_steps(Box::new(sink.clone()));
        told.push((table.table_id, sink.told));
    }
    many(&state, &tables).unwrap();
    for (id, sink) in &told {
        assert_eq!(sink.kinds(), PART, "table {id}: no word yet");
    }
    state.journals.tell_whole_late(&mut state.tables());
    assert!(told.iter().all(|(_, sink)| sink.kinds() == PART));
    holds.store(true, Ordering::Relaxed);
    state.journals.tell_whole_late(&mut state.tables());
    state.journals.tell_whole_late(&mut state.tables());
    let mut groups = Vec::new();
    for (id, sink) in &told {
        assert_eq!(sink.kinds(), WHOLE, "table {id}: said once");
        let records = sink.0.lock().unwrap();
        let part = journal_part(&records[0]).unwrap();
        assert_eq!(journal_whole(&records[3]), Some(part.group));
        // The step is tied by the action's own number, and a journal started again from the table says of it
        // what this one was told.
        let open = state.tables();
        let session = &open[id].session;
        assert_eq!(session.undo_group().map(|g| g.id), Some(part.group));
        let again = session.unsaved_as_records().unwrap();
        assert_eq!(again.iter().map(|r| r[0]).collect::<Vec<_>>(), WHOLE);
        assert_eq!(journal_part(&again[0]), Some(part.clone()));
        assert_eq!(journal_whole(&again[3]), Some(part.group));
        groups.push(part.group);
    }
    groups.dedup();
    assert_eq!(groups.len(), 1, "one action");

    // A notice alone: every disk holds its part, and the word is there at once.
    let (state, _, tables) = opened(&made);
    let mut told = Vec::new();
    for table in &tables {
        let sink = Shaky {
            holds: Arc::new(true.into()),
            notice: true,
            ..Shaky::default()
        };
        let mut open = state.tables();
        let doc = open.get_mut(&table.table_id).unwrap();
        doc.session.keep_steps(Box::new(sink.clone()));
        told.push(sink.told);
    }
    many(&state, &tables).unwrap();
    assert!(told.iter().all(|sink| sink.kinds() == WHOLE));
}

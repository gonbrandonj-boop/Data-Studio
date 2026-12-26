//! What refers to what ([`super`]), held to a made-up client whose every reference is known
//! ([`super::super::graph_fixture`]).

use std::collections::{BTreeSet, HashMap, HashSet};

use studio_formats::tables::labels::{Label, LabelSource};
use studio_formats::tables::links::links;
use studio_formats::tables::relations::{Followed, HELD_TO_THE_FIXTURE, relations};

use super::super::graph_fixture::{Fixture, ITEMS, Planted, QUESTS, fixture};
use super::*;

fn graph(fixture: Fixture) -> Graph {
    let built = Graph::of(
        fixture.read,
        CodePage::default(),
        &one_language,
        &|| false,
        &mut |_, _| {},
    );
    built.unwrap().unwrap()
}

fn text(path: &[Step]) -> String {
    rest_of(path).into_string()
}

/// A line as the fixture tells one: its table, its place, what it names and how it stands.
type Told = (String, String, String, u64, String);

fn told(graph: &Graph, line: &Line) -> Told {
    let table = graph.tables[line.at.table].title.clone();
    let path = text(&line.at.path);
    let (to, state) = (format!("{:?}", line.to.target), format!("{:?}", line.state));
    (table, path, to, line.to.key, state)
}

fn planted(p: &Planted) -> Told {
    let (to, state) = (format!("{:?}", p.to.0), format!("{:?}", p.state));
    (p.table.to_owned(), p.path.clone(), to, p.to.1, state)
}

/// Every reference the made-up client holds is found where it is, naming what it names and standing as it stands,
/// and nothing is found that was not written: 100% of what is known, none beside it. Three seeds, three sizes.
#[test]
fn every_planted_reference_is_found_and_nothing_else() {
    for (seed, scale) in [(1, 6), (20_261_222, 40), (0xDEAD_BEEF, 120)] {
        let made = fixture(seed, scale);
        let wanted: BTreeSet<Told> = made.planted.iter().map(planted).collect();
        assert_eq!(
            wanted.len(),
            made.planted.len(),
            "a place holds one reference"
        );
        let graph = graph(made);
        let found: Vec<Told> = graph.every().map(|l| told(&graph, &l)).collect();
        let found_set: BTreeSet<Told> = found.iter().cloned().collect();
        assert_eq!(found.len(), found_set.len(), "no reference is listed twice");
        let missed: Vec<_> = wanted.difference(&found_set).collect();
        let wrong: Vec<_> = found_set.difference(&wanted).collect();
        assert!(
            missed.is_empty() && wrong.is_empty(),
            "seed {seed} scale {scale}: {} planted, {} found; missed {:?}; not planted {:?}",
            wanted.len(),
            found_set.len(),
            missed.iter().take(5).collect::<Vec<_>>(),
            wrong.iter().take(5).collect::<Vec<_>>()
        );
        assert!(graph.unread.is_empty());
        assert_eq!(graph.links(), wanted.len());
    }
}

/// The made-up client holds a reference by every rule of the tables it has, found and missing both where a rule can
/// be either, and the rules it does not hold are the ones named here: a new rule fails this until it is planted or
/// said to be outside a client's index.
#[test]
fn the_fixture_plants_every_rule_of_the_tables_a_client_index_reads() {
    let made = fixture(7, 60);
    let mut by_rule: HashMap<(&str, &str), HashSet<State>> = HashMap::new();
    for p in &made.planted {
        by_rule.entry(p.rule).or_default().insert(p.state);
    }
    let mut outside = BTreeSet::new();
    for rule in relations() {
        let last = *rule.fields.last().unwrap();
        if !HELD_TO_THE_FIXTURE.contains(&rule.schema) {
            outside.insert(rule.schema);
            continue;
        }
        let states = by_rule.remove(&(rule.object, last));
        let states = states
            .unwrap_or_else(|| panic!("{} {}.{last} is not planted", rule.schema, rule.object));
        match rule.followed {
            Followed::LookedUp => assert!(
                states.contains(&State::Found) && states.contains(&State::Missing),
                "{}.{last}: {states:?}",
                rule.object
            ),
            Followed::NamedOnly => assert_eq!(states, HashSet::from([State::NamedOnly])),
            other => panic!(
                "{}.{last} is {other:?} in a table a client index reads",
                rule.object
            ),
        }
    }
    assert!(by_rule.is_empty(), "planted by no rule: {by_rule:?}");
    // A server's monster file and maps, and the places inside one model list or action list.
    let outside: Vec<_> = outside.into_iter().collect();
    assert_eq!(outside, ["ALT_", "ITM_", "MLT_", "MONX", "vMAP"]);
}

/// "What uses this" and "what this uses" of every record are the planted references to it and of it, no more and no
/// fewer, counted in full even where the list sent is cut.
#[test]
fn what_names_a_record_and_what_it_names_are_the_planted_ones() {
    let made = fixture(99, 30);
    let mut into: HashMap<Node, BTreeSet<Told>> = HashMap::new();
    let mut out: HashMap<Node, BTreeSet<Told>> = HashMap::new();
    for p in &made.planted {
        into.entry(p.to).or_default().insert(planted(p));
        if let Some(holder) = p.holder {
            out.entry(holder).or_default().insert(planted(p));
        }
    }
    let rows = made.rows.clone();
    let graph = graph(made);
    let none = BTreeSet::new();
    let mut asked = 0;
    for (&target, keys) in &rows {
        for &key in keys {
            let uses = graph.uses((target, key));
            let tell = |lines: &[Line]| -> BTreeSet<Told> {
                lines.iter().map(|l| told(&graph, l)).collect()
            };
            let want_in = into.get(&(target, key)).unwrap_or(&none);
            let want_out = out.get(&(target, key)).unwrap_or(&none);
            assert_eq!(uses.into_found, want_in.len(), "{target:?} {key}");
            assert_eq!(uses.out_found, want_out.len(), "{target:?} {key}");
            if want_in.len() <= SHOWN {
                assert_eq!(&tell(&uses.into), want_in, "{target:?} {key}");
            }
            assert_eq!(&tell(&uses.out), want_out, "{target:?} {key}");
            assert!(uses.node.there);
            let in_tables: usize = uses.tables.iter().map(|t| t.found).sum();
            assert_eq!(in_tables, uses.into.len() + uses.out.len());
            asked += 1;
        }
    }
    assert!(asked > 400, "{asked}");
    // A record that is not there is said so, with what names it all the same.
    let gone = (Target::Item, (12 << 8) | 1);
    let uses = graph.uses(gone);
    assert!(!uses.node.there);
    assert_eq!(uses.into_found, into.get(&gone).map_or(0, BTreeSet::len));
    assert!(uses.into.iter().all(|l| l.state == State::Missing));
}

/// What the index calls a reference that leads nowhere is what the check of links calls one, table for table: the
/// two read the same rules. Costumes are the one difference: the check of links does not look them up.
#[test]
fn a_missing_reference_is_one_the_check_of_links_lists() {
    struct Rows(HashMap<Target, HashSet<u64>>);
    impl LabelSource for Rows {
        fn label(&self, target: Target, key: u64) -> Option<Label> {
            self.0.get(&target)?.contains(&key).then(|| Label {
                name: String::new(),
                server: None,
                note: None,
            })
        }

        fn covers(&self, target: Target) -> bool {
            target != Target::Costume && self.0.contains_key(&target)
        }
    }
    let made = fixture(5, 50);
    let source = Rows(made.rows.clone());
    let mut by_check = BTreeSet::new();
    for (place, doc) in &made.read {
        let doc = doc.as_ref().unwrap();
        let Some(rules) = rules_for(&doc.schema_id) else {
            continue;
        };
        let found = links(doc, rules, &source, &|| false).unwrap().unwrap();
        for broken in found.broken {
            by_check.insert((place.title.clone(), text(&broken.path)));
        }
    }
    let graph = graph(made);
    let by_index: BTreeSet<_> = (graph.missing().iter())
        .filter(|l| l.to.target != Target::Costume)
        .map(|l| (graph.tables[l.at.table].title.clone(), text(&l.at.path)))
        .collect();
    assert!(by_index.len() > 50, "{}", by_index.len());
    assert_eq!(by_index, by_check);
}

/// A table that could not be read is said, a table the client does not have makes its rows "not indexed" and never
/// "missing", and with either the answer is not called whole.
#[test]
fn what_was_not_read_is_never_told_as_nothing() {
    let mut made = fixture(3, 10);
    let whole = graph(fixture(3, 10));
    let sword = (Target::Item, (10 << 8) | 1);
    assert!(whole.uses(sword).unread.is_empty());
    // The mall's table is damaged, and the client has no monster table.
    for (place, doc) in &mut made.read {
        if place.title.contains("Cash") {
            *doc = Err("it is cut short".to_owned());
        }
    }
    made.read
        .retain(|(place, _)| !place.title.contains("Monster"));
    let graph = graph(made);
    let uses = graph.uses(sword);
    assert_eq!(uses.unread.len(), 1);
    assert_eq!(uses.unread[0].title, r"Item\Cash.SData");
    assert!(!uses.complete);
    let monsters: Vec<_> = (graph.every())
        .filter(|l| l.to.target == Target::Monster)
        .collect();
    assert!(!monsters.is_empty());
    assert!(monsters.iter().all(|l| l.state == State::NotIndexed));
    assert!(
        graph
            .missing()
            .iter()
            .all(|l| l.to.target != Target::Monster)
    );
    // An item has gaps the rules do not follow (drops, text): its list is never called whole.
    assert!(!whole.uses(sword).complete);
    assert!(!whole.uses(sword).gaps.is_empty());
}

/// A change reaches what names the record (it breaks), then what names those records (it follows), each record once
/// at its nearest, with the records in between.
#[test]
fn a_change_reaches_what_names_the_record_and_then_what_names_those() {
    let made = fixture(11, 12);
    let planted = made.planted.clone();
    let graph = graph(made);
    // An item some quest holds, whose quest another record names.
    let holders_of = |node: Node| -> HashSet<Node> {
        let of_it = planted.iter().filter(|p| p.to == node);
        of_it.filter_map(|p| p.holder).collect()
    };
    let item = planted
        .iter()
        .filter(|p| p.to.0 == Target::Item && p.table == QUESTS)
        .map(|p| p.to)
        .find(|&item| holders_of(item).iter().any(|&h| !holders_of(h).is_empty()))
        .unwrap();
    let impact = graph.impact(item);
    let direct = planted.iter().filter(|p| p.to == item).count();
    assert_eq!(impact.breaks, direct);
    assert!(impact.follows > 0);
    assert!(!impact.cut);
    // Breadth first: a record is reached at its nearest, and every reached record's references are counted once.
    let mut depth: HashMap<Node, u32> = HashMap::from([(item, 0)]);
    let mut order = vec![item];
    let mut at = 0;
    while at < order.len() {
        let of = order[at];
        at += 1;
        for holder in holders_of(of) {
            if !depth.contains_key(&holder) {
                depth.insert(holder, depth[&of] + 1);
                order.push(holder);
            }
        }
    }
    assert_eq!(impact.records, order.len() - 1);
    let all: usize = order
        .iter()
        .map(|&n| planted.iter().filter(|p| p.to == n).count())
        .sum();
    assert_eq!(impact.breaks + impact.follows, all);
    for hit in &impact.hits {
        let named = (hit.line.to.target, hit.line.to.key);
        assert_eq!(hit.depth, depth[&named] + 1, "{named:?}");
        assert_eq!(hit.through.len() as u32, hit.depth - 1);
        let severity = match hit.depth {
            1 => Severity::Breaks,
            _ => Severity::Follows,
        };
        assert_eq!(hit.level, severity);
        // The chain ends at the record this line names.
        if let Some(last) = hit.through.last() {
            assert_eq!((last.target, last.key), named);
        }
    }
    assert!(impact.hits.windows(2).all(|w| w[0].depth <= w[1].depth));
    // Nothing names a record nothing names.
    let alone = graph.impact((Target::Item, (12 << 8) | 250));
    assert_eq!((alone.breaks, alone.follows, alone.records), (0, 0, 0));
    assert_eq!(ITEMS, r"Item\Item.SData");
}

#[test]
fn a_cancelled_reading_keeps_nothing() {
    let made = fixture(1, 5);
    let stopped = Graph::of(
        made.read,
        CodePage::default(),
        &one_language,
        &|| true,
        &mut |_, _| {},
    );
    assert!(stopped.unwrap().is_none());
}

#[test]
fn a_path_is_kept_short_and_read_back_as_it_was() {
    let path = vec![
        Step::Field("results".to_owned()),
        Step::Index(1),
        Step::Field("reward_items".to_owned()),
        Step::Index(0),
        Step::Field("type_id".to_owned()),
    ];
    assert_eq!(&*rest_of(&path), "results/1/reward_items/0/type_id");
    assert_eq!(steps_of(&rest_of(&path)), path);
    assert_eq!(steps_of(""), Vec::<Step>::new());
}

/// A text is found without its letters' case, where it is and of the record its row is; what holds the typed words
/// whole comes before what holds each of them; the count is of every text that answers, also of those not sent.
#[test]
fn a_text_is_found_where_it_is_whatever_its_case() {
    let graph = graph(fixture(4, 20));
    let found = graph.find_text("ERRAND 7", None, 50);
    assert!(found.found >= 1 && !found.more);
    // Errand 70 holds it too; the one asked about is this.
    let is = |h: &&TextHit| h.snippet == "Made-up errand 7";
    let hit = found.hits.iter().find(is).unwrap();
    assert_eq!((hit.field.as_str(), hit.language.as_str()), ("name", ""));
    assert!(hit.whole);
    assert_eq!(graph.tables[hit.at.table].title, QUESTS);
    assert_eq!(text(&hit.at.path), "quests/6/name");
    let quest = hit.holder.as_ref().unwrap();
    assert_eq!((quest.target, quest.key), (Target::Quest, 7));
    // Each word, in any order, after the texts that hold them as typed.
    let words = graph.find_text("7 errand", None, 50);
    assert!(words.found >= 1);
    assert!(words.hits.iter().all(|h| !h.whole));
    assert!(words.hits.iter().any(|h| h.snippet == "Made-up errand 7"));
    // More answer than are sent: said, with how many.
    let many = graph.find_text("made-up", None, 5);
    assert_eq!(many.hits.len(), 5);
    assert!(many.more && many.found > 100 && many.found <= many.searched);
    // A language nothing was read in has no texts; nothing typed finds nothing.
    assert_eq!(graph.find_text("errand", Some("GER"), 50).found, 0);
    assert_eq!(graph.find_text("", None, 50).found, 0);
    assert_eq!(graph.find_text("no such text anywhere", None, 50).found, 0);
}

/// A table's other languages are searched with it, each text at the field of the row it goes to, and say which
/// language they are of; a language file that could not be read is said, never passed over.
#[test]
fn another_language_is_searched_and_says_which_it_is() {
    let made = fixture(4, 20);
    let german = |place: &Place, _: &TableDocument| -> Vec<Language> {
        if place.title != QUESTS {
            return Vec::new();
        }
        let path = vec![
            Step::Field("quests".to_owned()),
            Step::Index(6),
            Step::Field("description".to_owned()),
        ];
        let texts = vec![TextAt {
            path,
            text: "Bringe den Ring zur\u{fc}ck.\nEr liegt in der H\u{d6}HLE.".to_owned(),
        }];
        vec![
            Language {
                name: "GER".to_owned(),
                file: "NpcQuest_GER".to_owned(),
                texts: Ok(texts),
            },
            Language {
                name: "FRA".to_owned(),
                file: "NpcQuest_FRA".to_owned(),
                texts: Err("it is cut short".to_owned()),
            },
        ]
    };
    let built = Graph::of(
        made.read,
        CodePage::default(),
        &german,
        &|| false,
        &mut |_, _| {},
    );
    let graph = built.unwrap().unwrap();
    // Letters outside ASCII are compared without their case too.
    let found = graph.find_text("höhle", None, 10);
    assert_eq!(found.found, 1);
    assert!(found.hits[0].snippet.ends_with("in der H\u{d6}HLE."));
    let found = graph.find_text("BRINGE DEN", None, 10);
    assert_eq!(found.found, 1);
    let hit = &found.hits[0];
    assert_eq!(hit.language, "GER");
    assert_eq!(text(&hit.at.path), "quests/6/description");
    assert_eq!(
        hit.snippet,
        "Bringe den Ring zur\u{fc}ck. Er liegt in der H\u{d6}HLE."
    );
    assert_eq!(hit.holder.as_ref().unwrap().key, 7);
    assert_eq!(graph.find_text("ring", Some("GER"), 10).found, 1);
    assert_eq!(graph.find_text("ring", Some(""), 10).found, 0);
    assert_eq!(found.languages, ["", "GER"]);
    assert_eq!(found.unread.len(), 1);
    assert_eq!(found.unread[0].title, "NpcQuest_FRA");

    // The record's own texts, in each language read for its table: the one that has a text, and the one that
    // has none, which is said and not left out.
    let own = graph.texts_of((Target::Quest, 7));
    let line = |field: &str| own.lines.iter().find(|l| l.field == field);
    let german = |l: &TextLine| l.texts.iter().find(|t| t.language == "GER").cloned();
    let described = german(line("description").unwrap()).unwrap();
    assert!(described.text.unwrap().starts_with("Bringe den Ring"));
    let other = graph.texts_of((Target::Quest, 6));
    assert!(!other.lines.is_empty(), "the quest has texts of its own");
    for line in &other.lines {
        assert_eq!(german(line).unwrap().text, None, "{}", line.field);
        assert!(
            line.texts.iter().any(|t| t.text.is_some()),
            "{}",
            line.field
        );
    }
    assert_eq!(other.missing, other.lines.len());
    assert_eq!(other.unread[0].title, "NpcQuest_FRA");
    // A record no row is has no text, and none is made up for it.
    assert!(graph.texts_of((Target::Quest, 999_999)).lines.is_empty());
}

#[test]
fn a_long_text_shows_the_part_that_was_found() {
    let long = format!("{}needle{}", "a ".repeat(100), " b".repeat(100));
    let at = find_low(&long, &['n', 'e', 'e', 'd', 'l', 'e']).unwrap();
    let shown = snippet(&long, at, 6);
    assert!(shown.starts_with('…') && shown.ends_with('…'));
    assert!(shown.contains("needle") && shown.chars().count() < 140);
    assert_eq!(snippet("needle", 0, 6), "needle");
    assert_eq!(find_low("", &['a']), None);
    assert_eq!(find_low("abc", &[]), None);
    assert_eq!(find_low("ab", &['a', 'b', 'c']), None);
    assert_eq!(find_low("xAbC", &['a', 'b', 'c']), Some(1));
    assert_eq!(find_low("жЖук", &['ж', 'у', 'к']), Some(2));
}

/// What the window is sent has each name once: a line's own fields and those added to it never share one.
#[test]
fn a_line_sent_to_the_window_has_each_name_once() {
    let made = fixture(11, 12);
    let item = made
        .planted
        .iter()
        .find(|p| p.to.0 == Target::Item)
        .unwrap()
        .to;
    let graph = graph(made);
    let impact = graph.impact(item);
    let hit = serde_json::to_string(&impact.hits[0]).unwrap();
    let text = serde_json::to_string(&graph.find_text("made-up", None, 1).hits[0]).unwrap();
    for sent in [hit, text] {
        let keys: Vec<&str> = sent.split('"').skip(1).step_by(2).collect();
        for name in [
            "severity", "level", "table", "path", "holder", "state", "language",
        ] {
            let times = keys.iter().filter(|k| **k == name).count();
            assert!(times <= 1, "{name} is sent {times} times in {sent}");
        }
    }
    let hit = serde_json::to_value(&impact.hits[0]).unwrap();
    assert_eq!(hit["level"], "breaks");
    assert!(hit["severity"].is_null());
}

/// Rows removed together: what names them from other rows is left behind and counted; what they name among
/// themselves goes with them. The rows of a list are the records ids elsewhere name, and a list of no such rows says so.
#[test]
fn rows_removed_together_leave_behind_only_what_other_rows_hold() {
    let made = fixture(11, 12);
    let planted = made.planted.clone();
    let items = made.read.iter().find(|(place, _)| place.title == ITEMS);
    let doc = items.unwrap().1.as_ref().unwrap();
    let records = rows_records(doc, "items", &[0, 1, 2, 9_999])
        .unwrap()
        .unwrap();
    assert_eq!(records.len(), 3, "a place past the end names no row");
    assert!(records.iter().all(|(target, _)| *target == Target::Item));
    assert_eq!(rows_records(doc, "no_such_list", &[0]).unwrap(), None);
    let quests = made.read.iter().find(|(place, _)| place.title == QUESTS);
    let quest_doc = quests.unwrap().1.as_ref().unwrap();
    assert_eq!(rows_records(quest_doc, "item_links", &[0]).unwrap(), None);
    let graph = graph(made);
    // Every item at once: what an item names of another item (its enchant material) goes with the rows.
    let all: Vec<Node> = (planted.iter())
        .filter(|p| p.to.0 == Target::Item)
        .map(|p| p.to)
        .collect();
    let together = graph.impact_of(&all, Gone::Everywhere);
    let held_by_items = |p: &&Planted| p.holder.is_some_and(|h| all.contains(&h));
    let named = planted.iter().filter(|p| all.contains(&p.to));
    let left = named.clone().filter(|p| !held_by_items(p)).count();
    assert!(
        named.clone().any(|p| held_by_items(&p)),
        "the fixture has such a reference"
    );
    assert_eq!(together.breaks, left);
    assert_eq!(together.nodes, all.iter().collect::<HashSet<_>>().len());
    // Renumbered, not removed: its own rows' references to it break too.
    let kept = graph.impact_of(&all, Gone::No);
    assert_eq!(kept.breaks, named.count());
    // One record alone is the same either way unless it names itself.
    let one = graph.impact_of(&all[..1], Gone::No);
    assert_eq!(one.breaks, graph.impact(all[0]).breaks);
    assert_eq!(one.nodes, 1);
    // Removed from one table: what the rows hold goes with them only where they are rows of that table. A row of
    // another table that is the same record stays, and what it names is counted.
    let tables = 0..graph.tables.len();
    let home = |t: &usize| all.iter().any(|n| graph.rows_in(*n, *t) > 0);
    let homes: Vec<usize> = tables.clone().filter(home).collect();
    assert_eq!(homes.len(), 1, "the fixture's items are rows of one table");
    assert_eq!(graph.impact_of(&all, Gone::From(homes[0])).breaks, left);
    let other = tables.clone().find(|t| !home(t)).unwrap();
    assert_eq!(graph.impact_of(&all, Gone::From(other)).breaks, kept.breaks);
}

/// Every record the made-up client has is found at its own row: the table, the list and the place there, which
/// read back is that record. A record no table has is at no row.
#[test]
fn every_record_is_found_at_its_own_row() {
    for (seed, scale) in [(5_u64, 6_u64), (20_261_222, 25)] {
        let made = fixture(seed, scale);
        let docs: HashMap<String, TableDocument> = (made.read.iter())
            .filter_map(|(place, doc)| Some((place.title.clone(), doc.as_ref().ok()?.clone())))
            .collect();
        let rows = made.rows.clone();
        let graph = graph(made);
        let mut looked = 0_usize;
        for (target, keys) in &rows {
            for key in keys {
                let homes = graph.homes((*target, *key));
                assert!(
                    !homes.is_empty(),
                    "seed {seed}: {target:?} {key} has no row"
                );
                for home in &homes {
                    let doc = &docs[&home.table.title];
                    let back = rows_records(doc, &home.list, &[home.row as usize]);
                    assert_eq!(back.unwrap(), Some(vec![(*target, *key)]), "seed {seed}");
                    looked += 1;
                }
            }
        }
        assert!(
            looked >= rows.values().map(HashSet::len).sum::<usize>(),
            "seed {seed}"
        );
        let nowhere = graph.homes((Target::Item, u64::MAX));
        assert!(nowhere.is_empty(), "a record no table has is at no row");
    }
}

/// What was read is late once a table was closed, changed, undone, read in another code page or listed otherwise
/// since; a table merely opened since holds what its file holds, and makes nothing late.
#[test]
fn a_table_opened_since_makes_nothing_late_and_any_change_does() {
    let copy = |name: &str| Some(std::path::PathBuf::from(name));
    let open = |table, revision, as_read| Some((table, revision, as_read, "windows-1252"));
    let built: Stand = vec![(3, None, None), (4, copy("a"), open(7, 2, false))];
    assert!(!late(&built, &built));
    let opened: Stand = vec![(3, None, open(9, 0, true)), built[1].clone()];
    assert!(!late(&built, &opened), "opened, not changed");
    let cases: [(&str, Stand); 9] = [
        (
            "edited after it was opened",
            vec![(3, None, open(9, 1, false)), built[1].clone()],
        ),
        (
            "opened and read in another code page",
            vec![(3, None, open(9, 0, false)), built[1].clone()],
        ),
        (
            "edited",
            vec![built[0].clone(), (4, copy("a"), open(7, 3, false))],
        ),
        (
            "shown in another code page",
            vec![built[0].clone(), (4, copy("a"), Some((7, 2, false, "GBK")))],
        ),
        ("closed", vec![built[0].clone(), (4, copy("a"), None)]),
        ("listed", vec![(3, copy("b"), None), built[1].clone()]),
        (
            "listed otherwise",
            vec![built[0].clone(), (4, copy("c"), open(7, 2, false))],
        ),
        ("another table", vec![(5, None, None), built[1].clone()]),
        ("one table fewer", vec![built[0].clone()]),
    ];
    for (what, now) in cases {
        assert!(late(&built, &now), "{what}");
    }
    // A table that was open when it was read and is closed now: late, its number is no table's any more.
    assert!(late(&opened, &built));
}

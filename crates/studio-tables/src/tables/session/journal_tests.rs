//! The journal (journal.rs): the steps a session hands on, brought back onto the table as it was opened, give the table
//! as it was, its file and its Undo steps; a step that is not of this table changes nothing; bytes that are no journal
//! are refused and never read past their end.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use super::changes_tests::NoNames;
use super::create_tests::{item_file, open};
use super::journal::every_base;
use super::tests::{document, many_items, path, session};
use super::*;

/// A sink that holds what it is given.
#[derive(Debug, Default, Clone)]
struct Kept(Arc<Mutex<Vec<Vec<u8>>>>);

impl StepSink for Kept {
    fn keep(&mut self, record: Vec<u8>) {
        self.0.lock().unwrap().push(record);
    }
}

fn kept(s: &mut Session) -> Kept {
    let sink = Kept::default();
    s.keep_steps(Box::new(sink.clone()));
    sink
}

fn records(sink: &Kept) -> Vec<Vec<u8>> {
    sink.0.lock().unwrap().clone()
}

/// A record of `kind` with nothing in it, made at revision 3.
fn of_kind(kind: u8) -> Vec<u8> {
    let mut record = vec![kind];
    record.extend_from_slice(&3u64.to_le_bytes());
    record
}

fn sha_of(bytes: &[u8]) -> [u8; 32] {
    studio_base::crypto::sha256(bytes)
}

/// The item table opened from `bytes`, with `records` brought back.
fn items_again(bytes: &[u8], records: &[Vec<u8>]) -> Session {
    let (mut s, _, _) = open("Item.SData", bytes);
    for record in records {
        s.bring_back(record).unwrap();
    }
    s
}

/// The file the item table `s`, opened from `bytes`, is saved as.
fn file_of(s: &Session, bytes: &[u8]) -> Vec<u8> {
    let (_, format, store) = open("Item.SData", bytes);
    format
        .write(&s.doc, bytes, &store, &mut Vec::new())
        .unwrap()
}

fn steps(s: &Session) -> (bool, bool, usize, bool) {
    (s.can_undo(), s.can_redo(), s.unsaved(), s.dirty())
}

#[test]
fn every_step_brought_back_gives_the_table_its_file_and_its_undo_steps_again() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    let sink = kept(&mut s);
    let items = path(&["items"]);
    let at = |row: usize, field: &str| path(&["items", &row.to_string(), field]);
    let same = |s: &Session, what: &str| {
        let back = items_again(&bytes, &records(&sink));
        assert!(back.doc.root == s.doc.root, "{what}: the values");
        assert_eq!(
            file_of(&back, &bytes),
            file_of(s, &bytes),
            "{what}: the file"
        );
        assert_eq!(steps(&back), steps(s), "{what}: the steps");
    };

    s.set(&at(0, "str"), "9").unwrap();
    same(&s, "a number");
    s.set(&at(0, "name_text"), "Long Sword").unwrap();
    same(&s, "a name");
    assert_eq!(
        s.batch(&items, &[0, 2], "required_level", "=41").unwrap(),
        2
    );
    same(&s, "two rows in one step");
    assert!(s.undo().unwrap());
    same(&s, "that step undone");
    assert!(s.undo().unwrap());
    same(&s, "two steps undone");
    assert!(s.redo().unwrap());
    same(&s, "one done again");
    s.set(&at(2, "str"), "4").unwrap();
    same(&s, "an edit in place of the Redo step");
    s.revert_all(s.revision()).unwrap();
    same(&s, "every change taken back");
    assert!(s.undo().unwrap());
    same(&s, "and given back");
    // The file a save starts from, as a step (a server map's walls): held whole in the journal.
    s.rebase(Arc::from(vec![7u8, 8, 9])).unwrap();
    let back = items_again(&bytes, &records(&sink));
    assert_eq!(back.base().map(|b| b.file.to_vec()), Some(vec![7, 8, 9]));
    assert_eq!(steps(&back), steps(&s));
    // A failed edit is no step: nothing is kept of it.
    let held = records(&sink).len();
    assert!(s.set(&at(0, "str"), "not a number").is_err());
    assert_eq!(records(&sink).len(), held);
}

#[test]
fn rows_added_and_removed_come_back_at_their_places() {
    let mut s = session(document());
    let sink = kept(&mut s);
    let npcs = path(&["npcs"]);
    let same = |s: &Session, what: &str| {
        let mut back = session(document());
        for record in records(&sink) {
            back.bring_back(&record).unwrap();
        }
        assert!(back.doc.root == s.doc.root, "{what}");
        assert_eq!(steps(&back), steps(s), "{what}");
    };
    s.remove_rows(&npcs, &[0]).unwrap();
    same(&s, "a row removed");
    s.set(&path(&["npcs", "0", "name"]), "Second").unwrap();
    same(&s, "the row now at its place edited");
    assert!(s.undo().unwrap() && s.undo().unwrap());
    same(&s, "the row back");
    let mut row = s.row(&npcs, 0).unwrap().clone();
    s.set_table_scalar(&mut row, "key", 9).unwrap();
    s.commit(Edit::Insert {
        path: npcs.clone(),
        index: 1,
        element: Element::Table(row),
    })
    .unwrap();
    s.set(&path(&["npcs", "1", "name"]), "New").unwrap();
    same(&s, "a row copied and named");
    s.remove_rows(&path(&["quests"]), &[1, 2]).unwrap();
    same(&s, "two rows of another list removed");
    assert!(s.undo().unwrap());
    same(&s, "and back");
}

#[test]
fn a_format_change_step_holds_the_file_and_its_format() {
    let bytes = item_file();
    let (mut s, format, _) = open("Item.SData", &bytes);
    let sink = kept(&mut s);
    let base = Base {
        file: Arc::from(bytes.clone()),
        format: Some(format),
    };
    s.reread(s.doc.clone(), Some(base), None).unwrap();
    let back = items_again(&bytes, &records(&sink));
    let (got, want) = (back.base().unwrap(), s.base().unwrap());
    assert_eq!(got.file, want.file);
    assert_eq!(format!("{:?}", got.format), format!("{:?}", want.format));
}

/// What `table_stage_only` does (tables.rs): the changes that were not picked are taken back as one step, the table
/// is saved as it then is, and Undo gives them back. A studio that stops anywhere in it loses none of them.
#[test]
fn a_stop_anywhere_in_a_save_of_some_changes_loses_none_of_the_others() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    let sink = kept(&mut s);
    let at = |field: &'static str| path(&["items", "0", field]);
    s.set(&at("name_text"), "Long Sword").unwrap();
    let picked = s.changes(0, 500, &NoNames).unwrap().changes;
    let picked: Vec<_> = picked.iter().map(|c| (c.kind, c.path.clone())).collect();
    s.set(&at("str"), "9").unwrap();
    let edited = s.doc.root.clone();
    let both = s.changes(0, 500, &NoNames).unwrap().total;

    // The others are taken back. Stopped here, nothing was saved: every step comes back, and the one Undo the save
    // would have made gives the others back.
    assert!(s.revert_but(s.revision(), &picked).unwrap());
    let taken_back = records(&sink).last().unwrap().clone();
    let mut stopped = items_again(&bytes, &records(&sink));
    assert!(stopped.doc.root == s.doc.root);
    assert!(stopped.undo().unwrap());
    assert!(
        stopped.doc.root == edited,
        "before the save: both edits are in the table again"
    );
    assert_eq!(stopped.changes(0, 500, &NoNames).unwrap().total, both);

    // The table is saved with the picked changes only. Stopped here, the saved file has them, and the step that took
    // the others back, undone on that file, gives the others back as the only unsaved changes.
    let saved = file_of(&s, &bytes);
    let (mut after, _, _) = open("Item.SData", &saved);
    after.bring_back_taken(&taken_back).unwrap();
    assert!(!after.dirty() && after.undo().unwrap());
    assert!(
        after.doc.root == edited,
        "after the save: the edit that was not picked is in the table"
    );
    assert!(after.dirty());
    let left: Vec<_> = after.changes(0, 500, &NoNames).unwrap().changes;
    assert!(
        !left.is_empty()
            && left
                .iter()
                .all(|c| !picked.iter().any(|(_, p)| *p == c.path)),
        "{left:?}"
    );

    // Not stopped: the save's own Undo is the first step of the journal the saved file starts, and brings the same.
    s.mark_saved();
    s.stop_keeping();
    let next = kept(&mut s);
    assert!(s.undo().unwrap() && s.doc.root == edited);
    let whole = items_again(&saved, &records(&next));
    assert!(whole.doc.root == edited);
    assert_eq!(file_of(&whole, &saved), file_of(&s, &saved));
    assert_eq!(whole.changes(0, 500, &NoNames).unwrap().total, left.len());
}

#[test]
fn a_step_of_another_state_of_the_table_changes_nothing_and_stops() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    let sink = kept(&mut s);
    let at = path(&["items", "0", "str"]);
    s.set(&at, "9").unwrap();
    s.set(&at, "12").unwrap();
    let kept = records(&sink);

    // The second step says the value was 9: on the table as opened it is not.
    let (mut other, _, _) = open("Item.SData", &bytes);
    let before = other.doc.root.clone();
    let why = other.bring_back(&kept[1]).unwrap_err().to_string();
    assert!(why.contains("does not fit the table as it is now"), "{why}");
    assert!(why.contains("items / 0 / str"), "{why}");
    assert!(other.doc.root == before && !other.dirty() && !other.can_undo());

    // A table changed since: the first step says what the value was, and it is another now.
    other.set(&at, "3").unwrap();
    let changed = other.doc.root.clone();
    assert!(other.bring_back(&kept[0]).is_err());
    assert!(other.doc.root == changed);

    // In a group, the steps before the one that does not fit are taken back: all or none.
    let (mut two, _, _) = open("Item.SData", &bytes);
    let sink = super::journal_tests::kept(&mut two);
    two.batch(&path(&["items"]), &[0, 2], "required_level", "=41")
        .unwrap();
    let group = records(&sink).pop().unwrap();
    let (mut third, _, _) = open("Item.SData", &bytes);
    third
        .set(&path(&["items", "2", "required_level"]), "7")
        .unwrap();
    let was = third.doc.root.clone();
    assert!(third.bring_back(&group).is_err());
    assert!(third.doc.root == was, "row 0 was set and taken back");

    // Nothing brought back is handed to the sink again.
    let (mut fresh, _, _) = open("Item.SData", &bytes);
    let again = super::journal_tests::kept(&mut fresh);
    fresh.bring_back(&kept[0]).unwrap();
    assert!(records(&again).is_empty() && fresh.keeps_steps());
}

#[test]
fn a_table_of_another_kind_layout_or_code_page_takes_no_journal() {
    let (s, _, _) = open("Item.SData", &item_file());
    let head = s.journal_head(&[0xab; 32], "Item.SData".to_owned(), "0.1.2".to_owned(), 5);
    assert!(s.journal_fits(&head).is_ok());
    for other in [
        JournalHead {
            schema: "MONS".to_owned(),
            ..head.clone()
        },
        JournalHead {
            layout: head.layout + 1,
            ..head.clone()
        },
        JournalHead {
            page: "windows-1251".to_owned(),
            ..head.clone()
        },
    ] {
        let why = s.journal_fits(&other).unwrap_err().to_string();
        assert!(why.contains("nothing was brought back"), "{why}");
    }
}

#[test]
fn a_journal_file_reads_to_its_last_whole_record_and_no_further() {
    let (s, _, _) = open("Item.SData", &item_file());
    let head = s.journal_head(&[0; 32], "Item.SData".to_owned(), "0.1.2".to_owned(), 5);
    let records: [&[u8]; 3] = [b"first", b"", b"the third record"];
    let mut file = journal_start(&head).unwrap();
    let starts: Vec<usize> = records
        .iter()
        .map(|r| {
            let at = file.len();
            file.extend_from_slice(&journal_frame(r));
            at
        })
        .collect();
    // The sum is the one zip and PNG use.
    assert_eq!(
        journal_frame(b"123456789")[8..12],
        0xCBF4_3926u32.to_le_bytes()
    );

    let read = journal_read(&file).unwrap();
    assert_eq!(
        (&read.head, read.records.as_slice(), read.torn),
        (&head, &records[..], 0)
    );

    // Cut anywhere: the records that are whole, and the count of the bytes that are not.
    for cut in starts[0]..file.len() {
        let read = journal_read(&file[..cut]).unwrap();
        let whole = starts
            .iter()
            .skip(1)
            .chain([&file.len()])
            .filter(|&&end| end <= cut)
            .count();
        assert_eq!(read.records, &records[..whole], "cut at {cut}");
        let end = if whole == 0 {
            starts[0]
        } else {
            *starts.get(whole).unwrap_or(&file.len())
        };
        assert_eq!(read.torn, cut - end, "cut at {cut}");
    }
    // A byte gone bad ends the journal there: what follows a record that cannot be trusted is not read as steps.
    let mut bad = file.clone();
    bad[starts[1] - 1] ^= 0x40;
    let read = journal_read(&bad).unwrap();
    assert!(read.records.is_empty() && read.torn == file.len() - starts[0]);

    // No journal, another layout, a head that is not whole: refused.
    for (bytes, why) in [
        (&b"PK\x03\x04 a zip"[..], "not a journal"),
        (&file[..6], "before its layout"),
        (&file[..starts[0] - 1], "head is not whole"),
    ] {
        let said = journal_read(bytes).unwrap_err().to_string();
        assert!(said.contains(why), "{said}");
    }
    let mut newer = file.clone();
    newer[4] = 2;
    let said = journal_read(&newer).unwrap_err().to_string();
    assert!(
        said.contains("layout 2") && said.contains("layout 1"),
        "{said}"
    );
    // A head with a field this studio does not know is of a studio that kept more: not read as ours.
    let mut odd = b"DSTJ\x01\x00\x00\x00".to_vec();
    odd.extend_from_slice(&journal_frame(br#"{"base":"","schema":"ITEM","layout":1,"name":"","page":"","studio":"","at":0,"more":1}"#));
    assert!(journal_read(&odd).is_err());
}

#[test]
fn bytes_that_are_no_step_are_refused_without_harm() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    let sink = kept(&mut s);
    s.batch(&path(&["items"]), &[0, 2], "required_level", "=41")
        .unwrap();
    s.set(&path(&["items", "0", "name_text"]), "Long Sword")
        .unwrap();
    let good = records(&sink);

    let (mut t, _, _) = open("Item.SData", &bytes);
    let before = t.doc.root.clone();
    // Every record cut short at every length, and with every byte changed: an error or a step, never a panic, and a
    // refused record leaves the table as it was.
    for record in &good {
        for cut in 0..record.len() {
            assert!(t.bring_back(&record[..cut]).is_err(), "cut at {cut}");
            assert!(t.doc.root == before);
        }
        for at in 0..record.len() {
            let mut bad = record.clone();
            bad[at] = bad[at].wrapping_add(0x55);
            let (mut u, _, _) = open("Item.SData", &bytes);
            let was = u.doc.root.clone();
            if u.bring_back(&bad).is_err() {
                assert!(u.doc.root == was, "byte {at}");
            }
        }
    }
    // A count far larger than the record: refused before anything is set aside for it.
    let mut huge = of_kind(RECORD_STEP);
    huge.push(5);
    huge.extend_from_slice(&u64::MAX.to_le_bytes());
    assert!(t.bring_back(&huge).is_err());
    // Groups nested without end: refused, the stack stays.
    let mut deep = of_kind(RECORD_STEP);
    for _ in 0..100_000 {
        deep.push(5);
        deep.extend_from_slice(&1u64.to_le_bytes());
    }
    assert!(t.bring_back(&deep).is_err());
    // The marks of an action over several tables: one that reads is a mark and changes nothing, one that is cut
    // short or has more bytes than a mark is refused.
    let (mut marked, _, _) = open("Item.SData", &bytes);
    let mark_sink = kept(&mut marked);
    marked.tell_part(7, "Repair", &["Item.SData".to_owned()]);
    marked.tell_whole(7);
    let marks = records(&mark_sink);
    assert_eq!(marks.len(), 2);
    for mark in &marks {
        let was = t.doc.root.clone();
        assert!(matches!(t.bring_back(mark), Ok(Brought::Mark)));
        assert!(t.doc.root == was);
        for cut in 1..mark.len() {
            assert!(t.bring_back(&mark[..cut]).is_err(), "cut at {cut}");
        }
        let mut more = mark.clone();
        more.push(0);
        assert!(t.bring_back(&more).is_err());
    }
    // Records of a kind the session does not make, the empty record, more bytes than the step.
    for kind in [
        0,
        RECORD_PART,
        RECORD_WHOLE,
        11,
        RECORD_SAVING,
        RECORD_OWN,
        RECORD_REPLACED,
    ] {
        assert!(t.bring_back(&of_kind(kind)).is_err(), "kind {kind}");
        assert!(
            t.bring_back(&[kind]).is_err(),
            "kind {kind} with no revision"
        );
    }
    assert!(t.bring_back(&[]).is_err());
    let mut more = good[0].clone();
    more.push(0);
    assert!(t.bring_back(&more).is_err());
    assert_eq!(
        t.bring_back(&of_kind(RECORD_BROKE)).unwrap(),
        Brought::Broke
    );
    assert!(t.doc.root == before && !t.dirty());
}

#[test]
fn every_type_of_value_is_kept_under_a_number_of_its_own() {
    let all: Vec<_> = every_base().collect();
    assert_eq!(all.len(), 19);
    for (base, back) in all {
        assert_eq!(back.unwrap(), base);
    }
}

#[test]
fn an_action_over_several_tables_is_kept_as_its_step_and_undone_as_one() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    let sink = kept(&mut s);
    s.set(&path(&["items", "0", "str"]), "9").unwrap();
    assert!(s.tie(StepGroup {
        id: 7,
        name: "Batch edit".to_owned(),
        tables: Vec::new(),
        archives: Vec::new(),
        files: None,
        marks: Marks::None,
    }));
    assert!(s.undo().unwrap());
    // The mark of the action names tables open then: it is not kept, and the Undo is the Undo of the step itself.
    let back = items_again(&bytes, &records(&sink));
    assert!(back.doc.root == s.doc.root);
    assert_eq!(steps(&back), steps(&s));
    assert!(back.can_redo() && !back.can_undo());
}

/// Numbers that look thrown and are the same on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % sides
    }
}

/// 40 runs of 60 thrown actions each (values, names, several rows at once, Undo, Redo, every change taken back, one
/// change taken back, failed edits): after every action the journal so far, brought back onto the file as opened,
/// gives the same values, the same file and the same steps.
#[test]
fn thrown_edits_undos_and_redos_come_back_the_same_after_every_one() {
    let bytes = item_file();
    let items = path(&["items"]);
    let fields = ["str", "required_level", "name_text"];
    let mut done = 0;
    for run in 0..40u64 {
        let mut dice = Dice(run * 7919 + 1);
        let (mut s, _, _) = open("Item.SData", &bytes);
        let sink = kept(&mut s);
        for turn in 0..60 {
            let row = [0, 2][dice.roll(2)];
            let did = match dice.roll(10) {
                0..=3 => {
                    let field = fields[dice.roll(3)];
                    let text = match field {
                        "name_text" => format!("Blade {}", dice.roll(9)),
                        _ => dice.roll(60).to_string(),
                    };
                    s.set(&path(&["items", &row.to_string(), field]), &text)
                        .is_ok()
                }
                4 => s
                    .batch(
                        &items,
                        &[0, 2],
                        "required_level",
                        &format!("={}", 1 + dice.roll(50)),
                    )
                    .is_ok(),
                5 | 6 => s.undo().unwrap(),
                7 => s.redo().unwrap(),
                8 => s.revert_all(s.revision()).is_ok(),
                _ => {
                    let found = s.changes(0, 500, &NoNames).unwrap().changes;
                    let one = found
                        .get(dice.roll(found.len().max(1)))
                        .map(|c| (c.kind, c.path.clone()));
                    one.is_some_and(|(kind, at)| s.revert_change(s.revision(), kind, &at).is_ok())
                }
            };
            done += usize::from(did);
            let back = items_again(&bytes, &records(&sink));
            let said = format!("run {run}, turn {turn}, done: {did}");
            assert!(back.doc.root == s.doc.root, "{said}: the values");
            assert_eq!(
                file_of(&back, &bytes),
                file_of(&s, &bytes),
                "{said}: the file"
            );
            assert_eq!(steps(&back), steps(&s), "{said}: the steps");
            let (a, b) = (
                back.changes(0, 500, &NoNames).unwrap(),
                s.changes(0, 500, &NoNames).unwrap(),
            );
            assert_eq!(
                format!("{:?}", a.changes),
                format!("{:?}", b.changes),
                "{said}: the list of changes"
            );
        }
    }
    assert!(
        done > 1200,
        "only {done} of 2,400 thrown actions did anything"
    );
}

/// A sink that counts what it is given and keeps none of it.
#[derive(Debug, Default, Clone)]
struct Counted(Arc<Mutex<(usize, usize)>>);

impl StepSink for Counted {
    fn keep(&mut self, record: Vec<u8>) {
        let mut seen = self.0.lock().unwrap();
        *seen = (seen.0 + 1, seen.1 + journal_frame(&record).len());
    }
}

/// Timing, not a check: `cargo test -p studio-tables --lib --release -j 6 -- --ignored --nocapture
/// speed_of_the_journal_steps`. What the journal costs in the session itself, no disk: one value typed, one column
/// of every row set at once, and both brought back. The limits are in docs/PERFORMANCE.md.
#[test]
#[ignore = "timing only"]
fn speed_of_the_journal_steps() {
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
    let p95 = |mut all: Vec<f64>| {
        all.sort_by(f64::total_cmp);
        (all[all.len() / 2], all[all.len() * 95 / 100])
    };
    let items = path(&["items"]);
    let every: Vec<usize> = (0..50_000).collect();
    for width in [14, 100] {
        // One value typed, 2,000 times, with nothing kept and with every step kept.
        let typed = |keep: bool| {
            let mut s = many_items(width);
            let sink = keep.then(|| kept(&mut s));
            let times = (0..2000usize).map(|i| {
                let at = path(&["items", &(i * 23).to_string(), "model"]);
                let t = std::time::Instant::now();
                s.set(&at, "77").unwrap();
                ms(t)
            });
            (p95(times.collect()), sink.map(|k| records(&k)))
        };
        let (plain, _) = typed(false);
        let (with, held) = typed(true);
        let held = held.unwrap();
        let size = journal_frame(&held[0]).len();
        let t = std::time::Instant::now();
        let mut back = many_items(width);
        let made = ms(t);
        let t = std::time::Instant::now();
        for record in &held[..500] {
            back.bring_back(record).unwrap();
        }
        println!(
            "{width} columns, one value (median, p95 ms): plain {plain:.4?}, kept {with:.4?}; its record {size} bytes; \
             500 steps brought back {:.2} ms (the table itself made in {made:.0} ms)",
            ms(t)
        );

        // One column of all 50,000 rows set at once, undone, and brought back.
        let all = |keep: bool| {
            let mut s = many_items(width);
            let count = Counted::default();
            if keep {
                s.keep_steps(Box::new(count.clone()));
            }
            let t = std::time::Instant::now();
            assert_eq!(s.batch(&items, &every, "model", "=200").unwrap(), 50_000);
            let set = ms(t);
            let t = std::time::Instant::now();
            assert!(s.undo().unwrap());
            (set, ms(t), *count.0.lock().unwrap())
        };
        // Eleven of each, turn about, so that what else the PC does falls on both; the median of each number by itself.
        let (mut plain, mut with) = (Vec::new(), Vec::new());
        for _ in 0..11 {
            plain.push(all(false));
            with.push(all(true));
        }
        type Timed = (f64, f64, (usize, usize));
        let median = |runs: &[Timed]| {
            let of = |pick: fn(&Timed) -> f64| {
                let mut all: Vec<f64> = runs.iter().map(pick).collect();
                all.sort_by(f64::total_cmp);
                all[all.len() / 2]
            };
            (of(|r| r.0), of(|r| r.1), runs[0].2)
        };
        let (plain, with) = (median(&plain), median(&with));
        let mut s = many_items(width);
        let sink = kept(&mut s);
        s.batch(&items, &every, "model", "=200").unwrap();
        let record = records(&sink).remove(0);
        let mut back = many_items(width);
        let t = std::time::Instant::now();
        back.bring_back(&record).unwrap();
        let brought = ms(t);
        assert!(back.doc.root == s.doc.root);
        println!(
            "{width} columns, 50,000 rows set at once (set ms, undone ms): plain ({:.1}, {:.1}), kept ({:.1}, {:.1}); \
             kept in {} records of {} bytes in all; brought back in {brought:.1} ms",
            plain.0, plain.1, with.0, with.1, with.2.0, with.2.1
        );
    }
}

/// The journal as its file would hold it: the head of a table opened from `base`, then `records`.
fn journal_file(s: &Session, base: &[u8], records: &[Vec<u8>]) -> Vec<u8> {
    let head = s.journal_head(&sha_of(base), "Item.SData".to_owned(), "test".to_owned(), 0);
    let mut file = journal_start(&head).unwrap();
    for record in records {
        file.extend_from_slice(&journal_frame(record));
    }
    file
}

/// What a studio that starts again finds: the table file `on_disk`, and the journal with `records` in it. The table
/// with the journal's steps brought back, or `None` where the journal is of other bytes.
fn started_again(first: &[u8], on_disk: &[u8], records: &[Vec<u8>]) -> Option<Session> {
    let (mut s, _, _) = open("Item.SData", on_disk);
    let file = journal_file(&s, first, records);
    let read = journal_read(&file).unwrap();
    s.journal_fits(&read.head).unwrap();
    // As the app brings a journal back (table_journal.rs).
    let since = journal_since(&read, &sha_of(on_disk))?;
    if let Some(taken) = since.took_back {
        s.bring_back_taken(taken).unwrap();
    }
    for record in &since.steps {
        s.bring_back(record).unwrap();
    }
    if since.took_back.is_some() && since.steps.is_empty() {
        assert!(s.undo().unwrap());
    }
    Some(s)
}

/// A whole save (every change) with the studio stopped at each point of it, and an edit made while its bytes were
/// written: what was saved is not brought back a second time, what was not saved is.
#[test]
fn a_stop_at_any_point_of_a_save_brings_back_what_the_saved_file_lacks_and_no_more() {
    let first = item_file();
    let (mut s, _, _) = open("Item.SData", &first);
    let sink = kept(&mut s);
    let at = |field: &'static str| path(&["items", "0", field]);
    s.set(&at("str"), "9").unwrap();
    s.set(&at("required_level"), "41").unwrap();

    // The save takes a copy of the table and makes its bytes; the journal is told before they are written.
    let copy = s.for_save();
    let saved = file_of(&copy, &first);
    let mut all = records(&sink);
    all.push(journal_saving(&sha_of(&saved), copy.revision(), false));
    let told = all.len();
    // The record gives its bytes' sum back, and a step is no such record.
    assert_eq!(journal_saving_sha(&all[told - 1]), Some(sha_of(&saved)));
    assert_eq!(journal_saving_sha(&all[0]), None);
    assert_eq!(journal_saving_sha(&[]), None);

    // Stopped before the bytes were written: the first file, and both edits come back.
    let back = started_again(&first, &first, &all).unwrap();
    assert!(back.doc.root == s.doc.root && back.unsaved() == 2);

    // Stopped after the bytes were written: the saved file has both, and nothing comes back.
    let back = started_again(&first, &saved, &all).unwrap();
    assert!(back.doc.root == s.doc.root && !back.dirty() && !back.can_undo());

    // An edit made while the bytes were written (the save holds no lock): it is not in them, and it alone comes back.
    s.set(&at("dex"), "5").unwrap();
    assert!(!s.mark_saved_at(copy.revision()));
    s.mark_unsaved();
    let all = records(&sink)
        .into_iter()
        .take(told - 1)
        .chain([all[told - 1].clone()]);
    let mut all: Vec<_> = all
        .chain(records(&sink).into_iter().skip(told - 1))
        .collect();
    let back = started_again(&first, &saved, &all).unwrap();
    assert!(
        back.doc.root == s.doc.root,
        "the edit made during the save is in the table"
    );
    assert!(back.dirty());
    assert_eq!(file_of(&back, &saved), file_of(&s, &saved));
    // The same with that edit's record before the save's (the two were written at the same moment).
    let last = all.len() - 1;
    let early = all.remove(last - 1);
    assert_eq!(journal_record(&early).map(|r| r.0), Some(RECORD_STEP));
    all.insert(told - 1, early);
    let back = started_again(&first, &saved, &all).unwrap();
    assert!(back.doc.root == s.doc.root && back.dirty());

    // A file that is neither the first nor a saved one: the journal is of other bytes, nothing is brought back.
    let (mut other, _, _) = open("Item.SData", &first);
    other.set(&at("str"), "77").unwrap();
    let other = file_of(&other, &first);
    assert!(started_again(&first, &other, &all).is_none());
}

/// The save of some changes, as the app does it (`table_stage_only`), with the journal told of the save before its
/// bytes are written and the studio stopped at each point: every change that was not picked comes back, whichever
/// file is found.
#[test]
fn a_save_of_some_changes_stopped_at_any_point_keeps_every_change_that_was_not_picked() {
    let first = item_file();
    let (mut s, _, _) = open("Item.SData", &first);
    let sink = kept(&mut s);
    let at = |field: &'static str| path(&["items", "0", field]);
    s.set(&at("name_text"), "Long Sword").unwrap();
    let picked = s.changes(0, 500, &NoNames).unwrap().changes;
    let picked: Vec<_> = picked.iter().map(|c| (c.kind, c.path.clone())).collect();
    s.set(&at("str"), "9").unwrap();
    s.set(&path(&["items", "2", "required_level"]), "33")
        .unwrap();
    let edited = s.doc.root.clone();
    let listed = |s: &Session| format!("{:?}", s.changes(0, 500, &NoNames).unwrap().changes);
    let both = listed(&s);

    // 1. The changes that were not picked are taken back.
    assert!(s.revert_but(s.revision(), &picked).unwrap());
    let back = started_again(&first, &first, &records(&sink)).unwrap();
    assert!(
        back.doc.root == s.doc.root,
        "stopped at 1: the table as the save left it"
    );
    let mut undone = back;
    assert!(undone.undo().unwrap() && undone.doc.root == edited && listed(&undone) == both);

    // 2. The journal is told, 3. the bytes are written.
    let copy = s.for_save();
    let saved = file_of(&copy, &first);
    let mut all = records(&sink);
    all.push(journal_saving(&sha_of(&saved), copy.revision(), true));
    let not_written = started_again(&first, &first, &all).unwrap();
    assert!(
        not_written.doc.root == s.doc.root && not_written.can_undo(),
        "stopped at 2"
    );
    // Stopped at 3, before the Undo: the saved file holds the picked change, and the step that took the others back
    // is in it too. The save's own Undo is made now: the others are back, as the changes that are not saved.
    let written = started_again(&first, &saved, &all).unwrap();
    assert!(
        written.doc.root == edited,
        "stopped at 3: every change is in the table"
    );
    assert!(written.dirty() && written.can_redo() && !written.can_undo());
    let left = written.changes(0, 500, &NoNames).unwrap().changes;
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(
        left.iter()
            .all(|c| !picked.iter().any(|(_, p)| *p == c.path)),
        "{left:?}"
    );

    // An edit made after the bytes were written and before the Undo (the app then leaves the Undo to the user and says
    // so): the table comes back as it was then, and two Undos give the others back, as they did.
    let (mut during, _, _) = open("Item.SData", &first);
    for record in &all[..all.len() - 1] {
        during.bring_back(record).unwrap();
    }
    let more = kept(&mut during);
    during.set(&path(&["items", "2", "str"]), "2").unwrap();
    let with_edit: Vec<_> = all.iter().cloned().chain(records(&more)).collect();
    let mut back = started_again(&first, &saved, &with_edit).unwrap();
    assert!(back.doc.root == during.doc.root && back.dirty());
    assert!(back.undo().unwrap() && back.undo().unwrap());
    assert!(
        back.doc.root == edited,
        "two Undos: the changes that were not picked are back"
    );

    // 4. Undo gives the others back. Stopped after it: they come back as the unsaved changes of the saved file.
    assert!(s.mark_saved_at(copy.revision()));
    assert!(s.undo().unwrap() && s.doc.root == edited);
    let mut all = records(&sink);
    let at_save = all
        .iter()
        .rposition(|r| journal_record(r).map(|r| r.0) == Some(RECORD_SAVED));
    all.insert(
        at_save.unwrap(),
        journal_saving(&sha_of(&saved), copy.revision(), true),
    );
    let whole = started_again(&first, &saved, &all).unwrap();
    assert!(
        whole.doc.root == edited,
        "stopped after 4: every change is in the table"
    );
    assert!(whole.dirty());
    assert_eq!(
        listed(&whole),
        listed(&s),
        "and the unsaved ones are those that were not picked"
    );
    assert_eq!(file_of(&whole, &saved), file_of(&s, &saved));
}

/// A journal started in the middle of the work (the table was saved by a way that tells no journal, or its session
/// was read again): the steps since the save, as records, give the table on the saved bytes.
#[test]
fn the_unsaved_steps_as_records_start_a_journal_of_the_saved_bytes() {
    let first = item_file();
    let (mut s, _, _) = open("Item.SData", &first);
    let at = |field: &'static str| path(&["items", "0", field]);
    s.set(&at("str"), "9").unwrap();
    let saved = file_of(&s, &first);
    s.mark_saved();
    assert_eq!(s.unsaved_as_records().unwrap().len(), 0);
    s.set(&at("required_level"), "41").unwrap();
    s.set(&at("name_text"), "Long Sword").unwrap();
    let again = |s: &Session| {
        let (mut back, _, _) = open("Item.SData", &saved);
        for record in s.unsaved_as_records().unwrap() {
            assert_eq!(journal_record(&record), Some((RECORD_STEP, s.revision())));
            back.bring_back(&record).unwrap();
        }
        assert!(back.doc.root == s.doc.root);
        assert_eq!(file_of(&back, &saved), file_of(s, &saved));
        assert_eq!(back.dirty(), s.dirty());
    };
    again(&s);
    // Undone past the save: the steps that lead from the saved bytes are the Undo's.
    assert!(s.undo().unwrap() && s.undo().unwrap() && s.undo().unwrap());
    assert_eq!(s.unsaved_as_records().unwrap().len(), 1);
    again(&s);
    // Nothing leads to what is saved any more: no records, and the caller says so.
    s.mark_unsaved();
    assert!(s.unsaved_as_records().is_none());
    // A journal taken over: the records made from now on are named after its own.
    s.revision_at_least(900);
    assert_eq!(s.revision(), 900);
    s.revision_at_least(5);
    assert_eq!(s.revision(), 900);
    assert!(s.steps_trouble().is_none());
}

#[test]
fn the_sum_taken_eight_bytes_at_a_step_is_the_sum() {
    let mut dice = Dice(11);
    let bytes: Vec<u8> = (0..4099).map(|_| dice.roll(256) as u8).collect();
    for len in (0..70).chain([255, 256, 257, 4096, 4099]) {
        for start in [0, 1, 3] {
            let part = &bytes[start..(start + len).min(bytes.len())];
            assert_eq!(
                super::journal::crc32(part),
                super::journal::crc32_plain(part),
                "{start} {len}"
            );
        }
    }
    assert_eq!(super::journal::crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(super::journal::crc32(b""), 0);
}

/// A step as a record, as a file could hold it.
fn as_record(edit: &Edit) -> Vec<u8> {
    super::journal::step_record(edit, 3)
}

#[test]
fn a_step_whose_values_are_not_shaped_as_the_table_holds_them_is_refused_whole() {
    let mut s = session(document());
    let before = s.doc.root.clone();
    // The first list of rows the test table has, by its field's name.
    let list =
        s.doc.root.fields.iter().position(
            |v| matches!(v, Some(Value::Vector(Vector::Tables(rows))) if !rows.is_empty()),
        );
    let list = list.expect("the test table has a list of rows");
    let field = s.schema().object(s.doc.root.object).unwrap().fields[list]
        .name
        .clone();
    let npcs = path(&[&field]);
    let Some(Value::Vector(Vector::Tables(rows))) = &s.doc.root.fields[list] else {
        unreachable!()
    };
    let row = rows[0].clone();
    let insert = |row: Table| Edit::Insert {
        path: npcs.clone(),
        index: 0,
        element: Element::Table(row),
    };
    // As it is, the row goes in: what follows is refused for its shape and nothing else.
    let mut good = session(document());
    good.bring_back(&as_record(&insert(row.clone()))).unwrap();

    let mut short = row.clone();
    short.fields.pop();
    let mut long = row.clone();
    long.fields.push(None);
    let mut no_object = row.clone();
    no_object.object = usize::MAX;
    let mut other_object = row.clone();
    other_object.object = s.doc.root.object;
    // A value of another type inside the row: the first one it holds, made a list of single bytes.
    let mut wrong_inside = row.clone();
    let held = wrong_inside
        .fields
        .iter()
        .position(Option::is_some)
        .unwrap();
    let bytes = Vector::Scalars {
        base: BaseType::UByte,
        bytes: vec![1, 2, 3],
    };
    wrong_inside.fields[held] = Some(Value::Vector(bytes.clone()));
    let misshapen = [
        ("a value too few", insert(short)),
        ("a value too many", insert(long)),
        ("an object the schema has not", insert(no_object)),
        ("another object than the list's rows", insert(other_object)),
        ("a list where a value is", insert(wrong_inside)),
        (
            "bytes where the rows are",
            Edit::Slot {
                path: path(&[&field]),
                old: s.doc.root.fields[list].clone(),
                new: Some(Value::Vector(bytes)),
            },
        ),
        (
            "a list of bytes that are no whole numbers",
            Edit::Slot {
                path: path(&[&field]),
                old: s.doc.root.fields[list].clone(),
                new: Some(Value::Vector(Vector::Scalars {
                    base: BaseType::None,
                    bytes: vec![1],
                })),
            },
        ),
    ];
    // The file a save starts from. A table that holds one takes a change of it only when the step names that file
    // as the old one; a table opened again holds none yet, and takes the step (the file it names is the one this
    // table was opened from, which its owner keeps).
    let other = |file: &[u8]| {
        Some(Base {
            file: Arc::from(file),
            format: None,
        })
    };
    let from = |old: Option<Base>| Edit::Base { old, new: None };
    let mut based = session(document());
    based.rebase(Arc::from(&b"mine"[..])).unwrap();
    let held = based.doc.root.clone();
    assert!(
        based
            .bring_back(&as_record(&from(other(b"other"))))
            .is_err()
    );
    assert!(based.bring_back(&as_record(&from(None))).is_err());
    assert!(based.doc.root == held && based.base().is_some());
    based.bring_back(&as_record(&from(other(b"mine")))).unwrap();
    assert!(based.base().is_none());
    let mut opened = session(document());
    opened
        .bring_back(&as_record(&from(other(b"other"))))
        .unwrap();

    // Into a list with no row in it, a row of another object than the list's field names: no first row says what
    // its rows are, the field does.
    let mut emptied = session(document());
    let rows_now = match &emptied.doc.root.fields[list] {
        Some(Value::Vector(Vector::Tables(rows))) => rows.len(),
        _ => unreachable!(),
    };
    emptied
        .remove_rows(&npcs, &(0..rows_now).collect::<Vec<_>>())
        .unwrap();
    let mut other = row.clone();
    other.object = emptied.doc.root.object;
    assert!(emptied.bring_back(&as_record(&insert(other))).is_err());
    emptied
        .bring_back(&as_record(&insert(row.clone())))
        .unwrap();

    for (what, edit) in misshapen {
        let again = edit.clone();
        assert!(s.bring_back(&as_record(&edit)).is_err(), "{what} was taken");
        assert!(s.doc.root == before, "{what} changed the table");
        assert!(!s.dirty() && !s.can_undo(), "{what} left a step");
        // In a group after a step that fits, the whole group is taken back.
        let fits = insert(row.clone());
        let group = Edit::Group(vec![fits, again]);
        assert!(
            s.bring_back(&as_record(&group)).is_err(),
            "{what}, in a group"
        );
        assert!(s.doc.root == before && !s.can_undo(), "{what}, in a group");
    }
}

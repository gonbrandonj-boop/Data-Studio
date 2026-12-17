//! An NPC's Key, Type and Type ID are one number in three columns, and each type counts 1, 2, 3 without a gap: what
//! keeps them so when rows are typed in, pasted over, batch edited and deleted, and what points at the NPCs follows.
//! Built in memory through the legacy layout, as NpcQuest.SData opens in both editions.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::changes_tests::NoNames;
use super::{
    Block, ChangeKind, Edit, FieldEdit, NpcChange, NpcMoves, NpcWrong, Session, Step, TableFormat,
    npc_faults,
};
use crate::error::FormatError;
use crate::sdata::npc_quest::{Gate, NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use crate::sdata::{envelope, file};
use crate::tables::LayoutStore;
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn npcs() -> [Step; 1] {
    [f("npcs")]
}

fn npc(group: u8, id: u16, name: &str) -> NpcRecord {
    let mut fixed = [0; 20];
    fixed[0] = group;
    fixed[1..3].copy_from_slice(&id.to_le_bytes());
    fixed[4] = 42; // the model
    let gate = || Gate {
        fixed: [0; 18],
        label: b"Apulune\0".to_vec(),
    };
    NpcRecord {
        fixed,
        texts: [format!("{name}\0").into_bytes(), b"Hello\0".to_vec()],
        shop: match group {
            1 => vec![[1, 2]],
            _ => vec![],
        },
        gates: match group {
            2 => vec![gate(), gate(), gate()],
            _ => vec![],
        },
        links: [vec![], vec![]],
    }
}

/// A quest that NPC `start` gives and NPC `end` takes.
fn quest(id: u16, start: (u8, u16), end: (u8, u16)) -> QuestRecord {
    let mut fixed = [0; 87];
    for (at, (kind, npc)) in [(51, start), (66, end)] {
        fixed[at] = kind;
        fixed[at + 1..at + 3].copy_from_slice(&npc.to_le_bytes());
    }
    QuestRecord {
        id,
        texts: [format!("Quest {id}\0").into_bytes(), b"\0".to_vec()],
        fixed,
        results: vec![
            QuestResult {
                fixed: [0; 33],
                response: b"\0".to_vec(),
            };
            6
        ],
        npc_texts: vec![b"\0".to_vec(); 4],
    }
}

/// Five merchants (rows 0 to 4), two gate keepers (5, 6) and a blacksmith (7). Quest 1 is of merchants 2 and 4, quest 2
/// of merchant 3 and the second gate keeper.
fn bytes() -> Vec<u8> {
    let mut groups = vec![Vec::new(); 13];
    let names = ["Ann", "Bea", "Cleo", "Dora", "Eve"];
    groups[0] = (1..).zip(names).map(|(i, n)| npc(1, i, n)).collect();
    groups[1] = vec![npc(2, 1, "Gate"), npc(2, 2, "Door")];
    groups[2] = vec![npc(3, 1, "Duke")];
    let file = NpcQuestFile {
        groups,
        items: vec![Default::default(); 256 * 256],
        quests: vec![quest(1, (1, 2), (1, 4)), quest(2, (1, 3), (2, 2))],
    };
    envelope::seal(&file.write()).unwrap()
}

fn open() -> (Session, file::SDataFormat, LayoutStore) {
    let store = store().unwrap();
    let (table, format) = file::open(
        "NpcQuest.SData",
        &bytes(),
        LAYOUT,
        &store,
        CodePage::default(),
    )
    .unwrap();
    let session = Session::open(&table, &store, CodePage::default()).unwrap();
    (session, format, store)
}

/// `type:id name` of every NPC by its Key, and `!` where the Type and Type ID say another.
fn told(s: &Session) -> Vec<String> {
    let of = |field| s.scalars_of(&npcs(), field).unwrap();
    let (keys, types, ids) = (of("key"), of("type"), of("template_id"));
    let rows = s.rows_of(&npcs()).unwrap();
    let one = |(i, row)| {
        let key = keys[i];
        let name = s.name_of(&npcs(), row).unwrap_or_default();
        let wrong = if key == types[i] << 16 | ids[i] {
            ""
        } else {
            "!"
        };
        format!("{}:{} {name}{wrong}", key >> 16, key & 0xFFFF)
    };
    rows.iter().enumerate().map(one).collect()
}

fn at(row: usize, field: &str) -> Vec<Step> {
    vec![f("npcs"), Step::Index(row), f(field)]
}

#[test]
fn key_type_and_type_id_are_one_number_whichever_is_typed() {
    let (mut s, ..) = open();
    s.set(&at(4, "key"), &(3 << 16 | 2).to_string()).unwrap();
    assert_eq!(told(&s)[4], "3:2 Eve");
    s.set(&at(4, "type"), "4").unwrap_err(); // 4:2, and no 4:1
    let first = [("type", "4"), ("template_id", "1")];
    let first = first.map(|(field, text)| FieldEdit {
        path: vec![f(field)],
        text: text.to_owned(),
    });
    s.set_fields(&at(4, "")[..2], &first).unwrap();
    assert_eq!(told(&s)[4], "4:1 Eve");
    s.set(&at(4, "type"), "5").unwrap();
    assert_eq!(told(&s)[4], "5:1 Eve");
}

#[test]
fn a_row_deleted_from_the_middle_of_its_type_never_leaves_a_gap_unsaid() {
    let (mut s, ..) = open();
    let before = told(&s);
    let why = s.remove_rows(&npcs(), &[1]).unwrap_err().to_string();
    assert!(why.contains("1:2"), "{why}");
    assert_eq!(told(&s), before);
    // The last of its type goes as ever.
    s.remove_rows(&npcs(), &[4]).unwrap();
    s.remove_rows(&npcs(), &[6]).unwrap();
    assert_eq!(told(&s).len(), 6);
}

/// The NPCs each quest starts and ends at.
fn quests(s: &Session) -> Vec<[u64; 4]> {
    let of = |field| s.scalars_of(&[f("quests")], field).unwrap();
    let fields = [
        "start_npc_type",
        "start_npc_template_id",
        "end_npc_type",
        "end_npc_template_id",
    ];
    let all = fields.map(of);
    (0..all[0].len())
        .map(|i| [0, 1, 2, 3].map(|c| all[c][i]))
        .collect()
}

/// As the app does it: the NPCs and what points at them in one step.
fn change(s: &mut Session, change: &NpcChange) -> NpcMoves {
    let (own, moves) = s.npc_change(change).unwrap();
    let follow = s.npc_follow(&moves).unwrap();
    s.npc_apply(vec![own, follow]).unwrap();
    moves
}

fn delete(rows: &[usize], close: bool) -> NpcChange {
    NpcChange::Delete {
        rows: rows.to_vec(),
        close,
    }
}

/// Saved as NpcQuest.SData and opened again.
fn saved(s: &Session, format: &file::SDataFormat, store: &LayoutStore) -> Session {
    let out = format
        .write(&s.doc, &bytes(), store, &mut Vec::new())
        .unwrap();
    let (table, _) =
        file::open("NpcQuest.SData", &out, LAYOUT, store, CodePage::default()).unwrap();
    Session::open(&table, store, CodePage::default()).unwrap()
}

#[test]
fn closing_the_gap_moves_the_later_ones_of_the_type_and_the_quests_with_them() {
    let (mut s, format, store) = open();
    let before = (told(&s), quests(&s));
    let moves = change(&mut s, &delete(&[1], true));
    let want = [
        "1:1 Ann", "1:2 Cleo", "1:3 Dora", "1:4 Eve", "2:1 Gate", "2:2 Door", "3:1 Duke",
    ];
    assert_eq!(told(&s), want);
    // Quest 1 was Bea's, who is gone: never Cleo's, who has her number now.
    assert_eq!(quests(&s), [[7, 0, 1, 3], [1, 2, 2, 2]]);
    assert_eq!(moves.to.len(), 4);
    assert!(npc_faults(&s.doc).is_empty());
    let back = saved(&s, &format, &store);
    assert_eq!((told(&back), quests(&back)), (told(&s), quests(&s)));
    assert!(s.undo().unwrap() && !s.can_undo());
    assert_eq!((told(&s), quests(&s)), before);
    assert!(s.redo().unwrap());
    assert_eq!(told(&s), want);
}

#[test]
fn keeping_the_numbers_leaves_an_empty_npc_the_game_reads() {
    let (mut s, format, store) = open();
    let before = (told(&s), quests(&s));
    // A merchant and a gate keeper, each with one behind it.
    let moves = change(&mut s, &delete(&[1, 5], false));
    assert!(moves.to.is_empty());
    assert_eq!(told(&s)[1], "1:2 ");
    assert_eq!(told(&s)[5], "2:1 ");
    assert_eq!(quests(&s), before.1);
    let back = saved(&s, &format, &store);
    assert_eq!(told(&back), told(&s));
    assert_eq!(back.scalars_of(&npcs(), "model").unwrap()[1], 0);
    assert!(s.undo().unwrap() && !s.can_undo());
    assert_eq!((told(&s), quests(&s)), before);
}

#[test]
fn several_at_once_the_end_and_the_only_one_of_a_type() {
    for (rows, close, want) in [
        // 2 and 4 from the middle: what is left counts on.
        (
            &[1, 3][..],
            true,
            "1:1 Ann|1:2 Cleo|1:3 Eve|2:1 Gate|2:2 Door|3:1 Duke",
        ),
        // 4 and 5 are the end once both are gone, 2 is not.
        (
            &[1, 3, 4],
            false,
            "1:1 Ann|1:2 |1:3 Cleo|2:1 Gate|2:2 Door|3:1 Duke",
        ),
        (
            &[1, 3, 4],
            true,
            "1:1 Ann|1:2 Cleo|2:1 Gate|2:2 Door|3:1 Duke",
        ),
        // Two types, and the only blacksmith.
        (
            &[0, 5, 7],
            true,
            "1:1 Bea|1:2 Cleo|1:3 Dora|1:4 Eve|2:1 Door",
        ),
        (
            &[7],
            false,
            "1:1 Ann|1:2 Bea|1:3 Cleo|1:4 Dora|1:5 Eve|2:1 Gate|2:2 Door",
        ),
    ] {
        let (mut s, format, store) = open();
        let before = told(&s);
        change(&mut s, &delete(rows, close));
        assert_eq!(told(&s).join("|"), want);
        assert_eq!(told(&saved(&s, &format, &store)), told(&s));
        assert!(s.undo().unwrap() && !s.can_undo());
        assert_eq!(told(&s), before);
    }
}

fn block(top: usize, left: usize, rows: usize, cols: usize) -> Block {
    Block {
        top,
        left,
        rows,
        cols,
    }
}

/// The places of the columns `names` in the grid.
fn columns(s: &Session, names: &[&str]) -> Vec<usize> {
    let view = s.view(&npcs(), 0, 0, "", None, None).unwrap();
    let at = |n: &&str| view.columns.iter().position(|c| c.key == *n).unwrap();
    names.iter().map(at).collect()
}

#[test]
fn a_paste_a_fill_and_a_batch_edit_keep_them_one_number() {
    let (mut s, ..) = open();
    let before = told(&s);
    let ids = columns(&s, &["template_id"]);
    let paste = |s: &mut Session, b, text: &str, cols: &[usize]| {
        s.paste_block(&npcs(), "", &[], None, b, text, cols)
    };
    // Two change places.
    paste(&mut s, block(0, 0, 2, 1), "2\n1", &ids).unwrap();
    assert_eq!(told(&s)[..2], ["1:2 Ann", "1:1 Bea"]);
    assert!(s.undo().unwrap() && !s.can_undo());
    // A fill gives one number to three.
    let why = paste(&mut s, block(0, 0, 3, 1), "9", &ids).unwrap_err();
    assert!(why.to_string().contains("in use already"), "{why}");
    // A number another NPC has.
    let why = paste(&mut s, block(0, 0, 1, 1), "3", &ids).unwrap_err();
    assert!(why.to_string().contains("by row 2, Cleo"), "{why}");
    // A Key and a Type ID that are not one.
    let both = columns(&s, &["key", "template_id"]);
    let why = paste(&mut s, block(0, 0, 1, 2), "65545\t8", &both).unwrap_err();
    assert!(why.to_string().contains("nothing was changed"), "{why}");
    assert_eq!((told(&s), s.can_undo()), (before.clone(), false));

    // Each onto the number of the one before it, which moves too: a gap closed by hand.
    let mut open = with_gap();
    let preview = open
        .batch_preview(&npcs(), &[1, 2, 3], "template_id", "-1")
        .unwrap();
    assert_eq!((preview.changes, told(&open)[1].as_str()), (3, "1:3 Cleo"));
    open.batch(&npcs(), &[1, 2, 3], "key", "-1").unwrap();
    assert_eq!(told(&open)[1..4], ["1:2 Cleo", "1:3 Dora", "1:4 Eve"]);
    assert!(s.batch(&npcs(), &[2, 3], "key", "+1").is_err());
    assert!(s.batch_preview(&npcs(), &[2, 3], "key", "+1").is_err());
    assert_eq!(told(&s), before);
}

#[test]
fn another_type_takes_its_destinations_along_and_no_number_is_out_of_range() {
    let (mut s, ..) = open();
    s.set(&at(4, "key"), &(2 << 16 | 3).to_string()).unwrap();
    let gates = |s: &Session, row: usize| {
        let path = [f("npcs"), Step::Index(row), f("gates")];
        s.view(&path, 0, 9, "", None, None).unwrap().count
    };
    assert_eq!((told(&s)[4].as_str(), gates(&s, 4)), ("2:3 Eve", 3));
    assert!(s.undo().unwrap());
    assert_eq!((told(&s)[4].as_str(), gates(&s, 4)), ("1:5 Eve", 0));
    for (field, text) in [
        ("type", "0"),
        ("type", "14"),
        ("template_id", "0"),
        ("key", "7"),
    ] {
        assert!(s.set(&at(4, field), text).is_err(), "{field} {text}");
    }
    assert_eq!(told(&s)[4], "1:5 Eve");
}

/// Merchants 3 to 5 as a real file had them: the Type IDs lowered by hand, the Keys left as they were.
fn by_hand() -> Session {
    let (mut s, ..) = open();
    for row in [2, 3, 4] {
        let mut new = s.row(&npcs(), row).unwrap().clone();
        s.set_table_scalar(&mut new, "template_id", row as u64)
            .unwrap();
        let slots = s.row_slots(&npcs(), row, s.row(&npcs(), row).unwrap(), new, |_| true);
        s.apply(&Edit::Group(slots.unwrap())).unwrap();
    }
    let gone = s.remove_edit(&npcs(), 1).unwrap();
    s.apply(&gone).unwrap();
    s.mark_saved();
    s
}

/// A file of the merchants 1, 3, 4 and 5.
fn with_gap() -> Session {
    let (mut s, ..) = open();
    let gone = s.remove_edit(&npcs(), 1).unwrap();
    s.apply(&gone).unwrap();
    s.mark_saved();
    s
}

#[test]
fn a_file_with_numbers_that_do_not_agree_opens_saves_and_is_found() {
    let mut s = by_hand();
    let wrong = ["1:1 Ann", "1:3 Cleo!", "1:4 Dora!", "1:5 Eve!"];
    assert_eq!(told(&s)[..4], wrong);
    // Another value of such a row, and Undo, leave its number as it is.
    s.set(&at(1, "model"), "7").unwrap();
    assert_eq!(told(&s)[..4], wrong);
    let found = npc_faults(&s.doc);
    use NpcWrong::{Gap, Mismatch};
    let rows: Vec<_> = found.iter().map(|f| (f.row, f.wrong)).collect();
    assert_eq!(
        rows,
        [(1, Mismatch), (2, Mismatch), (3, Mismatch), (1, Gap)]
    );
    assert!(
        found[3].why.starts_with("No NPC has the number 1:2:"),
        "{}",
        found[3].why
    );

    // The Keys follow the Type IDs: the gap is gone with them, and the quests go along.
    let moves = change(&mut s, &NpcChange::KeyFromId { kind: 1 });
    assert_eq!(
        told(&s)[..4],
        ["1:1 Ann", "1:2 Cleo", "1:3 Dora", "1:4 Eve"]
    );
    assert_eq!(moves.to.len(), 3);
    assert_eq!(quests(&s), [[1, 2, 1, 3], [1, 2, 2, 2]]);
    assert!(npc_faults(&s.doc).is_empty());
    s.undo().unwrap();
    assert_eq!(told(&s)[..4], wrong);

    // Or the Type IDs the Keys, which leaves the gap: an empty NPC there, or none.
    change(&mut s, &NpcChange::IdFromKey { kind: 1 });
    assert_eq!(
        told(&s)[..4],
        ["1:1 Ann", "1:3 Cleo", "1:4 Dora", "1:5 Eve"]
    );
    let gaps = npc_faults(&s.doc);
    assert!(matches!(&gaps[..], [gap] if gap.wrong == Gap && gap.row == 1));
    change(&mut s, &NpcChange::FillGaps { kind: 1 });
    assert_eq!(
        told(&s)[..5],
        ["1:1 Ann", "1:2 ", "1:3 Cleo", "1:4 Dora", "1:5 Eve"]
    );
    assert!(npc_faults(&s.doc).is_empty());
    s.undo().unwrap();
    change(&mut s, &NpcChange::CloseGaps { kind: 1 });
    assert_eq!(
        told(&s)[..4],
        ["1:1 Ann", "1:2 Cleo", "1:3 Dora", "1:4 Eve"]
    );
}

#[test]
fn a_saved_number_comes_back_whole_also_one_that_did_not_agree() {
    let mut s = by_hand();
    let wrong = told(&s);
    s.set(&at(3, "key"), &(3 << 16 | 2).to_string()).unwrap();
    assert_eq!(told(&s)[3], "3:2 Eve");
    s.revert_change(s.revision(), ChangeKind::Cell, &at(3, "template_id"))
        .unwrap();
    assert_eq!((told(&s), s.dirty()), (wrong.clone(), false));
    s.set(&at(3, "key"), &(3 << 16 | 2).to_string()).unwrap();
    s.revert_all(s.revision()).unwrap();
    assert_eq!((told(&s), s.dirty()), (wrong, false));
}

#[test]
fn the_last_edit_tells_which_npcs_have_another_number() {
    let (mut s, ..) = open();
    let key = |id: u64| 1 << 16 | id;
    s.set(&at(4, "key"), &(3 << 16 | 2).to_string()).unwrap();
    assert_eq!(s.npc_moved(), [(key(5), 3 << 16 | 2)]);
    s.undo().unwrap();
    assert_eq!(s.npc_moved(), []);
    s.redo().unwrap();
    s.set(&at(4, "name"), "Eva").unwrap();
    assert_eq!(s.npc_moved(), []);
    // A copy is a new NPC: nothing pointed at it.
    s.insert_row(&npcs(), None, Some(0)).unwrap();
    assert_eq!(s.npc_moved(), []);
    // A change that asked itself says nothing more.
    change(&mut s, &NpcChange::CloseGaps { kind: 1 });
    assert_eq!(s.npc_moved(), []);
}

#[test]
fn numbers_changed_by_hand_can_be_followed_after() {
    let (mut s, ..) = open();
    s.set(&at(4, "key"), &(3 << 16 | 2).to_string()).unwrap();
    s.set(&at(3, "key"), &(3 << 16 | 3).to_string()).unwrap();
    let moved = NpcChange::Moved {
        moves: vec![(1 << 16 | 4, 3 << 16 | 3)],
    };
    let (own, moves) = s.npc_change(&moved).unwrap();
    assert!(own.is_empty());
    let follow = s.npc_follow(&moves).unwrap();
    assert_eq!(follow.lines.len(), 1);
    assert_eq!(follow.lines[0].what, "Quest 1 Quest 1, end");
    s.npc_apply(vec![follow]).unwrap();
    assert_eq!(quests(&s)[0], [1, 2, 3, 3]);
}

/// The code, token and words of an edit the NPC numbers refuse.
fn asked<T: std::fmt::Debug>(refused: crate::Result<T>) -> (&'static str, String, String) {
    match refused.unwrap_err() {
        FormatError::Npc { code, why, token } => (code, token, why),
        other => panic!("{other}"),
    }
}

#[test]
fn a_number_typed_over_a_gap_asks_and_changes_nothing() {
    let (mut s, ..) = open();
    let before = told(&s);
    let key = |id: u64| 1 << 16 | id;
    let (code, token, why) = asked(s.set(&at(2, "template_id"), "9"));
    assert_eq!((code, token), ("npc_gap", format!("2:{}", key(9))));
    assert!(why.contains("no NPC has 1:3 and 1:6 to 1:8."), "{why}");
    // Another type: a gap where it was and one before it.
    let (_, token, why) = asked(s.set(&at(2, "type"), "3"));
    assert_eq!(token, format!("2:{}", 3 << 16 | 3));
    assert!(why.contains("no NPC has 1:3 and 3:2."), "{why}");
    // More than one NPC: no question, the reason only.
    let ids = columns(&s, &["template_id"]);
    let b = block(1, 0, 2, 1);
    let paste = s.paste_block(&npcs(), "", &[], None, b, "8\n9", &ids);
    assert!(asked(paste).2.contains("no NPC has 1:2 to 1:3"));
    let batch = s.batch(&npcs(), &[2, 3, 4], "template_id", "+10");
    assert_eq!(asked(batch).1, "");
    let preview = s.batch_preview(&npcs(), &[2, 3, 4], "template_id", "+10");
    assert_eq!(asked(preview).0, "npc_gap");
    assert_eq!((told(&s), s.can_undo()), (before, false));
}

#[test]
fn an_old_gap_may_be_moved_up_by_hand_until_it_is_gone() {
    let mut s = with_gap();
    for (row, id) in [(1, "2"), (2, "3"), (3, "4")] {
        s.set(&at(row, "template_id"), id).unwrap();
    }
    assert_eq!(
        told(&s)[..4],
        ["1:1 Ann", "1:2 Cleo", "1:3 Dora", "1:4 Eve"]
    );
    assert!(npc_faults(&s.doc).is_empty());
}

#[test]
fn the_number_asked_about_keeps_an_empty_npc_or_closes_the_gap() {
    let (mut s, ..) = open();
    let before = told(&s);
    let key = |id: u64| 1 << 16 | id;
    let number = |key, close| NpcChange::Number { row: 2, key, close };
    // 1:9 is behind the last: the next free one.
    let moves = change(&mut s, &number(key(9), false));
    assert_eq!(
        told(&s)[..6],
        [
            "1:1 Ann", "1:2 Bea", "1:6 Cleo", "1:3 ", "1:4 Dora", "1:5 Eve"
        ]
    );
    assert_eq!(moves.to, [(key(3), Some(key(6)))].into());
    assert_eq!(quests(&s)[1][..2], [1, 6]);
    s.undo().unwrap();
    change(&mut s, &number(key(9), true));
    assert_eq!(
        told(&s)[..5],
        ["1:1 Ann", "1:2 Bea", "1:5 Cleo", "1:3 Dora", "1:4 Eve"]
    );
    assert_eq!(quests(&s), [[1, 2, 1, 3], [1, 5, 2, 2]]);
    s.undo().unwrap();
    // Another type: the next number there, and its old type has no gap.
    change(&mut s, &number(3 << 16 | 3, true));
    assert_eq!(told(&s)[2..5], ["3:2 Cleo", "1:3 Dora", "1:4 Eve"]);
    s.undo().unwrap();
    // A number in use, and one behind the last for the last.
    assert!(s.npc_change(&number(key(4), false)).is_err());
    let last = NpcChange::Number {
        row: 4,
        key: key(9),
        close: false,
    };
    let why = s.npc_change(&last).unwrap_err().to_string();
    assert!(why.contains("the last number already"), "{why}");
    assert_eq!(told(&s), before);
}

#[test]
fn an_import_of_new_npcs_leaves_no_gap() {
    let (mut s, ..) = open();
    let before = told(&s);
    let import = |s: &mut Session, ids: &[u64]| {
        let lines = ids.iter().map(|id| format!("{},New\n", 1 << 16 | id));
        let text = format!("key,name\n{}", lines.collect::<String>());
        let csv = TableFormat::Csv;
        let plan = s.import_plan_adding(&npcs(), &text, csv, None, None)?;
        let done = s.import_previewed_adding(&npcs(), &text, csv, None, None, &plan.token);
        Ok::<_, FormatError>((plan, done))
    };
    let (plan, done) = import(&mut s, &[6, 900]).unwrap();
    let why = "line 3: NPC 1:900 would leave a gap: no NPC has 1:7 to 1:899";
    assert_eq!(plan.problems[0].message, why);
    assert_eq!(plan.problems[0].line, 3);
    assert!(done.unwrap_err().to_string().contains(why));
    assert_eq!((told(&s), s.can_undo()), (before, false));
    // Together they leave none, in any order.
    let (plan, done) = import(&mut s, &[7, 6, 8]).unwrap();
    assert!(plan.problems.is_empty(), "{:?}", plan.problems);
    done.unwrap();
    assert_eq!(s.npc_number_rows().unwrap().len(), 11);
    assert!(npc_faults(&s.doc).is_empty());
}

#[test]
fn a_removed_npc_comes_back_only_behind_the_ones_before_it() {
    let (mut s, ..) = open();
    let (other, ..) = open();
    s.remove_rows(&npcs(), &[3, 4]).unwrap();
    let list = s.changes(0, 99, &NoNames).unwrap().changes.into_iter();
    let gone = list.filter(|c| c.kind == ChangeKind::Removed);
    let gone: Vec<_> = gone.map(|c| c.path).collect();
    assert_eq!(gone.len(), 2);
    // The fifth, whose place in the saved file is named, and whose place in the other file is the same.
    let why = s.revert_change(s.revision(), ChangeKind::Removed, &gone[1]);
    let why = why.unwrap_err().to_string();
    assert!(why.contains("Put the earlier NPCs back first"), "{why}");
    let why = s.use_from(&other, None, s.revision(), ChangeKind::Removed, &gone[1]);
    let why = why.unwrap_err().to_string();
    assert!(
        why.contains("no NPC has 1:4.") && why.contains("earlier NPCs"),
        "{why}"
    );
    assert_eq!(told(&s).len(), told(&other).len() - 2);
    s.revert_change(s.revision(), ChangeKind::Removed, &gone[0])
        .unwrap();
    s.use_from(&other, None, s.revision(), ChangeKind::Removed, &gone[1])
        .unwrap();
    assert_eq!(told(&s), told(&other));
}

#[test]
fn gaps_are_not_closed_or_filled_over_numbers_that_do_not_agree() {
    let s = by_hand();
    for change in [
        NpcChange::CloseGaps { kind: 1 },
        NpcChange::FillGaps { kind: 1 },
        NpcChange::Delete {
            rows: vec![1],
            close: true,
        },
    ] {
        let (code, token, why) = asked(s.npc_change(&change));
        assert_eq!((code, token.as_str()), ("npc_numbers", "1"));
        assert!(why.contains("Repair the numbers of type 1 first"), "{why}");
    }
}

/// `s` with the number columns of row `row` written as they are given, as a file can have them.
fn written(mut s: Session, row: usize, key: u64, id: u64) -> Session {
    let old = s.row(&npcs(), row).unwrap().clone();
    let mut new = old.clone();
    s.set_table_scalar(&mut new, "key", key).unwrap();
    s.set_table_scalar(&mut new, "template_id", id).unwrap();
    let slots = s.row_slots(&npcs(), row, &old, new, |_| true).unwrap();
    s.apply(&Edit::Group(slots)).unwrap();
    s.mark_saved();
    s
}

#[test]
fn a_repair_that_would_give_one_number_twice_says_so_before_it_is_done() {
    // The last one's Type ID is the one of the fourth.
    let s = written(open().0, 4, 1 << 16 | 5, 4);
    let why = s.npc_change(&NpcChange::KeyFromId { kind: 1 });
    let why = why.unwrap_err().to_string();
    assert!(why.contains("in use already, by row 3, Dora"), "{why}");
    s.npc_change(&NpcChange::IdFromKey { kind: 1 }).unwrap();
}

#[test]
fn two_npcs_of_one_key_are_found_and_the_later_gets_the_next_number() {
    let mut s = written(open().0, 4, 1 << 16 | 2, 2);
    let found = npc_faults(&s.doc);
    let twins = found.iter().filter(|f| f.wrong == NpcWrong::Twin);
    assert_eq!(twins.map(|f| f.row).collect::<Vec<_>>(), [1, 4]);
    let before = quests(&s);
    let moves = change(&mut s, &NpcChange::Apart { kind: 1 });
    assert!(moves.is_empty());
    assert_eq!(
        told(&s)[1..5],
        ["1:2 Bea", "1:3 Cleo", "1:4 Dora", "1:5 Eve"]
    );
    assert_eq!(quests(&s), before);
    assert!(npc_faults(&s.doc).is_empty());
    s.undo().unwrap();
    assert_eq!(told(&s)[4], "1:2 Eve");
}

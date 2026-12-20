//! What each edit owns, and the proof a save makes of it: every kind of edit the map tab keeps is applied to a
//! synthetic field and proven against the file before it; the same change is not proven for an edit that owns
//! nothing, or for another edit.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::legacy::world_write::proof::Allowed;
use studio_formats::legacy::world_write::{self as ww, Form};
use studio_formats::tables::text::CodePage;

use super::proof::{UNPROVEN, gate, laid, owned, proven, structural};
use super::{Op, apply, ground};
use crate::legacy::map_edit_tests::{field, field_with, opened, set};
use crate::legacy::route::tests::entry;

const FORM: Form = Form::World { episode8: false };

fn op(json: &str) -> Op {
    serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"))
}

/// Each of `ops` applied in turn, proven against the file before it; the file after the last.
fn run(mut bytes: Vec<u8>, ops: &[&str]) -> Vec<u8> {
    let page = CodePage::default();
    for text in ops {
        let mut o = op(text);
        let before = bytes.clone();
        apply(FORM, page, &mut bytes, &mut o).unwrap_or_else(|e| panic!("{text}: {}", e.message));
        assert_ne!(before, bytes, "{text} changed nothing");
        let mine = owned(FORM, page, &before, &o);
        proven(FORM, (&before, &bytes), &mine, "Edit 1")
            .unwrap_or_else(|e| panic!("{text}: {}", e.message));
        // The same change, for an edit that owns nothing.
        let refused = proven(FORM, (&before, &bytes), &Allowed::default(), "Edit 1").unwrap_err();
        assert_eq!(refused.code, UNPROVEN, "{text}");
        assert!(
            refused
                .message
                .starts_with("Edit 1 did not pass the check a save makes of every edit: ")
        );
        assert!(
            refused
                .message
                .ends_with("Nothing was written, and the edits are still here.")
        );
    }
    bytes
}

const PLACE: &str = "[3,0,1,0,0,1,0,1,0]";

#[test]
fn every_kind_of_edit_is_proven_against_the_file_before_it() {
    let add = |list: &str, name: &str| {
        format!(r#"{{"op":"add","list":"{list}","name":"{name}","like":null,"place":{PLACE}}}"#)
    };
    let bytes = run(
        field(false),
        &[
            r#"{"op":"set","list":"place0","row":0,"column":"x","value":"2.5","also":[{"column":"y","value":"0.5"}]}"#,
            r#"{"op":"rename","names":"place0","at":0,"name":"hut.smod"}"#,
            &add("place0", "tower.smod"),
            &add("place0", "hut.smod"),
            &add("place2", "oak.smod"),
            &add("objects", "ladder.smod"),
            &add("effects", "3"),
            &add("music", "town.wav"),
            &add("sounds", "bird.wav"),
            // Each again as a copy of a row the list has, and with no place given.
            r#"{"op":"add","list":"place0","name":"tower.smod","like":0}"#,
            r#"{"op":"add","list":"effects","name":"5","like":0}"#,
            r#"{"op":"add","list":"music","name":"town.wav","like":0,"place":[9,1,9,0,0,1,0,1,0]}"#,
            r#"{"op":"add","list":"sounds","name":"owl.wav","like":0,"place":[9,1,9,0,0,1,0,1,0]}"#,
            r#"{"op":"addBox","list":"areas","minimum":[0,0,0],"maximum":[1,1,1],"names":["Town"]}"#,
            r#"{"op":"addBox","list":"soundZones","minimum":[0,0,0],"maximum":[1,1,1],"names":["bird.wav","owl.wav"]}"#,
            r#"{"op":"appendRow","list":"portals","like":null}"#,
            r#"{"op":"appendRow","list":"portals","like":0}"#,
            r#"{"op":"appendRow","list":"npcs","like":null}"#,
            r#"{"op":"appendRow","list":"npcs","like":0}"#,
            r#"{"op":"set","list":"npcs","row":1,"column":"id","value":"77"}"#,
            r#"{"op":"set","list":"areas","row":0,"column":"name","value":"Port"}"#,
            r#"{"op":"set","list":"fog","row":0,"column":"start","value":"25"}"#,
            r#"{"op":"replace","list":"place0","rows":[0,2],"from":"hut.smod","name":"inn.smod"}"#,
            r#"{"op":"replace","list":"effects","rows":[0],"from":"3","name":"4"}"#,
            r#"{"op":"ground","x":0,"z":0,"w":2,"rise":[5,5,5,5],"follow":true}"#,
            r#"{"op":"layer","slot":1,"texture":"sand.tga","tile":4}"#,
            r#"{"op":"paint","x":0,"z":0,"w":1,"slots":[1]}"#,
            r#"{"op":"water","from":"lake","to":"lake0.wtr","tile":8}"#,
            r#"{"op":"removeRow","list":"place0","row":1}"#,
            r#"{"op":"removeRow","list":"effects","row":0}"#,
            r#"{"op":"removeRow","list":"soundZones","row":0}"#,
            r#"{"op":"removeRow","list":"areas","row":0}"#,
            r#"{"op":"removeRow","list":"npcs","row":1}"#,
            r#"{"op":"removeRow","list":"portals","row":1}"#,
            r#"{"op":"delete","list":"place2","at":0}"#,
            // The last file of its list, with the two rows that name it: the name goes too.
            r#"{"op":"delete","list":"place0","at":2}"#,
        ],
    );
    // What is left reads as a map, and its bytes are all accounted for.
    super::reads(FORM, &bytes).unwrap();
    gate(FORM, "world\\0.wld", &bytes).unwrap();
}

#[test]
fn a_change_is_not_proven_for_another_edit_or_for_a_value_not_typed() {
    let page = CodePage::default();
    let before = field(false);
    let mut bytes = before.clone();
    let mut moved = set("place0", 0, "x", "2.5");
    apply(FORM, page, &mut bytes, &mut moved).unwrap();
    // The edit that was applied, said to have typed another value; and an edit of another value of the row.
    for (other, why) in [
        (
            set("place0", 0, "x", "2.75"),
            "X does not hold the value the edit set",
        ),
        (
            set("place0", 0, "z", "1"),
            "changed, and the edit does not own it",
        ),
        (
            op(r#"{"op":"rename","names":"place0","at":0,"name":"house.smod"}"#),
            "row 1 of Buildings",
        ),
        (
            op(r#"{"op":"ground","x":0,"z":0,"w":1,"rise":[1],"follow":true}"#),
            "row 1 of Buildings",
        ),
    ] {
        let said = owned(FORM, page, &before, &other);
        let refused = proven(FORM, (&before, &bytes), &said, "Edit 3").unwrap_err();
        assert!(refused.message.contains(why), "{}", refused.message);
    }
    // A byte no list names, changed beside an edit that is itself right.
    let effect_name = ww::map(FORM, &bytes)
        .unwrap()
        .list("effects")
        .unwrap()
        .count_at
        - 100;
    bytes[effect_name] = b'x';
    let mine = owned(FORM, page, &before, &moved);
    let refused = proven(FORM, (&before, &bytes), &mine, "Edit 1").unwrap_err();
    assert!(
        refused
            .message
            .contains("a byte the studio does not read changed"),
        "{}",
        refused.message
    );
}

#[test]
fn lines_and_rules_are_proven_together_as_they_are_laid() {
    let page = CodePage::default();
    let ops = [
        op(
            r#"{"op":"line","line":"road","points":[[0,0],[2,2]],"width":2,"depth":-1,"slot":0,"follow":true}"#,
        ),
        op(
            r#"{"op":"scatter","rule":"wood","list":"place2","name":"oak.smod","places":[{"x":1,"z":1},{"x":0.5,"z":1.5,"of":1},{"x":1.5,"z":0.5}],"more":[{"list":"place3","name":"reed.smod"}]}"#,
        ),
        // An older run of the same rule: only the latest is laid.
        op(
            r#"{"op":"scatter","rule":"wood","list":"place2","name":"oak.smod","places":[{"x":1,"z":1}]}"#,
        ),
    ];
    let ops = [ops[2].clone(), ops[0].clone(), ops[1].clone()];
    let before = field(false);
    let mut bytes = before.clone();
    ground::layers(FORM, page, &mut bytes, &ops).unwrap();
    assert_ne!(before, bytes);
    let mine = laid(FORM, page, &before, &ops);
    assert!(mine.heights && mine.slots);
    proven(
        FORM,
        (&before, &bytes),
        &mine,
        "The lines and rules of this map",
    )
    .unwrap();
    let m = ww::map(FORM, &bytes).unwrap();
    assert_eq!(
        (
            m.list("place2").unwrap().rows.len(),
            m.list("place3").unwrap().rows.len()
        ),
        (2, 1)
    );
    // One place fewer than was laid, or the heights not owned: not proven.
    let fewer = laid(FORM, page, &before, &ops[..2]);
    let refused = proven(
        FORM,
        (&before, &bytes),
        &fewer,
        "The lines and rules of this map",
    )
    .unwrap_err();
    assert!(
        refused.message.contains("rows after the edit"),
        "{}",
        refused.message
    );
    let rules_only = laid(FORM, page, &before, &ops[2..]);
    let refused = proven(FORM, (&before, &bytes), &rules_only, "The lines").unwrap_err();
    assert!(
        refused.message.contains("the field's heights changed"),
        "{}",
        refused.message
    );
    // The same rule with one place elsewhere, turned another way or of another model: not the places that were laid.
    let wood = |places: &str, more: &str| {
        let rule = format!(
            r#"{{"op":"scatter","rule":"wood","list":"place2","name":"oak.smod","places":{places},"more":[{{"list":"place3","name":"{more}"}}]}}"#
        );
        [ops[0].clone(), ops[1].clone(), op(&rule)]
    };
    for (places, more, why) in [
        (
            r#"[{"x":1,"z":1},{"x":0.5,"z":1.5,"of":1},{"x":1.5,"z":0.75}]"#,
            "reed.smod",
            "row 2 of Trees, which the edit added: Z does not hold the value the edit set",
        ),
        (
            r#"[{"x":1,"z":1,"turn":1},{"x":0.5,"z":1.5,"of":1},{"x":1.5,"z":0.5}]"#,
            "reed.smod",
            "row 1 of Trees, which the edit added: Forward X does not hold",
        ),
        (
            r#"[{"x":1,"z":1},{"x":0.5,"z":1.5,"of":1},{"x":1.5,"z":0.5}]"#,
            "rush.smod",
            "which the edit added, does not hold the name it set",
        ),
    ] {
        let other = laid(FORM, page, &before, &wood(places, more));
        let refused = proven(FORM, (&before, &bytes), &other, "The lines").unwrap_err();
        assert!(refused.message.contains(why), "{}", refused.message);
    }
}

/// `applied` made on the field, and the words of the proof when the edit is said to have been `said`.
fn mistaken(before: &[u8], applied: &str, said: &str) -> String {
    let page = CodePage::default();
    let mut bytes = before.to_vec();
    apply(FORM, page, &mut bytes, &mut op(applied))
        .unwrap_or_else(|e| panic!("{applied}: {}", e.message));
    let mine = owned(FORM, page, before, &op(applied));
    proven(FORM, (before, &bytes), &mine, "Edit 1")
        .unwrap_or_else(|e| panic!("{applied}: {}", e.message));
    let other = owned(FORM, page, before, &op(said));
    match proven(FORM, (before, &bytes), &other, "Edit 1") {
        Ok(()) => panic!("{applied} is proven for {said}"),
        Err(e) => e.message,
    }
}

#[test]
fn what_an_added_row_holds_beside_the_values_its_edit_names_is_proven_too() {
    let page = CodePage::default();
    let before = run(
        field_with(false, &[b"house.smod"], &[(0, 1.0)]),
        &[
            r#"{"op":"appendRow","list":"portals","like":null}"#,
            r#"{"op":"set","list":"portals","row":0,"column":"map","value":"5"}"#,
            r#"{"op":"add","list":"music","name":"town.wav","like":null,"place":[10,20,30,0,0,1,0,1,0]}"#,
            r#"{"op":"add","list":"sounds","name":"wind.wav","like":null,"place":[10,20,30,0,0,1,0,1,0]}"#,
        ],
    );
    // The edit, the list its row goes to, and a byte of the new row no value of the edit names.
    let cases = [
        (
            r#"{"op":"appendRow","list":"portals","like":null}"#,
            "portals",
            100,
        ),
        (
            r#"{"op":"appendRow","list":"portals","like":0}"#,
            "portals",
            543,
        ),
        (
            r#"{"op":"appendRow","list":"portals","like":null}"#,
            "portals",
            538,
        ),
        (
            r#"{"op":"add","list":"music","name":"town.wav","like":null,"place":[1,2,3,0,0,1,0,1,0]}"#,
            "music",
            0,
        ),
        (
            r#"{"op":"add","list":"music","name":"town.wav","like":0,"place":[1,2,3,0,0,1,0,1,0]}"#,
            "music",
            12,
        ),
        (
            r#"{"op":"add","list":"music","name":"town.wav","like":null,"place":[1,2,3,0,0,1,0,1,0]}"#,
            "music",
            24,
        ),
        (
            r#"{"op":"add","list":"sounds","name":"wind.wav","like":null,"place":[1,2,3,0,0,1,0,1,0]}"#,
            "sounds",
            16,
        ),
        (
            r#"{"op":"add","list":"sounds","name":"wind.wav","like":0,"place":[1,2,3,0,0,1,0,1,0]}"#,
            "sounds",
            19,
        ),
    ];
    for (edit, list, byte) in cases {
        let mut after = before.clone();
        apply(FORM, page, &mut after, &mut op(edit))
            .unwrap_or_else(|e| panic!("{edit}: {}", e.message));
        let mine = owned(FORM, page, &before, &op(edit));
        proven(FORM, (&before, &after), &mine, "Edit 1")
            .unwrap_or_else(|e| panic!("{edit}: {}", e.message));
        let m = ww::map(FORM, &after).unwrap();
        let last = *m.list(list).unwrap().rows.last().unwrap();
        after[last + byte] ^= 0x40;
        let refused = proven(FORM, (&before, &after), &mine, "Edit 1").expect_err(&format!(
            "{edit}: byte {byte} of the new row changed and the edit was proven"
        ));
        assert!(
            refused.message.contains("which the edit added"),
            "{edit}: {}",
            refused.message
        );
    }
    // A new sound starts with the radius 10, a new zone is the box round its place, a new portal is for levels 0 to 999.
    let after = run(before.clone(), &[cases[3].0, cases[6].0, cases[0].0]);
    let m = ww::map(FORM, &after).unwrap();
    let last = |list: &str| *m.list(list).unwrap().rows.last().unwrap();
    let f = |at: usize| f32::from_le_bytes(after[at..at + 4].try_into().unwrap());
    assert_eq!(f(last("sounds") + 16), 10.0);
    let zone = last("music");
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(|k| f(zone + k * 4)),
        [-31.0, -48.0, -29.0, 33.0, 202.0, 35.0]
    );
    assert_eq!(after[last("portals") + 538..][..2], 999u16.to_le_bytes());
}

#[test]
fn a_row_taken_out_or_added_is_proven_only_for_the_edit_that_named_it() {
    // Three buildings of two files, an NPC and a portal with values of their own.
    let before = run(
        field_with(
            false,
            &[b"house.smod", b"tower.smod"],
            &[(0, 1.0), (1, 2.0), (0, 3.0)],
        ),
        &[
            r#"{"op":"appendRow","list":"npcs","like":null}"#,
            r#"{"op":"set","list":"npcs","row":0,"column":"id","value":"77"}"#,
            r#"{"op":"appendRow","list":"portals","like":null}"#,
            r#"{"op":"set","list":"portals","row":0,"column":"map","value":"5"}"#,
        ],
    );
    let check = |applied: &str, said: &str, why: &str| {
        let words = mistaken(&before, applied, said);
        assert!(words.contains(why), "{applied} as {said}: {words}");
    };
    // Another row than the one the edit named; a file's places where one place was meant, and the other way round.
    check(
        r#"{"op":"removeRow","list":"place0","row":1}"#,
        r#"{"op":"removeRow","list":"place0","row":0}"#,
        "row 2 of Buildings",
    );
    check(
        r#"{"op":"delete","list":"place0","at":1}"#,
        r#"{"op":"removeRow","list":"place0","row":0}"#,
        "row 2 of Buildings",
    );
    check(
        r#"{"op":"delete","list":"place0","at":0}"#,
        r#"{"op":"delete","list":"place0","at":1}"#,
        "after the edit",
    );
    // A place put elsewhere, of another file the list holds, or of a file it does not.
    let add = |name: &str, x: f32| {
        format!(
            r#"{{"op":"add","list":"place0","name":"{name}","like":null,"place":[{x},0,1,0,0,1,0,1,0]}}"#
        )
    };
    let held = |at: usize| {
        let m = ww::map(FORM, &before).unwrap();
        let slot = m.name_list("place0").unwrap().slots[at];
        String::from_utf8(ww::slot_text(&before, slot).to_vec()).unwrap()
    };
    check(
        &add(&held(0), 3.0),
        &add(&held(0), 3.5),
        "which the edit added: its byte",
    );
    check(
        &add(&held(0), 3.0),
        &add(&held(1), 3.0),
        "which the edit added: its byte 0",
    );
    check(
        &add("new.smod", 3.0),
        &add(&held(0), 3.0),
        "which the edit added: its byte 0",
    );
    check(
        &add("new.smod", 3.0),
        &add("other.smod", 3.0),
        "which the edit added, does not hold the name it set",
    );
    // A copy of a row where an empty one was meant; a box under another name or of another size.
    check(
        r#"{"op":"appendRow","list":"npcs","like":0}"#,
        r#"{"op":"appendRow","list":"npcs","like":null}"#,
        "row 2 of NPCs, which the edit added: its byte",
    );
    check(
        r#"{"op":"appendRow","list":"portals","like":0}"#,
        r#"{"op":"appendRow","list":"portals","like":null}"#,
        "row 2 of Portals, which the edit added",
    );
    let area = |name: &str, top: f32| {
        format!(
            r#"{{"op":"addBox","list":"areas","minimum":[0,0,0],"maximum":[1,{top},1],"names":["{name}"]}}"#
        )
    };
    check(
        &area("Town", 1.0),
        &area("Port", 1.0),
        "which the edit added: its byte 28",
    );
    check(
        &area("Town", 1.0),
        &area("Town", 2.0),
        "which the edit added: its byte",
    );
    let zone = |names: &str| {
        format!(
            r#"{{"op":"addBox","list":"soundZones","minimum":[0,0,0],"maximum":[1,1,1],"names":[{names}]}}"#
        )
    };
    check(
        &zone(r#""owl.wav","crow.wav""#),
        &zone(r#""crow.wav","owl.wav""#),
        "which the edit added",
    );
    // Rows made to name another file than the one the edit named.
    let replace = |name: &str| {
        let from = held(0);
        format!(r#"{{"op":"replace","list":"place0","rows":[0],"from":"{from}","name":"{name}"}}"#)
    };
    check(
        &replace("inn.smod"),
        &replace("pub.smod"),
        "which the edit added, does not hold the name it set",
    );
    check(
        &replace("inn.smod"),
        &replace(&held(1)),
        "File does not hold the value the edit set",
    );
}

#[test]
fn only_an_edit_that_moves_bytes_needs_the_file_accounted_for() {
    let moves = [
        r#"{"op":"add","list":"place0","name":"a.smod","like":null}"#,
        r#"{"op":"delete","list":"place0","at":0}"#,
        r#"{"op":"appendRow","list":"npcs","like":null}"#,
        r#"{"op":"removeRow","list":"npcs","row":0}"#,
        r#"{"op":"replace","list":"place0","rows":[0],"from":"a","name":"b"}"#,
        r#"{"op":"layer","slot":1,"texture":"sand.tga","tile":4}"#,
        r#"{"op":"scatter","rule":"r","list":"place2","name":"oak.smod","places":[{"x":1,"z":1}]}"#,
        r#"{"op":"set","list":"zones","row":0,"column":"text","value":"abc"}"#,
    ];
    let stays = [
        r#"{"op":"set","list":"place0","row":0,"column":"x","value":"1"}"#,
        r#"{"op":"rename","names":"place0","at":0,"name":"b.smod"}"#,
        r#"{"op":"ground","x":0,"z":0,"w":1,"rise":[1]}"#,
        r#"{"op":"paint","x":0,"z":0,"w":1,"slots":[0]}"#,
        r#"{"op":"scatter","rule":"r","list":"place2","name":"oak.smod","places":[]}"#,
    ];
    assert!(moves.iter().all(|o| structural(&op(o))));
    assert!(!stays.iter().any(|o| structural(&op(o))));
    // A file the walk does not read is not accounted for, in words that say what still can be done.
    let refused = gate(FORM, "world\\0.wld", &field(false)[..500]).unwrap_err();
    assert_eq!(refused.code, UNPROVEN);
    assert!(
        refused.message.contains("takes no added or removed rows"),
        "{}",
        refused.message
    );
}

/// The save itself: every edit proven on the way, and the saved file is the edited one.
#[test]
fn a_save_proves_each_edit_and_writes_what_was_proven() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\0.wld");
    let view = super::edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let ops = vec![
        set("place0", 0, "x", "2.5"),
        op(
            r#"{"op":"add","list":"place2","name":"oak.smod","like":null,"place":[1,0,1,0,0,1,0,1,0]}"#,
        ),
        op(r#"{"op":"appendRow","list":"npcs","like":null}"#),
        op(
            r#"{"op":"line","line":"road","points":[[0,0],[2,2]],"width":2,"depth":-1,"follow":true}"#,
        ),
    ];
    let target = dir.path().join("out").join("0.wld");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    super::save(&state, id, at, &view.seen, &view.base, ops, Some(&target)).unwrap();
    let saved = std::fs::read(&target).unwrap();
    let m = ww::map(FORM, &saved).unwrap();
    assert_eq!(
        (
            m.list("place2").unwrap().rows.len(),
            m.list("npcs").unwrap().rows.len()
        ),
        (1, 1)
    );
}

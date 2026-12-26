//! A weapon row drawn in the hand of a character, as the game draws it equipped (the Episode 5 game, 004288b0: the
//! item at a bone of the body's motion; 004cb8c0 and 004cb760: the actions an item's type stands in and attacks with).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::looks::Body;

use super::tests::{Opened, character, list, mlt_rows, positions};
use super::{SkinLook, held_at, looked_at, open_parts, pose_parts};

/// An `.ANI` without a signature of `bones` bones at rest, frames 0 to 10: the root held at 5 along X, every other
/// bone its child, held at `lift` along Y.
fn clip(bones: u16, lift: f32) -> Vec<u8> {
    let mut out = Vec::new();
    let u = |out: &mut Vec<u8>, v: u32| out.extend(v.to_le_bytes());
    u(&mut out, 0);
    u(&mut out, 10);
    out.extend(bones.to_le_bytes());
    for bone in 0..bones {
        u(&mut out, if bone == 0 { u32::MAX } else { 0 });
        for k in 0..16 {
            out.extend((if k % 5 == 0 { 1.0f32 } else { 0.0 }).to_le_bytes());
        }
        u(&mut out, 0);
        u(&mut out, 2);
        let at = if bone == 0 {
            [5.0f32, 0.0, 0.0]
        } else {
            [0.0, lift, 0.0]
        };
        for frame in [0u32, 10] {
            u(&mut out, frame);
            out.extend(at.iter().flat_map(|x| x.to_le_bytes()));
        }
    }
    out
}

/// A body's action list (AL3) of 39 actions: a one-handed sword's (34 to stand in, 35 to 38 to attack with) named as
/// given, every other one empty.
fn actions(sword: [&str; 5]) -> Vec<u8> {
    let mut out = b"AL3".to_vec();
    out.extend(39u32.to_le_bytes());
    for row in 0..39usize {
        let name = row.checked_sub(34).map_or("", |i| sword[i]);
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
        if !name.is_empty() {
            out.extend([0u8; 24]);
        }
    }
    out
}

/// A body part list (ML2) whose one row names `mesh`, drawn white.
fn part_list(mesh: &str) -> Vec<u8> {
    mlt_rows(&[mesh], &[], &[(0, u32::MAX)])
}

/// A Vail Assassin, a man: the body `vimr`.
const VAIL: Body = Body {
    race: 2,
    job: 2,
    sex: 0,
};

/// The small client with a Vail man's body (`vimr`): an upper part and the actions of a sword. `short`: a clip of
/// too few bones for his weapon hand (bone 24).
fn client(sword: [&str; 5]) -> Opened {
    Opened::with(
        None,
        vec![
            (r"Character\Vile\vimr_action.alt", actions(sword)),
            (r"Character\Vile\vimr_upper.MLT", part_list("vup.3DC")),
            (r"Character\Vile\3DC\vup.3DC", character()),
            (r"Character\Vile\ANI\ready.ANI", clip(25, 3.0)),
            (r"Character\Vile\ANI\hit.ANI", clip(25, 7.0)),
            (r"Character\Vile\ANI\short.ANI", clip(24, 3.0)),
            // Cut off inside its header.
            (r"Character\Vile\ANI\cut.ANI", vec![0u8; 3]),
        ],
    )
}

fn held(
    o: &Opened,
    row: usize,
    body: Option<Body>,
) -> crate::error::CommandResult<super::ClientTarget> {
    let table = o.table(r"Item\Item.SData");
    let skin = SkinLook::default();
    held_at(&o.state, table, &list("items"), row, &[], body, skin)
        .map(|held| held.expect("a row a hand holds"))
}

#[test]
fn a_weapon_row_is_drawn_in_the_hand_of_the_body_picked_and_moves_with_its_bone() {
    let o = client(["ready.ANI", "hit.ANI", "", "gone.ANI", "short.ANI"]);
    let t = held(&o, 0, Some(VAIL)).unwrap();
    assert_eq!(
        (t.kind, t.worn, t.alpha, t.held_by),
        ("equipped", true, None, Some(VAIL))
    );
    assert!(t.look.is_none());
    // The body's parts this client has, then the sword at his weapon hand's bone.
    let meshes: Vec<_> = t.parts.iter().map(|p| p.mesh.as_str()).collect();
    assert_eq!(
        meshes,
        [r"Character\Vile\3DC\vup.3DC", r"Item\3DO\sword.3DO"]
    );
    let hold = t.parts[1].hold.unwrap();
    assert_eq!((hold.bone, hold.turned), (24, false));
    assert!(t.parts[0].hold.is_none());
    // The motion it stands in first, then each attack the client has whose motion has that bone; the others said.
    assert_eq!(
        t.clips,
        [
            r"Character\Vile\ANI\ready.ANI",
            r"Character\Vile\ANI\hit.ANI"
        ]
    );
    let said = |words: &str| t.notes.iter().any(|n| n.contains(words));
    assert!(said(r"Character\Vile\ANI\gone.ANI"), "{:?}", t.notes);
    assert!(
        said("short.ANI moves 24 bones") && said("bone 24"),
        "{:?}",
        t.notes
    );
    // The sword row is a Human's: a Vail is drawn because he was picked, and the page offers those that may hold it.
    assert!(said("cannot equip this item"), "{:?}", t.notes);
    assert!(!t.bodies.is_empty() && !t.bodies.contains(&VAIL));

    // Opened as stored; posed, the body is skinned and the sword is at the hand: the root's 5 along X and the
    // hand's own 3 up (7 in the attack).
    let info = open_parts(&o.state, o.id, &t.parts).unwrap();
    assert_eq!(info.meshes.len(), 2);
    let stored = [0, 1].map(|mesh| positions(&o.state, info.model_id, mesh));
    for (clip, lift) in [(&t.clips[0], 3.0), (&t.clips[1], 7.0)] {
        pose_parts(&o.state, info.model_id, o.id, &t.parts, clip, 0.0, t.worn).unwrap();
        let posed = [0, 1].map(|mesh| positions(&o.state, info.model_id, mesh));
        let moved = |mesh: usize, axis: usize| posed[mesh][axis] - stored[mesh][axis];
        assert!(
            (moved(0, 0) - 5.0).abs() < 1e-5 && moved(0, 1).abs() < 1e-5,
            "body {clip}"
        );
        assert!((moved(1, 0) - 5.0).abs() < 1e-5, "sword along X, {clip}");
        assert!((moved(1, 1) - lift).abs() < 1e-5, "sword up, {clip}");
    }
}

#[test]
fn an_attack_that_does_not_read_is_left_out_and_the_stance_must_read() {
    // The attack's file is cut off: the character still stands with the sword, and the note names the file.
    let o = client(["ready.ANI", "cut.ANI", "hit.ANI", "", ""]);
    let t = held(&o, 0, Some(VAIL)).unwrap();
    assert!(t.refused.is_none() && t.can_hold);
    assert_eq!(
        t.clips,
        [
            r"Character\Vile\ANI\ready.ANI",
            r"Character\Vile\ANI\hit.ANI"
        ]
    );
    let said = (t.notes.iter()).any(|n| n.contains("cut.ANI") && n.contains("it is left out"));
    assert!(said, "{:?}", t.notes);
    // The motion it stands in cut off: nothing is drawn, and the file is named.
    let o = client(["cut.ANI", "hit.ANI", "", "", ""]);
    let t = held(&o, 0, Some(VAIL)).unwrap();
    assert!(t.can_hold && t.parts.is_empty());
    assert!(t.refused.unwrap().contains("cut.ANI"));
}

#[test]
fn a_row_says_whether_a_hand_holds_it() {
    let o = client(["ready.ANI", "", "", "", ""]);
    let items = o.table(r"Item\Item.SData");
    let alone = |row: usize| {
        let skin = SkinLook::default();
        looked_at(&o.state, items, &list("items"), row, &[], None, skin).unwrap()
    };
    // The sword alone may be asked for in a hand; the armour, worn on a body, may not.
    let sword = alone(0);
    assert_eq!(
        (sword.kind, sword.held_by, sword.can_hold),
        ("held", None, true)
    );
    assert!(!alone(2).can_hold);
    // The sword table's own row, as an item's row of it.
    let own = o.table(r"Item\01.ITM");
    let skin = SkinLook::default();
    let row = looked_at(&o.state, own, &list("entries"), 1, &[], None, skin).unwrap();
    assert!(row.can_hold);
}

#[test]
fn what_is_not_held_is_refused_in_words() {
    // The motion the game stands in with a sword has too few bones for the hand, or is not in the client.
    for (ready, words) in [
        ("short.ANI", "moves 24 bones"),
        ("gone.ANI", "is not in this client"),
    ] {
        let o = client([ready, "hit.ANI", "", "", ""]);
        let t = held(&o, 0, Some(VAIL)).unwrap();
        // Nothing is drawn, in words; who was asked and who may hold it stay, so the page offers another.
        let why = t.refused.unwrap();
        assert!(why.contains(words) && why.contains("cannot equip"), "{why}");
        assert_eq!(
            (t.kind, t.held_by, t.parts.len()),
            ("equipped", Some(VAIL), 0)
        );
        assert!(!t.bodies.is_empty());
    }
    let o = client(["ready.ANI", "", "", "", ""]);
    let refused = |row: usize, body: Option<Body>| held(&o, row, body).unwrap().refused.unwrap();
    // With no body picked, the first that may hold it: a Human man, whose action list in this client ends before a
    // sword's.
    let why = refused(0, None);
    assert!(
        why.contains("action 34") && !why.contains("cannot equip"),
        "{why}"
    );
    let first = held(&o, 0, None).unwrap();
    assert_eq!(first.held_by, first.bodies.first().copied());
    // An armour row is worn, not held: no hand holds it, and the page draws it as it is. A sword of a model the
    // client lacks is the weapon's own refusal.
    let items = o.table(r"Item\Item.SData");
    let skin = SkinLook::default();
    let armour = held_at(&o.state, items, &list("items"), 2, &[], Some(VAIL), skin);
    assert!(armour.unwrap().is_none());
    assert!(refused(1, Some(VAIL)).contains(r"Item\01.ITM"));
    // The sword table's own row is held as an item's row of it is: by anyone, so nothing is said of who may.
    let own = o.table(r"Item\01.ITM");
    let t = held_at(&o.state, own, &list("entries"), 1, &[], Some(VAIL), skin)
        .unwrap()
        .unwrap();
    assert_eq!((t.kind, t.parts.len()), ("equipped", 2));
    assert_eq!(t.parts[1].hold.unwrap().bone, 24);
    assert!(
        t.notes.iter().all(|n| !n.contains("cannot equip")),
        "{:?}",
        t.notes
    );
    // A body the client has no action list for.
    let elf = Body {
        race: 1,
        job: 3,
        sex: 0,
    };
    let why = refused(0, Some(elf));
    assert!(why.contains(r"Character\Elf\elmr_action.alt"), "{why}");
}

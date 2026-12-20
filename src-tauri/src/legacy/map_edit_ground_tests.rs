//! A field's ground edited by strokes and layers: a stroke adds to its box and lifts the building on it; a paint
//! stroke takes only a slot with a texture; a road is laid over the hand work and moved without losing it; a rule run
//! again keeps the places marked as made by hand.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::Form;
use studio_formats::legacy::world_write::ground::ground;
use studio_formats::tables::text::CodePage;

use super::super::Op;
use super::*;
use crate::legacy::map_edit_tests::field;

/// Samples a side of [`big`]: extent 16.
const SIDE: usize = 9;
/// Every height of [`big`]: 0 in the game.
const FLAT: u16 = 10_000;

/// The test field made 16 units wide, flat at height 0, its building at (1, 0, 1).
fn big() -> Vec<u8> {
    let small = field(false);
    let mut out = small[..4].to_vec();
    out.extend(16u32.to_le_bytes());
    (0..SIDE * SIDE).for_each(|_| out.extend(FLAT.to_le_bytes()));
    out.extend(vec![0u8; SIDE * SIDE]);
    out.extend(&small[8 + 4 * 3..]);
    read_wld(&out, false).unwrap();
    out
}

fn building_y(bytes: &[u8]) -> f32 {
    read_wld(bytes, false).unwrap().placements[0].rows[0]
        .placement
        .position
        .y
}

fn line(name: &str, points: Vec<[f32; 2]>) -> Op {
    Op::Line(Line {
        line: name.into(),
        points,
        width: 4.0,
        depth: 1.0,
        slot: None,
        follow: false,
    })
}

fn rule(places: Vec<Spot>) -> Op {
    Op::Scatter(Rule {
        rule: "rocks".into(),
        list: "place1".into(),
        name: "rock.smod".into(),
        places,
        more: Vec::new(),
        weights: Vec::new(),
    })
}

fn spot(x: f32, hand: bool) -> Spot {
    Spot {
        x,
        z: 8.0,
        lift: 0.5,
        turn: 0.0,
        hand,
        of: 0,
    }
}

fn laid(bytes: &[u8], ops: &[Op]) -> Vec<u8> {
    let mut b = bytes.to_vec();
    layers(
        Form::World { episode8: false },
        CodePage::default(),
        &mut b,
        ops,
    )
    .unwrap();
    b
}

#[test]
fn a_stroke_adds_to_its_box_and_lifts_the_building_standing_there() {
    let mut bytes = big();
    let s = Stroke {
        x: 0,
        z: 0,
        w: 2,
        rise: vec![50; 4],
        follow: true,
    };
    stroke(false, &mut bytes, &s).unwrap();
    let g = ground(false, &bytes).unwrap();
    assert_eq!(&g.heights[..3], [FLAT + 50, FLAT + 50, FLAT]);
    assert!((building_y(&bytes) - 1.0).abs() < 1e-4);
    let mut kept = big();
    stroke(
        false,
        &mut kept,
        &Stroke {
            follow: false,
            ..s.clone()
        },
    )
    .unwrap();
    assert_eq!(building_y(&kept), 0.0);
    let mut outside = big();
    assert!(stroke(false, &mut outside, &Stroke { x: 8, ..s.clone() }).is_err());
    assert_eq!(outside, big());
    // A stroke that would take a height out of the ground's range is refused with nothing changed, never rounded
    // into it: one made on other ground than it is applied to.
    for rise in [i16::MIN, i16::MAX] {
        let mut far = big();
        let over = Stroke {
            rise: vec![rise; 4],
            ..s.clone()
        };
        // Twice up leaves the range; once down does.
        let mut last = stroke(false, &mut far, &over);
        if rise > 0 {
            let once = far.clone();
            last = last.and_then(|()| stroke(false, &mut far, &over));
            assert_eq!(far, once, "the refused stroke changed nothing");
        } else {
            assert_eq!(far, big());
        }
        let words = last.unwrap_err().message;
        assert!(
            words.contains("The stroke would put the ground at")
                && words.contains("its heights go from -200 to 1110.7"),
            "{words}"
        );
    }
}

#[test]
fn a_line_that_would_leave_the_grounds_range_is_refused_and_changes_nothing() {
    // The ground lowered to 100 under the game's 0: a line 200 below it is under the lowest level a height holds.
    let mut bytes = big();
    let low = Stroke {
        x: 0,
        z: 0,
        w: SIDE,
        rise: vec![-5000; SIDE * SIDE],
        follow: false,
    };
    stroke(false, &mut bytes, &low).unwrap();
    let deep = Op::Line(Line {
        line: "pit".into(),
        points: vec![[4.0, 4.0], [8.0, 8.0]],
        width: 4.0,
        depth: 200.0,
        slot: None,
        follow: false,
    });
    let mut after = bytes.clone();
    let refused = layers(
        Form::World { episode8: false },
        CodePage::default(),
        &mut after,
        &[deep],
    )
    .unwrap_err();
    assert_eq!(after, bytes);
    assert!(
        refused
            .message
            .starts_with("The line pit: The ground cannot stand at")
            && refused.message.contains("Give the line less depth there"),
        "{}",
        refused.message
    );
}

#[test]
fn paint_takes_only_a_slot_with_a_texture() {
    let mut bytes = big();
    assert!(
        paint(
            false,
            &mut bytes,
            &Paint {
                x: 0,
                z: 0,
                w: 1,
                slots: vec![1]
            }
        )
        .is_err()
    );
    paint(
        false,
        &mut bytes,
        &Paint {
            x: 0,
            z: 0,
            w: 2,
            slots: vec![0, 255, 0, 0],
        },
    )
    .unwrap();
    assert_eq!(bytes, big());
}

#[test]
fn a_road_lies_over_the_hand_work_and_moves_without_losing_it() {
    let mut hand = big();
    stroke(
        false,
        &mut hand,
        &Stroke {
            x: 7,
            z: 7,
            w: 1,
            rise: vec![500],
            follow: false,
        },
    )
    .unwrap();
    let first = laid(&hand, &[line("road", vec![[0.0, 8.0], [16.0, 8.0]])]);
    let g = ground(false, &first).unwrap();
    // One unit below the ground under its ends, across its width.
    assert_eq!(g.heights[4 * SIDE + 4], FLAT - 50);
    assert_eq!(
        g.heights[7 * SIDE + 7],
        FLAT + 500,
        "the hill beside the road stays"
    );
    // Moved: the latest edit of the line wins, and the hand work under the old one is back.
    let moved = laid(
        &hand,
        &[
            line("road", vec![[0.0, 8.0], [16.0, 8.0]]),
            line("road", vec![[0.0, 0.0], [16.0, 0.0]]),
        ],
    );
    let g = ground(false, &moved).unwrap();
    assert_eq!(g.heights[4 * SIDE + 4], FLAT);
    assert_eq!(g.heights[4], FLAT - 50);
    assert_eq!(
        laid(
            &hand,
            &[
                line("road", vec![[0.0, 8.0], [16.0, 8.0]]),
                line("road", vec![])
            ]
        ),
        hand
    );
    let mut far = hand.clone();
    let off = [line("road", vec![[0.0, 8.0], [99.0, 8.0]])];
    assert!(
        layers(
            Form::World { episode8: false },
            CodePage::default(),
            &mut far,
            &off
        )
        .is_err()
    );
}

#[test]
fn a_rule_run_again_keeps_the_places_made_by_hand() {
    let bytes = big();
    let first = laid(&bytes, &[rule(vec![spot(2.0, false), spot(4.0, true)])]);
    let w = read_wld(&first, false).unwrap();
    assert_eq!(w.placements[1].names, [b"rock.smod".to_vec()]);
    assert_eq!(w.placements[1].rows.len(), 2);
    assert!((w.placements[1].rows[0].placement.position.y - 0.5).abs() < 1e-4);
    let again = laid(
        &bytes,
        &[
            rule(vec![spot(2.0, false), spot(4.0, true)]),
            rule(vec![spot(4.0, true), spot(6.0, false), spot(7.0, false)]),
        ],
    );
    let rows = &read_wld(&again, false).unwrap().placements[1].rows;
    assert_eq!(
        rows.iter()
            .map(|r| r.placement.position.x)
            .collect::<Vec<_>>(),
        [4.0, 6.0, 7.0]
    );
    assert_eq!(
        laid(&bytes, &[rule(vec![spot(2.0, false)]), rule(vec![])]),
        bytes
    );
}

#[test]
fn a_rule_of_several_models_puts_each_place_in_its_own_models_list() {
    let bytes = big();
    let group = |places: Vec<Spot>| {
        Op::Scatter(Rule {
            rule: "wood".into(),
            list: "place1".into(),
            name: "rock.smod".into(),
            places,
            more: vec![
                Asset {
                    list: "place2".into(),
                    name: "oak.smod".into(),
                },
                Asset {
                    list: "place2".into(),
                    name: "pine.smod".into(),
                },
            ],
            weights: vec![3.0, 1.0, 0.5],
        })
    };
    let of = |x: f32, of: u8| Spot {
        of,
        ..spot(x, false)
    };
    let made = laid(
        &bytes,
        &[group(vec![of(2.0, 0), of(4.0, 2), of(6.0, 1), of(8.0, 2)])],
    );
    let w = read_wld(&made, false).unwrap();
    assert_eq!(w.placements[1].names, [b"rock.smod".to_vec()]);
    assert_eq!(w.placements[1].rows.len(), 1);
    // A model no place names is not added to its list's names.
    assert_eq!(
        w.placements[2].names,
        [b"oak.smod".to_vec(), b"pine.smod".to_vec()]
    );
    let xs = |name: usize| -> Vec<f32> {
        (w.placements[2].rows.iter())
            .filter(|r| r.index as usize == name)
            .map(|r| r.placement.position.x)
            .collect()
    };
    assert_eq!(xs(0), [6.0]);
    assert_eq!(xs(1), [4.0, 8.0]);
    // Run again with nothing, the file is as it was.
    assert_eq!(
        laid(&bytes, &[group(vec![of(2.0, 1)]), group(vec![])]),
        bytes
    );
    // A place that names a model the rule does not have is refused, and so is a model outside the placement lists.
    let mut b = bytes.clone();
    let wrong = [group(vec![of(2.0, 3)])];
    let form = Form::World { episode8: false };
    assert!(layers(form, CodePage::default(), &mut b, &wrong).is_err());
    assert_eq!(b, bytes, "a refused rule changes nothing");
    // A model no place uses is checked as the others are, and so is a rule with no place at all (one taken away): the
    // tab keeps what was sent, and the rule run again would place it.
    for text in [
        r#"[{"op":"scatter","rule":"wood","list":"place2","name":"oak.smod","places":[{"x":2,"z":2}],"more":[{"list":"place2","name":""}]}]"#,
        r#"[{"op":"scatter","rule":"wood","list":"place2","name":"oak.smod","places":[{"x":2,"z":2}],"more":[{"list":"place2","name":"a\u0001b.smod"}]}]"#,
        r#"[{"op":"scatter","rule":"wood","list":"place2","name":"oak.smod","places":[],"weights":[1,2,3]}]"#,
        r#"[{"op":"scatter","rule":"wood","list":"sky","name":"oak.smod","places":[]}]"#,
    ] {
        let mut b = bytes.clone();
        let ops: Vec<Op> = serde_json::from_str(text).unwrap();
        assert!(
            layers(form, CodePage::default(), &mut b, &ops).is_err(),
            "{text}"
        );
        assert_eq!(b, bytes, "{text}");
    }
    let sent = r#"{"op":"scatter","rule":"wood","list":"place2","name":"oak.smod","places":[{"x":1,"z":1,"of":1}],"more":[{"list":"place3","name":"fern.smod"}]}"#;
    let op: Op = serde_json::from_str(sent).unwrap();
    assert!(matches!(&op, Op::Scatter(r) if r.more[0].name == "fern.smod" && r.places[0].of == 1));
    // The weights it was run with are kept as sent, and ones that are not one for each model are refused.
    let kept = serde_json::to_string(&group(vec![])).unwrap();
    assert!(kept.contains(r#""weights":[3.0,1.0,0.5]"#), "{kept}");
    for weights in [vec![1.0], vec![1.0, 1.0, -1.0], vec![1.0, f64::NAN, 1.0]] {
        let Op::Scatter(mut r) = group(vec![of(2.0, 1)]) else {
            unreachable!()
        };
        r.weights = weights;
        let mut b = bytes.clone();
        assert!(layers(form, CodePage::default(), &mut b, &[Op::Scatter(r)]).is_err());
        assert_eq!(b, bytes);
    }
    // A rule of one model is written as it always was: no new field.
    let one = serde_json::to_string(&rule(vec![spot(2.0, false)])).unwrap();
    assert!(
        !one.contains("more") && !one.contains("\"of\"") && !one.contains("weights"),
        "{one}"
    );
}

#[test]
fn a_line_and_a_rule_are_kept_and_read_as_the_tab_sends_them() {
    let sent = r#"[{"op":"ground","x":1,"z":2,"w":1,"rise":[-3],"follow":true},
        {"op":"paint","x":0,"z":0,"w":1,"slots":[0]},
        {"op":"line","line":"river","points":[[0,0],[4,4]],"width":6,"depth":2,"slot":0},
        {"op":"scatter","rule":"trees","list":"place2","name":"oak.smod","places":[{"x":1,"z":1,"turn":1.5,"hand":true}]}]"#;
    let ops: Vec<Op> = serde_json::from_str(sent).unwrap();
    assert!(matches!(&ops[0], Op::Ground(s) if s.rise == [-3] && s.follow));
    assert!(matches!(&ops[2], Op::Line(l) if l.line == "river" && !l.follow));
    assert!(matches!(&ops[3], Op::Scatter(r) if r.places[0].hand && r.places[0].lift == 0.0));
    let back = serde_json::to_value(&ops).unwrap();
    assert_eq!(back[0]["op"], "ground");
    assert_eq!(back[3]["places"][0]["turn"], 1.5);
}

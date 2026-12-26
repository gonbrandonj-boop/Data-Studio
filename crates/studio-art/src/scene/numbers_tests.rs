//! The numbers a step holds, each at its own width: singles, whole numbers that name things, and numbers that do
//! not fit. A step is text on its way from the page to the studio and in the project file; these tests hold that
//! text to giving back the number it was written from, and the studio to refusing a number it cannot hold before
//! anything changes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::MOST_WHOLE;
use super::super::Scene;
use super::super::history::{History, Step};
use super::super::ops::{Axes, Change, SceneOp};
use super::super::place::Place;
use super::super::refs::Reference;
use super::super::tests::a_box;
use super::*;

fn lcg(seed: &mut u64) -> u64 {
    *seed = (seed.wrapping_mul(6_364_136_223_846_793_005)).wrapping_add(1_442_695_040_888_963_407);
    *seed
}

/// Singles of every size one can have, the same every run; first the ones a typed number and a limit give.
fn singles(n: usize) -> Vec<f32> {
    let mut out = vec![
        0.1,
        -0.1,
        0.3,
        1.0e-7,
        16_777_217.0,
        123_456.79,
        f32::MIN_POSITIVE,
        f32::MAX,
        -f32::MAX,
        1.0e-45,
        f32::EPSILON,
        1.0 + f32::EPSILON,
        -0.0,
    ];
    let mut seed = 0x0051_4E61_6C73;
    while out.len() < n {
        let v = f32::from_bits((lcg(&mut seed) >> 32) as u32);
        if v.is_finite() {
            out.push(v);
        }
    }
    out
}

fn place_of(v: &[f32]) -> Place {
    Place {
        moved: [v[0], v[1], v[2]],
        turned: [v[3], v[4], v[5], v[6]],
        scaled: [v[7], v[8], v[9]],
        pivot: [v[10], v[11], v[12]],
    }
}

fn bits(p: &Place) -> Vec<u32> {
    (p.moved.iter())
        .chain(&p.turned)
        .chain(&p.scaled)
        .chain(&p.pivot)
        .map(|x| x.to_bits())
        .collect()
}

fn read_place(text: &[u8]) -> Place {
    let Step::Op {
        op: SceneOp::Place { place, .. },
    } = serde_json::from_slice(text).unwrap()
    else {
        panic!("another step came back");
    };
    place
}

#[test]
fn a_single_reads_back_to_the_bit_as_the_studio_writes_it_and_as_the_page_sends_it() {
    let all = singles(13 * 4_000);
    for v in all.as_chunks::<13>().0 {
        let place = place_of(v);
        // As the studio writes it into the project file.
        let text = serde_json::to_vec(&Step::Op {
            op: SceneOp::Place { object: 7, place },
        })
        .unwrap();
        assert_eq!(bits(&read_place(&text)), bits(&place), "{v:?}");
        // As the page sends it: the page holds every number as a double, and writes the double's own digits.
        let wide = |x: &[f32]| {
            let all: Vec<String> = x.iter().map(|x| format!("{:?}", f64::from(*x))).collect();
            all.join(",")
        };
        let sent = format!(
            r#"{{"kind":"op","op":{{"op":"place","object":7,"place":{{"moved":[{}],"turned":[{}],"scaled":[{}],"pivot":[{}]}}}}}}"#,
            wide(&v[0..3]),
            wide(&v[3..7]),
            wide(&v[7..10]),
            wide(&v[10..13])
        );
        assert_eq!(bits(&read_place(sent.as_bytes())), bits(&place), "{sent}");
    }
    // The other steps that hold singles: a move, a turn, a scale, a pivot, an origin, a starting shape's sizes.
    for v in all.as_chunks::<3>().0.iter().take(4_000) {
        let v = [v[0], v[1], v[2]];
        for change in [
            Change::Move { by: v },
            Change::Turn { degrees: v },
            Change::Scale { by: v },
        ] {
            let op = SceneOp::Transform {
                objects: vec![0, u32::MAX],
                change,
                axes: Axes::Local,
            };
            let text = serde_json::to_vec(&op).unwrap();
            let back: SceneOp = serde_json::from_slice(&text).unwrap();
            assert_eq!(serde_json::to_vec(&back).unwrap(), text);
            let SceneOp::Transform { change: read, .. } = back else {
                panic!("another step came back");
            };
            let (Change::Move { by: a } | Change::Turn { degrees: a } | Change::Scale { by: a }) =
                read;
            assert_eq!(a.map(f32::to_bits), v.map(f32::to_bits));
        }
        for op in [
            SceneOp::Pivot {
                object: 3,
                pivot: v,
            },
            SceneOp::Origin {
                object: 3,
                to: v,
                stays: true,
            },
            a_box(v),
        ] {
            let text = serde_json::to_vec(&op).unwrap();
            let back: SceneOp = serde_json::from_slice(&text).unwrap();
            assert_eq!(
                serde_json::to_vec(&back).unwrap(),
                text,
                "the same digits, so the same bits: {v:?}"
            );
        }
    }
}

#[test]
fn a_number_typed_in_a_box_is_the_single_nearest_to_it_and_stays_that_through_the_file() {
    // What the page sends for a typed "0.1" is the double 0.1; the studio holds the single nearest to it, and the
    // project file gives that single back, whatever was typed.
    for (typed, held) in [
        ("0.1", 0.1f32),
        ("-0.30000000000000004", -0.3),
        ("16777217", 16_777_216.0),
        ("1e-7", 1.0e-7),
        ("123456.789", 123_456.79),
        ("0.000001", 1.0e-6),
    ] {
        let sent = format!(r#"{{"op":"pivot","object":0,"pivot":[{typed},0,-0.0]}}"#);
        let SceneOp::Pivot { pivot, .. } = serde_json::from_str(&sent).unwrap() else {
            panic!("another step came back");
        };
        assert_eq!(pivot[0].to_bits(), held.to_bits(), "{typed}");
        assert_eq!(pivot[2].to_bits(), (-0.0f32).to_bits(), "a minus stays");
        let kept = serde_json::to_vec(&SceneOp::Pivot { object: 0, pivot }).unwrap();
        let SceneOp::Pivot { pivot: again, .. } = serde_json::from_slice(&kept).unwrap() else {
            panic!("another step came back");
        };
        assert_eq!(again.map(f32::to_bits), pivot.map(f32::to_bits), "{typed}");
    }
}

#[test]
fn a_whole_number_that_names_a_thing_is_read_as_itself_or_not_at_all() {
    // The largest number an object can have reads as itself and is written as itself.
    let text = format!(r#"{{"op":"rename","object":{},"name":"Blade"}}"#, u32::MAX);
    let op: SceneOp = serde_json::from_str(&text).unwrap();
    assert_eq!(
        op,
        SceneOp::Rename {
            object: u32::MAX,
            name: "Blade".into()
        }
    );
    assert_eq!(serde_json::to_string(&op).unwrap(), text);
    // One past it, one below nothing, a part of a number, a number written with a point or an exponent, and a
    // number in quotes are refused: none is rounded, wrapped around or cut to a number that names another object.
    for wrong in [
        "4294967296",
        "-1",
        "1.5",
        "1.0",
        "1e3",
        "\"7\"",
        "null",
        "18446744073709551616",
        "9007199254740993",
    ] {
        for text in [
            format!(r#"{{"op":"rename","object":{wrong},"name":"Blade"}}"#),
            format!(r#"{{"op":"hide","objects":[0,{wrong}],"hidden":true}}"#),
            format!(r#"{{"op":"reparent","objects":[1],"parent":{wrong},"keep":true}}"#)
                .replace("\"parent\":null", "\"parent\":true"),
            format!(r#"{{"kind":"restore","checkpoint":{wrong}}}"#),
        ] {
            let read = if text.contains("\"kind\"") {
                serde_json::from_str::<Step>(&text).map(|_| ())
            } else {
                serde_json::from_str::<SceneOp>(&text).map(|_| ())
            };
            assert!(read.is_err(), "{text}");
        }
    }
    // A count that is a whole number of the same width: the sides of a starting shape.
    let text = r#"{"op":"addPrimitive","prim":{"shape":"cylinder","radius":1,"height":1,"sides":4294967296,"ends":true}}"#;
    assert!(serde_json::from_str::<SceneOp>(text).is_err());
}

fn picture(size: u64) -> SceneOp {
    SceneOp::RefAdd {
        reference: Reference {
            path: "blade.dds".into(),
            sha256: "ab".repeat(32),
            size,
        },
    }
}

/// What must not change when a step is refused.
fn held(h: &History) -> (Vec<Entry>, Vec<String>, usize, Scene, bool) {
    (
        h.log().to_vec(),
        h.steps().0.to_vec(),
        h.steps().1,
        h.scene().clone(),
        h.can_redo(),
    )
}

#[test]
fn a_whole_number_the_page_cannot_hold_exactly_is_refused_before_anything_changes() {
    // The page holds whole numbers exactly up to 2^53 - 1. A picture's size and a checkpoint's time cross to it.
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(a_box([2.0; 3])).unwrap();
    h.undo().unwrap();
    let was = held(&h);
    for size in [MOST_WHOLE + 1, u64::MAX] {
        let said = h.step(picture(size)).unwrap_err().to_string();
        assert!(said.contains("Nothing was changed"), "{said}");
        assert_eq!(held(&h), was);
    }
    let said = (h.checkpoint("Before", MOST_WHOLE + 1).unwrap_err()).to_string();
    assert!(said.contains("Nothing was changed"), "{said}");
    assert_eq!(held(&h), was);
    assert!(h.redo().unwrap(), "what was undone can still be made again");
    h.undo().unwrap();

    // At the limit both are taken, and read back from the project file as they were.
    h.step(picture(MOST_WHOLE)).unwrap();
    h.checkpoint("Before", MOST_WHOLE).unwrap();
    let bytes = whole(
        &Head {
            title: "Numbers".into(),
            studio: "test".into(),
            at: MOST_WHOLE,
            kept_of: None,
            named_from: None,
        },
        &h,
    )
    .unwrap();
    let opened = read(&bytes).unwrap();
    assert_eq!(opened.head.at, MOST_WHOLE);
    let again = History::from_log(opened.log, opened.blobs).unwrap();
    assert_eq!(again.scene(), h.scene());
    assert_eq!(again.scene().refs.values().next().unwrap().size, MOST_WHOLE);
    assert_eq!(
        again.checkpoints().map(|(_, c)| c.at).collect::<Vec<_>>(),
        [MOST_WHOLE]
    );
}

#[test]
fn a_number_no_single_holds_is_refused_before_anything_changes() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(a_box([2.0; 3])).unwrap();
    h.undo().unwrap();
    let was = held(&h);
    // 1e39 is a number a double holds and a single does not. Each step that holds singles is sent with it.
    let steps = [
        r#"{"op":"transform","objects":[0],"change":{"how":"move","by":[1e39,0,0]},"axes":"world"}"#,
        r#"{"op":"transform","objects":[0],"change":{"how":"turn","degrees":[0,-1e39,0]},"axes":"local"}"#,
        r#"{"op":"transform","objects":[0],"change":{"how":"scale","by":[1,1,1e39]},"axes":"world"}"#,
        r#"{"op":"place","object":0,"place":{"moved":[0,1e39,0],"turned":[0,0,0,1],"scaled":[1,1,1],"pivot":[0,0,0]}}"#,
        r#"{"op":"place","object":0,"place":{"moved":[0,0,0],"turned":[0,0,1e39,1],"scaled":[1,1,1],"pivot":[0,0,0]}}"#,
        r#"{"op":"place","object":0,"place":{"moved":[0,0,0],"turned":[0,0,0,1],"scaled":[-1e39,1,1],"pivot":[0,0,0]}}"#,
        r#"{"op":"place","object":0,"place":{"moved":[0,0,0],"turned":[0,0,0,1],"scaled":[1,1,1],"pivot":[0,0,1e39]}}"#,
        r#"{"op":"pivot","object":0,"pivot":[0,1e39,0]}"#,
        r#"{"op":"origin","object":0,"to":[0,0,1e39]}"#,
        r#"{"op":"addPrimitive","prim":{"shape":"box","size":[1,1e39,1]}}"#,
        r#"{"op":"addPrimitive","prim":{"shape":"plane","size":[1e39,1],"squares":[1,1]}}"#,
        r#"{"op":"addPrimitive","prim":{"shape":"cylinder","radius":1e39,"height":1,"sides":8,"ends":true}}"#,
        r#"{"op":"addPrimitive","prim":{"shape":"sphere","radius":-1e39,"around":8,"rings":4}}"#,
        r#"{"op":"mesh","object":0,"step":{"step":"edit","op":{"op":"transform","points":[0],"m":[[1,0,0,1e39],[0,1,0,0],[0,0,1,0]],"how":"move"}}}"#,
        r#"{"op":"mesh","object":0,"step":{"step":"edit","op":{"op":"inset","faces":[0],"by":1e39,"depth":0,"each":true}}}"#,
        r#"{"op":"mesh","object":0,"step":{"step":"edit","op":{"op":"inset","faces":[0],"by":0.1,"depth":-1e39,"each":true}}}"#,
    ];
    for text in steps {
        // The reader takes the text (a single it cannot hold reads as endless), and the step is then refused.
        let Ok(op) = serde_json::from_str::<SceneOp>(text) else {
            continue;
        };
        let said = match h.step(op) {
            Ok(_) => panic!("made: {text}"),
            Err(e) => e.to_string(),
        };
        assert!(!said.is_empty(), "{text}");
        assert_eq!(held(&h), was, "{text}");
    }
    // A number not even a double holds does not read at all, as text that is no number does not.
    for text in [
        r#"{"op":"pivot","object":0,"pivot":[0,1e400,0]}"#,
        r#"{"op":"pivot","object":0,"pivot":[0,NaN,0]}"#,
        r#"{"op":"pivot","object":0,"pivot":[0,Infinity,0]}"#,
        r#"{"op":"pivot","object":0,"pivot":[0,null,0]}"#,
        r#"{"op":"pivot","object":0,"pivot":[0,"1",0]}"#,
        r#"{"op":"pivot","object":0,"pivot":[0,1]}"#,
        r#"{"op":"mesh","object":0,"step":{"step":"edit","op":{"op":"transform","points":[0],"m":[[1,0,0,1e400],[0,1,0,0],[0,0,1,0]],"how":"move"}}}"#,
    ] {
        assert!(serde_json::from_str::<SceneOp>(text).is_err(), "{text}");
    }
    assert_eq!(held(&h), was);
    assert!(h.redo().unwrap());
}

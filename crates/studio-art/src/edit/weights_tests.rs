#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::file::{bake, take};
use super::super::ops::Op;
use super::super::tests::{body_444, character, point_at, square, taken};
use super::*;

/// Four points of a layout 444 mesh, made up here: weights that add up to 0.8, to 4, to 1, and two that add up to
/// 0.4.
fn uneven() -> Vec<u8> {
    character(
        444,
        b"",
        &[
            (
                [0.0, 0.0, 0.0],
                vec![0.4, 0.2, 0.2],
                [0, 1, 0, 0],
                [0.0, 0.0],
            ),
            (
                [1.0, 0.0, 0.0],
                vec![2.0, 1.0, 1.0],
                [1, 0, 1, 0],
                [1.0, 0.0],
            ),
            (
                [0.0, 1.0, 0.0],
                vec![0.5, 0.5, 0.0],
                [1, 0, 0, 0],
                [0.0, 1.0],
            ),
            (
                [1.0, 1.0, 0.0],
                vec![0.3, 0.1, 0.0],
                [0, 1, 0, 0],
                [1.0, 1.0],
            ),
        ],
        &[[0, 1, 2], [1, 3, 2]],
    )
}

fn skin_at(mesh: &EditMesh, at: [f32; 3]) -> Skin {
    mesh.points[&point_at(mesh, at)].skin.unwrap()
}

fn all(mesh: &EditMesh) -> Vec<PointId> {
    mesh.points.keys().copied().collect()
}

#[test]
fn weights_are_scaled_to_1_and_each_point_keeps_its_bones_and_the_ratio_between_them() {
    let file = uneven();
    let mut mesh = taken(Kind::Character, &file);
    let before = mesh.clone();
    let made = Op::Normalize { points: all(&mesh) }.on(&mut mesh).unwrap();
    assert_eq!(made.points, all(&mesh));
    // 0.4, 0.2, 0.2 and 2, 1, 1 are both a half and two quarters; 0.3, 0.1 is three quarters and a quarter.
    assert_eq!(skin_at(&mesh, [0.0, 0.0, 0.0]).weights, [0.5, 0.25, 0.25]);
    assert_eq!(skin_at(&mesh, [1.0, 0.0, 0.0]).weights, [0.5, 0.25, 0.25]);
    assert_eq!(skin_at(&mesh, [1.0, 1.0, 0.0]).weights, [0.75, 0.25, 0.0]);
    // The point that added up to 1 has its bits; every point has its bones, its place and nothing else changed.
    for (id, was) in &before.points {
        let now = &mesh.points[id];
        assert_eq!(now.skin.unwrap().bones, was.skin.unwrap().bones);
        assert_eq!((now.at, &now.frames), (was.at, &was.frames));
    }
    assert_eq!(
        skin_at(&mesh, [0.0, 1.0, 0.0]),
        skin_at(&before, [0.0, 1.0, 0.0])
    );
    assert_eq!(mesh.faces, before.faces);
    // No bone was added and none dropped: a weight is above 0 exactly where it was.
    for (id, was) in &before.points {
        let (was, now) = (
            was.skin.unwrap().weights,
            mesh.points[id].skin.unwrap().weights,
        );
        assert_eq!(was.map(|w| w > 0.0), now.map(|w| w > 0.0));
    }

    // The file takes them where its vertices are, and reads back as the mesh has them.
    let baked = bake(&mut mesh, &file).unwrap();
    assert!(!baked.rebuilt && baked.notes.is_empty());
    let again = take(Kind::Character, &baked.bytes).unwrap();
    for at in [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
    ] {
        assert_eq!(skin_at(&again, at).bits(), skin_at(&mesh, at).bits());
    }
    // The same step again changes nothing, and says so.
    let said = Op::Normalize { points: all(&mesh) }
        .on(&mut mesh.clone())
        .unwrap_err()
        .to_string();
    assert!(said.contains("add up to 1 already"), "{said}");
}

#[test]
fn two_weights_come_out_as_a_file_that_stores_one_reads_them() {
    // The second of two is 1 minus the first in single precision, whatever the division gives.
    for first in [0.1f32, 0.3, 0.7, 1.9, 123.456] {
        for second in [0.05f32, 0.2, 0.9, 77.7] {
            let [a, b, c] = scaled([first, second, 0.0]).unwrap();
            assert_eq!((b.to_bits(), c), ((1.0 - a).to_bits(), 0.0));
            assert!(a > 0.0 && b > 0.0);
            let share = f64::from(first) / (f64::from(first) + f64::from(second));
            assert!((f64::from(a) - share).abs() < 1e-7, "{first} {second}");
        }
    }
    assert_eq!(scaled([0.25, 0.0, 0.0]), Some([1.0, 0.0, 0.0]));
    assert_eq!(scaled([0.0, 0.0, 3.0]), Some([0.0, 0.0, 1.0]));
    let three = scaled([0.2, 0.3, 0.5]).unwrap();
    assert!((three.iter().sum::<f32>() - 1.0).abs() < 1e-6);
    // A weight so small beside the others that it would be lost is not scaled at all.
    assert_eq!(scaled([1.0e30, 1.0e-30, 0.0]), None);
}

#[test]
fn what_has_no_ratio_to_keep_refuses_the_whole_step_and_names_the_points() {
    let file = character(
        444,
        b"",
        &[
            (
                [0.0, 0.0, 0.0],
                vec![0.4, 0.2, 0.2],
                [0, 1, 0, 0],
                [0.0, 0.0],
            ),
            (
                [1.0, 0.0, 0.0],
                vec![0.0, 0.0, 0.0],
                [0, 0, 0, 0],
                [1.0, 0.0],
            ),
            (
                [0.0, 1.0, 0.0],
                vec![0.5, 0.5, 0.0],
                [1, 0, 0, 0],
                [0.0, 1.0],
            ),
        ],
        &[[0, 1, 2]],
    );
    let mesh = taken(Kind::Character, &file);
    let empty = point_at(&mesh, [1.0, 0.0, 0.0]);
    let refused = |points: Vec<PointId>, mesh: &EditMesh| {
        let mut copy = mesh.clone();
        let said = (Op::Normalize { points }.on(&mut copy))
            .unwrap_err()
            .to_string();
        // Compared as written out: a weight that is no number is not equal to itself.
        assert_eq!(
            format!("{copy:?}"),
            format!("{mesh:?}"),
            "a refused step changes nothing"
        );
        said
    };
    // One point that follows no bone: nothing is scaled, not the point beside it either.
    let said = refused(all(&mesh), &mesh);
    assert!(
        said.contains("1 point follows no bone at all")
            && said.contains(&format!("(point {empty})"))
            && said.contains("Nothing was changed"),
        "{said}"
    );
    // A weight below 0, set here as a damaged file would have it.
    let mut bent = mesh.clone();
    bent.points.get_mut(&empty).unwrap().skin = Some(Skin {
        bones: [0, 1, 0],
        weights: [1.5, -0.5, 0.0],
    });
    let said = refused(vec![empty], &bent);
    assert!(said.contains("no number from 0 up"), "{said}");
    bent.points
        .get_mut(&empty)
        .unwrap()
        .skin
        .as_mut()
        .unwrap()
        .weights = [f32::NAN, 0.5, 0.0];
    assert!(refused(vec![empty], &bent).contains("no number from 0 up"));
    // Nothing selected, a point that is gone, and a mesh without bones.
    assert!(refused(Vec::new(), &mesh).contains("Nothing is selected"));
    assert!(refused(vec![9_999], &mesh).contains("no longer in the model"));
    let item = taken(Kind::Item, &square());
    assert!(refused(all(&item), &item).contains("Only a character mesh"));
    // Many points are named up to five, and counted beyond.
    assert_eq!(named(&[1, 2, 3, 4, 5, 6, 7]), "1, 2, 3, 4, 5 and 2 more");
}

#[test]
fn the_step_is_written_down_and_made_again_and_says_what_it_did() {
    let op = Op::Normalize {
        points: vec![3, 3, 1],
    };
    assert_eq!(op.words(), "Weights of 2 points made to add up to 1");
    let kept = serde_json::to_string(&op).unwrap();
    assert_eq!(kept, r#"{"op":"normalize","points":[3,3,1]}"#);
    assert_eq!(serde_json::from_str::<Op>(&kept).unwrap(), op);
    // Made again on the same mesh it gives the same mesh, to the bit.
    let mut once = taken(Kind::Character, &uneven());
    let mut twice = once.clone();
    let points = all(&once);
    Op::Normalize {
        points: points.clone(),
    }
    .on(&mut once)
    .unwrap();
    Op::Normalize { points }.on(&mut twice).unwrap();
    assert_eq!(once, twice);
    // The mesh that adds up already is left alone by a step that names only it.
    let mut fine = taken(Kind::Character, &body_444());
    assert!(Op::Normalize { points: all(&fine) }.on(&mut fine).is_err());
}

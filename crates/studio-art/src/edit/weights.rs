//! The weights a character mesh's points already have, made to add up to 1.
//!
//! The client does not make them so itself: a point whose three weights add up to less follows its bones too little
//! and is pulled towards the mesh's origin, one whose weights add up to more is thrown past them. This step scales a
//! point's own weights by one number, so each bone keeps its share of the point and no bone is added or dropped.
//!
//! What it never does: guess. A point whose weights add up to 0 has no ratio to keep, and one with a weight that is
//! no number, or below 0, has no meaning to keep. Either refuses the whole step and names the points, so they can be
//! set by hand ([`super::ops::Op::Weights`]). A weight above 0 that would come out as 0 refuses it too.
//!
//! The file's layout is the bake's business, as for every weights step: a layout 333 file stores one weight and
//! works out the second, and a point that then follows three bones makes the baked file a layout 444 one, which the
//! bake says ([`super::file::bake`]). The second of two weights is written as 1 minus the first in single
//! precision, which is the number a layout 333 file gives back.

use super::ops::Outcome;
use super::{EditMesh, Kind, PointId, Skin, refuse};
use crate::error::Result;

/// How many points a refusal names before it says how many more there are.
const NAMED: usize = 5;

fn named(ids: &[PointId]) -> String {
    let shown: Vec<String> = ids.iter().take(NAMED).map(u32::to_string).collect();
    match ids.len().saturating_sub(NAMED) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    }
}

/// `weights` scaled to add up to 1. `None` when a weight above 0 would not stay above 0.
fn scaled(weights: [f32; 3]) -> Option<[f32; 3]> {
    let sum: f64 = weights.iter().map(|w| f64::from(*w)).sum();
    let share = |i: usize| (f64::from(weights[i]) / sum) as f32;
    let out = match (weights[1] > 0.0, weights[2] > 0.0) {
        (false, false) => [1.0, 0.0, 0.0],
        // What is left of 1 in single precision: the number a file that stores one weight reads back.
        (true, false) => [share(0), 1.0 - share(0), 0.0],
        (false, true) => [share(0), 0.0, 1.0 - share(0)],
        (true, true) => [share(0), share(1), 1.0 - share(0) - share(1)],
    };
    let kept = (0..3).all(|i| (weights[i] > 0.0) == (out[i] > 0.0));
    kept.then_some(out)
}

/// The weights of `points` made to add up to 1, each point keeping its bones and the ratio between its weights.
pub(super) fn normalize(mesh: &mut EditMesh, points: &[PointId]) -> Result<Outcome> {
    if mesh.kind != Kind::Character {
        return Err(refuse(
            "Only a character mesh has bones and weights: an item mesh follows one bone whole",
        ));
    }
    if points.is_empty() {
        return Err(refuse("Nothing is selected: select what to change first"));
    }
    let (mut no_number, mut nothing, mut lost) = (Vec::new(), Vec::new(), Vec::new());
    let mut next: Vec<(PointId, Skin)> = Vec::new();
    for &id in points {
        let Some(skin) = mesh.point(id)?.skin else {
            return Err(refuse(format!(
                "Point {id} has no bones and weights: nothing was changed"
            )));
        };
        let w = skin.weights;
        if w.iter().any(|x| !x.is_finite() || *x < 0.0) {
            no_number.push(id);
        } else if w.iter().all(|x| *x == 0.0) {
            nothing.push(id);
        } else {
            match scaled(w) {
                Some(weights) if weights.map(f32::to_bits) != w.map(f32::to_bits) => {
                    next.push((id, Skin { weights, ..skin }));
                }
                Some(_) => {}
                None => lost.push(id),
            }
        }
    }
    if !no_number.is_empty() {
        return Err(refuse(format!(
            "{} a weight that is no number from 0 up (point {}): there is nothing to keep the ratio of. Set their \
             weights by hand first. Nothing was changed",
            if no_number.len() == 1 {
                "1 point has"
            } else {
                "Some points have"
            },
            named(&no_number)
        )));
    }
    if !nothing.is_empty() {
        return Err(refuse(format!(
            "{} no bone at all (point {}): weights that add up to 0 have no ratio to keep. Set their weights by hand \
             first. Nothing was changed",
            if nothing.len() == 1 {
                "1 point follows"
            } else {
                "Some points follow"
            },
            named(&nothing)
        )));
    }
    if !lost.is_empty() {
        return Err(refuse(format!(
            "A weight of point {} is so small beside the others that it would become 0 and the point would stop \
             following that bone. Set those weights by hand. Nothing was changed",
            named(&lost)
        )));
    }
    if next.is_empty() {
        return Err(refuse(format!(
            "The weights of the {} selected {} add up to 1 already: nothing was changed",
            points.len(),
            if points.len() == 1 { "point" } else { "points" }
        )));
    }
    for (id, skin) in next {
        if let Some(point) = mesh.points.get_mut(&id) {
            point.skin = Some(skin);
        }
    }
    Ok(Outcome {
        points: points.to_vec(),
        faces: Vec::new(),
        notes: Vec::new(),
    })
}

#[cfg(test)]
#[path = "weights_tests.rs"]
mod tests;

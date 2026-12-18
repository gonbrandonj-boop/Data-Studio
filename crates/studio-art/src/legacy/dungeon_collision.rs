//! The collision that follows a piece of a dungeon.
//!
//! Measured on every real `.DG` of the test clients (197 files, 79,503 pieces in 6,711 nodes with collision): a node's
//! collision is its own simpler mesh, not its pieces' triangles (3% of its triangles have their three corners on a
//! render vertex). A piece's collision is told apart when every collision triangle that reaches into the piece's box
//! lies whole in it and in no other piece's box, and shares no point with a triangle outside it: 2,195 pieces (3%) are
//! so, 31,582 (40%) have no collision in their box at all, and 45,726 (57%) cannot be told from their neighbours'. The
//! first move, turn or delete their collision with them; the second have none to take along; for the third only the
//! piece's share is rebuilt ([`rebuild_share`]): the triangles that lie whole in its box and in no other piece's give
//! way to its own triangles, and every other triangle, those of no piece included, stays where it was. A piece is solid
//! when one collision triangle of its node lies whole in its box, judged once on the node as it was before the builder
//! first touched it (a placed piece is solid when it is placed so).

use std::collections::HashMap;

use super::{Collision, Node, Object, refuse};
use crate::error::Result;

type Box3 = ([f32; 3], [f32; 3]);

/// How far outside a box a point still counts as in it: the files' boxes and points are written to this.
const NEAR: f32 = 0.01;
/// The most points one node's collision holds: its indices are 16-bit, and the client's reader takes no more.
const MOST_POINTS: usize = 65536;

pub(super) fn position(v: &super::Vertex) -> [f32; 3] {
    [0, 1, 2].map(|k| f32::from_bits(v[k]))
}

pub(super) fn bounds(o: &Object) -> Option<Box3> {
    let mut points = o
        .meshes
        .iter()
        .flat_map(|m| m.vertices.iter().map(position));
    let first = points.next()?;
    Some(points.fold((first, first), |(mut lo, mut hi), p| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        (lo, hi)
    }))
}

pub(super) fn inside(p: [f32; 3], (lo, hi): &Box3) -> bool {
    (0..3).all(|k| p[k] >= lo[k] - NEAR && p[k] <= hi[k] + NEAR)
}

/// The three point numbers of each triangle; one naming a point the collision does not have is left out.
fn triangles(c: &Collision) -> impl Iterator<Item = [usize; 3]> + '_ {
    c.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| t.map(usize::from))
        .filter(|t| t.iter().all(|&i| i < c.positions.len()))
}

/// Marks each object of `n` not marked yet: solid when one triangle of the node's collision lies whole in its box.
pub(super) fn mark(n: &mut Node) {
    let tris: Vec<[[f32; 3]; 3]> = n.collision.as_ref().map_or_else(Vec::new, |c| {
        triangles(c).map(|t| t.map(|i| c.positions[i])).collect()
    });
    for o in n.objects.iter_mut().filter(|o| o.solid.is_none()) {
        let solid =
            bounds(o).is_some_and(|b| tris.iter().any(|t| t.iter().all(|&p| inside(p, &b))));
        o.solid = Some(solid);
    }
}

/// The points of the collision of object `object` of `n`, when it can be told apart (empty: it has none); `None` when
/// it cannot.
pub(super) fn own_points(n: &Node, object: usize) -> Option<Vec<usize>> {
    let Some(c) = &n.collision else {
        return Some(Vec::new());
    };
    let boxes: Vec<Option<Box3>> = n.objects.iter().map(bounds).collect();
    let Some(Some(mine)) = boxes.get(object) else {
        return Some(Vec::new());
    };
    let (mut points, mut others) = (Vec::new(), Vec::new());
    for t in triangles(c) {
        let p = t.map(|i| c.positions[i]);
        match p.iter().filter(|&&p| inside(p, mine)).count() {
            0 => others.extend(t),
            3 => {
                let shared = boxes.iter().enumerate().any(|(k, b)| {
                    k != object && b.as_ref().is_some_and(|b| p.iter().all(|&p| inside(p, b)))
                });
                if shared {
                    return None;
                }
                points.extend(t);
            }
            _ => return None,
        }
    }
    points.sort_unstable();
    points.dedup();
    if others.iter().any(|i| points.binary_search(i).is_ok()) {
        return None;
    }
    Some(points)
}

/// The points `points` of the collision of `n` put where `f` says.
pub(super) fn move_points(n: &mut Node, points: &[usize], f: impl Fn([f32; 3]) -> [f32; 3]) {
    if let Some(c) = &mut n.collision {
        for &i in points {
            if let Some(p) = c.positions.get_mut(i) {
                *p = f(*p);
            }
        }
    }
}

/// The triangles of the collision of `n` that use any of `points` taken out, and the points no triangle uses then.
pub(super) fn drop_points(n: &mut Node, points: &[usize]) {
    let Some(c) = &mut n.collision else { return };
    let kept: Vec<[usize; 3]> = triangles(c)
        .filter(|t| t.iter().all(|i| points.binary_search(i).is_err()))
        .collect();
    let mut renumber = HashMap::new();
    let mut positions = Vec::new();
    let mut indices = Vec::with_capacity(kept.len() * 3);
    for i in kept.into_iter().flatten() {
        let at = *renumber.entry(i).or_insert_with(|| {
            positions.push(c.positions[i]);
            positions.len() - 1
        });
        // At most as many points as there were, and they were 16-bit.
        indices.push(at as u16);
    }
    *c = Collision { positions, indices };
}

/// Point `p` added to `positions` once (`renumber` knows those already in): its number.
fn point(
    renumber: &mut HashMap<[u32; 3], u16>,
    positions: &mut Vec<[f32; 3]>,
    p: [f32; 3],
) -> Result<u16> {
    if let Some(&at) = renumber.get(&p.map(f32::to_bits)) {
        return Ok(at);
    }
    let next = positions.len();
    if next >= MOST_POINTS {
        return Err(refuse(
            "The node's collision would have more than 65,536 points: the piece's share of it cannot be rebuilt",
        ));
    }
    positions.push(p);
    // Below 65,536, checked above.
    renumber.insert(p.map(f32::to_bits), next as u16);
    Ok(next as u16)
}

/// The collision of `n` after a piece whose collision cannot be told apart was edited: the piece's share (the
/// triangles that lay whole in its box `before` and lie whole in no other piece's box) gives way to its triangles as
/// drawn now when it is solid (`now`: its number; `None`, taken out); every other triangle stays where it was, so
/// collision that matches no piece (the game's invisible walls) is never lost. On an error `n` may be half done.
pub(super) fn rebuild_share(n: &mut Node, before: Option<Box3>, now: Option<usize>) -> Result<()> {
    let others: Vec<Box3> = (n.objects.iter().enumerate())
        .filter(|&(k, _)| Some(k) != now)
        .filter_map(|(_, o)| bounds(o))
        .collect();
    let mut renumber = HashMap::new();
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    if let Some(c) = &n.collision {
        for t in triangles(c) {
            let p = t.map(|i| c.positions[i]);
            let whole = |b: &Box3| p.iter().all(|&q| inside(q, b));
            if before.as_ref().is_some_and(whole) && !others.iter().any(whole) {
                continue;
            }
            for q in p {
                indices.push(point(&mut renumber, &mut positions, q)?);
            }
        }
    }
    let piece = now.and_then(|k| n.objects.get(k));
    for m in piece
        .filter(|o| o.solid == Some(true))
        .iter()
        .flat_map(|o| &o.meshes)
    {
        for t in m.indices.as_chunks::<3>().0 {
            let corners = t.map(|i| m.vertices.get(usize::from(i)).map(position));
            let [Some(a), Some(b), Some(c)] = corners else {
                continue;
            };
            for q in [a, b, c] {
                indices.push(point(&mut renumber, &mut positions, q)?);
            }
        }
    }
    n.collision = (!indices.is_empty()).then_some(Collision { positions, indices });
    Ok(())
}

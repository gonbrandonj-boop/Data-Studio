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

use super::{Collision, Node, Object};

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

/// How many more points the collision of `n` takes.
pub(super) fn room(n: &Node) -> usize {
    MOST_POINTS.saturating_sub(n.collision.as_ref().map_or(0, |c| c.positions.len()))
}

/// A collision triangle: its three corners.
pub(super) type Tri = [[f32; 3]; 3];

/// The triangles of `o` as drawn; one naming a vertex its mesh does not have is left out.
pub(super) fn object_triangles(o: &Object) -> Vec<Tri> {
    let mut out = Vec::new();
    for m in &o.meshes {
        for t in m.indices.as_chunks::<3>().0 {
            let corners = t.map(|i| m.vertices.get(usize::from(i)).map(position));
            if let [Some(a), Some(b), Some(c)] = corners {
                out.push([a, b, c]);
            }
        }
    }
    out
}

/// The box of `tris`; `None` when there are none.
pub(super) fn tris_bounds(tris: &[Tri]) -> Option<Box3> {
    let mut points = tris.iter().flatten();
    let first = *points.next()?;
    Some(points.fold((first, first), |(mut lo, mut hi), p| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        (lo, hi)
    }))
}

/// `tris` added to the collision of `n`, each point once: the triangles that do not fit (its points would pass
/// [`MOST_POINTS`], the most the client reads) are given back, in order.
pub(super) fn add_triangles(n: &mut Node, tris: &[Tri]) -> Vec<Tri> {
    let c = n.collision.get_or_insert_with(|| Collision {
        positions: Vec::new(),
        indices: Vec::new(),
    });
    let mut renumber: HashMap<[u32; 3], u16> = HashMap::new();
    for (i, p) in c.positions.iter().enumerate().take(MOST_POINTS) {
        // Below 65,536 by the take.
        renumber.entry(p.map(f32::to_bits)).or_insert(i as u16);
    }
    let mut left = Vec::new();
    for t in tris {
        let mut fresh: Vec<[u32; 3]> = t
            .iter()
            .map(|p| p.map(f32::to_bits))
            .filter(|b| !renumber.contains_key(b))
            .collect();
        fresh.sort_unstable();
        fresh.dedup();
        if c.positions.len() + fresh.len() > MOST_POINTS {
            left.push(*t);
            continue;
        }
        for p in t {
            let next = c.positions.len();
            let at = *renumber.entry(p.map(f32::to_bits)).or_insert_with(|| {
                c.positions.push(*p);
                // At most 65,536 points, checked above.
                next as u16
            });
            c.indices.push(at);
        }
    }
    if c.indices.is_empty() {
        n.collision = None;
    }
    left
}

/// The child slot whose octree cell holds the whole of `t`, in a node of cell centre `centre` and half side `half`;
/// `None` when `t` crosses its children's cells or leaves the node's. Every real `.DG` (197 files, 8,844 children)
/// splits a cell so: cubes halving at each depth, slot bit 1 the +z half, bit 2 the +x half, bit 4 the +y half.
pub(super) fn slot_of(centre: [f32; 3], half: f32, t: &Tri) -> Option<usize> {
    let mut slot = 0;
    for (k, bit) in [(2, 1), (0, 2), (1, 4)] {
        if !t.iter().all(|p| (p[k] - centre[k]).abs() <= half + NEAR) {
            return None;
        }
        let low = t.iter().all(|p| p[k] <= centre[k] + NEAR);
        let high = t.iter().all(|p| p[k] >= centre[k] - NEAR);
        match (low, high) {
            (true, _) => {}
            (false, true) => slot |= bit,
            (false, false) => return None,
        }
    }
    Some(slot)
}

/// A triangle's corners' bits, to find it again exactly.
pub(super) type TriKey = [[u32; 3]; 3];

pub(super) fn key(t: &Tri) -> TriKey {
    t.map(|p| p.map(f32::to_bits))
}

/// The triangles of the collision of `n` equal, corner for corner, to one of `pool` taken out, each of `pool` once:
/// the numbers `pool` gave those taken.
pub(super) fn take_matching(n: &mut Node, pool: &mut HashMap<TriKey, Vec<usize>>) -> Vec<usize> {
    let Some(c) = &n.collision else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    let kept: Vec<Tri> = triangles(c)
        .map(|t| t.map(|i| c.positions[i]))
        .filter(|t| match pool.get_mut(&key(t)).and_then(Vec::pop) {
            Some(i) => {
                taken.push(i);
                false
            }
            None => true,
        })
        .collect();
    if !taken.is_empty() {
        n.collision = None;
        // They were the node's own, each point once at most: they fit again.
        add_triangles(n, &kept);
    }
    taken
}

/// The collision of `n` after a piece whose collision cannot be told apart was edited: the piece's share (the
/// triangles that lay whole in its box `before` and lie whole in no other piece's box) gives way to its triangles as
/// drawn now when it is solid (`now`: its number; `None`, taken out); every other triangle stays where it was, so
/// collision that matches no piece (the game's invisible walls) is never lost. The piece's triangles that do not fit
/// the node's collision any more are given back, for another node's.
pub(super) fn rebuild_share(n: &mut Node, before: Option<Box3>, now: Option<usize>) -> Vec<Tri> {
    let others: Vec<Box3> = (n.objects.iter().enumerate())
        .filter(|&(k, _)| Some(k) != now)
        .filter_map(|(_, o)| bounds(o))
        .collect();
    let kept: Vec<Tri> = n.collision.as_ref().map_or_else(Vec::new, |c| {
        triangles(c)
            .map(|t| t.map(|i| c.positions[i]))
            .filter(|p| {
                let whole = |b: &Box3| p.iter().all(|&q| inside(q, b));
                !(before.as_ref().is_some_and(whole) && !others.iter().any(whole))
            })
            .collect()
    });
    n.collision = None;
    // They were the node's own, each point once at most: they fit again.
    add_triangles(n, &kept);
    let piece = now
        .and_then(|k| n.objects.get(k))
        .filter(|o| o.solid == Some(true));
    let mine = piece.map(object_triangles).unwrap_or_default();
    add_triangles(n, &mine)
}

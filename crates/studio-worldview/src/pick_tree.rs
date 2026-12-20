//! A tree of boxes over a model's triangles (a bounding volume hierarchy), so a pick tests the few triangles whose
//! boxes its ray passes and not every one. It names the same nearest distance as testing every triangle, bit for bit:
//! a triangle's hit counts only when the point found lies in the triangle's own box, `slack` beyond it at most
//! (`hit_triangle`, pick.rs), and a ray is walked through every box grown by `pad`, which is that slack and more than
//! the rounding of the walk's own sums. So no triangle whose hit counts is ever in a box the walk passes by.

use crate::view::V3;

/// A leaf holds this many triangles at most.
const LEAF: usize = 4;
/// A shape of this many triangles or fewer has no tree: trying each is quicker than walking boxes (measured:
/// `many_rays_at_made_up_models_agree_and_are_timed`).
pub const FEW: usize = 16;
/// The deepest the walk's stack gets: the tree halves its triangles at each level, so 2^32 of them are 31 deep.
const DEEPEST: usize = 64;
/// A hit counts within this part of the ray's reach (`Tree::reach` and the origin's largest coordinate) beyond its
/// triangle's box: far over what a sound hit is off by (a few 1e-7 of the reach), so only a hit the sums made up
/// (a ray almost in the triangle's plane, a triangle without area) is left out.
const SLACK: f32 = 1e-4;
/// The boxes are grown by twice the slack. The walk's own sums are off by under 4e-7 of the reach, so the half over
/// the slack is some hundred times what they need.
const PAD: f32 = 2e-4;
/// Added to both, so they hold for a model of no size.
const LEAST: f32 = 1e-20;

/// One box of the tree. A leaf has `count` triangles from `first`; a branch has `count` 0 and its two children are
/// the nodes `first` and `first + 1`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Node {
    lo: V3,
    hi: V3,
    first: u32,
    count: u32,
}

/// The tree over a shape's triangles, which it put in its own order when it was made.
#[derive(Debug, Default, PartialEq)]
pub struct Tree {
    nodes: Vec<Node>,
    /// The largest coordinate of any triangle, either way from 0.
    reach: f32,
}

/// The box around `triangles`.
fn around(triangles: &[[V3; 3]]) -> (V3, V3) {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for point in triangles.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(point[k]);
            hi[k] = hi[k].max(point[k]);
        }
    }
    (lo, hi)
}

fn middle(triangle: &[V3; 3], axis: usize) -> f32 {
    triangle[0][axis] + triangle[1][axis] + triangle[2][axis]
}

impl Tree {
    /// The tree over `triangles`, which are put in its order.
    pub fn over(triangles: &mut [[V3; 3]]) -> Self {
        let reach =
            (triangles.iter().flatten().flatten()).fold(0.0f32, |most, v| most.max(v.abs()));
        let mut tree = Self {
            nodes: Vec::with_capacity(triangles.len() / 2 + 1),
            reach,
        };
        if triangles.len() > FEW && u32::try_from(triangles.len()).is_ok() {
            let (lo, hi) = around(triangles);
            tree.nodes.push(Node {
                lo,
                hi,
                first: 0,
                count: 0,
            });
            tree.split(0, triangles, 0);
        }
        tree
    }

    /// Makes node `at` (its box is set) a leaf of `triangles`, the shape's from `first` on, or a branch over their
    /// two halves along the box's longest side.
    fn split(&mut self, at: usize, triangles: &mut [[V3; 3]], first: usize) {
        if triangles.len() <= LEAF {
            (self.nodes[at].first, self.nodes[at].count) = (first as u32, triangles.len() as u32);
            return;
        }
        let Node { lo, hi, .. } = self.nodes[at];
        let wide = |k: usize| {
            let side = hi[k] - lo[k];
            if side.is_finite() { side } else { f32::MAX }
        };
        let axis = (1..3).fold(0, |best, k| if wide(k) > wide(best) { k } else { best });
        let half = triangles.len() / 2;
        triangles.select_nth_unstable_by(half, |a, b| middle(a, axis).total_cmp(&middle(b, axis)));
        let (near, far) = triangles.split_at_mut(half);
        let left = self.nodes.len();
        for part in [&*near, &*far] {
            let (lo, hi) = around(part);
            self.nodes.push(Node {
                lo,
                hi,
                first: 0,
                count: 0,
            });
        }
        (self.nodes[at].first, self.nodes[at].count) = (left as u32, 0);
        self.split(left, near, first);
        self.split(left + 1, far, first + half);
    }

    /// Whether there is no tree: over `FEW` triangles or fewer, or more than `u32::MAX`. Every triangle is then
    /// tried.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The slack a hit counts within and the pad the boxes are walked with, for a ray from `o` (in the model's space).
    pub fn margins(&self, o: V3) -> (f32, f32) {
        let reach = o.iter().fold(0.0f32, |most, v| most.max(v.abs())) + self.reach;
        (SLACK * reach + LEAST, PAD * reach + 2.0 * LEAST)
    }

    /// The nearest of `triangles` (the ones the tree was made over) the ray meets, as `hit` finds it: the least of
    /// the distances `hit` gives, by `f32::total_cmp`, as trying every triangle names it.
    pub fn nearest(
        &self,
        triangles: &[[V3; 3]],
        o: V3,
        d: V3,
        pad: f32,
        hit: impl Fn(&[V3; 3]) -> Option<f32>,
    ) -> Option<f32> {
        let root = self.nodes.first()?;
        let mut stack = [(0u32, 0.0f32); DEEPEST];
        let mut held = 0;
        if let Some(near) = enters(o, d, root, pad) {
            stack[0] = (0, near);
            held = 1;
        }
        let mut best: Option<f32> = None;
        while held > 0 {
            held -= 1;
            let (at, near) = stack[held];
            // Nothing in a box the ray enters past the best hit is nearer than it.
            if best.is_some_and(|b| near > b) {
                continue;
            }
            let node = &self.nodes[at as usize];
            if node.count > 0 {
                let leaf = triangles.get(node.first as usize..(node.first + node.count) as usize);
                for t in leaf.unwrap_or_default().iter().filter_map(&hit) {
                    if best.is_none_or(|b| t.total_cmp(&b).is_lt()) {
                        best = Some(t);
                    }
                }
                continue;
            }
            let children = [node.first, node.first + 1].map(|child| {
                let near = enters(o, d, self.nodes.get(child as usize)?, pad)?;
                Some((child, near))
            });
            // The nearer child is walked first, so the farther is often passed by.
            let order = match children {
                [Some(a), Some(b)] if a.1 < b.1 => [Some(b), Some(a)],
                other => other,
            };
            for child in order.into_iter().flatten() {
                if held < DEEPEST {
                    stack[held] = child;
                    held += 1;
                }
            }
        }
        best
    }

    /// How deep the tree is: 0 without triangles.
    #[cfg(test)]
    pub fn depth(&self) -> usize {
        fn below(nodes: &[Node], at: usize) -> usize {
            match nodes[at].count {
                0 => {
                    let first = nodes[at].first as usize;
                    1 + below(nodes, first).max(below(nodes, first + 1))
                }
                _ => 1,
            }
        }
        if self.nodes.is_empty() {
            0
        } else {
            below(&self.nodes, 0)
        }
    }
}

/// Where the ray enters `node`'s box grown by `pad`, in front of its origin (0 when it starts inside); `None` when
/// it passes the box by. For a `t` at which `o + t * d`, summed as `hit_triangle` sums it, lies within the slack of a
/// triangle in the box, this is `Some` and at most `t`.
fn enters(o: V3, d: V3, node: &Node, pad: f32) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    for k in 0..3 {
        let (lo, hi) = (node.lo[k] - pad, node.hi[k] + pad);
        if d[k] == 0.0 {
            if o[k] < lo || o[k] > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}

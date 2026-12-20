//! The dungeon builder's pieces: an object of an octree node (a texture and its meshes), numbered as the reader names
//! them ("node N object O": nodes depth first, each before its children).
//!
//! What real files show (every `.DG` of the test clients): a node's first point is its octree cell's centre, the next
//! two the box of it and everything below it, the last two the box of its own geometry (the root, which holds none,
//! keeps 99999 and -99999 there). Collision is the node's own simpler mesh; a move, a turn or a delete takes the
//! piece's collision along when it can be told apart, else rebuilds only its share of the node's
//! ([`super::collision`]). A piece placed "solid" adds its own triangles to the root's collision. A node's collision
//! holds at most 65,536 points (the client's 16-bit indices): what does not fit goes only below it, each triangle into
//! the child whose octree cell holds it (made when missing, split as the real files split theirs), so no triangle is
//! ever put in a node whose cell does not hold it; one that crosses the cells is refused. A dungeon of no octree gets a root when a piece is placed. Each edit grows the
//! boxes of the node it touches, of every node above it and of the file, so the client's culling never hides it; no box
//! ever shrinks.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::collision::{self, bounds as object_bounds, position};
use super::{Doc, Node, Object, refuse};
use crate::error::Result;

/// A piece as the builder lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    pub node: usize,
    pub object: usize,
    /// Its texture's name as the client reads it (to the first NUL), each byte shown as Latin-1.
    pub texture: String,
    pub meshes: usize,
    pub vertices: usize,
    pub triangles: usize,
    /// The lightmap of its first mesh; `None` when it has none the client uses.
    pub lightmap: Option<i32>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Where a placed piece comes from: object `object` of node `node`, or only its mesh `mesh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub node: usize,
    pub object: usize,
    #[serde(default)]
    pub mesh: Option<usize>,
}

type Box3 = ([f32; 3], [f32; 3]);

fn grow(lo: &mut [f32; 3], hi: &mut [f32; 3], with: Box3) {
    for k in 0..3 {
        lo[k] = lo[k].min(with.0[k]);
        hi[k] = hi[k].max(with.1[k]);
    }
}

fn finite(values: &[f32], what: &str) -> Result<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(refuse(format!("{what} is given as numbers only")))
    }
}

/// `(x, z)` turned a quarter `q` times about `(cx, cz)`, seen from above.
fn turn_xz(x: f32, z: f32, (cx, cz): (f32, f32), q: u32) -> (f32, f32) {
    let (dx, dz) = (x - cx, z - cz);
    let (dx, dz) = match q {
        1 => (-dz, dx),
        2 => (-dx, -dz),
        3 => (dz, -dx),
        _ => return (x, z),
    };
    (cx + dx, cz + dz)
}

/// Every vertex of `o` put where `f` says, its normal turned a quarter `q` times.
fn transform(o: &mut Object, q: u32, f: impl Fn([f32; 3]) -> [f32; 3]) {
    for v in o.meshes.iter_mut().flat_map(|m| m.vertices.iter_mut()) {
        let p = f(position(v));
        (0..3).for_each(|k| v[k] = p[k].to_bits());
        if q != 0 {
            let (nx, nz) = turn_xz(f32::from_bits(v[3]), f32::from_bits(v[5]), (0.0, 0.0), q);
            (v[3], v[5]) = (nx.to_bits(), nz.to_bits());
        }
    }
}

fn quarter(quarters: i32) -> u32 {
    quarters.rem_euclid(4).unsigned_abs()
}

/// The middle of the box of `o`, seen from above.
fn centre(o: &Object) -> Option<(f32, f32)> {
    let (lo, hi) = object_bounds(o)?;
    Some(((lo[0] + hi[0]) / 2.0, (lo[2] + hi[2]) / 2.0))
}

/// `p` turned a quarter `q` times about `c`, seen from above.
fn turn_point([x, y, z]: [f32; 3], c: (f32, f32), q: u32) -> [f32; 3] {
    let (x, z) = turn_xz(x, z, c, q);
    [x, y, z]
}

/// `o` turned a quarter `q` times about the middle of its box, seen from above.
fn turn_object(o: &mut Object, q: u32) {
    if let Some(c) = centre(o) {
        transform(o, q, |p| turn_point(p, c, q));
    }
}

/// What the builder does to a piece in its node.
#[derive(Clone, Copy)]
enum Edit {
    Move([f32; 3]),
    Turn(u32),
    Delete,
}

/// The node numbered `index` (depth first), as the child slots that lead to it from the root.
fn path_to(root: &Node, index: usize) -> Option<Vec<usize>> {
    fn walk(n: &Node, index: usize, seen: &mut usize, path: &mut Vec<usize>) -> bool {
        if *seen == index {
            return true;
        }
        *seen += 1;
        for (slot, (_, child)) in n.children.iter().enumerate() {
            if let Some(child) = child {
                path.push(slot);
                if walk(child, index, seen, path) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }
    let mut path = Vec::new();
    walk(root, index, &mut 0, &mut path).then_some(path)
}

fn each<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
    out.push(n);
    n.children
        .iter()
        .filter_map(|(_, c)| c.as_ref())
        .for_each(|c| each(c, out));
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

const NO_OCTREE: &str = "This dungeon has no octree yet: place a piece first";
/// The most nodes the client's reader takes, and the deepest a node may be (the root at 0).
const MOST_NODES: usize = 10000;
const DEEPEST: usize = 32;

/// Node numbers in words: "node 3" or "nodes 3, 4".
fn node_list(nodes: &[usize]) -> String {
    let list: Vec<String> = nodes.iter().map(usize::to_string).collect();
    match nodes {
        [_] => format!("node {}", list.join("")),
        _ => format!("nodes {}", list.join(", ")),
    }
}

impl Doc {
    fn root(&self) -> Result<&Node> {
        self.root.1.as_ref().ok_or_else(|| refuse(NO_OCTREE))
    }

    /// The root, made when the dungeon has none: a node of no pieces, its boxes the file's, its own box empty (as
    /// real roots keep it, 99999 and -99999) until something is put in it.
    fn root_or_new(&mut self) -> &mut Node {
        let [lo, hi] = self.bounds;
        let centre = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
        if self.root.1.is_none() {
            self.root = (1, None);
        }
        self.root.1.get_or_insert_with(|| Node {
            points: [centre, lo, hi, [99999.0; 3], [-99999.0; 3]],
            objects: Vec::new(),
            collision: None,
            children: vec![(0, None); 8],
        })
    }

    /// Every node, depth first.
    pub(super) fn nodes(&self) -> Vec<&Node> {
        let mut out = Vec::new();
        if let Some(root) = &self.root.1 {
            each(root, &mut out);
        }
        out
    }

    /// The texture name the client reads for index `t`.
    fn name(&self, t: u32) -> &[u8] {
        let raw = self.names.get(t as usize).map_or(&[][..], Vec::as_slice);
        &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())]
    }

    /// The textures' names as the client reads them.
    pub fn texture_names(&self) -> Vec<String> {
        (0..self.names.len())
            .map(|t| latin1(self.name(t as u32)))
            .collect()
    }

    /// The lightmap count as written.
    pub fn lightmap_count(&self) -> i32 {
        self.lightmaps
    }

    /// Every piece, in the reader's order.
    pub fn pieces(&self) -> Vec<Piece> {
        let mut out = Vec::new();
        for (node, n) in self.nodes().into_iter().enumerate() {
            for (object, o) in n.objects.iter().enumerate() {
                let (min, max) = object_bounds(o).unwrap_or_default();
                let first = o.meshes.first().map(|m| m.lightmap);
                out.push(Piece {
                    node,
                    object,
                    texture: latin1(self.name(o.texture)),
                    meshes: o.meshes.len(),
                    vertices: o.meshes.iter().map(|m| m.vertices.len()).sum(),
                    triangles: o.meshes.iter().map(|m| m.indices.len() / 3).sum(),
                    lightmap: first.filter(|l| (0..self.lightmaps).contains(l)),
                    min,
                    max,
                });
            }
        }
        out
    }

    /// Every node's path, depth first: node `k` is the `k`th.
    fn paths(&self) -> Vec<Vec<usize>> {
        fn walk(n: &Node, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
            out.push(path.clone());
            for (slot, (_, child)) in n.children.iter().enumerate() {
                if let Some(child) = child {
                    path.push(slot);
                    walk(child, path, out);
                    path.pop();
                }
            }
        }
        let mut out = Vec::new();
        if let Some(root) = &self.root.1 {
            walk(root, &mut Vec::new(), &mut out);
        }
        out
    }

    /// Half the side of the root's octree cell: twice its children's step from its centre (in every real `.DG` the
    /// cells are cubes halving at each depth, the root's low corner the file's), else the file's box about its centre.
    fn root_half(&self) -> f32 {
        let Some(root) = &self.root.1 else {
            return 0.0;
        };
        let c = root.points[0];
        if let Some(child) = root.children.iter().find_map(|(_, ch)| ch.as_ref()) {
            return 2.0 * (child.points[0][0] - c[0]).abs();
        }
        let [lo, hi] = self.bounds;
        (0..3)
            .map(|k| (c[k] - lo[k]).max(hi[k] - c[k]))
            .fold(0.0, f32::max)
    }

    /// `tris` added to the collision of the node at `path` (its cell's half side `half`), its boxes grown to hold
    /// them; what does not fit goes, triangle by triangle, to the child whose octree cell holds it (made when there is
    /// none), and so on down, so a triangle is only ever in a node whose cell holds it. `took`: every node below the
    /// first that took some.
    fn spill(
        &mut self,
        path: &mut Vec<usize>,
        half: f32,
        tris: Vec<collision::Tri>,
        took: &mut Vec<Vec<usize>>,
    ) -> Result<()> {
        let left = collision::add_triangles(self.node_at_mut(path), &tris);
        if left.len() < tris.len() {
            // Grown by all it was given: a box never shrinks, and one a little large only draws a little more.
            self.grow_along(path, collision::tris_bounds(&tris));
            took.push(path.clone());
        }
        if left.is_empty() {
            return Ok(());
        }
        let centre = self.node_at(path).points[0];
        let mut groups: [Vec<collision::Tri>; 8] = Default::default();
        for t in left {
            let slot = collision::slot_of(centre, half, &t).ok_or_else(|| {
                refuse(
                    "A node's collision holds 65,536 points, the most the client reads, and this piece's collision \
                     crosses the octree cells below it: it does not fit",
                )
            })?;
            groups[slot].push(t);
        }
        for (slot, group) in groups.into_iter().enumerate() {
            if group.is_empty() {
                continue;
            }
            if self.node_at(path).children[slot].1.is_none() {
                if path.len() >= DEEPEST || self.nodes().len() >= MOST_NODES {
                    return Err(refuse(
                        "This piece's collision needs a new octree node, and the dungeon already has the most the \
                         client reads (10,000 nodes, 32 levels deep): it does not fit",
                    ));
                }
                let step = half / 2.0;
                let side = |bit: usize| if slot & bit != 0 { step } else { -step };
                let c = [
                    centre[0] + side(2),
                    centre[1] + side(4),
                    centre[2] + side(1),
                ];
                self.node_at_mut(path).children[slot] = (
                    1,
                    Some(Node {
                        // Its boxes empty, as real roots keep theirs, until the triangles it takes grow them.
                        points: [c, [99999.0; 3], [-99999.0; 3], [99999.0; 3], [-99999.0; 3]],
                        objects: Vec::new(),
                        collision: None,
                        children: vec![(0, None); 8],
                    }),
                );
            }
            path.push(slot);
            let done = self.spill(path, half / 2.0, group, took);
            path.pop();
            done?;
        }
        Ok(())
    }

    /// `tris` added to the collision of the node at `first` and, what does not fit there, below it ([`Self::spill`]):
    /// the numbers of the nodes below it that took some. Refused, with the dungeon as it was, when they do not fit.
    fn add_collision(&mut self, first: &[usize], tris: Vec<collision::Tri>) -> Result<Vec<usize>> {
        if tris.is_empty() {
            return Ok(Vec::new());
        }
        // Each triangle takes at most three new points: when the first node's room holds them so, all fit there.
        let backup = (collision::room(self.node_at(first)) / 3 < tris.len()).then(|| self.clone());
        let half = self.root_half() / 2f32.powi(first.len() as i32);
        let mut took = Vec::new();
        if let Err(e) = self.spill(&mut first.to_vec(), half, tris, &mut took) {
            if let Some(backup) = backup {
                *self = backup;
            }
            return Err(e);
        }
        let paths = self.paths();
        Ok(took
            .iter()
            .filter(|p| p.len() > first.len())
            .filter_map(|p| paths.iter().position(|q| q == p))
            .collect())
    }

    /// The triangles of the nodes below the node at `path` equal to one of `old` (a solid piece's, as they were) taken
    /// out, each of `old` once: those a full node gave its children ([`Self::spill`]). Their numbers in `old`.
    fn take_spilled(&mut self, path: &[usize], old: &[collision::Tri]) -> Vec<usize> {
        fn walk(
            n: &mut Node,
            pool: &mut HashMap<collision::TriKey, Vec<usize>>,
            out: &mut Vec<usize>,
        ) {
            for child in n.children.iter_mut().filter_map(|(_, c)| c.as_mut()) {
                out.extend(collision::take_matching(child, pool));
                walk(child, pool, out);
            }
        }
        let mut pool: HashMap<collision::TriKey, Vec<usize>> = HashMap::new();
        for (i, t) in old.iter().enumerate().rev() {
            pool.entry(collision::key(t)).or_default().push(i);
        }
        let mut out = Vec::new();
        walk(self.node_at_mut(path), &mut pool, &mut out);
        out
    }

    fn piece_path(&self, node: usize, object: usize) -> Result<Vec<usize>> {
        let missing = || {
            refuse(format!(
                "This dungeon has no piece node {node} object {object}"
            ))
        };
        let path = path_to(self.root()?, node).ok_or_else(missing)?;
        if object >= self.node_at(&path).objects.len() {
            return Err(missing());
        }
        Ok(path)
    }

    fn node_at(&self, path: &[usize]) -> &Node {
        let mut n = self.root.1.as_ref();
        for &slot in path {
            n = n.and_then(|n| n.children[slot].1.as_ref());
        }
        n.unwrap_or_else(|| unreachable!("a path is taken from this tree"))
    }

    fn node_at_mut(&mut self, path: &[usize]) -> &mut Node {
        let mut n = self.root.1.as_mut();
        for &slot in path {
            n = n.and_then(|n| n.children[slot].1.as_mut());
        }
        n.unwrap_or_else(|| unreachable!("a path is taken from this tree"))
    }

    /// The boxes along `path` grown by `b`: the file's, each node's box of what is below it, and the last node's own.
    fn grow_along(&mut self, path: &[usize], b: Option<Box3>) {
        let Some(b) = b else { return };
        let [lo, hi] = &mut self.bounds;
        grow(lo, hi, b);
        for depth in 0..=path.len() {
            let [_, lo, hi, own_lo, own_hi] = &mut self.node_at_mut(&path[..depth]).points;
            grow(lo, hi, b);
            if depth == path.len() {
                grow(own_lo, own_hi, b);
            }
        }
    }

    /// Piece `object` of node `node` edited, its collision with it ([`super::collision`]): in words, what was done.
    fn edit_piece(&mut self, node: usize, object: usize, edit: Edit) -> Result<String> {
        let path = self.piece_path(node, object)?;
        let n = self.node_at_mut(&path);
        collision::mark(n);
        let own = collision::own_points(n, object);
        let before = object_bounds(&n.objects[object]);
        let old = (n.objects[object].solid == Some(true))
            .then(|| collision::object_triangles(&n.objects[object]));
        let done = match edit {
            Edit::Move(by) => {
                let f = move |p: [f32; 3]| [0, 1, 2].map(|k| p[k] + by[k]);
                transform(&mut n.objects[object], 0, f);
                own.iter()
                    .for_each(|points| collision::move_points(n, points, f));
                "moved"
            }
            Edit::Turn(q) => {
                if let Some(c) = centre(&n.objects[object]) {
                    transform(&mut n.objects[object], q, |p| turn_point(p, c, q));
                    own.iter().for_each(|points| {
                        collision::move_points(n, points, |p| turn_point(p, c, q));
                    });
                }
                "turned"
            }
            Edit::Delete => {
                n.objects.remove(object);
                own.iter()
                    .for_each(|points| collision::drop_points(n, points));
                "taken out"
            }
        };
        let (mut follows, mut left) = match &own {
            Some(points) if points.is_empty() => {
                ("it has no collision of its own".to_owned(), Vec::new())
            }
            Some(_) => (format!("its collision was {done} with it"), Vec::new()),
            None => {
                let now = (!matches!(edit, Edit::Delete)).then_some(object);
                let left = collision::rebuild_share(n, before, now);
                let words = format!(
                    "its collision cannot be told from its neighbours', so only its share of node {node}'s collision \
                     was rebuilt (the rest stays where it was)"
                );
                (words, left)
            }
        };
        // What a full node gave the nodes below it goes too; moved or turned, it is put back as it is now (a share
        // rebuilt puts back all of the piece's triangles already).
        let spilled = old.map_or_else(Vec::new, |old| self.take_spilled(&path, &old));
        if !spilled.is_empty() {
            follows.push_str(&format!(
                ", and {} of its collision triangles in the nodes below node {node} with it",
                spilled.len()
            ));
            if own.is_some() && !matches!(edit, Edit::Delete) {
                let now = collision::object_triangles(&self.node_at(&path).objects[object]);
                left.extend(spilled.iter().filter_map(|&i| now.get(i)));
            }
        }
        let below = self.add_collision(&path, left)?;
        if !below.is_empty() {
            follows.push_str(&format!(
                "; node {node}'s collision being full, the rest of it went into {}'s, below it",
                node_list(&below)
            ));
        }
        if !matches!(edit, Edit::Delete) {
            let b = object_bounds(&self.node_at(&path).objects[object]);
            self.grow_along(&path, b);
        }
        Ok(format!("Node {node} object {object} {done}; {follows}."))
    }

    /// Piece `object` of node `node` moved by `by`.
    pub fn move_piece(&mut self, node: usize, object: usize, by: [f32; 3]) -> Result<String> {
        finite(&by, "A move")?;
        self.edit_piece(node, object, Edit::Move(by))
    }

    /// Piece `object` of node `node` turned a quarter `quarters` times about the middle of its box, seen from above.
    pub fn turn_piece(&mut self, node: usize, object: usize, quarters: i32) -> Result<String> {
        self.edit_piece(node, object, Edit::Turn(quarter(quarters)))
    }

    /// Piece `object` of node `node` taken out; the objects after it in its node move up one.
    pub fn delete_piece(&mut self, node: usize, object: usize) -> Result<String> {
        self.edit_piece(node, object, Edit::Delete)
    }

    /// The lightmaps piece `source` uses, each once: those the client draws it with (`0 <= n < count`).
    pub fn piece_lightmaps(&self, source: Source) -> Result<Vec<i32>> {
        let path = self.piece_path(source.node, source.object)?;
        let o = &self.node_at(&path).objects[source.object];
        let meshes = o.meshes.iter().enumerate();
        let mut out: Vec<i32> = meshes
            .filter(|(m, _)| source.mesh.is_none_or(|only| only == *m))
            .map(|(_, m)| m.lightmap)
            .filter(|l| (0..self.lightmaps).contains(l))
            .collect();
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// One more lightmap: its number (the count before). The client reads at most 1,024.
    pub fn add_lightmap(&mut self) -> Result<i32> {
        self.add_lightmap_as(self.lightmaps.max(0))
    }

    /// Lightmap `n` added (`n` at or past the count): the count becomes `n + 1`, so the numbers skipped are read from
    /// the files already of those names. The client reads at most 1,024.
    pub fn add_lightmap_as(&mut self, n: i32) -> Result<i32> {
        if n < self.lightmaps.max(0) {
            return Err(refuse(format!(
                "Lightmap {n} is one of this dungeon's already"
            )));
        }
        if n >= 1024 {
            return Err(refuse(
                "This dungeon would have more than 1,024 lightmaps, the most the client reads",
            ));
        }
        self.lightmaps = n + 1;
        Ok(n)
    }

    /// A copy of piece `source` of `from` (another dungeon, else this one), turned a quarter `quarters` times, put
    /// with the low corner of its box at `at`, as a new object of the root. Its texture name is added when this
    /// dungeon has no such name. From another dungeon each mesh's lightmap is the one `lightmaps` gives for it (that
    /// dungeon's lightmap brought into this one's set: [`Self::add_lightmap`]), else none. `solid`: its triangles are
    /// added to the root's collision too.
    pub fn place_piece(
        &mut self,
        from: Option<&Doc>,
        source: Source,
        at: [f32; 3],
        (quarters, solid): (i32, bool),
        lightmaps: &HashMap<i32, i32>,
    ) -> Result<String> {
        finite(&at, "A place")?;
        let other = from.is_some();
        let from = from.unwrap_or(self);
        let (mut lost, mut brought) = (0, 0);
        let path = from.piece_path(source.node, source.object)?;
        let mut o = from.node_at(&path).objects[source.object].clone();
        let raw_name = from.names.get(o.texture as usize).cloned();
        let wanted = from.name(o.texture).to_vec();
        if let Some(m) = source.mesh {
            let mesh = o.meshes.get(m).cloned().ok_or_else(|| {
                refuse(format!(
                    "Node {} object {} has no mesh {m}",
                    source.node, source.object
                ))
            })?;
            o.meshes = vec![mesh];
        }
        if other {
            for m in &mut o.meshes {
                let had = (0..from.lightmaps).contains(&m.lightmap);
                m.lightmap = lightmaps.get(&m.lightmap).copied().unwrap_or(-1);
                lost += usize::from(had && m.lightmap < 0);
                brought += usize::from(m.lightmap >= 0);
            }
            let found = (0..self.names.len()).find(|&t| self.name(t as u32) == wanted);
            o.texture = match (found, raw_name) {
                (Some(t), _) => t as u32,
                (None, Some(raw)) => {
                    self.names.push(raw);
                    (self.names.len() - 1) as u32
                }
                (None, None) => {
                    return Err(refuse("That piece names a texture its file does not have"));
                }
            };
        }
        turn_object(&mut o, quarter(quarters));
        // A piece of no vertices has no corner to put: it is placed as it is.
        if let Some((lo, _)) = object_bounds(&o) {
            transform(&mut o, 0, |p| [0, 1, 2].map(|k| p[k] - lo[k] + at[k]));
        }
        let b = object_bounds(&o);
        o.solid = Some(solid);
        let tris = if solid {
            collision::object_triangles(&o)
        } else {
            Vec::new()
        };
        let root = self.root_or_new();
        // The root's own pieces are judged on its collision before this one's triangles join it.
        collision::mark(root);
        root.objects.push(o);
        let object = root.objects.len() - 1;
        self.grow_along(&[], b);
        let spilled = self.add_collision(&[], tris)?;
        let mut words = format!("Placed as node 0 object {object}");
        if lost > 0 {
            words.push_str(&format!(
                ", {lost} of its meshes without a lightmap (its own dungeon's could not be brought)"
            ));
        } else if brought > 0 {
            words.push_str(", with its lightmap brought into this dungeon's set");
        }
        if solid {
            words.push_str(", solid");
        }
        if !spilled.is_empty() {
            words.push_str(&format!(
                " (the root's collision being full, some of its collision went into {}'s, below it)",
                node_list(&spilled)
            ));
        }
        words.push('.');
        Ok(words)
    }
}

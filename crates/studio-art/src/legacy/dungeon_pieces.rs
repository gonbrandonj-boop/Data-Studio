//! The dungeon builder's pieces: an object of an octree node (a texture and its meshes), numbered as the reader names
//! them ("node N object O": nodes depth first, each before its children).
//!
//! What real files show (every `.DG` of the test clients): a node's first point is its octree cell's centre, the next
//! two the box of it and everything below it, the last two the box of its own geometry (the root, which holds none,
//! keeps 99999 and -99999 there). Collision is the node's own simpler mesh; a move, a turn or a delete takes the
//! piece's collision along when it can be told apart, else rebuilds only its share of the node's
//! ([`super::collision`]). A piece placed "solid" adds its own triangles to the root's collision. Each edit grows the
//! boxes of the node it touches, of every node above it and of the file, so the client's culling never hides it; no box
//! ever shrinks.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::collision::{self, bounds as object_bounds, position};
use super::{Collision, Doc, Node, Object, refuse};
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

const NO_OCTREE: &str = "This dungeon has no octree: nothing can be built in it";

impl Doc {
    fn root(&self) -> Result<&Node> {
        self.root.1.as_ref().ok_or_else(|| refuse(NO_OCTREE))
    }

    /// Every node, depth first.
    fn nodes(&self) -> Vec<&Node> {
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
        // When the collision is rebuilt and cannot be, the node is put back as it was.
        let saved = own.is_none().then(|| n.clone());
        let before = object_bounds(&n.objects[object]);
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
        let follows = match &own {
            Some(points) if points.is_empty() => "it has no collision of its own".to_owned(),
            Some(_) => format!("its collision was {done} with it"),
            None => {
                let now = (!matches!(edit, Edit::Delete)).then_some(object);
                if let Err(e) = collision::rebuild_share(n, before, now) {
                    if let Some(saved) = saved {
                        *n = saved;
                    }
                    return Err(e);
                }
                format!(
                    "its collision cannot be told from its neighbours', so only its share of node {node}'s collision \
                     was rebuilt (the rest stays where it was)"
                )
            }
        };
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
        let n = self.lightmaps.max(0);
        if n >= 1024 {
            return Err(refuse(
                "This dungeon has 1,024 lightmaps, the most the client reads",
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
        self.root()?;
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
        let (lo, _) = object_bounds(&o).ok_or_else(|| refuse("That piece has no vertices"))?;
        transform(&mut o, 0, |p| [0, 1, 2].map(|k| p[k] - lo[k] + at[k]));
        let b = object_bounds(&o);
        o.solid = Some(solid);
        let root = self.root.1.as_mut().ok_or_else(|| refuse(NO_OCTREE))?;
        // The root's own pieces are judged on its collision before this one's triangles join it.
        collision::mark(root);
        if solid {
            let c = root.collision.get_or_insert_with(|| Collision {
                positions: Vec::new(),
                indices: Vec::new(),
            });
            let more: usize = o.meshes.iter().map(|m| m.vertices.len()).sum();
            if c.positions.len() + more > 65536 {
                return Err(refuse(
                    "The root's collision holds at most 65,536 points: this piece does not fit as solid",
                ));
            }
            for m in &o.meshes {
                let base = c.positions.len();
                c.positions.extend(m.vertices.iter().map(position));
                c.indices
                    .extend(m.indices.iter().map(|&i| (base + usize::from(i)) as u16));
            }
        }
        root.objects.push(o);
        let object = root.objects.len() - 1;
        self.grow_along(&[], b);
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
        words.push('.');
        Ok(words)
    }
}

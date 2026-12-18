//! The dungeon builder's pieces: an object of an octree node (a texture and its meshes), numbered as the reader names
//! them ("node N object O": nodes depth first, each before its children).
//!
//! What real files show (every `.DG` of the test clients): a node's first point is its octree cell's centre, the next
//! two the box of it and everything below it, the last two the box of its own geometry (the root, which holds none,
//! keeps 99999 and -99999 there). Collision is the node's own simpler mesh: almost none of its triangles are a render
//! triangle, so it cannot be told which piece a collision triangle belongs to. So a move, a turn or a delete leaves the
//! node's collision where it is (the words say so), and a piece placed "solid" adds its own triangles to the root's
//! collision. Each edit grows the boxes of the node it touches, of every node above it and of the file, so the client's
//! culling never hides it; no box ever shrinks.

use serde::{Deserialize, Serialize};

use super::{Collision, Doc, Node, Object, Vertex, refuse};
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

fn position(v: &Vertex) -> [f32; 3] {
    [0, 1, 2].map(|k| f32::from_bits(v[k]))
}

fn object_bounds(o: &Object) -> Option<Box3> {
    let points = o
        .meshes
        .iter()
        .flat_map(|m| m.vertices.iter().map(position));
    points.fold(None, |b, p| {
        let (mut lo, mut hi) = b.unwrap_or((p, p));
        grow(&mut lo, &mut hi, (p, p));
        Some((lo, hi))
    })
}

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

/// `o` turned a quarter `q` times about the middle of its box, seen from above.
fn turn_object(o: &mut Object, q: u32) {
    let Some((lo, hi)) = object_bounds(o) else {
        return;
    };
    let c = ((lo[0] + hi[0]) / 2.0, (lo[2] + hi[2]) / 2.0);
    transform(o, q, |[x, y, z]| {
        let (x, z) = turn_xz(x, z, c, q);
        [x, y, z]
    });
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

    /// Piece `object` of node `node` moved by `by`.
    pub fn move_piece(&mut self, node: usize, object: usize, by: [f32; 3]) -> Result<String> {
        finite(&by, "A move")?;
        let path = self.piece_path(node, object)?;
        let o = &mut self.node_at_mut(&path).objects[object];
        transform(o, 0, |p| [0, 1, 2].map(|k| p[k] + by[k]));
        let b = object_bounds(o);
        self.grow_along(&path, b);
        Ok(format!(
            "Node {node} object {object} moved; the node's collision stays where it was."
        ))
    }

    /// Piece `object` of node `node` turned a quarter `quarters` times about the middle of its box, seen from above.
    pub fn turn_piece(&mut self, node: usize, object: usize, quarters: i32) -> Result<String> {
        let path = self.piece_path(node, object)?;
        let o = &mut self.node_at_mut(&path).objects[object];
        turn_object(o, quarter(quarters));
        let b = object_bounds(o);
        self.grow_along(&path, b);
        Ok(format!(
            "Node {node} object {object} turned; the node's collision stays where it was."
        ))
    }

    /// Piece `object` of node `node` taken out; the objects after it in its node move up one.
    pub fn delete_piece(&mut self, node: usize, object: usize) -> Result<String> {
        let path = self.piece_path(node, object)?;
        self.node_at_mut(&path).objects.remove(object);
        Ok(format!(
            "Node {node} object {object} taken out; the node's collision stays where it was."
        ))
    }

    /// A copy of piece `source` of `from` (another dungeon, else this one), turned a quarter `quarters` times, put
    /// with the low corner of its box at `at`, as a new object of the root. Its texture name is added when this
    /// dungeon has no such name. From another dungeon its lightmap is dropped: that dungeon's lightmap files are not
    /// this one's. `solid`: its triangles are added to the root's collision too.
    pub fn place_piece(
        &mut self,
        from: Option<&Doc>,
        source: Source,
        at: [f32; 3],
        quarters: i32,
        solid: bool,
    ) -> Result<String> {
        finite(&at, "A place")?;
        self.root()?;
        let other = from.is_some();
        let from = from.unwrap_or(self);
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
            o.meshes.iter_mut().for_each(|m| m.lightmap = -1);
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
        let root = self.root.1.as_mut().ok_or_else(|| refuse(NO_OCTREE))?;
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
        if other {
            words.push_str(", without a lightmap (its own dungeon's lightmaps are not this one's)");
        }
        if solid {
            words.push_str(", solid");
        }
        words.push('.');
        Ok(words)
    }
}

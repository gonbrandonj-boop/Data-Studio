//! What a mesh is checked for before it is trusted: which way its faces wind, edges that are open or that more than
//! two faces meet at, faces with no area, where a seam splits a point into more vertices, and how many triangles and
//! vertices the game file would hold.
//!
//! [`report`] says what is wrong or risky in one mesh; [`review`] says what an edit did to the seams, the bone
//! weights and the vertex frames, by comparing the mesh before it with the mesh after it. Neither changes anything.
//!
//! **What stops an export** is not decided here: a finding is a [`Level::Stop`] only where the bake itself refuses
//! ([`EditMesh::check`], [`super::file::bake`], and the client's reader the bake reads its own output with). All
//! else is a [`Level::Note`], also what looks bad: the bake writes a number that is no number as it is, because the
//! client's own meshes hold some.
//!
//! **Cost.** Each function makes one map of the edges of each mesh it is given and sorts the corners by their point:
//! `n log n` in the corners, with no loop over the mesh inside another. A review looks at two meshes, so it costs a
//! little more than two reports.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use super::file::{MOST_TRIANGLES, MOST_VERTICES};
use super::ops::WEIGHT_SLACK;
use super::topo::{self, Edge, Side};
use super::{Corner, EditMesh, Face, FaceId, Kind, NO_PLACE, Point, PointId, Skin};

/// The most ids one finding names in each of its lists. Its `count` is always the whole number.
pub const MOST_IDS: usize = 1000;

/// A face has no area when its doubled area is at most this share of its longest reach, squared. Far below what the
/// file's single precision can tell apart, so only a face that is truly a line or a dot counts.
const NO_AREA: f64 = 1e-9;

/// How far past a right angle (as a cosine) a normal may lean before it counts as pointing against its face: room
/// for the rounding of a normal that lies in the face.
const AGAINST: f64 = 1e-6;

/// What a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FindingKind {
    /// Faces with fewer than three corners, or with a corner at a point that is not there.
    BrokenFaces,
    /// Faces whose points or corners do not have one position and normal for each vertex frame.
    FrameMismatch,
    /// Points that follow a bone the mesh does not have.
    MissingBones,
    /// Points of a character mesh with no bones and weights.
    NoSkin,
    /// The mesh has no triangle at all.
    NoTriangles,
    TooManyTriangles,
    TooManyVertices,
    /// Points with a position, frame position or weight that is no number.
    PointNumbers,
    /// Faces with a UV or normal that is no number.
    CornerNumbers,
    /// Faces of more than three corners whose triangles in the file fold over.
    FoldedFaces,
    /// Edges both faces run along in the same direction.
    WoundAgainst,
    /// Faces with a normal that points against the side they wind to.
    NormalsAgainst,
    /// Edges with one face.
    OpenEdges,
    /// Edges with more than two faces.
    ForkedEdges,
    UnusedPoints,
    NoArea,
    /// Faces that name one point twice.
    RepeatedPoints,
    /// Points with more than one UV.
    UvSeams,
    /// Points with more than one normal.
    NormalSeams,
    /// Points whose weights do not add up to 1.
    WeightSums,
}

impl FindingKind {
    /// Whether the bake refuses a mesh with this.
    pub fn level(self) -> Level {
        match self {
            // `EditMesh::check` (mod.rs), which `file::bake` asks first.
            Self::BrokenFaces | Self::FrameMismatch => Level::Stop,
            // The client's reader refuses the bone (legacy/mesh.rs, "Invalid character vertex bone index"), and the
            // bake reads what it wrote with it.
            Self::MissingBones => Level::Stop,
            // `mesh_write::character`: "Every vertex of the mesh needs its bones and weights".
            Self::NoSkin => Level::Stop,
            // `file::rebuilt`: a mesh needs a triangle, and the two limits.
            Self::NoTriangles | Self::TooManyTriangles | Self::TooManyVertices => Level::Stop,
            Self::PointNumbers
            | Self::CornerNumbers
            | Self::FoldedFaces
            | Self::WoundAgainst
            | Self::NormalsAgainst
            | Self::OpenEdges
            | Self::ForkedEdges
            | Self::UnusedPoints
            | Self::NoArea
            | Self::RepeatedPoints
            | Self::UvSeams
            | Self::NormalSeams
            | Self::WeightSums => Level::Note,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// The mesh cannot be written as a game file while this is so.
    Stop,
    /// Worth knowing; the file is written all the same.
    Note,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub kind: FindingKind,
    pub level: Level,
    /// How many points, faces or edges it is about, all of them; for a limit, how many the file would hold.
    pub count: usize,
    /// What it is about, for the view to select: at most [`MOST_IDS`] in each list.
    pub points: Vec<PointId>,
    pub faces: Vec<FaceId>,
    /// Each edge's two points, the lower id first.
    pub edges: Vec<[PointId; 2]>,
    /// Open edges: how many borders they make. The edges are listed border by border.
    pub borders: Option<usize>,
    /// Seams: how many more vertices the file holds for them. A point split by both its UV and its normal counts in
    /// both findings, so the two do not add up to the whole.
    pub extra: Option<usize>,
    pub words: String,
}

/// How many of something the file would hold, and the most it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub count: usize,
    pub most: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub points: usize,
    pub faces: usize,
    /// The triangles and vertices of a file written whole from the mesh.
    pub triangles: Held,
    pub vertices: Held,
    /// What stops an export first.
    pub findings: Vec<Finding>,
}

impl Report {
    /// Whether something found keeps the mesh from being written as a game file.
    pub fn stops(&self) -> bool {
        self.findings.iter().any(|f| f.level == Level::Stop)
    }
}

/// A mesh in numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tally {
    pub points: usize,
    pub faces: usize,
    pub triangles: usize,
    pub vertices: usize,
    /// Points with more than one UV, and with more than one normal.
    pub uv_seams: usize,
    pub normal_seams: usize,
    pub open_edges: usize,
}

/// What an edit did to the bones and weights of a character mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoneReview {
    pub new_points: usize,
    /// New points whose bones and weights no point had before: mixed from several. One mixed from points that all
    /// follow the same bones alike cannot be told from a copy, and is not counted.
    pub mixed: usize,
    /// Points that were there before and follow other bones or by other weights now.
    pub changed: usize,
    /// Points whose weights do not add up to 1 after the edit, whether or not it made them so.
    pub off: usize,
    pub add_up: bool,
}

/// What an edit did to the vertex frames of an item mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameReview {
    pub frames: usize,
    pub new_points: usize,
    /// Every new point has a position in every frame.
    pub complete: bool,
    /// Points that were there before and lie elsewhere in a frame now.
    pub moved: usize,
}

/// What an edit did to the places the mesh has in the file it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceReview {
    /// Faces with the same id and the same points in the same order as before.
    pub kept_faces: usize,
    /// None of those lost the place it had.
    pub kept_in_place: bool,
    /// Faces still there that had a place in the file and have none now.
    pub lost_faces: usize,
    /// Vertices of the file that a corner had before and none has now.
    pub lost_vertices: usize,
    /// The file has to be written whole. When `false` the bake may still do so for a reason only the file knows: a
    /// file that stores one weight a vertex cannot take three.
    pub rebuilt: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub before: Tally,
    pub after: Tally,
    pub new_points: usize,
    pub gone_points: usize,
    /// Points that were there before and lie elsewhere now.
    pub moved_points: usize,
    pub new_faces: usize,
    pub gone_faces: usize,
    /// Faces that were there before and have other corners, UVs or normals now.
    pub changed_faces: usize,
    /// `None` for an item mesh.
    pub bones: Option<BoneReview>,
    /// `None` for a mesh without vertex frames.
    pub frames: Option<FrameReview>,
    pub places: PlaceReview,
    /// What [`report`] finds now and did not find before, only the new part of each.
    pub findings: Vec<Finding>,
    pub lines: Vec<String>,
}

/// What a finding is about, one thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum On {
    Point(PointId),
    Face(FaceId),
    Edge(Edge),
}

#[derive(Debug, Clone, Copy)]
struct Item {
    on: On,
    /// An open edge's border, or how many more vertices a seam's point costs.
    more: usize,
    /// The two faces along an edge wound against each other.
    beside: Option<[FaceId; 2]>,
}

/// A finding with everything it is about, before its lists are cut to [`MOST_IDS`].
struct Found {
    kind: FindingKind,
    items: Vec<Item>,
    /// The number of a finding about the mesh as a whole, which has no items.
    whole: usize,
}

struct Looked {
    tally: Tally,
    found: Vec<Found>,
}

/// What is wrong or risky in the mesh. See the module for what stops an export and what this costs.
pub fn report(mesh: &EditMesh) -> Report {
    let Looked { tally, found } = look(mesh);
    Report {
        points: tally.points,
        faces: tally.faces,
        triangles: Held {
            count: tally.triangles,
            most: MOST_TRIANGLES,
        },
        vertices: Held {
            count: tally.vertices,
            most: MOST_VERTICES,
        },
        findings: found.iter().map(finding).collect(),
    }
}

fn look(mesh: &EditMesh) -> Looked {
    let mut lists: HashMap<FindingKind, Vec<Item>> = HashMap::new();
    let mut add = |kind: FindingKind, on: On, more: usize, beside: Option<[FaceId; 2]>| {
        (lists.entry(kind).or_default()).push(Item { on, more, beside });
    };

    let sign = topo::sign(mesh);
    for (&id, face) in &mesh.faces {
        look_at_face(mesh, sign, face, &mut |kind| {
            add(kind, On::Face(id), 0, None);
        });
    }

    let edges = topo::edges(mesh);
    let mut open: Vec<(Edge, Side)> = Vec::new();
    for (&edge, sides) in &edges {
        match sides[..] {
            [side] => open.push((edge, side)),
            [a, b] if a.face != b.face && a.forward == b.forward => {
                let beside = Some([a.face, b.face]);
                add(FindingKind::WoundAgainst, On::Edge(edge), 0, beside);
            }
            [_, _] => {}
            _ => add(FindingKind::ForkedEdges, On::Edge(edge), 0, None),
        }
    }
    let mut bordered: Vec<(usize, Edge)> = (borders(mesh, &edges, &open).into_iter())
        .zip(open.iter().map(|o| o.0))
        .collect();
    bordered.sort_unstable();
    for (border, edge) in bordered {
        add(FindingKind::OpenEdges, On::Edge(edge), border, None);
    }

    let mut corners: Vec<(PointId, &Corner)> = (mesh.faces.values())
        .flat_map(|f| f.corners.iter().map(|c| (c.point, c)))
        .collect();
    corners.sort_unstable_by_key(|c| c.0);
    let (mut vertices, mut uv_seams, mut normal_seams) = (0, 0, 0);
    let mut used: HashSet<PointId> = HashSet::with_capacity(mesh.points.len());
    for at_point in corners.chunk_by(|a, b| a.0 == b.0) {
        let id = at_point[0].0;
        used.insert(id);
        let mut group: Vec<&Corner> = at_point.iter().map(|c| c.1).collect();
        // A vertex of the file is a point with one UV and one normal, to the bit: `file::rebuilt`.
        let uvs = distinct(&mut group, by_uv);
        let normals = distinct(&mut group, by_normal);
        vertices += match (uvs, normals) {
            (1, n) | (n, 1) => n,
            _ => distinct(&mut group, |a, b| by_uv(a, b).then_with(|| by_normal(a, b))),
        };
        if uvs > 1 {
            uv_seams += 1;
            add(FindingKind::UvSeams, On::Point(id), uvs - 1, None);
        }
        if normals > 1 {
            normal_seams += 1;
            add(FindingKind::NormalSeams, On::Point(id), normals - 1, None);
        }
    }
    for (&id, point) in &mesh.points {
        look_at_point(mesh, point, used.contains(&id), &mut |kind| {
            add(kind, On::Point(id), 0, None);
        });
    }

    let triangles = mesh.triangles();
    let mut found = Vec::new();
    for kind in ORDER {
        let whole = match kind {
            FindingKind::NoTriangles if triangles == 0 => 1,
            FindingKind::TooManyTriangles if triangles > MOST_TRIANGLES => triangles,
            FindingKind::TooManyVertices if vertices > MOST_VERTICES => vertices,
            _ => 0,
        };
        let items = lists.remove(&kind).unwrap_or_default();
        if whole > 0 || !items.is_empty() {
            found.push(Found { kind, items, whole });
        }
    }
    Looked {
        tally: Tally {
            points: mesh.points.len(),
            faces: mesh.faces.len(),
            triangles,
            vertices,
            uv_seams,
            normal_seams,
            open_edges: open.len(),
        },
        found,
    }
}

/// The order findings are listed in: what stops an export, what is likely a mistake, what is only worth knowing.
const ORDER: [FindingKind; 20] = [
    FindingKind::BrokenFaces,
    FindingKind::FrameMismatch,
    FindingKind::MissingBones,
    FindingKind::NoSkin,
    FindingKind::NoTriangles,
    FindingKind::TooManyTriangles,
    FindingKind::TooManyVertices,
    FindingKind::PointNumbers,
    FindingKind::CornerNumbers,
    FindingKind::FoldedFaces,
    FindingKind::WoundAgainst,
    FindingKind::NormalsAgainst,
    FindingKind::ForkedEdges,
    FindingKind::WeightSums,
    FindingKind::OpenEdges,
    FindingKind::NoArea,
    FindingKind::RepeatedPoints,
    FindingKind::UnusedPoints,
    FindingKind::UvSeams,
    FindingKind::NormalSeams,
];

fn numbers<const N: usize>(v: &[f32; N]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn look_at_face(mesh: &EditMesh, sign: f64, face: &Face, says: &mut impl FnMut(FindingKind)) {
    let frames = mesh.frame_keys.len();
    let numbered = (face.corners.iter())
        .all(|c| numbers(&c.uv) && numbers(&c.normal) && c.frame_normals.iter().all(numbers));
    if !numbered {
        says(FindingKind::CornerNumbers);
    }
    let points: Vec<&Point> = (face.corners.iter())
        .filter_map(|c| mesh.points.get(&c.point))
        .collect();
    if points.len() < 3 || points.len() != face.corners.len() {
        says(FindingKind::BrokenFaces);
        return;
    }
    if points.iter().any(|p| p.frames.len() != frames)
        || (face.corners.iter()).any(|c| c.frame_normals.len() != frames)
    {
        says(FindingKind::FrameMismatch);
    }
    let mut ids: Vec<PointId> = face.corners.iter().map(|c| c.point).collect();
    ids.sort_unstable();
    let repeats = ids.windows(2).any(|w| w[0] == w[1]);
    if repeats {
        says(FindingKind::RepeatedPoints);
    }
    if !points.iter().all(|p| numbers(&p.at)) {
        return;
    }
    // Seen from the first corner, which keeps the precision of a face that lies far out. The triangles of the file
    // are the fan from that corner, and their normals add up to the face's own.
    let first = points[0].at.map(f64::from);
    let at: Vec<[f64; 3]> = (points.iter())
        .map(|p| [0, 1, 2].map(|k| f64::from(p.at[k]) - first[k]))
        .collect();
    let fan: Vec<[f64; 3]> = at[1..].windows(2).map(|w| cross(w[0], w[1])).collect();
    let n = (fan.iter()).fold([0.0; 3], |sum, t| [0, 1, 2].map(|k| sum[k] + t[k]));
    let reach = at.iter().map(|p| dot(*p, *p)).fold(0.0, f64::max);
    let size = dot(n, n);
    if size.sqrt() <= NO_AREA * reach {
        if !repeats {
            says(FindingKind::NoArea);
        }
        return;
    }
    if fan.len() > 1 && fan.iter().any(|t| dot(*t, n) < -NO_AREA * size) {
        says(FindingKind::FoldedFaces);
    }
    let against = face.corners.iter().any(|c| {
        let normal = c.normal.map(f64::from);
        dot(n, normal) * sign < -AGAINST * (size * dot(normal, normal)).sqrt()
    });
    if against {
        says(FindingKind::NormalsAgainst);
    }
}

/// `used`: a face has a corner there. What a point no face uses carries never reaches the file, so it is not looked
/// at beyond its numbers.
fn look_at_point(mesh: &EditMesh, point: &Point, used: bool, says: &mut impl FnMut(FindingKind)) {
    let skinned = mesh.kind == Kind::Character;
    let weighed = !skinned || point.skin.is_none_or(|s| numbers(&s.weights));
    if !numbers(&point.at) || !point.frames.iter().all(numbers) || !weighed {
        says(FindingKind::PointNumbers);
    }
    if !used {
        says(FindingKind::UnusedPoints);
        return;
    }
    if !skinned {
        return;
    }
    let Some(skin) = &point.skin else {
        says(FindingKind::NoSkin);
        return;
    };
    // As the client's reader asks it (legacy/mesh.rs `character`): the first bone always, another only when its
    // weight is not 0.
    let missing = (0..3).any(|slot| {
        (slot == 0 || skin.weights[slot] != 0.0) && usize::from(skin.bones[slot]) >= mesh.bones
    });
    if missing {
        says(FindingKind::MissingBones);
    }
    if weighed && !adds_up(skin) {
        says(FindingKind::WeightSums);
    }
}

/// Within [`WEIGHT_SLACK`], which is also what the client's reader notes a vertex by. No number never does.
fn adds_up(skin: &Skin) -> bool {
    let [a, b, c] = skin.weights;
    (a + b + c - 1.0).abs() <= WEIGHT_SLACK
}

fn by_uv(a: &Corner, b: &Corner) -> Ordering {
    a.uv.map(f32::to_bits).cmp(&b.uv.map(f32::to_bits))
}

fn normal_bits(c: &Corner) -> impl Iterator<Item = u32> {
    (c.normal.iter())
        .chain(c.frame_normals.iter().flatten())
        .map(|x| x.to_bits())
}

/// By the normal, then the normal in each vertex frame.
fn by_normal(a: &Corner, b: &Corner) -> Ordering {
    normal_bits(a).cmp(normal_bits(b))
}

/// How many different corners there are, by `order`.
fn distinct(group: &mut [&Corner], order: impl Fn(&Corner, &Corner) -> Ordering) -> usize {
    let first = group[0];
    if group.iter().all(|c| order(first, c).is_eq()) {
        return 1;
    }
    group.sort_unstable_by(|a, b| order(a, b));
    1 + (group.windows(2))
        .filter(|w| order(w[0], w[1]).is_ne())
        .count()
}

/// The border each open edge lies on, numbered from 0 in the order of the edges. From the end of an open edge the
/// faces around its point are crossed one by one until the next open edge, so two sheets that touch at a point only
/// have a border each, and two holes that do have one border running round both. A border that runs into an edge
/// more than two faces meet at ends there.
fn borders(
    mesh: &EditMesh,
    edges: &BTreeMap<Edge, Vec<Side>>,
    open: &[(Edge, Side)],
) -> Vec<usize> {
    let place: HashMap<Edge, usize> = open.iter().enumerate().map(|(i, o)| (o.0, i)).collect();
    let mut beside: Vec<[Option<usize>; 2]> = vec![[None; 2]; open.len()];
    for (i, (_, side)) in open.iter().enumerate() {
        beside[i] = [false, true].map(|end| {
            next_open(mesh, edges, *side, end).and_then(|edge| place.get(&edge).copied())
        });
    }
    let mut border = vec![usize::MAX; open.len()];
    let mut count = 0;
    for start in 0..open.len() {
        if border[start] != usize::MAX {
            continue;
        }
        border[start] = count;
        let mut left = vec![start];
        while let Some(i) = left.pop() {
            for next in beside[i].into_iter().flatten() {
                if border[next] == usize::MAX {
                    border[next] = count;
                    left.push(next);
                }
            }
        }
        count += 1;
    }
    border
}

/// The open edge the border goes on along, past the first point of `side` or past its second (`end`). Every step
/// can be walked back in one way only, and the walk begins at an open edge, so it never comes round to itself.
fn next_open(
    mesh: &EditMesh,
    edges: &BTreeMap<Edge, Vec<Side>>,
    side: Side,
    end: bool,
) -> Option<Edge> {
    let mut face = side.face;
    let mut came = side.at;
    let corners = &mesh.faces.get(&face)?.corners;
    let mut corner = if end {
        (came + 1) % corners.len()
    } else {
        came
    };
    let pivot = corners[corner].point;
    loop {
        // At a corner two sides of the face meet: the one that leaves it and the one before.
        let corners = &mesh.faces.get(&face)?.corners;
        let n = corners.len();
        let other = if corner == came {
            (corner + n - 1) % n
        } else {
            corner
        };
        let edge = topo::edge(corners[other].point, corners[(other + 1) % n].point);
        let next = match edges.get(&edge)?[..] {
            [_] => return Some(edge),
            [a, b] if a.face == face && a.at == other => b,
            [a, _] => a,
            _ => return None,
        };
        face = next.face;
        came = next.at;
        let corners = &mesh.faces.get(&face)?.corners;
        corner = if corners[came].point == pivot {
            came
        } else {
            (came + 1) % corners.len()
        };
    }
}

fn some(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn finding(found: &Found) -> Finding {
    let Found { kind, items, whole } = found;
    let (mut points, mut faces, mut edges) = (Vec::new(), Vec::new(), Vec::new());
    for item in items.iter().take(MOST_IDS) {
        match item.on {
            On::Point(id) => points.push(id),
            On::Face(id) => faces.push(id),
            On::Edge((a, b)) => edges.push([a, b]),
        }
        faces.extend(item.beside.iter().flatten());
    }
    faces.sort_unstable();
    faces.dedup();
    faces.truncate(MOST_IDS);
    let borders = (*kind == FindingKind::OpenEdges).then(|| {
        let each: HashSet<usize> = items.iter().map(|i| i.more).collect();
        each.len()
    });
    let extra = matches!(kind, FindingKind::UvSeams | FindingKind::NormalSeams)
        .then(|| items.iter().map(|i| i.more).sum());
    let count = if items.is_empty() {
        *whole
    } else {
        items.len()
    };
    Finding {
        kind: *kind,
        level: kind.level(),
        count,
        points,
        faces,
        edges,
        borders,
        extra,
        words: words(*kind, count, borders.or(extra).unwrap_or(0)),
    }
}

/// `more`: the borders of open edges, or the vertices a seam costs.
fn words(kind: FindingKind, n: usize, more: usize) -> String {
    let points =
        |one: &str, many: &str| some(n, &format!("point {one}"), &format!("points {many}"));
    let faces = |one: &str, many: &str| some(n, &format!("face {one}"), &format!("faces {many}"));
    let edges = |one: &str, many: &str| some(n, &format!("edge {one}"), &format!("edges {many}"));
    let costs = some(more, "more vertex", "more vertices");
    match kind {
        FindingKind::BrokenFaces => faces(
            "has fewer than three corners or a corner at a point that is gone",
            "have fewer than three corners or a corner at a point that is gone",
        ),
        FindingKind::FrameMismatch => faces(
            "does not have a position and a normal in every vertex frame",
            "do not have a position and a normal in every vertex frame",
        ),
        FindingKind::MissingBones => points(
            "follows a bone this mesh does not have",
            "follow a bone this mesh does not have",
        ),
        FindingKind::NoSkin => points("has no bones and weights", "have no bones and weights"),
        FindingKind::NoTriangles => {
            "The mesh has no triangle: a game file needs at least one".to_owned()
        }
        FindingKind::TooManyTriangles => {
            format!("The file would hold {n} triangles: the game reads {MOST_TRIANGLES} at most")
        }
        FindingKind::TooManyVertices => {
            format!("The file would hold {n} vertices: it can number {MOST_VERTICES} at most")
        }
        FindingKind::PointNumbers => points(
            "has a position or a weight that is not a number. It is written to the file as it is",
            "have a position or a weight that is not a number. They are written to the file as they are",
        ),
        FindingKind::CornerNumbers => faces(
            "has a UV or a normal that is not a number. It is written to the file as it is",
            "have a UV or a normal that is not a number. They are written to the file as they are",
        ),
        FindingKind::FoldedFaces => faces(
            "would fold over itself in the game: the triangles the file makes of it do not fill its outline. Cut it \
             into smaller faces",
            "would fold over themselves in the game: the triangles the file makes of them do not fill their \
             outlines. Cut them into smaller faces",
        ),
        FindingKind::WoundAgainst => edges(
            "joins two faces that look to opposite sides: one of them is inside out",
            "join two faces that look to opposite sides: one of the two is inside out",
        ),
        FindingKind::NormalsAgainst => faces(
            "has a normal that points to its back: it is lit from the wrong side there",
            "have a normal that points to their back: they are lit from the wrong side there",
        ),
        FindingKind::OpenEdges => format!(
            "{}, along {}. That is often meant, as around a blade or a cloak",
            edges(
                "has a face on one side only",
                "have a face on one side only"
            ),
            some(more, "border", "borders")
        ),
        FindingKind::ForkedEdges => edges(
            "has more than two faces along it",
            "have more than two faces along them",
        ),
        FindingKind::UnusedPoints => points(
            "is not part of any face: nothing is drawn there",
            "are not part of any face: nothing is drawn there",
        ),
        FindingKind::NoArea => faces(
            "has no area: the game draws nothing for it",
            "have no area: the game draws nothing for them",
        ),
        FindingKind::RepeatedPoints if n == 1 => {
            "1 face uses one point twice. If it has three corners, the game draws nothing for it"
                .to_owned()
        }
        FindingKind::RepeatedPoints => format!(
            "{n} faces use one point twice. The game draws nothing for those of them with three corners"
        ),
        FindingKind::UvSeams => format!(
            "{}: the file holds {costs} for that",
            points("lies on a UV seam", "lie on a UV seam")
        ),
        FindingKind::NormalSeams => format!(
            "{}: the file holds {costs} for that",
            points("lies on a hard edge", "lie on a hard edge")
        ),
        FindingKind::WeightSums => points(
            "has weights that do not add up to 1: the game does not correct that",
            "have weights that do not add up to 1: the game does not correct that",
        ),
    }
}

/// Every edge of `edges` with the two ends of the run it lies on: the run goes on through each point that was not
/// `kept` and that just two of the edges meet at. An edge on a run without two such ends is left out.
fn runs(edges: &[Edge], kept: impl Fn(PointId) -> bool) -> HashMap<Edge, Edge> {
    let mut beside: HashMap<PointId, Vec<PointId>> = HashMap::new();
    for &(a, b) in edges {
        beside.entry(a).or_default().push(b);
        beside.entry(b).or_default().push(a);
    }
    let mut out: HashMap<Edge, Edge> = HashMap::with_capacity(edges.len());
    let mut seen: HashSet<Edge> = HashSet::with_capacity(edges.len());
    for &start in edges {
        if !seen.insert(start) {
            continue;
        }
        let mut run = vec![start];
        let ends = [(start.1, start.0), (start.0, start.1)].map(|(mut from, mut to)| {
            while !kept(to) {
                let next = match beside[&to][..] {
                    [a, b] => {
                        if a == from {
                            b
                        } else {
                            a
                        }
                    }
                    _ => return None,
                };
                let edge = topo::edge(to, next);
                if !seen.insert(edge) {
                    return None;
                }
                run.push(edge);
                (from, to) = (to, next);
            }
            Some(to)
        });
        if let [Some(a), Some(b)] = ends {
            out.extend(run.into_iter().map(|e| (e, topo::edge(a, b))));
        }
    }
    out
}

/// The part of each finding of `after` that `before` did not have. An edge that was cut into shorter ones, or that
/// several became, is the same edge still: a cut through the border of a cloak opens nothing.
fn fresh(before: (&EditMesh, &[Found]), after: (&EditMesh, Vec<Found>)) -> Vec<Finding> {
    let edges_of = |items: &[Item]| -> Vec<Edge> {
        (items.iter())
            .filter_map(|i| match i.on {
                On::Edge(e) => Some(e),
                _ => None,
            })
            .collect()
    };
    let mut out = Vec::new();
    for mut found in after.1 {
        if let Some(was) = before.1.iter().find(|f| f.kind == found.kind) {
            let had: HashSet<On> = was.items.iter().map(|i| i.on).collect();
            let old: HashSet<Edge> =
                runs(&edges_of(&was.items), |p| after.0.points.contains_key(&p))
                    .into_values()
                    .collect();
            let now = runs(&edges_of(&found.items), |p| {
                before.0.points.contains_key(&p)
            });
            found.items.retain(|item| {
                let same =
                    matches!(item.on, On::Edge(e) if now.get(&e).is_some_and(|r| old.contains(r)));
                !same && !had.contains(&item.on)
            });
            // About the mesh as a whole, and so before the edit too; or nothing new in it.
            if found.items.is_empty() {
                continue;
            }
        }
        out.push(finding(&found));
    }
    out
}

fn bits3(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

/// The bones a skin follows and by how much, whatever slots they stand in: a mix lists the strongest first.
fn follows(skin: &Skin) -> [(u32, u8); 3] {
    let mut out = [0, 1, 2].map(|slot| match skin.weights[slot] {
        0.0 => (0, 0),
        weight => (weight.to_bits(), skin.bones[slot]),
    });
    out.sort_unstable();
    out
}

fn same_corner(a: &Corner, b: &Corner) -> bool {
    a.point == b.point && by_uv(a, b).is_eq() && by_normal(a, b).is_eq()
}

/// What the edit that made `after` of `before` did. `before` is the mesh as it was taken from its file or last baked
/// to one: that is the file its places are of.
pub fn review(before: &EditMesh, after: &EditMesh) -> Review {
    let (was, now) = (look(before), look(after));
    let skins: HashSet<[(u32, u8); 3]> = (before.points.values())
        .filter_map(|p| p.skin.as_ref().map(follows))
        .collect();
    let (mut new_points, mut moved_points) = (0, 0);
    let (mut mixed, mut reweighed, mut off) = (0, 0, 0);
    let (mut complete, mut frames_moved) = (true, 0);
    for (id, point) in &after.points {
        let skin = point.skin.as_ref().map(Skin::bits);
        off += usize::from(!point.skin.as_ref().is_some_and(adds_up));
        if let Some(old) = before.points.get(id) {
            moved_points += usize::from(bits3(old.at) != bits3(point.at));
            reweighed += usize::from(old.skin.as_ref().map(Skin::bits) != skin);
            let same =
                (old.frames.iter().map(|f| bits3(*f))).eq(point.frames.iter().map(|f| bits3(*f)));
            frames_moved += usize::from(!same);
        } else {
            new_points += 1;
            mixed +=
                usize::from((point.skin.as_ref()).is_some_and(|s| !skins.contains(&follows(s))));
            complete &= point.frames.len() == after.frame_keys.len();
        }
    }
    let gone_points = (before.points.keys())
        .filter(|id| !after.points.contains_key(id))
        .count();

    let (mut new_faces, mut changed_faces) = (0, 0);
    let (mut kept_faces, mut kept_in_place, mut lost_faces) = (0, true, 0);
    for (id, face) in &after.faces {
        let Some(old) = before.faces.get(id) else {
            new_faces += 1;
            continue;
        };
        let lost = old.place != NO_PLACE && face.place == NO_PLACE;
        lost_faces += usize::from(lost);
        let same_length = old.corners.len() == face.corners.len();
        let mut pairs = old.corners.iter().zip(&face.corners);
        if same_length && pairs.clone().all(|(a, b)| a.point == b.point) {
            kept_faces += 1;
            kept_in_place &= !lost;
        }
        changed_faces += usize::from(!same_length || !pairs.all(|(a, b)| same_corner(a, b)));
    }
    let gone_faces = (before.faces.keys())
        .filter(|id| !after.faces.contains_key(id))
        .count();

    let named = |mesh: &EditMesh| -> HashSet<u32> {
        (mesh.faces.values().flat_map(|f| &f.corners))
            .map(|c| c.vertex)
            .filter(|v| *v != NO_PLACE)
            .collect()
    };
    let still = named(after);
    let lost_vertices = named(before).iter().filter(|v| !still.contains(v)).count();

    let mut out = Review {
        before: was.tally,
        after: now.tally,
        new_points,
        gone_points,
        moved_points,
        new_faces,
        gone_faces,
        changed_faces,
        bones: (after.kind == Kind::Character).then_some(BoneReview {
            new_points,
            mixed,
            changed: reweighed,
            off,
            add_up: off == 0,
        }),
        frames: (!after.frame_keys.is_empty()).then_some(FrameReview {
            frames: after.frame_keys.len(),
            new_points,
            complete,
            moved: frames_moved,
        }),
        places: PlaceReview {
            kept_faces,
            kept_in_place,
            lost_faces,
            lost_vertices,
            // A face or a vertex that lost its place says the same: the file it had the place in is not the one
            // that is written. (Seen on a client's mesh with vertices that repeat another: an edge dissolved
            // there said both "18 vertices lost their place" and "every vertex still has its place".)
            rebuilt: was.tally.triangles != now.tally.triangles
                || out_of_place(after)
                || lost_faces + lost_vertices > 0,
        },
        findings: fresh((before, &was.found), (after, now.found)),
        lines: Vec::new(),
    };
    let same_head = before.frame_keys == after.frame_keys
        && before.span == after.span
        && before.bones == after.bones;
    out.lines = lines(&out, same_head);
    out
}

/// Whether the mesh no longer fits the vertices and triangles of its file, as `file::patched` asks it: a face or a
/// corner has no place there, or two corners of one vertex differ.
fn out_of_place(mesh: &EditMesh) -> bool {
    let mut owner: HashMap<u32, &Corner> = HashMap::new();
    mesh.faces.values().any(|face| {
        face.place == NO_PLACE
            || (face.corners.iter()).any(|c| {
                c.vertex == NO_PLACE || !same_corner(owner.entry(c.vertex).or_insert(c), c)
            })
    })
}

/// The review in words. `same_head`: the mesh's frame keys, span and bones are as they were.
fn lines(r: &Review, same_head: bool) -> Vec<String> {
    let mut out = Vec::new();
    let (b, a) = (&r.before, &r.after);
    let mut counted = |what: &str, was: usize, now: usize| {
        if was != now {
            out.push(format!("{what}: {was} before, {now} now"));
        }
    };
    counted("Points", b.points, a.points);
    counted("Faces", b.faces, a.faces);
    counted("Triangles in the file", b.triangles, a.triangles);
    counted("Vertices in the file", b.vertices, a.vertices);
    counted("Points on a UV seam", b.uv_seams, a.uv_seams);
    counted("Points on a hard edge", b.normal_seams, a.normal_seams);
    counted(
        "Edges with a face on one side only",
        b.open_edges,
        a.open_edges,
    );
    if r.moved_points > 0 {
        out.push(format!("{} moved", some(r.moved_points, "point", "points")));
    }
    if r.changed_faces > 0 {
        out.push(format!(
            "{} other corners, UVs or normals than before",
            some(r.changed_faces, "face has", "faces have")
        ));
    }
    let reweighed = r.bones.map_or(0, |b| b.changed);
    let frames_moved = r.frames.map_or(0, |f| f.moved);
    let p = &r.places;
    let changed = !out.is_empty()
        || !same_head
        || reweighed + frames_moved + p.lost_faces + p.lost_vertices > 0
        || r.new_points + r.gone_points + r.new_faces + r.gone_faces > 0;
    if !changed {
        return vec!["Nothing changed".to_owned()];
    }
    if let Some(bones) = &r.bones {
        if bones.new_points > 0 {
            out.push(format!(
                "{}, {} of them with weights mixed from the points around",
                some(bones.new_points, "new point", "new points"),
                bones.mixed
            ));
        }
        if bones.changed > 0 {
            out.push(format!(
                "{} other bones or weights than before",
                some(bones.changed, "point follows", "points follow")
            ));
        }
        out.push(if bones.add_up {
            "The weights of every point add up to 1".to_owned()
        } else {
            words(FindingKind::WeightSums, bones.off, 0)
        });
    }
    if let Some(frames) = &r.frames {
        if frames.new_points > 0 {
            out.push(format!(
                "{} {} a position in {} of the mesh",
                some(frames.new_points, "new point", "new points"),
                match (frames.complete, frames.new_points) {
                    (true, 1) => "has",
                    (true, _) => "all have",
                    (false, 1) => "does not have",
                    (false, _) => "do not all have",
                },
                match frames.frames {
                    1 => "the 1 vertex frame".to_owned(),
                    n => format!("each of the {n} vertex frames"),
                }
            ));
        }
        out.push(match frames.moved {
            0 => "No point that was there before moved in a vertex frame".to_owned(),
            n => format!(
                "{} there before moved in the vertex frames",
                some(n, "point that was", "points that were")
            ),
        });
    }
    if p.lost_faces + p.lost_vertices > 0 {
        out.push(format!(
            "{} and {} lost their place in the file",
            some(p.lost_faces, "face", "faces"),
            some(p.lost_vertices, "vertex", "vertices")
        ));
    }
    out.push(if p.rebuilt {
        "The file is written anew as a whole".to_owned()
    } else {
        "Every face and vertex still has its place in the file".to_owned()
    });
    out.extend((r.findings.iter()).map(|f| format!("New with this edit: {}", f.words)));
    out
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;

//! The source mesh a model is edited as, and its way to and from the client's files.
//!
//! A game file holds vertices and triangles, named by their place in the file. Editing needs more: a point that is
//! one thing although the file stores it three times (once for each UV or normal it has), faces of more than three
//! corners, and names that stay when something before them is removed. So an item mesh (`.3DO`) or a character mesh
//! (`.3DC`) is taken into an [`EditMesh`]: points with an id each, faces with an id each, and on every corner of a face
//! its own UV and normal. Ids are never given twice in one mesh.
//!
//! [`file`] takes a file in and bakes the mesh back out; [`ops`] holds the edits, each a value that can be written
//! down and made again; [`wire`] is the mesh as the editing view is sent it.
//!
//! The axes are the file's own, as stored: nothing here mirrors or renames them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{FormatError, Result};

pub mod check;
pub mod clip;
mod clip_fit;
pub mod curve;
pub mod file;
pub mod ops;
mod ops_cut;
mod ops_fill;
mod ops_shape;
mod ops_soft;
pub mod project;
pub mod stack_bend;
pub mod stack_bool;
pub mod stack_shape;
mod topo;
mod weights;
pub mod wire;

pub type PointId = u32;
pub type FaceId = u32;

/// The most faces a modifier or a curve builds ([`stack_shape`], [`stack_bool`], [`curve`]). What would hold more is
/// refused before anything is built, with the number it would hold: twice what the game's file takes as triangles,
/// so the stack's memory is bounded and a result that could never be exported is not waited for.
pub const MOST_BUILT: usize = 400_000;

/// A corner or a face that has no place in the file the mesh was last baked to.
pub const NO_PLACE: u32 = u32::MAX;

pub(crate) fn refuse(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

/// Which of the client's two skinless or skinned mesh files the mesh is baked to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A `.3DO` item mesh: no bones, and vertex frames after its triangles.
    Item,
    /// A `.3DC` character mesh: a palette of bones, three bones and weights a vertex.
    Character,
}

/// The three bones a point follows and how much each. A weight of 0 names no bone: the client does not read it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub bones: [u8; 3],
    pub weights: [f32; 3],
}

impl Skin {
    pub(crate) fn bits(&self) -> [u32; 6] {
        let w = self.weights.map(f32::to_bits);
        // A bone of weight 0 is not read by the client, so two skins that differ only there are one.
        let b = |i: usize| {
            if i > 0 && self.weights[i] == 0.0 {
                0
            } else {
                u32::from(self.bones[i])
            }
        };
        [w[0], w[1], w[2], b(0), b(1), b(2)]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub at: [f32; 3],
    /// A character mesh's point; `None` in an item mesh.
    pub skin: Option<Skin>,
    /// Its position in each vertex frame of an item mesh.
    pub frames: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Corner {
    pub point: PointId,
    pub uv: [f32; 2],
    pub normal: [f32; 3],
    /// Its normal in each vertex frame.
    pub frame_normals: Vec<[f32; 3]>,
    /// The vertex of the file it was last read from or baked to, or [`NO_PLACE`].
    pub vertex: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    /// Three or more, in the order the file winds them.
    pub corners: Vec<Corner>,
    /// The first triangle of the file it was last read from or baked to (one of more than three corners lies there as
    /// a fan of triangles, one after the other), or [`NO_PLACE`].
    pub place: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditMesh {
    pub kind: Kind,
    pub points: BTreeMap<PointId, Point>,
    pub faces: BTreeMap<FaceId, Face>,
    next_point: PointId,
    next_face: FaceId,
    /// An item mesh's vertex frames: each frame's key, and the span before them.
    pub frame_keys: Vec<i32>,
    pub span: i32,
    /// A character mesh's palette: how many bones a point may name.
    pub bones: usize,
}

/// The most points or faces a source mesh holds: far above what a file can take, so a bake refuses first and says why.
const MOST: u32 = 4_000_000;

impl EditMesh {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            points: BTreeMap::new(),
            faces: BTreeMap::new(),
            next_point: 0,
            next_face: 0,
            frame_keys: Vec::new(),
            span: 0,
            bones: 0,
        }
    }

    pub(crate) fn add_point(&mut self, point: Point) -> Result<PointId> {
        if self.next_point >= MOST {
            return Err(refuse("The mesh holds too many points to edit"));
        }
        let id = self.next_point;
        self.next_point += 1;
        self.points.insert(id, point);
        Ok(id)
    }

    pub(crate) fn add_face(&mut self, face: Face) -> Result<FaceId> {
        if self.next_face >= MOST {
            return Err(refuse("The mesh holds too many faces to edit"));
        }
        let id = self.next_face;
        self.next_face += 1;
        self.faces.insert(id, face);
        Ok(id)
    }

    pub(crate) fn point(&self, id: PointId) -> Result<&Point> {
        self.points.get(&id).ok_or_else(|| gone("point", id))
    }

    pub(crate) fn face(&self, id: FaceId) -> Result<&Face> {
        self.faces.get(&id).ok_or_else(|| gone("face", id))
    }

    /// The triangles the file would hold: a face of more corners counts as a fan of them.
    pub fn triangles(&self) -> usize {
        self.faces
            .values()
            .map(|f| f.corners.len().saturating_sub(2))
            .sum()
    }

    /// Points no face uses are dropped: a file's vertex that no triangle names is never drawn.
    pub(crate) fn drop_unused_points(&mut self) -> usize {
        let used: std::collections::BTreeSet<PointId> = self
            .faces
            .values()
            .flat_map(|f| f.corners.iter().map(|c| c.point))
            .collect();
        let before = self.points.len();
        self.points.retain(|id, _| used.contains(id));
        before - self.points.len()
    }

    /// Every corner names a point that is there and every face has three corners or more.
    pub(crate) fn check(&self) -> Result<()> {
        for (id, face) in &self.faces {
            if face.corners.len() < 3 {
                return Err(refuse(format!(
                    "Face {id} would have fewer than three corners"
                )));
            }
            for corner in &face.corners {
                let point = self.point(corner.point)?;
                if corner.frame_normals.len() != self.frame_keys.len()
                    || point.frames.len() != self.frame_keys.len()
                {
                    return Err(refuse(format!(
                        "Face {id} does not fit the mesh's vertex frames"
                    )));
                }
            }
        }
        Ok(())
    }
}

fn gone(what: &str, id: u32) -> FormatError {
    refuse(format!(
        "The {what} {id} is no longer in the model: it changed since it was selected. Select again"
    ))
}

/// A number an edit made, as a file holds it; one too large for the file is refused, never written as infinity.
pub(crate) fn held(value: f64) -> Result<f32> {
    let held = value as f32;
    if !held.is_finite() {
        return Err(refuse(
            "The edit would give a number too large for the file: nothing was made",
        ));
    }
    Ok(held)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod unsafe_tests;

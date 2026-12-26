//! A source mesh of a scene and the steps that change it: the three a model document has always had.
//!
//! A mesh along its steps is a file the game's reader takes and, from the first edit of its points and faces on, the
//! mesh with ids that those edits name ([`MeshNow`]). The steps ([`MeshStep`]): the whole mesh reshaped (no count
//! changes), the whole mesh taken from a model file, one edit of points and faces. Each is made by the code a model
//! document makes it with, in the same order, so the same steps on the same file give the same bytes here and there.
//!
//! The bytes of a file a step brings along are not in the step: it names them by their SHA-256, and whoever makes
//! the step again holds them ([`Blobs`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_base::crypto::sha256;

use crate::edit::ops::{Op, Outcome};
use crate::edit::{EditMesh, Kind, file, refuse};
use crate::error::Result;
use crate::legacy::convert::{self, Reshape};

/// Files that steps name, by their SHA-256 in hex.
pub type Blobs = BTreeMap<String, Arc<Vec<u8>>>;

/// The name steps know `bytes` by.
pub fn blob_name(bytes: &[u8]) -> String {
    crate::edit::project::hex(&sha256(bytes))
}

/// `bytes` among `blobs`; the name to put in a step.
pub fn keep_blob(blobs: &mut Blobs, bytes: Vec<u8>) -> String {
    let name = blob_name(&bytes);
    blobs.entry(name.clone()).or_insert_with(|| Arc::new(bytes));
    name
}

pub(crate) fn blob<'a>(blobs: &'a Blobs, name: &str) -> Result<&'a Arc<Vec<u8>>> {
    blobs.get(name).ok_or_else(|| {
        refuse(format!(
            "The file a step names ({}...) is not with the project: the step cannot be made",
            &name[..name.len().min(12)]
        ))
    })
}

/// A source mesh as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshNow {
    pub kind: Kind,
    /// The file the game's reader takes.
    pub bytes: Arc<Vec<u8>>,
    /// The mesh with ids, from the first edit of points and faces on.
    pub mesh: Option<Arc<EditMesh>>,
    /// Where it came from, in words: a primitive's kind, or a file's name.
    pub from: String,
    /// One more whenever the mesh is taken whole from another file: the ids of points and faces start anew then.
    pub era: u32,
}

/// One step on one source mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum MeshStep {
    /// Positions, normals and UVs moved: no count changes.
    Reshape { edit: Reshape },
    /// The whole mesh taken from the model file `from`, whose mesh file is `blob`.
    Replace { from: String, blob: String },
    /// Points and faces edited, each named by its id.
    Edit { op: Op },
}

/// A step made: the mesh after it, what the step said, and what an edit made or left selected.
#[derive(Debug, Clone, PartialEq)]
pub struct Stepped {
    pub mesh: MeshNow,
    pub notes: Vec<String>,
    pub outcome: Option<Outcome>,
}

impl MeshNow {
    /// The file `bytes` as a source mesh, checked by the game's reader.
    pub fn of_file(kind: Kind, bytes: Arc<Vec<u8>>, from: &str) -> Result<Self> {
        file::counts(kind, &bytes)?;
        Ok(Self {
            kind,
            bytes,
            mesh: None,
            from: from.to_owned(),
            era: 0,
        })
    }

    /// The mesh with ids: the one carried, or the file read as one.
    pub fn source(&self) -> Result<Arc<EditMesh>> {
        match &self.mesh {
            Some(mesh) => Ok(Arc::clone(mesh)),
            None => Ok(Arc::new(file::take(self.kind, &self.bytes)?)),
        }
    }

    /// The mesh with `step` made. Refused, nothing is made.
    pub fn stepped(&self, step: &MeshStep, blobs: &Blobs) -> Result<Stepped> {
        match step {
            MeshStep::Reshape { edit } => {
                let made = convert::reshape(&self.bytes, edit)?;
                // The mesh keeps its ids and reads its numbers again where its corners lie in the file.
                let mesh = match &self.mesh {
                    Some(mesh) => {
                        let mut mesh = (**mesh).clone();
                        file::follow(&mut mesh, &made.bytes)?.then(|| Arc::new(mesh))
                    }
                    None => None,
                };
                Ok(Stepped {
                    mesh: MeshNow {
                        bytes: Arc::new(made.bytes),
                        mesh,
                        ..self.clone()
                    },
                    notes: made.notes,
                    outcome: None,
                })
            }
            MeshStep::Replace { from, blob: name } => {
                let bytes = Arc::clone(blob(blobs, name)?);
                file::counts(self.kind, &bytes)?;
                Ok(Stepped {
                    mesh: MeshNow {
                        kind: self.kind,
                        bytes,
                        mesh: None,
                        from: from.clone(),
                        era: self.era + 1,
                    },
                    notes: Vec::new(),
                    outcome: None,
                })
            }
            MeshStep::Edit { op } => {
                let mut mesh = match &self.mesh {
                    Some(mesh) => (**mesh).clone(),
                    None => file::take(self.kind, &self.bytes)?,
                };
                let outcome = op.on(&mut mesh)?;
                let baked = file::bake(&mut mesh, &self.bytes)?;
                Ok(Stepped {
                    mesh: MeshNow {
                        bytes: Arc::new(baked.bytes),
                        mesh: Some(Arc::new(mesh)),
                        ..self.clone()
                    },
                    notes: baked.notes,
                    outcome: Some(outcome),
                })
            }
        }
    }
}

impl MeshStep {
    pub fn words(&self) -> String {
        match self {
            MeshStep::Reshape { edit } => edit.words(),
            MeshStep::Replace { from, .. } => format!("Replaced from {from}"),
            MeshStep::Edit { op } => op.words(),
        }
    }
}

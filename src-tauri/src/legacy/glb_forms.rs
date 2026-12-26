//! The kinds of file a model is exported as. The studio makes one `.glb` of a model ([`super::glb`]); a `.gltf`, an
//! `.fbx` and an `.obj` are written from that `.glb`, each with the files it keeps beside itself, and each says what
//! of the `.glb` it cannot hold.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use studio_formats::model::glb::{to_fbx, to_gltf, to_obj};

use super::glb::refuse;
use crate::error::CommandResult;
use crate::state::AppState;

/// What a model is exported as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelForm {
    /// One file, everything in it.
    #[default]
    Glb,
    /// The `.glb`'s JSON as text, its numbers in a `.bin`, its pictures as files.
    Gltf,
    /// Text FBX 7.4, its pictures as files.
    Fbx,
    /// Meshes and pictures only, with an `.mtl`.
    Obj,
}

/// A model as the files of one kind.
pub(super) struct Files {
    /// The file the user names first, those beside it after: each a name and its bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// What the kind cannot hold of the `.glb`.
    pub lost: Vec<String>,
    /// What is good to know of the kind.
    pub notes: Vec<String>,
}

impl ModelForm {
    pub fn ending(self) -> &'static str {
        match self {
            Self::Glb => "glb",
            Self::Gltf => "gltf",
            Self::Fbx => "fbx",
            Self::Obj => "obj",
        }
    }

    /// The kind with its article, to start a sentence.
    pub(super) fn a(self) -> &'static str {
        match self {
            Self::Glb => "A .glb",
            Self::Gltf => "A .gltf",
            Self::Fbx => "An .fbx",
            Self::Obj => "An .obj",
        }
    }

    /// The name before the ending of `target`, which the files beside it are named by; refused when `target` does
    /// not end as this kind does, so that no file is written under an ending that is not its own.
    pub(super) fn stem(self, target: &Path) -> CommandResult<String> {
        let ending = target.extension().and_then(|e| e.to_str());
        let stem = target.file_stem().and_then(|s| s.to_str());
        match (ending, stem) {
            (Some(ending), Some(stem)) if ending.eq_ignore_ascii_case(self.ending()) => {
                Ok(stem.to_owned())
            }
            _ => Err(refuse(format!(
                "The file must be named with the ending .{}. Nothing was written.",
                self.ending()
            ))),
        }
    }

    /// `glb` as this kind's files, named `stem`.
    pub(super) fn files(self, glb: Vec<u8>, stem: &str) -> CommandResult<Files> {
        let (files, lost, notes) = match self {
            Self::Glb => (vec![(format!("{stem}.glb"), glb)], Vec::new(), Vec::new()),
            Self::Gltf => (to_gltf::split(&glb, stem)?, Vec::new(), Vec::new()),
            Self::Fbx => {
                let made = to_fbx::write(&glb, stem)?;
                let note = "The .fbx is text, version 7.4, Y up, one unit a metre.".to_owned();
                (made.files, made.lost, vec![note])
            }
            Self::Obj => {
                let made = to_obj::write(&glb, stem)?;
                (made.files, made.lost, Vec::new())
            }
        };
        Ok(Files { files, lost, notes })
    }
}

/// Where each of `files` goes: beside `target`, which is the first of them. Refused, before anything is written,
/// when one is there already or is a place the studio never writes.
pub(super) fn places(
    state: &AppState,
    target: &Path,
    files: &[(String, Vec<u8>)],
) -> CommandResult<Vec<PathBuf>> {
    let folder = target.parent().unwrap_or(Path::new(""));
    let mut places = Vec::with_capacity(files.len());
    for (name, _) in files {
        let place = studio_formats::disk::below(folder, name);
        super::import::refuse_key(&place).map_err(|_| {
            refuse("A place holding key material was chosen: the studio never writes a model there. Nothing was written.")
        })?;
        crate::project::refuse_export_into(state, &place, "The file")?;
        if place.exists() {
            return Err(refuse(format!(
                "{} is there already: a model is exported as a new file only. Nothing was written: pick another name.",
                crate::file_io::shown(&place)
            )));
        }
        places.push(place);
    }
    Ok(places)
}

/// Writes every file, each a new one; a failure removes those this call wrote before it, so that no half of a
/// model is left behind.
pub(super) fn write_all(places: &[PathBuf], files: &[(String, Vec<u8>)]) -> CommandResult<()> {
    for (i, (place, (_, bytes))) in places.iter().zip(files).enumerate() {
        if let Err(e) = crate::file_io::write_new(place, bytes) {
            for written in &places[..i] {
                if let Err(left) = std::fs::remove_file(written) {
                    tracing::warn!(
                        "{} could not be removed after a failed export: {left}",
                        written.display()
                    );
                }
            }
            return Err(e);
        }
    }
    Ok(())
}

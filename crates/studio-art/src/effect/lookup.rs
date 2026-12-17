//! The client files an effect's stored names stand for. Paths are relative to the data root, with no `data\` prefix: a
//! texture is `Effect\DDS\<name>` whatever folder the effect sits in; an EFT's mesh is `<EFT folder>\3DE\<name>`.

use crate::file_name::{decode_ansi, name_problem};

/// Where EFT and Seff textures live.
const EFFECT_TEXTURE_FOLDER: &[u8] = b"Effect\\DDS\\";
/// The mesh folder of an EFT directly in `Effect`.
pub const EFFECT_MESH_FOLDER: &[u8] = b"Effect\\3DE\\";

/// The file a stored name stands for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryLookup {
    /// Its path, for display and for finding it.
    pub path: String,
    /// Why no file can have this path; the game then finds nothing.
    pub refused: Option<&'static str>,
}

fn lookup(path: &[u8]) -> EntryLookup {
    EntryLookup {
        path: decode_ansi(path),
        refused: name_problem(path),
    }
}

/// An EFT or Seff texture name as the game asks for it: `Effect\DDS\<name>`.
pub fn effect_texture_lookup(name: &[u8]) -> EntryLookup {
    lookup(&[EFFECT_TEXTURE_FOLDER, name].concat())
}

/// An EFT mesh name under a mesh folder (ending in a backslash, as [`effect_mesh_folder`] gives it).
pub fn effect_mesh_lookup_in(folder: &[u8], name: &[u8]) -> EntryLookup {
    lookup(&[folder, name].concat())
}

/// The mesh folder of the EFT at `eft_path`: `3DE` beside it, with a trailing backslash.
pub fn effect_mesh_folder(eft_path: &[u8]) -> Vec<u8> {
    match eft_path.iter().rposition(|&b| b == b'\\') {
        Some(at) => [&eft_path[..=at], b"3DE\\"].concat(),
        None => b"3DE\\".to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stands_for_a_file_below_the_effect_folder() {
        assert_eq!(
            effect_texture_lookup(b"fog.dds").path,
            r"Effect\DDS\fog.dds"
        );
        assert_eq!(
            effect_mesh_folder(br"Effect\Monster\x.EFT"),
            br"Effect\Monster\3DE\"
        );
        assert_eq!(effect_mesh_folder(b"x.EFT"), br"3DE\");
        assert!(effect_texture_lookup(b"a?.dds").refused.is_some());
    }
}

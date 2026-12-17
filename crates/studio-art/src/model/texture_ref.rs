//! Which client file a scene model's texture name stands for.
//!
//! SMOD, DG and VANI meshes name a texture ("x.tga", "x.DDS"); the game reads it as `Entity\Texture\<name>`, its last three
//! characters replaced by "dds". A texture that is not there leaves the mesh drawn untextured.

use std::sync::Arc;

use crate::file_name::{decode_ansi, name_problem};

/// The folder scene textures load from.
pub const SCENE_TEXTURE_FOLDER: &[u8] = b"Entity\\Texture";

/// A texture a model names and the client file it stands for.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureRef {
    /// The name as stored in the model, for display (Windows-1252).
    pub name: String,
    /// The stored bytes.
    #[serde(skip)]
    pub name_bytes: Vec<u8>,
    /// The path the game reads (`Entity\Texture\<name with "dds">`), or `None` when the name is refused.
    pub path: Option<String>,
    /// Why the game cannot read this texture at all, when it cannot.
    pub problem: Option<String>,
    /// A .glb's own texture: the entry the names reach is the .glb.
    #[serde(skip)]
    pub image: Option<Arc<EmbeddedImage>>,
}

/// A texture a model file holds itself, level 0 as RGBA.
#[derive(Debug, PartialEq, Eq)]
pub struct EmbeddedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// `name` with its last three characters replaced by "dds", when it has at least `minimum_length`.
pub fn original_dds_name(name: &[u8], minimum_length: usize) -> Vec<u8> {
    let mut out = name.to_vec();
    if out.len() >= minimum_length && out.len() >= 3 {
        let at = out.len() - 3;
        out[at..].copy_from_slice(b"dds");
    }
    out
}

/// Why `name` cannot name a file below the data root: empty, rooted, with a ':' or NUL, or with a part (split at '\' and
/// '/') that is empty, "." or "..", ends in '.' or ' ', or holds `<>"|?*`.
fn asset_name_problem(name: &[u8]) -> Option<&'static str> {
    let separator = |b: u8| b == b'\\' || b == b'/';
    if name.is_empty() || separator(name[0]) || name.contains(&b':') || name.contains(&0) {
        return Some("Asset name must be a relative path without streams");
    }
    let mut parts: Vec<&[u8]> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < name.len() {
        if separator(name[i]) {
            parts.push(&name[start..i]);
            while i < name.len() && separator(name[i]) {
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }
    parts.push(&name[start..]);
    for part in parts {
        if part.is_empty()
            || part == b"."
            || part == b".."
            || matches!(part.last(), Some(b'.' | b' '))
            || part.iter().any(|b| b"<>\"|?*".contains(b))
        {
            return Some("Invalid asset path component");
        }
    }
    None
}

/// Why no client file can have the full path `path`.
fn ansi_name_problem(path: &[u8]) -> Option<&'static str> {
    if path.len() > 240 {
        return Some("the file name is too long");
    }
    name_problem(path)
}

/// The texture a SMOD, DG or VANI mesh names (non-empty), with the file the game reads for it.
pub fn scene_texture(name: &[u8]) -> TextureRef {
    let rewritten = original_dds_name(name, 5);
    let mut texture = TextureRef {
        name: decode_ansi(name),
        name_bytes: name.to_vec(),
        path: None,
        problem: None,
        image: None,
    };
    if let Some(problem) = asset_name_problem(&rewritten) {
        texture.problem = Some(format!(
            "Invalid texture name '{}': {problem}",
            decode_ansi(&rewritten)
        ));
        return texture;
    }
    let mut path = SCENE_TEXTURE_FOLDER.to_vec();
    path.push(b'\\');
    path.extend_from_slice(&rewritten);
    if let Some(problem) = ansi_name_problem(&path) {
        texture.problem = Some(format!("{problem}: {}", decode_ansi(&path)));
        return texture;
    }
    texture.path = Some(decode_ansi(&path));
    texture
}

/// Any file the game reads by its full path, or why the name is refused.
pub fn asset_ref(path: &[u8]) -> TextureRef {
    let mut asset = TextureRef {
        name: decode_ansi(path),
        name_bytes: path.to_vec(),
        path: None,
        problem: None,
        image: None,
    };
    if let Some(problem) = asset_name_problem(path).or_else(|| ansi_name_problem(path)) {
        asset.problem = Some(format!("{problem}: {}", asset.name));
        return asset;
    }
    asset.path = Some(asset.name.clone());
    asset
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_last_three_characters_become_dds() {
        assert_eq!(original_dds_name(b"wall.tga", 5), b"wall.dds");
        assert_eq!(original_dds_name(b"wall.psd", 5), b"wall.dds");
        assert_eq!(original_dds_name(b"a.tg", 5), b"a.tg");
        assert_eq!(original_dds_name(b"texture01", 5), b"texturdds");
        assert_eq!(original_dds_name(b"x.jpeg", 5), b"x.jdds");
    }

    #[test]
    fn bad_names_are_refused_like_the_client() {
        assert!(scene_texture(b"..\\x.tga").problem.is_some());
        assert!(scene_texture(b"c:x.tga").problem.is_some());
        assert!(scene_texture(b"x .tga").problem.is_none());
        assert!(scene_texture(b"dir.\\x.tga").problem.is_some());
        assert!(scene_texture(b"a\\b.tga").problem.is_none());
        assert_eq!(
            asset_name_problem(b"a\\"),
            Some("Invalid asset path component")
        );
        assert_eq!(asset_name_problem(b"a\\\\b"), None);
        assert!(
            scene_texture(b"a/b.tga").problem.is_some(),
            "the pack refuses '/'"
        );
    }
}

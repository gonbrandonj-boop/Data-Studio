//! Pictures the table editor shows beside rows: icon atlases.

use studio_formats::tables::Path as ListPath;
use studio_formats::tables::icons::{IconChoices, atlas_path, is_atlas_file};
use studio_formats::texture::codec::{decode_level, encode_png};
use studio_formats::texture::ktx2::level_size;
use tauri::AppHandle;

use crate::commands::tables::with_doc;
use crate::commands::textures::load;
use crate::error::{CommandError, CommandResult};

/// What the icon picker offers for row `row` (a document index) of the list at `list`: the values its icon can take,
/// each with its cell and the other rows that use it, named by the list's label rule.
#[tauri::command]
pub async fn table_icon_choices(
    app: AppHandle,
    table_id: u64,
    list: ListPath,
    row: usize,
    page: Option<u32>,
) -> CommandResult<IconChoices> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            doc.session
                .icon_choices(&list, row, page)
                .map_err(|e| CommandError::new("invalid_input", e.to_string()))
        })
    })
    .await
}

/// The client paths of an atlas and its fallback; a name that is a path is refused.
pub(crate) fn atlas_paths(file: &str, fallback: Option<&str>) -> CommandResult<Vec<String>> {
    let names = std::iter::once(file).chain(fallback);
    if let Some(bad) = names.clone().find(|f| !is_atlas_file(f)) {
        return Err(CommandError::new(
            "invalid_input",
            format!("Invalid asset path component: {bad:?} is no file of the icon folder"),
        ));
    }
    Ok(names.map(atlas_path).collect())
}

/// Level 0 as PNG of the first atlas that decodes, in the game's order (`name` as the client shows it, then its bytes):
/// one that cannot be read or decoded leaves its place to the next. `None` when none was found; the first error, naming
/// its atlas, when none decodes.
pub(crate) fn first_atlas_png(
    atlases: impl IntoIterator<Item = (String, CommandResult<Vec<u8>>)>,
) -> Option<CommandResult<Vec<u8>>> {
    let mut first_error = None;
    for (name, bytes) in atlases {
        match bytes.and_then(|bytes| atlas_level_png(&bytes)) {
            Ok(png) => return Some(Ok(png)),
            Err(e) => {
                first_error
                    .get_or_insert(CommandError::new(e.code, format!("{name}: {}", e.message)));
            }
        }
    }
    first_error.map(Err)
}

/// An atlas's level 0 as PNG. The codec comes from the bytes, not the name, as the game takes it (a client can ship TGA
/// data as `interface\icon\11.dds`): `load` knows DDS by its magic; the rest is a bitmap by `BM`, else TGA.
fn atlas_level_png(bytes: &[u8]) -> CommandResult<Vec<u8>> {
    let by_content = if bytes.starts_with(b"BM") {
        ".bmp"
    } else {
        ".tga"
    };
    let (_, t) = load(bytes, by_content)?;
    let (w, h) = level_size(t.width, t.height, 0);
    let level = t
        .levels
        .first()
        .ok_or_else(|| CommandError::new("invalid_data", "texture has no levels"))?;
    Ok(encode_png(w, h, &decode_level(t.format, w, h, level)?)?)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn an_atlas_name_that_leaves_the_icon_folder_is_refused() {
        for path in [r"..\x.dds", "..", ".", "", "a/b.dds", r"a\b.dds", "c:x.dds"] {
            for (file, fallback) in [(path, None), ("01.dds", Some(path))] {
                let e = atlas_paths(file, fallback).unwrap_err();
                assert_eq!(e.code, "invalid_input", "{path}");
                assert!(e.message.contains("Invalid asset path component"));
            }
        }
    }

    /// An uncompressed 32-bit TGA, `w` x `h`, top-left origin: no magic, as the client's icon atlases.
    fn tga(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        b.extend_from_slice(&w.to_le_bytes());
        b.extend_from_slice(&h.to_le_bytes());
        b.extend_from_slice(&[32, 0x28]);
        b.resize(18 + 4 * usize::from(w) * usize::from(h), 0x80);
        b
    }

    /// A PNG's width and height (its IHDR).
    fn png_size(png: &[u8]) -> (u32, u32) {
        let be = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (be(16), be(20))
    }

    fn decoded(atlases: Vec<(&str, Vec<u8>)>) -> CommandResult<Vec<u8>> {
        first_atlas_png(atlases.into_iter().map(|(n, b)| (n.to_owned(), Ok(b)))).unwrap()
    }

    #[test]
    fn a_tga_stored_under_a_dds_name_decodes_by_its_bytes() {
        let png = decoded(vec![(r"interface\icon\11.dds", tga(4, 2))]).unwrap();
        assert_eq!(png_size(&png), (4, 2));
    }

    #[test]
    fn an_atlas_that_does_not_decode_leaves_the_fallback_to_draw() {
        let broken = || (r"interface\icon\25.dds", b"DDS broken".to_vec());
        let fallback = (r"interface\icon\icon_somo.dds", tga(2, 1));
        let png = decoded(vec![broken(), fallback]).unwrap();
        assert_eq!(png_size(&png), (2, 1));
        // Nothing to fall back to: the atlas's own error, naming it.
        let e = decoded(vec![broken()]).unwrap_err();
        assert!(
            e.message.contains(r"interface\icon\25.dds"),
            "{}",
            e.message
        );
    }
}

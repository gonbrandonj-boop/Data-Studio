//! A texture that is one of the client's icon sheets, and a part of a level cut out for an export.

use studio_formats::tables::icon_sheets::sheet_columns;
use studio_formats::texture::region::{self, Rect};

use crate::commands::textures::TextureDoc;
use crate::error::{CommandError, CommandResult};

/// The folder of a client the game reads its icon sheets from.
const ICON_FOLDER: &str = r"interface\icon\";

/// The sheet's name when `title` is a file of the client's icon folder itself, not of a folder inside it.
fn sheet_name(title: &str) -> Option<&str> {
    let folder = title.get(..ICON_FOLDER.len())?;
    let same = folder
        .chars()
        .zip(ICON_FOLDER.chars())
        .all(|(a, b)| a.eq_ignore_ascii_case(&b) || (a == '/' && b == '\\'));
    let name = title.get(ICON_FOLDER.len()..)?;
    (same && !name.is_empty() && !name.contains(['/', '\\'])).then_some(name)
}

/// How many icons across the game cuts this texture into, when it is an icon sheet of a client: a file of the
/// client's icon folder that a rule of the client draws icons from (`sheet_columns`), whose size is a whole number
/// of square icons. A picture opened from disk is never taken for a sheet by its name alone.
pub(crate) fn atlas_columns(doc: &TextureDoc) -> Option<u32> {
    if doc.file.is_some() {
        return None;
    }
    let columns = sheet_columns(sheet_name(&doc.title)?)?;
    let (width, height) = (doc.current.width, doc.current.height);
    Rect::icon((width, height), columns, (0, 0)).ok()?;
    Some(columns)
}

/// The part `[x, y, width, height]` of a level of `size` pixels, as its own RGBA picture. Refused when it is empty
/// or reaches past the level: a part is never filled up or cut short.
pub(crate) fn cut(
    rgba: &[u8],
    size: (u32, u32),
    part: [u32; 4],
) -> CommandResult<(u32, u32, Vec<u8>)> {
    let [x, y, width, height] = part;
    let inside = |from: u32, len: u32, of: u32| from.checked_add(len).is_some_and(|end| end <= of);
    if width == 0 || height == 0 || !inside(x, width, size.0) || !inside(y, height, size.1) {
        return Err(CommandError::new(
            "invalid_input",
            format!(
                "The part at {x}, {y} of {width}x{height} pixels is not inside the level of {}x{} pixels",
                size.0, size.1
            ),
        ));
    }
    let rect = Rect {
        x,
        y,
        width,
        height,
    };
    Ok((width, height, region::crop(rgba, size.0, rect)?))
}

/// The level as the page shows it with some channels switched off (`shown`: red, green, blue, alpha), for an
/// export of what is on screen (planeRules.ts `greyOf`, the page's `present`): one colour alone without alpha, or
/// alpha alone, is that channel as grey and opaque; otherwise a colour that is off reads 0 and alpha that is off
/// reads opaque. With all four shown nothing changes.
pub(crate) fn planes(rgba: &mut [u8], shown: [bool; 4]) {
    let [r, g, b, a] = shown;
    if r && g && b && a {
        return;
    }
    let colours = [r, g, b].iter().filter(|on| **on).count();
    let grey = match (colours, a) {
        (1, false) => Some(if r {
            0
        } else if g {
            1
        } else {
            2
        }),
        (0, true) => Some(3),
        _ => None,
    };
    for pixel in rgba.as_chunks_mut::<4>().0 {
        match grey {
            Some(channel) => {
                let value = pixel[channel];
                *pixel = [value, value, value, u8::MAX];
            }
            None => {
                for (value, on) in pixel.iter_mut().zip([r, g, b]) {
                    if !on {
                        *value = 0;
                    }
                }
                if !a {
                    pixel[3] = u8::MAX;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn an_export_takes_the_channels_shown() {
        let of = |shown| {
            let mut rgba = vec![10, 20, 30, 40];
            planes(&mut rgba, shown);
            rgba
        };
        assert_eq!(
            of([true, true, true, true]),
            [10, 20, 30, 40],
            "all four: the level's own pixels"
        );
        assert_eq!(
            of([true, true, true, false]),
            [10, 20, 30, 255],
            "without alpha: opaque"
        );
        assert_eq!(
            of([true, false, false, false]),
            [10, 10, 10, 255],
            "red alone: grey"
        );
        assert_eq!(of([false, true, false, false]), [20, 20, 20, 255]);
        assert_eq!(of([false, false, true, false]), [30, 30, 30, 255]);
        assert_eq!(
            of([false, false, false, true]),
            [40, 40, 40, 255],
            "alpha alone: grey"
        );
        assert_eq!(
            of([true, false, false, true]),
            [10, 0, 0, 40],
            "red with alpha stays red"
        );
        assert_eq!(of([true, true, false, false]), [10, 20, 0, 255]);
        assert_eq!(of([false, false, false, false]), [0, 0, 0, 255]);
    }

    #[test]
    fn a_sheet_is_a_file_of_the_icon_folder_itself() {
        assert_eq!(sheet_name(r"interface\icon\01.dds"), Some("01.dds"));
        assert_eq!(
            sheet_name(r"Interface\Icon\icon_pet.dds"),
            Some("icon_pet.dds")
        );
        assert_eq!(sheet_name("interface/icon/01.dds"), Some("01.dds"));
        assert_eq!(sheet_name(r"interface\icon\old\01.dds"), None);
        assert_eq!(sheet_name(r"interface\icon\"), None);
        assert_eq!(sheet_name(r"item\texture\01.dds"), None);
        assert_eq!(sheet_name("01.dds"), None);
    }

    #[test]
    fn a_part_is_cut_whole_or_refused() {
        // A level of 4x2: each pixel's red is its place.
        let rgba: Vec<u8> = (0..8u8).flat_map(|n| [n, 0, 0, 255]).collect();
        let (w, h, out) = cut(&rgba, (4, 2), [2, 0, 2, 2]).unwrap();
        assert_eq!((w, h), (2, 2));
        let reds: Vec<u8> = out.chunks(4).map(|p| p[0]).collect();
        assert_eq!(reds, [2, 3, 6, 7]);
        // Past the right edge: the next row's pixels must never fill it up.
        for part in [
            [3, 0, 2, 1],
            [0, 1, 1, 2],
            [0, 0, 0, 1],
            [0, 0, 1, 0],
            [u32::MAX, 0, 2, 1],
        ] {
            let e = cut(&rgba, (4, 2), part).unwrap_err();
            assert_eq!(e.code, "invalid_input", "{part:?}");
        }
    }
}

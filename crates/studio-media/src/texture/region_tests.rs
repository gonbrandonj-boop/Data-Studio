//! One rectangle of a picture written over ([`super::region`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::codec::{decode_level, psnr};
use super::ktx2::{TexFormat, level_size};
use super::legacy_write::{Own, write_new};
use super::legacy_write_tests::{dds, each_sample, picture};
use super::region::{Rect, crop, read_level0, write_region};

/// A sheet of `fourcc` (32-bit when `None`), `size` a side with `mips` levels, holding the test picture.
fn sheet(fourcc: Option<&[u8; 4]>, size: u32, mips: u32) -> Vec<u8> {
    let empty = dds(fourcc, size, size, mips);
    super::legacy_write::write(&empty, &picture(size, size))
        .unwrap()
        .bytes
}

/// A picture that fills `rect`: a checker of two colours, opaque.
fn icon(rect: Rect) -> Vec<u8> {
    (0..rect.height)
        .flat_map(|y| (0..rect.width).map(move |x| (x, y)))
        .flat_map(|(x, y)| match (x / 4 + y / 4) % 2 {
            0 => [250, 30, 30, 255],
            _ => [20, 40, 240, 255],
        })
        .collect()
}

/// Where the level bytes of `file` differ, as (level, block x, block y) for a block format of `block` bytes.
fn changed_blocks(
    before: &[u8],
    after: &[u8],
    size: u32,
    mips: u32,
    format: TexFormat,
) -> Vec<(u32, u32, u32)> {
    let (mut at, mut out) = (128, Vec::new());
    for n in 0..mips {
        let (w, h) = level_size(size, size, n);
        let across = w.div_ceil(4);
        for i in 0..across * h.div_ceil(4) {
            let b = at + i as usize * format.block_bytes();
            if before[b..b + format.block_bytes()] != after[b..b + format.block_bytes()] {
                out.push((n, i % across, i / across));
            }
        }
        at += format.level_bytes(w, h);
    }
    assert_eq!(before[at..], after[at..], "the bytes after the levels");
    out
}

#[test]
fn a_cell_of_a_sheet_is_its_rectangle() {
    let cell = |at| Rect::cell((512, 256), (16, 8), at);
    assert_eq!(
        cell((0, 0)).unwrap(),
        Rect {
            x: 0,
            y: 0,
            width: 32,
            height: 32
        }
    );
    assert_eq!(
        cell((15, 7)).unwrap(),
        Rect {
            x: 480,
            y: 224,
            width: 32,
            height: 32
        }
    );
    assert!(
        cell((16, 0))
            .unwrap_err()
            .to_string()
            .contains("no icon at column 16")
    );
    assert!(cell((0, 8)).is_err());
    let odd = Rect::cell((500, 256), (16, 8), (0, 0))
        .unwrap_err()
        .to_string();
    assert!(odd.contains("not a whole number of icons"), "{odd}");
    assert!(Rect::cell((512, 256), (0, 8), (0, 0)).is_err());
}

#[test]
fn an_icon_written_into_a_block_sheet_changes_only_its_own_blocks() {
    for (fourcc, format) in [
        (b"DXT1", TexFormat::Bc1),
        (b"DXT3", TexFormat::Bc2),
        (b"DXT5", TexFormat::Bc3),
    ] {
        let before = sheet(Some(fourcc), 64, 1);
        let rect = Rect {
            x: 16,
            y: 32,
            width: 16,
            height: 16,
        };
        let new = icon(rect);
        let written = write_region(&before, rect, &new).unwrap();
        assert_eq!(written.bytes.len(), before.len());
        assert_eq!(written.bytes[..128], before[..128], "the header");
        let changed = changed_blocks(&before, &written.bytes, 64, 1, format);
        assert!(!changed.is_empty());
        assert!(
            changed
                .iter()
                .all(|&(_, bx, by)| (4..8).contains(&bx) && (8..12).contains(&by)),
            "{fourcc:?}: {changed:?}"
        );
        // The other icons read as they did, pixel for pixel; this one reads as the new picture, as near as blocks hold it.
        let (w, h, old) = read_level0(&before).unwrap();
        let (_, _, now) = read_level0(&written.bytes).unwrap();
        assert_eq!((w, h), (64, 64));
        for (i, (p, q)) in old
            .as_chunks::<4>()
            .0
            .iter()
            .zip(now.as_chunks::<4>().0.iter())
            .enumerate()
        {
            let (x, y) = (i as u32 % 64, i as u32 / 64);
            let inside = (16..32).contains(&x) && (32..48).contains(&y);
            assert!(
                inside || p == q,
                "{fourcc:?}: pixel {x},{y} outside the icon changed"
            );
        }
        assert!(
            psnr(&crop(&now, 64, rect).unwrap(), &new) > 30.0,
            "{fourcc:?}"
        );
        assert!(
            !written.notes.iter().any(|n| n.contains("packed again")),
            "{:?}",
            written.notes
        );
    }
}

#[test]
fn an_icon_that_does_not_end_on_blocks_says_how_many_pixels_beside_it_changed() {
    let before = sheet(Some(b"DXT5"), 64, 1);
    let rect = Rect {
        x: 18,
        y: 18,
        width: 10,
        height: 10,
    };
    let written = write_region(&before, rect, &icon(rect)).unwrap();
    let changed = changed_blocks(&before, &written.bytes, 64, 1, TexFormat::Bc3);
    assert!(
        changed
            .iter()
            .all(|&(_, bx, by)| (4..7).contains(&bx) && (4..7).contains(&by)),
        "{changed:?}"
    );
    assert!(
        written
            .notes
            .iter()
            .any(|n| n.contains("pixels beside it were packed again")),
        "{:?}",
        written.notes
    );
}

#[test]
fn every_smaller_level_takes_the_icon_and_keeps_its_other_blocks() {
    let before = sheet(Some(b"DXT1"), 64, 7);
    let rect = Rect {
        x: 32,
        y: 0,
        width: 32,
        height: 32,
    };
    let written = write_region(&before, rect, &icon(rect)).unwrap();
    assert_eq!(written.bytes.len(), before.len());
    let changed = changed_blocks(&before, &written.bytes, 64, 7, TexFormat::Bc1);
    for n in 0..7u32 {
        let (w, _) = level_size(64, 64, n);
        // The icon is the right half of the upper half: the blocks its pixels are in at this level.
        let (from, to) = ((32 >> n) / 4, ((63 >> n) / 4).min(w.div_ceil(4) - 1));
        let rows = (31 >> n) / 4;
        let level: Vec<_> = changed.iter().filter(|c| c.0 == n).collect();
        assert!(!level.is_empty(), "level {n} did not take the icon");
        assert!(
            level
                .iter()
                .all(|&&(_, bx, by)| (from..=to).contains(&bx) && by <= rows),
            "level {n}: {level:?}"
        );
    }
    // From 4x4 down the level is one block, the other icons' too: what of theirs was packed again is counted and said.
    let note = (written.notes.iter())
        .find(|n| n.contains("6 smaller levels"))
        .unwrap_or_else(|| panic!("{:?}", written.notes));
    assert!(
        note.contains("pixels of the icons beside it were packed again with it"),
        "{note}"
    );
    // A sheet with one level, or an icon that fills whole blocks of every level, says nothing of the kind.
    let flat = write_region(&sheet(Some(b"DXT1"), 64, 1), rect, &icon(rect)).unwrap();
    assert!(
        !flat.notes.iter().any(|n| n.contains("smaller level")),
        "{:?}",
        flat.notes
    );
    // Level 1 reads as the new picture, halved.
    let l1 = decode_level(
        TexFormat::Bc1,
        32,
        32,
        &written.bytes[128 + 2048..128 + 2048 + 512],
    )
    .unwrap();
    let half = crop(
        &l1,
        32,
        Rect {
            x: 16,
            y: 0,
            width: 16,
            height: 16,
        },
    )
    .unwrap();
    assert!(
        half.as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 255 && (p[0] > 100 || p[2] > 100)),
        "the icon's colours"
    );
}

#[test]
fn an_uncompressed_sheet_changes_only_the_icons_own_bytes() {
    let before = sheet(None, 32, 3);
    let rect = Rect {
        x: 8,
        y: 16,
        width: 8,
        height: 8,
    };
    let new = icon(rect);
    let written = write_region(&before, rect, &new).unwrap();
    assert_eq!(written.bytes.len(), before.len());
    for (i, (a, b)) in before
        .iter()
        .zip(&written.bytes)
        .enumerate()
        .skip(128)
        .take(32 * 32 * 4)
    {
        let (x, y) = (((i - 128) / 4 % 32) as u32, ((i - 128) / 4 / 32) as u32);
        let inside = (8..16).contains(&x) && (16..24).contains(&y);
        assert!(
            inside || a == b,
            "byte {i} (pixel {x},{y}) outside the icon changed"
        );
    }
    let (_, _, now) = read_level0(&written.bytes).unwrap();
    assert_eq!(crop(&now, 32, rect).unwrap(), new, "exactly the new pixels");
    assert!(written.notes.iter().any(|n| n.contains("2 smaller levels")));
}

#[test]
fn a_tga_a_bmp_and_a_png_keep_every_other_pixel() {
    for kind in [Own::Tga, Own::Bmp, Own::Png] {
        let before = write_new(kind, &picture(32, 16)).unwrap().bytes;
        let rect = Rect {
            x: 8,
            y: 4,
            width: 8,
            height: 8,
        };
        let new = icon(rect);
        let written = write_region(&before, rect, &new).unwrap();
        let (w, h, old) = read_level0(&before).unwrap();
        let (_, _, now) = read_level0(&written.bytes).unwrap();
        assert_eq!((w, h), (32, 16));
        for (i, (p, q)) in old
            .as_chunks::<4>()
            .0
            .iter()
            .zip(now.as_chunks::<4>().0.iter())
            .enumerate()
        {
            let (x, y) = (i as u32 % 32, i as u32 / 32);
            let inside = (8..16).contains(&x) && (4..12).contains(&y);
            assert!(
                inside || p == q,
                "{kind:?}: pixel {x},{y} outside the icon changed"
            );
        }
        let got = crop(&now, 32, rect).unwrap();
        assert!(
            got.as_chunks::<4>()
                .0
                .iter()
                .zip(new.as_chunks::<4>().0.iter())
                .all(|(p, q)| p[..3] == q[..3]),
            "{kind:?}"
        );
    }
}

#[test]
fn what_cannot_keep_the_rest_is_refused_and_nothing_is_made() {
    let rect = Rect {
        x: 0,
        y: 0,
        width: 8,
        height: 8,
    };
    let jpg = write_new(Own::Jpg, &picture(16, 16)).unwrap().bytes;
    let e = write_region(&jpg, rect, &icon(rect))
        .unwrap_err()
        .to_string();
    assert!(e.contains("a JPG packs the whole picture at once"), "{e}");
    let dxt = sheet(Some(b"DXT1"), 16, 1);
    for outside in [
        Rect { x: 12, ..rect },
        Rect { y: 9, ..rect },
        Rect {
            x: u32::MAX,
            ..rect
        },
        Rect { width: 0, ..rect },
    ] {
        let pixels = vec![0; outside.width as usize * outside.height as usize * 4];
        let e = write_region(&dxt, outside, &pixels)
            .unwrap_err()
            .to_string();
        assert!(e.contains("is not inside the picture of 16x16"), "{e}");
    }
    let e = write_region(&dxt, rect, &[0; 12]).unwrap_err().to_string();
    assert!(e.contains("do not fill the rectangle"), "{e}");
    assert!(write_region(b"not a picture", rect, &icon(rect)).is_err());
    assert!(
        write_region(&dxt[..200], rect, &icon(rect))
            .unwrap_err()
            .to_string()
            .contains("shorter than its levels")
    );
}

/// Real: every icon sheet of the four sample clients takes a new icon in its second cell of 32 pixels, keeps its
/// length and every byte outside the blocks of that cell, and reads the same everywhere else. Prints what the sheets are.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_real_icon_sheet_takes_an_icon_and_keeps_the_rest() {
    let (mut kinds, mut refused, mut wrong) =
        (std::collections::BTreeMap::new(), Vec::new(), Vec::new());
    let ran = each_sample(&[".dds", ".tga", ".bmp", ".png", ".jpg"], |name, bytes| {
        if !name.contains(r"interface\icon\") {
            return;
        }
        let Ok((w, h, old)) = read_level0(bytes) else {
            return refused.push(format!("{name}: does not read"));
        };
        let kind = Own::of(bytes).map_or("?", Own::extension);
        let mips = if kind == "dds" {
            u32::from_le_bytes(bytes[28..32].try_into().unwrap())
        } else {
            0
        };
        let fourcc = if kind == "dds" && bytes[80] & 4 != 0 {
            String::from_utf8_lossy(&bytes[84..88]).into_owned()
        } else {
            String::new()
        };
        *kinds
            .entry(format!("{kind} {fourcc} {w}x{h} mips {mips}"))
            .or_insert(0) += 1;
        if w < 64 || h < 32 {
            return;
        }
        let rect = Rect {
            x: 32,
            y: 0,
            width: 32,
            height: 32,
        };
        let new = icon(rect);
        let written = match write_region(bytes, rect, &new) {
            Ok(w) => w,
            Err(e) => return refused.push(format!("{name}: {e}")),
        };
        let (_, _, now) = read_level0(&written.bytes).unwrap();
        let outside = (old
            .as_chunks::<4>()
            .0
            .iter()
            .zip(now.as_chunks::<4>().0.iter())
            .enumerate())
        .filter(|(i, (p, q))| {
            let (x, y) = (*i as u32 % w, *i as u32 / w);
            p != q && !((32..64).contains(&x) && y < 32)
        })
        .count();
        if outside != 0 {
            wrong.push(format!("{name}: {outside} pixels outside the cell changed"));
        }
        if kind == "dds" && written.bytes.len() != bytes.len() {
            wrong.push(format!("{name}: the file's length changed"));
        }
        if psnr(&crop(&now, w, rect).unwrap(), &new) < 30.0 {
            wrong.push(format!("{name}: the cell does not read as the new icon"));
        }
    });
    assert!(ran);
    for (kind, n) in &kinds {
        println!("{n:5} x {kind}");
    }
    println!("refused: {}", refused.len());
    refused.iter().take(12).for_each(|r| println!("  {r}"));
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(kinds.values().sum::<i32>() > 0, "no icon sheet was found");
}

#[test]
fn an_icon_is_as_high_as_it_is_wide_whatever_the_sheets_height() {
    let at =
        |sheet, columns, at| Rect::icon(sheet, columns, at).map(|r| (r.x, r.y, r.width, r.height));
    // The sheets the sample clients hold: 4, 8 and 16 icons across, 16 down.
    assert_eq!(at((128, 512), 4, (3, 15)).unwrap(), (96, 480, 32, 32));
    assert_eq!(at((256, 512), 8, (7, 15)).unwrap(), (224, 480, 32, 32));
    assert_eq!(at((512, 512), 16, (15, 15)).unwrap(), (480, 480, 32, 32));
    // Episode 4's numbered sheets are half as high: 8 rows of whole icons, not 16 of halves.
    assert_eq!(at((128, 256), 4, (1, 7)).unwrap(), (32, 224, 32, 32));
    assert!(
        at((128, 256), 4, (0, 8))
            .unwrap_err()
            .to_string()
            .contains("4 across and 8 down")
    );
    assert_eq!(at((128, 128), 4, (3, 3)).unwrap(), (96, 96, 32, 32));
    assert_eq!(at((32, 32), 1, (0, 0)).unwrap(), (0, 0, 32, 32));
    // A larger sheet of the same grid has larger icons.
    assert_eq!(at((256, 1024), 4, (1, 1)).unwrap(), (64, 64, 64, 64));
    for (sheet, columns) in [
        ((130, 512), 4),
        ((128, 100), 4),
        ((128, 512), 0),
        ((0, 0), 4),
        ((0, 64), 4),
    ] {
        let e = at(sheet, columns, (0, 0)).unwrap_err().to_string();
        assert!(e.contains("not a whole number of square icons"), "{e}");
    }
}

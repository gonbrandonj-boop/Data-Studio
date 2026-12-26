//! A picture and its strokes ([`super`]) on pictures made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::texture::codec::encode_png;
use studio_formats::texture::region::{Rect, read_level0};

use super::*;

/// A DDS of `side` a side with one level: 4x4 blocks of `fourcc`, or 32 bits a pixel with alpha when `None`. Its
/// pixels are all zero.
pub(crate) fn dds(fourcc: Option<&[u8; 4]>, side: u32) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    let mut put = |at: usize, v: u32| out[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(4, 124);
    put(8, 0x1007);
    put(12, side);
    put(16, side);
    put(76, 32);
    put(108, 0x1000);
    match fourcc {
        Some(cc) => {
            put(80, 0x4);
            out[84..88].copy_from_slice(cc);
        }
        None => {
            put(80, 0x41);
            put(88, 32);
            put(92, 0x00FF_0000);
            put(96, 0x0000_FF00);
            put(100, 0x0000_00FF);
            put(104, 0xFF00_0000);
        }
    }
    out[..4].copy_from_slice(b"DDS ");
    let blocks = (side.div_ceil(4) * side.div_ceil(4)) as usize;
    let bytes = match fourcc {
        Some(b"DXT1") => blocks * 8,
        Some(_) => blocks * 16,
        None => (side * side * 4) as usize,
    };
    out.resize(128 + bytes, 0);
    out
}

/// [`dds`] of DXT1 with every smaller level down to one pixel.
fn with_levels(side: u32) -> Vec<u8> {
    let mut out = dds(Some(b"DXT1"), side);
    out[8..12].copy_from_slice(&0x2_1007u32.to_le_bytes());
    let levels = side.ilog2() + 1;
    out[28..32].copy_from_slice(&levels.to_le_bytes());
    let bytes: usize = (0..levels)
        .map(|n| {
            let s = (side >> n).max(1).div_ceil(4) as usize;
            s * s * 8
        })
        .sum();
    out.resize(128 + bytes, 0);
    out
}

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// `rect` filled with one colour.
pub(crate) fn flat(rect: Rect, colour: [u8; 4]) -> Vec<u8> {
    colour.repeat(rect.pixels())
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

#[test]
fn a_stroke_changes_its_rectangle_and_undo_puts_back_what_was_there() {
    let mut p = Painted::of(dds(None, 32)).unwrap();
    let first = p.pixels().to_vec();
    let at = rect(4, 6, 3, 2);
    assert_eq!(p.stroke(at, &flat(at, RED)).unwrap(), at);
    let after = p.pixels().to_vec();
    let differing = (first.as_chunks::<4>().0.iter())
        .zip(after.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differing, 6);
    assert_eq!(&after[(6 * 32 + 4) * 4..][..4], &RED);
    assert_eq!(p.steps(), (1, 1));
    assert_eq!(p.undo(), Some(at));
    assert_eq!(p.pixels(), &first[..]);
    assert!(p.untouched());
    assert_eq!(p.undo(), None);
    assert_eq!(p.redo(), Some(at));
    assert_eq!(p.pixels(), &after[..]);
    assert_eq!(p.redo(), None);
}

#[test]
fn a_stroke_is_kept_as_the_part_that_changed() {
    let mut p = Painted::of(dds(None, 32)).unwrap();
    let wide = rect(0, 0, 16, 16);
    // The picture made here is all zero.
    let mut pixels = vec![0u8; 16 * 16 * 4];
    // Two pixels of the sixteen by sixteen change.
    pixels[(5 * 16 + 7) * 4..][..4].copy_from_slice(&RED);
    pixels[(6 * 16 + 9) * 4..][..4].copy_from_slice(&RED);
    assert_eq!(p.stroke(wide, &pixels).unwrap(), rect(7, 5, 3, 2));
}

#[test]
fn a_stroke_after_an_undo_drops_the_undone_one() {
    let mut p = Painted::of(dds(None, 16)).unwrap();
    let (a, b) = (rect(0, 0, 2, 2), rect(8, 8, 2, 2));
    p.stroke(a, &flat(a, RED)).unwrap();
    p.stroke(b, &flat(b, BLUE)).unwrap();
    p.undo();
    p.stroke(a, &flat(a, BLUE)).unwrap();
    assert_eq!(p.steps(), (2, 2));
    assert_eq!(p.redo(), None);
    assert_eq!(&p.pixels()[(8 * 16 + 8) * 4..][..4], &[0, 0, 0, 0]);
}

#[test]
fn what_is_no_stroke_is_refused_and_changes_nothing() {
    let mut p = Painted::of(dds(None, 16)).unwrap();
    let before = p.pixels().to_vec();
    let outside = rect(15, 0, 2, 1);
    let inside = rect(0, 0, 2, 2);
    let same = p.pixels()[..16].to_vec();
    for (at, pixels, says) in [
        (outside, flat(outside, RED), "not inside the picture"),
        (inside, flat(rect(0, 0, 1, 1), RED), "do not fill"),
        (inside, same, "changes no pixel"),
    ] {
        let refused = p.stroke(at, &pixels).unwrap_err();
        assert!(refused.message.contains(says), "{}", refused.message);
        assert!(refused.message.ends_with("nothing was painted."));
    }
    assert_eq!(p.pixels(), &before[..]);
    assert_eq!(p.steps(), (0, 0));
}

#[test]
fn a_file_that_is_no_picture_or_too_large_is_refused() {
    assert!(Painted::of(b"no picture at all".to_vec()).is_err());
    let large = Painted::of(dds(Some(b"DXT1"), MOST_SIDE + 4)).unwrap_err();
    assert!(
        large.message.contains("is painted here"),
        "{}",
        large.message
    );
}

#[test]
fn an_untouched_picture_bakes_byte_for_byte_in_every_form() {
    let png = encode_png(8, 8, &[200u8; 8 * 8 * 4]).unwrap();
    for file in [
        dds(None, 16),
        dds(Some(b"DXT1"), 16),
        dds(Some(b"DXT3"), 16),
        png,
    ] {
        let mut p = Painted::of(file.clone()).unwrap();
        let baked = p.baked().unwrap();
        assert_eq!(baked.bytes, file);
        assert!(baked.notes.is_empty(), "{:?}", baked.notes);
        // A stroke made and taken back is no change either.
        let at = rect(1, 1, 2, 2);
        p.stroke(at, &flat(at, RED)).unwrap();
        p.undo();
        assert_eq!(p.baked().unwrap().bytes, file);
    }
}

#[test]
fn a_picture_that_holds_its_pixels_exactly_reads_back_as_painted() {
    let png = encode_png(16, 16, &[10u8; 16 * 16 * 4]).unwrap();
    for file in [dds(None, 16), png] {
        let mut p = Painted::of(file.clone()).unwrap();
        let (a, b) = (rect(1, 2, 3, 4), rect(12, 12, 4, 4));
        p.stroke(a, &flat(a, RED)).unwrap();
        p.stroke(b, &flat(b, BLUE)).unwrap();
        let baked = p.baked().unwrap();
        assert_eq!(read_level0(&baked.bytes).unwrap().2, p.pixels());
        assert!(baked.notes.is_empty(), "{:?}", baked.notes);
    }
}

#[test]
fn in_a_picture_of_blocks_only_the_painted_squares_change() {
    let file = dds(Some(b"DXT1"), 64);
    let mut p = Painted::of(file.clone()).unwrap();
    // Two strokes far apart: one in the first square, one in the last.
    let (a, b) = (rect(1, 1, 2, 2), rect(60, 60, 3, 3));
    p.stroke(a, &flat(a, RED)).unwrap();
    p.stroke(b, &flat(b, BLUE)).unwrap();
    let baked = p.baked().unwrap().bytes;
    assert_eq!(baked.len(), file.len());
    let changed: Vec<usize> = (0..16 * 16)
        .filter(|i| baked[128 + i * 8..][..8] != file[128 + i * 8..][..8])
        .collect();
    // 4x4 blocks, sixteen across: every changed block lies in the square of sixteen pixels a stroke is in.
    assert!(!changed.is_empty());
    for block in changed {
        let (x, y) = (block % 16, block / 16);
        assert!((x < 4 && y < 4) || (x >= 12 && y >= 12), "block {x}, {y}");
    }
    let reads = read_level0(&baked).unwrap().2;
    assert_eq!(&reads[(61 * 64 + 61) * 4..][..3], &BLUE[..3]);
}

#[test]
fn squares_beside_and_below_each_other_are_one_part() {
    let mut p = Painted::of(dds(None, 64)).unwrap();
    let at = rect(10, 10, 30, 30);
    p.stroke(at, &flat(at, RED)).unwrap();
    assert_eq!(p.changed_parts(), vec![rect(0, 0, 48, 48)]);
}

#[test]
fn a_picture_with_smaller_levels_says_once_that_they_took_the_strokes() {
    let file = with_levels(64);
    let mut p = Painted::of(file.clone()).unwrap();
    assert_eq!(p.baked().unwrap().bytes, file);
    let (a, b) = (rect(1, 1, 6, 6), rect(40, 40, 6, 6));
    p.stroke(a, &flat(a, RED)).unwrap();
    p.stroke(b, &flat(b, BLUE)).unwrap();
    let baked = p.baked().unwrap();
    assert_eq!(baked.bytes.len(), file.len());
    // The level after the first changed too: sixteen 4x4 blocks of eight bytes follow the first level's 256.
    let second = 128 + 256 * 8;
    assert_ne!(
        baked.bytes[second..second + 16 * 8],
        file[second..second + 16 * 8]
    );
    let levels: Vec<&String> = (baked.notes.iter())
        .filter(|n| n.contains("smaller levels"))
        .collect();
    assert_eq!(levels.len(), 1, "{:?}", baked.notes);
    assert!(
        baked
            .notes
            .iter()
            .all(|n| !n.contains("icon") && !n.contains("sheet")),
        "{:?}",
        baked.notes
    );
}

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

fn solid(width: u32, height: u32, rgba: [u8; 4]) -> EmbeddedImage {
    EmbeddedImage {
        width,
        height,
        rgba: rgba.repeat((width * height) as usize),
    }
}

fn pixel(atlas: &EmbeddedImage, u: f32, v: f32) -> [u8; 4] {
    let x = (u * atlas.width as f32) as usize;
    let y = (v * atlas.height as f32) as usize;
    let at = (y * atlas.width as usize + x) * 4;
    atlas.rgba[at..at + 4].try_into().unwrap()
}

const SQUARE: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0];

#[test]
fn one_picture_is_kept_as_it_is() {
    let red = solid(8, 8, [255, 0, 0, 255]);
    let uvs = [0.0, 0.0, 3.0, 7.0];
    let pieces = [Piece {
        name: "a",
        uvs: &uvs,
        image: &red,
    }];
    let atlas = pack(&pieces).unwrap();
    assert_eq!(atlas.image, red);
    assert_eq!(atlas.uvs[0], uvs);
    assert!(atlas.notes.is_empty());
}

#[test]
fn a_tiled_part_is_baked_repeated_and_padded_with_its_edge() {
    // A picture whose left half is black and right half white, tiled twice across from u = -1.
    let mut halves = solid(4, 4, [0, 0, 0, 255]);
    for y in 0..4 {
        for x in 2..4 {
            halves.rgba[(y * 4 + x) * 4..][..3].copy_from_slice(&[255; 3]);
        }
    }
    let red = solid(4, 4, [255, 0, 0, 255]);
    let tiled = [-1.0, 0.0, 1.0, 0.0, 1.0, 1.0, -1.0, 1.0];
    let pieces = [
        Piece {
            name: "tiled",
            uvs: &tiled,
            image: &halves,
        },
        Piece {
            name: "red",
            uvs: &SQUARE,
            image: &red,
        },
    ];
    let atlas = pack(&pieces).unwrap();
    // Cells of 16 x 12 and 12 x 12: two shelves in 16 x 32, the first of the smallest atlases tried.
    assert_eq!((atlas.image.width, atlas.image.height), (16, 32));
    let uvs = &atlas.uvs[0];
    assert_eq!(&uvs[..2], &[4.0 / 16.0, 4.0 / 32.0]);
    assert_eq!(&uvs[2..4], &[12.0 / 16.0, 4.0 / 32.0]);
    // Black, white, black, white across the two repeats; the padding repeats the edges.
    let row = 6.0 / 32.0;
    let across: Vec<u8> = (0..16)
        .map(|x| pixel(&atlas.image, (x as f32 + 0.5) / 16.0, row)[0])
        .collect();
    assert_eq!(
        across,
        [
            0, 0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 255, 255, 255, 255
        ]
    );
    // The red cell lies past the tiled one.
    let red_uv = &atlas.uvs[1];
    assert_eq!(pixel(&atlas.image, red_uv[0], red_uv[1]), [255, 0, 0, 255]);
}

#[test]
fn a_part_tiled_more_than_four_times_is_refused_with_its_name() {
    let (a, b) = (solid(2, 2, [1; 4]), solid(2, 2, [2; 4]));
    let wide = [0.0, 0.0, 5.0, 1.0];
    let pieces = [
        Piece {
            name: "floor",
            uvs: &wide,
            image: &a,
        },
        Piece {
            name: "wall",
            uvs: &SQUARE,
            image: &b,
        },
    ];
    let why = pack(&pieces).unwrap_err();
    assert_eq!(why.len(), 1);
    assert!(
        why[0].contains("floor") && why[0].contains("5 times across"),
        "{why:?}"
    );
    // Four times each way, with a whole number's float noise, is baked.
    let four = [0.0, 0.0, 4.000_01, 3.999_99];
    let pieces = [
        Piece {
            name: "floor",
            uvs: &four,
            image: &a,
        },
        Piece {
            name: "wall",
            uvs: &SQUARE,
            image: &b,
        },
    ];
    assert!(pack(&pieces).is_ok());
}

#[test]
fn pictures_over_the_largest_side_are_scaled_down_and_said() {
    let (a, b) = (
        solid(LARGEST_SIDE, LARGEST_SIDE, [10, 20, 30, 255]),
        solid(LARGEST_SIDE, LARGEST_SIDE, [40, 50, 60, 255]),
    );
    let pieces = [
        Piece {
            name: "a",
            uvs: &SQUARE,
            image: &a,
        },
        Piece {
            name: "b",
            uvs: &SQUARE,
            image: &b,
        },
    ];
    let atlas = pack(&pieces).unwrap();
    // Two cells of 512 + 8: halved twice, 2048 x 1024 either way round.
    let (w, h) = (atlas.image.width, atlas.image.height);
    assert_eq!(w.max(h), LARGEST_SIDE);
    assert_eq!(w.min(h), LARGEST_SIDE / 2);
    assert!(
        atlas.notes.iter().any(|n| n.contains("1/4")),
        "{:?}",
        atlas.notes
    );
    let uv = &atlas.uvs[1];
    assert_eq!(
        pixel(&atlas.image, uv[4] - 0.001, uv[5] - 0.001),
        [40, 50, 60, 255]
    );
}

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
fn a_tiled_part_is_baked_repeated_and_bordered_by_its_opposite_edge() {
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
    // The left border is the picture's right edge (white), the right border its left edge (black): seamless.
    let row = 6.0 / 32.0;
    let across: Vec<u8> = (0..16)
        .map(|x| pixel(&atlas.image, (x as f32 + 0.5) / 16.0, row)[0])
        .collect();
    assert_eq!(
        across,
        [
            0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255
        ]
    );
    // The red cell lies past the tiled one.
    let red_uv = &atlas.uvs[1];
    assert_eq!(pixel(&atlas.image, red_uv[0], red_uv[1]), [255, 0, 0, 255]);
}

#[test]
fn a_part_tiled_many_times_is_baked_with_its_repeats_scaled_down() {
    let (a, b) = (solid(64, 64, [1; 4]), solid(64, 64, [2; 4]));
    // 100 repeats of a 64-pixel picture: 6400 pixels, far past 2048, so every picture shrinks to fit.
    let wide = [0.0, 0.0, 100.0, 1.0];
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
    let atlas = pack(&pieces).unwrap();
    assert!(atlas.image.width <= LARGEST_SIDE && atlas.image.height <= LARGEST_SIDE);
    // Each repeat is as wide as the atlas allows: 100 * 20 + 8 = 2008 fits, 100 * 21 + 8 does not.
    let across = (atlas.uvs[0][2] - atlas.uvs[0][0]) * atlas.image.width as f32;
    assert!((across - 2000.0).abs() < 0.5, "{across}");
    assert!(
        atlas.notes.iter().any(|n| n.contains("scaled to")),
        "{:?}",
        atlas.notes
    );
    // Every pixel of the floor's cell is its colour, the border included.
    assert_eq!(
        pixel(&atlas.image, atlas.uvs[0][0], atlas.uvs[0][1]),
        [1; 4]
    );
}

#[test]
fn a_repeat_smaller_than_one_pixel_is_refused_with_its_name() {
    let (a, b) = (solid(2, 2, [1; 4]), solid(2, 2, [2; 4]));
    let wide = [0.0, 0.0, 5000.0, 1.0];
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
        why[0].contains("floor")
            && why[0].contains("5000 times across")
            && why[0].contains("1 pixel"),
        "{why:?}"
    );
    // Many parts each tiled 1500 times fit alone but not together: refused, saying why.
    let many = [0.0, 0.0, 1500.0, 1500.0];
    let pictures: Vec<EmbeddedImage> = (0..4).map(|k| solid(2, 2, [k; 4])).collect();
    let pieces: Vec<Piece> = pictures
        .iter()
        .map(|image| Piece {
            name: "p",
            uvs: &many,
            image,
        })
        .collect();
    let why = pack(&pieces).unwrap_err();
    assert!(why[0].contains("smaller than 1 pixel"), "{why:?}");
}

#[test]
fn pictures_over_the_largest_side_are_scaled_by_the_exact_factor_that_fits() {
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
    // Two cells side by side in 2048 x 1024: each 1016 + 8 wide, not the 512 halving gave.
    let (w, h) = (atlas.image.width, atlas.image.height);
    assert_eq!((w.max(h), w.min(h)), (LARGEST_SIDE, LARGEST_SIDE / 2));
    let side = (atlas.uvs[0][2] - atlas.uvs[0][0]) * w as f32;
    assert!((1015.5..=1016.5).contains(&side), "{side}");
    assert!(
        atlas.notes.iter().any(|n| n.contains("scaled to")),
        "{:?}",
        atlas.notes
    );
    let uv = &atlas.uvs[1];
    assert_eq!(
        pixel(&atlas.image, uv[4] - 0.001, uv[5] - 0.001),
        [40, 50, 60, 255]
    );
}

#[test]
fn a_resampled_picture_keeps_its_mean_colour() {
    let mut checks = solid(4, 4, [0, 0, 0, 255]);
    for (k, p) in checks.rgba.chunks_mut(4).enumerate() {
        if (k + k / 4) % 2 == 0 {
            p.copy_from_slice(&[200, 100, 50, 255]);
        }
    }
    assert_eq!(resampled(&checks, 2, 2), [100, 50, 25, 255].repeat(4));
    assert_eq!(resampled(&checks, 4, 4), checks.rgba);
}

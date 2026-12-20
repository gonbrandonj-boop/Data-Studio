//! The coverage codec on pictures made here: what is read, what a paint writes, and what it leaves alone.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

/// A DDS of `width` by `height` in `four` with `levels` levels: every colour block `colour`, every alpha byte `fill`.
fn picture(
    four: &[u8; 4],
    width: u32,
    height: u32,
    levels: u32,
    fill: u8,
    colour: [u8; 8],
) -> Vec<u8> {
    let mut out = vec![0u8; HEADER];
    out[..4].copy_from_slice(b"DDS ");
    out[4..8].copy_from_slice(&124u32.to_le_bytes());
    out[12..16].copy_from_slice(&height.to_le_bytes());
    out[16..20].copy_from_slice(&width.to_le_bytes());
    out[28..32].copy_from_slice(&levels.to_le_bytes());
    out[84..88].copy_from_slice(four);
    for level in 0..levels {
        let n = blocks(side_at(width, level)) * blocks(side_at(height, level));
        for _ in 0..n {
            out.extend_from_slice(&[fill; 8]);
            out.extend_from_slice(&colour);
        }
    }
    out
}

/// Mid grey at both ends, every texel the first end.
const GREY: [u8; 8] = [0x10, 0x84, 0x10, 0x84, 0, 0, 0, 0];

fn colours_of(bytes: &[u8]) -> Vec<u8> {
    (bytes[HEADER..].as_chunks::<BLOCK>().0.iter())
        .flat_map(|b| b[8..].to_vec())
        .collect()
}

#[test]
fn a_header_that_is_not_a_coverage_picture_is_refused_with_why() {
    let good = picture(b"DXT3", 256, 256, 9, 0, GREY);
    assert_eq!(good.len(), 87_536, "the size of the client's own with mips");
    assert_eq!(picture(b"DXT5", 256, 256, 1, 0, GREY).len(), 65_664);
    let c = read(&good).unwrap();
    assert_eq!(
        (c.width, c.height, c.form, c.levels),
        (256, 256, AlphaForm::Explicit, 9)
    );
    let mut uncounted = picture(b"DXT5", 8, 8, 1, 0, GREY);
    uncounted[28] = 0;
    assert_eq!(read(&uncounted).unwrap().levels, 1, "no count is one level");
    let why = |bytes: &[u8]| read(bytes).unwrap_err().to_string();
    assert_eq!(why(b"DDS "), "This is not a DDS picture");
    assert_eq!(
        why(&picture(b"DXT1", 256, 256, 1, 0, GREY)),
        "A coverage texture is DXT3 or DXT5; this picture is DXT1"
    );
    assert_eq!(
        why(&picture(b"DXT3", 0, 256, 1, 0, GREY)),
        "A picture of 0 by 256 is not read as coverage"
    );
    assert_eq!(
        why(&good[..HEADER + 100]),
        "The picture ends inside its first level (228 of 65664 bytes)"
    );
    // A header that counts more levels than the file holds: the ones it holds whole are its levels.
    let mut short = picture(b"DXT3", 16, 16, 5, 0, GREY);
    short.truncate(HEADER + 16 * BLOCK + 4 * BLOCK + 7);
    assert_eq!(read(&short).unwrap().levels, 2);
    // And one that counts more than a picture of its side can have.
    assert_eq!(
        read(&picture(b"DXT3", 4, 4, 40, 0, GREY)).unwrap().levels,
        3
    );
}

#[test]
fn the_alpha_is_read_row_by_row_in_both_forms() {
    // DXT3: four bits a texel, the low four first: texel 0 is 1 * 17, texel 1 is 15 * 17.
    let mut p = picture(b"DXT3", 4, 4, 1, 0, GREY);
    p[HEADER] = 0xF1;
    p[HEADER + 7] = 0x90;
    let (_, a) = alpha(&p).unwrap();
    assert_eq!((a[0], a[1], a[2], a[15], a[14]), (17, 255, 0, 153, 0));
    // DXT5: two ends, then three bits a texel. Ends 200 and 100 (eight steps), texel 0 the second end, texel 1 the
    // step after the first end, texel 15 the last step.
    let mut p = picture(b"DXT5", 4, 4, 1, 0, GREY);
    p[HEADER..HEADER + 8].copy_from_slice(&[200, 100, 0b0001_0001, 0, 0, 0, 0, 0b1110_0000]);
    let (_, a) = alpha(&p).unwrap();
    assert_eq!((a[0], a[1], a[2], a[15]), (100, 186, 200, 114));
    // Ends 100 and 200 (the first not above the second): six steps, then 0 and 255.
    // Texels 0 and 1 the seventh of the eight, texel 2 the last, texel 3 the first end.
    p[HEADER..HEADER + 8].copy_from_slice(&[100, 200, 0b1111_0110, 0b0000_0001, 0, 0, 0, 0]);
    let (_, a) = alpha(&p).unwrap();
    assert_eq!((a[0], a[1], a[2], a[3]), (0, 0, 255, 100));
    assert_eq!(ramp(100, 200), [100, 200, 120, 140, 160, 180, 0, 255]);
    // The colour is the block's own: mid grey here.
    let (_, all) = rgba(&p).unwrap();
    assert_eq!(&all[..4], &[132, 130, 132, 0]);
}

#[test]
fn a_sixty_percent_alpha_is_153_in_both_forms_and_reads_back() {
    for four in [b"DXT3", b"DXT5"] {
        let p = picture(four, 256, 256, 9, 0, GREY);
        let mut a = vec![0u8; 256 * 256];
        // A disc of 153 with a soft rim, as a brush lays it.
        for z in 0..256usize {
            for x in 0..256usize {
                let d = ((x as f32 - 100.0).powi(2) + (z as f32 - 60.0).powi(2)).sqrt();
                a[z * 256 + x] = if d < 20.0 {
                    153
                } else if d < 30.0 {
                    (153.0 * (30.0 - d) / 10.0) as u8
                } else {
                    0
                };
            }
        }
        let out = painted(&p, &a).unwrap();
        let (_, back) = alpha(&out).unwrap();
        assert_eq!(
            back[60 * 256 + 100],
            153,
            "{four:?}: the middle is 153 exactly"
        );
        assert!(
            (0..256 * 256)
                .filter(|&k| a[k] == 153)
                .all(|k| back[k].abs_diff(153) <= 8)
        );
        let worst = (a.iter().zip(&back).map(|(x, y)| x.abs_diff(*y)).max()).unwrap();
        assert!(
            worst <= 9,
            "{four:?}: no texel is more than a step off ({worst})"
        );
        assert_eq!(back[0], 0);
        assert_eq!(out.len(), p.len());
        assert_eq!(out[..HEADER], p[..HEADER], "the header is as it was");
        assert_eq!(
            colours_of(&out),
            colours_of(&p),
            "every colour block is as it was"
        );
        // Painted again with what it reads as: not a byte moves.
        assert_eq!(painted(&out, &back).unwrap(), out);
    }
}

#[test]
fn only_the_blocks_a_paint_touches_change_and_each_mip_follows() {
    for four in [b"DXT3", b"DXT5"] {
        let p = picture(four, 16, 16, 5, 0, GREY);
        let c = read(&p).unwrap();
        let (_, mut a) = alpha(&p).unwrap();
        // One texel of the second block across, first block along.
        a[2 * 16 + 5] = 255;
        let out = painted(&p, &a).unwrap();
        let differing: Vec<usize> = (0..p.len()).filter(|&i| out[i] != p[i]).collect();
        // Level 0: block 1 only. Level 1 (8 by 8): its texel (2, 1) is the mean of four, 64, in block 0. Level 2
        // (4 by 4): 16. Level 3 (2 by 2): 4. Level 4 (1 by 1): 1.
        let block_of = |i: usize| {
            (0..c.levels)
                .rev()
                .find(|&l| i >= c.start(l))
                .map(|l| (l, (i - c.start(l)) / BLOCK))
        };
        let touched: std::collections::BTreeSet<_> =
            differing.iter().map(|&i| block_of(i).unwrap()).collect();
        // Four bits a texel hold no alpha under 9 as other than 0, so the two smallest levels stay as they were.
        let levels: &[(u32, usize)] = match c.form {
            AlphaForm::Explicit => &[(0, 1), (1, 0), (2, 0)],
            AlphaForm::Interpolated => &[(0, 1), (1, 0), (2, 0), (3, 0), (4, 0)],
        };
        assert_eq!(touched.into_iter().collect::<Vec<_>>(), levels, "{four:?}");
        assert!(
            differing.iter().all(|&i| (i - HEADER) % BLOCK < 8),
            "alpha bytes only"
        );
        let near = |l: u32, k: usize, want: u8| {
            let got = level_alpha(&out, &c, l)[k];
            assert!(
                got.abs_diff(want) <= 9,
                "{four:?} level {l}: {got} is not {want}"
            );
        };
        near(0, 2 * 16 + 5, 255);
        near(1, 8 + 2, 64);
        near(2, 1, 16);
        assert_eq!(level_alpha(&out, &c, 0)[0], 0);
    }
}

#[test]
fn what_follows_the_levels_and_a_level_the_header_does_not_count_stay_as_they_were() {
    let mut p = picture(b"DXT5", 8, 8, 1, 40, GREY);
    p.extend_from_slice(b"something after the picture");
    let (_, mut a) = alpha(&p).unwrap();
    assert!(a.iter().all(|&x| x == 40));
    a[0] = 200;
    let out = painted(&p, &a).unwrap();
    assert!(out.ends_with(b"something after the picture"));
    assert_eq!(out[HEADER + BLOCK..], p[HEADER + BLOCK..]);
    assert_eq!(alpha(&out).unwrap().1[0], 200);
    // A plane of the wrong size is refused, and nothing comes back.
    assert_eq!(
        painted(&p, &[0; 5]).unwrap_err().to_string(),
        "5 alphas do not fill a coverage of 8 by 8"
    );
}

#[test]
fn an_interpolated_block_keeps_0_and_255_exactly_beside_values_between() {
    let mut alphas = [0u8; TEXELS];
    alphas[3] = 255;
    alphas[4] = 90;
    alphas[5] = 120;
    let back = unpack(
        AlphaForm::Interpolated,
        &pack(AlphaForm::Interpolated, &alphas),
    );
    assert_eq!((back[0], back[3], back[4], back[5]), (0, 255, 90, 120));
    // A smooth ramp is held to within a step of its eight.
    let slope: [u8; TEXELS] = std::array::from_fn(|i| 40 + 10 * i as u8);
    let back = unpack(
        AlphaForm::Interpolated,
        &pack(AlphaForm::Interpolated, &slope),
    );
    assert!(slope.iter().zip(&back).all(|(a, b)| a.abs_diff(*b) <= 11));
    // Explicit: to the nearest sixteenth.
    let back = unpack(AlphaForm::Explicit, &pack(AlphaForm::Explicit, &slope));
    assert!(slope.iter().zip(&back).all(|(a, b)| a.abs_diff(*b) <= 8));
}

#[test]
fn the_names_are_the_clients_and_a_stroke_is_laid_on_the_tiles_it_crosses() {
    assert_eq!(file_name("0", 0, 1, 7), "0_01_A7.dds");
    assert_eq!(light_name("18", 1, 0), "18_10_L.dds");
    assert_eq!(
        folder_of("world\\18.wld"),
        Some(("world\\Field\\18".to_owned(), "18".to_owned()))
    );
    assert_eq!(
        folder_of("World/Select_A.WLD"),
        Some(("World\\Field\\Select_A".to_owned(), "Select_A".to_owned()))
    );
    assert_eq!(
        folder_of("2.wld"),
        Some(("Field\\2".to_owned(), "2".to_owned()))
    );
    assert_eq!(folder_of("world\\18.dg"), None);
    assert_eq!(folder_of(".wld"), None);
    // A box of 4 by 2 texels across the seam between tile column 0 and 1, on the second tile row.
    let stroke = Cover {
        slot: 3,
        side: 256,
        x: 254,
        z: 300,
        w: 4,
        alpha: vec![10, 20, 30, 40, KEEP, 60, 70, 80],
    };
    stroke.check().unwrap();
    assert_eq!(stroke.tiles(), [(1, 0), (1, 1)]);
    // A tile the box crosses only with texels left as they are is not one the stroke is laid on.
    let kept = Cover {
        alpha: vec![10, 20, KEEP, KEEP, KEEP, 60, KEEP, KEEP],
        ..stroke.clone()
    };
    assert_eq!(kept.tiles(), [(1, 0)]);
    // A box past the last tile a field can have is refused, however large its numbers.
    for (x, z) in [(u32::MAX, 0), (0, u32::MAX), (510, 0), (0, 511)] {
        let far = Cover {
            x,
            z,
            ..stroke.clone()
        };
        assert!(far.check().is_err(), "{x}, {z}");
    }
    let (mut left, mut right) = (vec![0u8; 256 * 256], vec![0u8; 256 * 256]);
    assert!(stroke.lay(&mut left, (1, 0)));
    assert!(stroke.lay(&mut right, (1, 1)));
    let row = (300 - 256) * 256;
    assert_eq!(&left[row + 254..row + 256], &[10, 20]);
    assert_eq!(&right[row..row + 2], &[30, 40]);
    assert_eq!(
        (left[row + 256 + 254], left[row + 256 + 255]),
        (0, 60),
        "-1 leaves its texel"
    );
    assert_eq!(left.iter().filter(|&&a| a != 0).count(), 3);
    assert!(
        !stroke.lay(&mut left, (1, 0)),
        "laid again it changes nothing"
    );
    assert!(
        !stroke.lay(&mut vec![0u8; 256 * 256], (0, 0)),
        "a tile it does not cross"
    );
    // What is refused.
    let bad = |c: Cover| c.check().unwrap_err().to_string();
    assert_eq!(
        bad(Cover {
            slot: 8,
            ..stroke.clone()
        }),
        "The client draws ground slots 0 to 7: slot 8 has no coverage"
    );
    assert_eq!(
        bad(Cover {
            w: 3,
            ..stroke.clone()
        }),
        "A box of coverage 3 texels wide cannot hold 8 alphas"
    );
    assert_eq!(
        bad(Cover {
            alpha: vec![256; 8],
            ..stroke.clone()
        }),
        "256 is not an alpha (0 to 255)"
    );
    assert_eq!(
        bad(Cover {
            alpha: vec![],
            ..stroke
        }),
        "A box of coverage 4 texels wide cannot hold 0 alphas"
    );
}

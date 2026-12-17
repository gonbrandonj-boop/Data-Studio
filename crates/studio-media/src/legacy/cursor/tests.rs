//! A Windows cursor: read as the samples hold them (one picture, 24- or 32-bit), written back
//! unchanged, replaced with its hotspot kept or set, and refused when it is not a cursor (type 2).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

/// A one-picture cursor of `bits` (24 or 32) bits, `w` x `h`, with its hotspot: the pixel at (x, y) is (x, y, x ^ y)
/// and see-through where x + y is odd (its mask; a 32-bit one also by its alpha).
fn cursor(bits: u16, w: u32, h: u32, hotspot: (u16, u16)) -> Vec<u8> {
    let stride = (w as usize * bits as usize).div_ceil(32) * 4;
    let mask_stride = (w as usize).div_ceil(32) * 4;
    let size = 40 + (stride + mask_stride) * h as usize;
    let mut out = vec![0, 0, 2, 0, 1, 0];
    out.extend([w as u8, h as u8, 0, 0]);
    out.extend(hotspot.0.to_le_bytes());
    out.extend(hotspot.1.to_le_bytes());
    out.extend((size as u32).to_le_bytes());
    out.extend(22u32.to_le_bytes());
    let mut info = vec![0u8; 40];
    info[0] = 40;
    info[4..8].copy_from_slice(&w.to_le_bytes());
    info[8..12].copy_from_slice(&(2 * h).to_le_bytes());
    info[12] = 1;
    info[14..16].copy_from_slice(&bits.to_le_bytes());
    info[20..24].copy_from_slice(&(((stride + mask_stride) * h as usize) as u32).to_le_bytes());
    out.extend(info);
    let mut colours = vec![0u8; stride * h as usize];
    let mut mask = vec![0u8; mask_stride * h as usize];
    for y in 0..h as usize {
        let row = h as usize - 1 - y;
        for x in 0..w as usize {
            let clear = (x + y) % 2 == 1;
            let at = row * stride + x * bits as usize / 8;
            colours[at..at + 3].copy_from_slice(&[(x ^ y) as u8, y as u8, x as u8]);
            if bits == 32 {
                colours[at + 3] = if clear { 0 } else { 255 };
            }
            if clear {
                mask[row * mask_stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    out.extend(colours);
    out.extend(mask);
    out
}

fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

#[test]
fn a_cursor_of_24_or_32_bits_reads_and_writes_back_unchanged() {
    for (bits, w) in [(24, 32), (32, 32), (24, 28)] {
        let bytes = cursor(bits, w, 32, (3, 5));
        let c = read(&bytes).unwrap();
        assert_eq!(
            (c.width, c.height, c.bits, c.hotspot, c.pictures),
            (w, 32, bits, (3, 5), 1)
        );
        // (2, 1): x + y odd, see-through; (2, 2): drawn, colour (x, y, x ^ y) as R, G, B.
        let px = |x: usize, y: usize| &c.rgba[(y * w as usize + x) * 4..][..4];
        assert_eq!(px(2, 1)[3], 0);
        assert_eq!(px(2, 2), [2, 2, 0, 255]);
        let (out, notes) = write(&bytes, w, 32, &c.rgba, None).unwrap();
        assert_eq!(out, bytes, "{bits}");
        assert!(notes.is_empty());
        assert!(words(&c).contains(&format!("{bits}-bit")) && words(&c).contains("hotspot 3, 5"));
    }
}

#[test]
fn a_hotspot_set_changes_only_its_four_bytes_and_one_pixel_only_its_own() {
    let bytes = cursor(24, 32, 32, (0, 0));
    let c = read(&bytes).unwrap();
    let (out, _) = write(&bytes, 32, 32, &c.rgba, Some((16, 31))).unwrap();
    assert_eq!(changed(&bytes, &out), vec![10, 12]);
    assert_eq!(read(&out).unwrap().hotspot, (16, 31));
    // One pixel drawn red: its 3 colour bytes; one made see-through: its mask bit too.
    let mut rgba = c.rgba.clone();
    rgba[(4 * 32 + 4) * 4..][..4].copy_from_slice(&[255, 0, 0, 255]);
    let (out, _) = write(&bytes, 32, 32, &rgba, None).unwrap();
    let row = 31 - 4;
    let at = 22 + 40 + row * 96 + 4 * 3;
    let diff = changed(&bytes, &out);
    assert!(
        !diff.is_empty() && diff.iter().all(|i| (at..at + 3).contains(i)),
        "{diff:?}"
    );
    assert_eq!(read(&out).unwrap().rgba, rgba);
}

#[test]
fn a_new_size_is_written_whole_and_the_hotspot_must_be_inside_it() {
    let bytes = cursor(32, 32, 32, (20, 20));
    let small: Vec<u8> = (0..16 * 16).flat_map(|i| [i as u8, 0, 0, 255]).collect();
    let why = write(&bytes, 16, 16, &small, None).unwrap_err().to_string();
    assert!(
        why.contains("hotspot 20, 20") && why.contains("16 x 16"),
        "{why}"
    );
    let (out, notes) = write(&bytes, 16, 16, &small, Some((1, 2))).unwrap();
    let c = read(&out).unwrap();
    assert_eq!((c.width, c.height, c.hotspot, c.bits), (16, 16, (1, 2), 32));
    assert_eq!(c.rgba, small);
    assert!(notes.iter().any(|n| n.contains("16x16")), "{notes:?}");
    assert!(write(&bytes, 300, 1, &vec![0; 1200], None).is_err());
}

#[test]
fn a_24_bit_cursor_draws_a_pixel_or_leaves_it_out() {
    let bytes = cursor(24, 32, 32, (0, 0));
    let mut rgba = read(&bytes).unwrap().rgba;
    rgba[..4].copy_from_slice(&[10, 20, 30, 100]);
    let (out, notes) = write(&bytes, 32, 32, &rgba, None).unwrap();
    assert_eq!(read(&out).unwrap().rgba[..4], [0, 0, 0, 0]);
    assert!(notes.iter().any(|n| n.contains("mask")), "{notes:?}");
}

#[test]
fn a_file_that_is_no_cursor_is_refused() {
    let bytes = cursor(24, 32, 32, (0, 0));
    let mut icon = bytes.clone();
    icon[2] = 1;
    let why = read(&icon).unwrap_err().to_string();
    assert!(why.contains("type 1") && why.contains("type 2"), "{why}");
    for bad in [
        &bytes[..10],
        &bytes[..100],
        b"BM not a cursor at all.........".as_slice(),
    ] {
        assert!(read(bad).is_err());
    }
    // A cursor of a palette is read, and not written back.
    let mut eight = cursor(24, 32, 32, (0, 0));
    eight[22 + 14] = 8;
    assert!(writable(&eight).is_err());
    assert!(writable(&bytes).is_ok());
}

#[test]
fn a_thousand_mutated_cursors_never_panic_and_write_back_unchanged_when_they_read() {
    let mut seed = 0x0C0F_FEE5_2727_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let bases = [cursor(24, 32, 32, (1, 1)), cursor(32, 28, 32, (0, 9))];
    let mut read_back = 0;
    for i in 0..2400 {
        let mut b = bases[i % 2].clone();
        match next() % 4 {
            0 => b.truncate((next() % (b.len() as u64 + 1)) as usize),
            1 => b.extend((0..next() % 300).map(|_| next() as u8)),
            _ => {}
        }
        for _ in 0..1 + next() % 6 {
            if b.is_empty() {
                break;
            }
            let at = if next() % 2 == 0 { next() % 70 } else { next() } as usize % b.len();
            b[at] = next() as u8;
        }
        let Ok(c) = read(&b) else { continue };
        read_back += 1;
        if writable(&b).is_ok() {
            let (out, _) = write(&b, c.width, c.height, &c.rgba, None).unwrap();
            assert_eq!(out, b);
        }
    }
    assert!(read_back > 300, "{read_back}");
}

/// A 24-bit picture may carry an optional palette (`biClrUsed` above 0), which Windows skips. It
/// reads, writes back unchanged, and a new size is written without it.
#[test]
fn a_24_bit_cursor_with_an_optional_palette_reads_and_is_replaced() {
    let plain = cursor(24, 4, 4, (1, 1));
    let mut with = plain[..22 + 40].to_vec();
    with[22 + 32] = 2;
    with.extend([1, 2, 3, 0, 4, 5, 6, 0]);
    with.extend(&plain[22 + 40..]);
    let size = (with.len() - 22) as u32;
    with[14..18].copy_from_slice(&size.to_le_bytes());
    let c = read(&with).unwrap();
    assert_eq!(c.rgba, read(&plain).unwrap().rgba);
    writable(&with).unwrap();
    assert_eq!(write(&with, 4, 4, &c.rgba, None).unwrap().0, with);
    let (bigger, _) = write(&with, 8, 8, &vec![9; 8 * 8 * 4], None).unwrap();
    assert_eq!((read(&bigger).unwrap().width, bigger[22 + 32]), (8, 0));
}

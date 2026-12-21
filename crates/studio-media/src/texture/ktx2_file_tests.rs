//! A KTX 2.0 file read to look at ([`super::ktx2_file`]), on files built here by the Khronos layout.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::import::Stored;
use super::ktx2::TexFormat;
use super::ktx2_file::{IDENTIFIER, is, read};

/// A KTX 2.0 file of `vk` with `levels` (the largest first), stored as the specification lays them: the smallest first,
/// each where the level index says. `count`: the level count written (0: left to the loader). `pairs`: its key and
/// value data, already laid out.
fn ktx2(vk: u32, size: (u32, u32), count: u32, levels: &[Vec<u8>], pairs: &[u8]) -> Vec<u8> {
    let index = 80 + levels.len() * 24;
    let mut out = IDENTIFIER.to_vec();
    for field in [vk, 1, size.0, size.1, 0, 0, 1, count, 0] {
        out.extend(field.to_le_bytes());
    }
    // No data format descriptor is read here; the key and value data follow the level index.
    for field in [0u32, 0, index as u32, pairs.len() as u32] {
        out.extend(field.to_le_bytes());
    }
    out.extend([0u8; 16]);
    let mut at = index + pairs.len().next_multiple_of(8);
    let mut places = vec![0; levels.len()];
    for (n, level) in levels.iter().enumerate().rev() {
        places[n] = at;
        at += level.len().next_multiple_of(8);
    }
    for (level, place) in levels.iter().zip(&places) {
        for field in [*place as u64, level.len() as u64, level.len() as u64] {
            out.extend(field.to_le_bytes());
        }
    }
    out.extend(pairs);
    for (n, level) in levels.iter().enumerate().rev() {
        out.resize(places[n], 0);
        out.extend(level);
    }
    out
}

fn pair(key: &str, value: &str) -> Vec<u8> {
    let body = [key.as_bytes(), &[0], value.as_bytes(), &[0]].concat();
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend(&body);
    out.resize(out.len().next_multiple_of(4), 0);
    out
}

fn refused(bytes: &[u8]) -> String {
    read(bytes).unwrap_err().to_string()
}

#[test]
fn an_rgba_file_reads_every_level_the_largest_first() {
    let levels = vec![(0..32).collect::<Vec<u8>>(), vec![9, 8, 7, 6, 5, 4, 3, 2]];
    let bytes = ktx2(43, (4, 2), 2, &levels, &[]);
    assert!(is(&bytes) && !is(b"DDS |"));
    let image = read(&bytes).unwrap();
    assert_eq!((image.width, image.height), (4, 2));
    assert_eq!(image.kind, "KTX2 R8G8B8A8, sRGB colours, 2 levels");
    let Stored::Rgba(read) = image.stored else {
        panic!("RGBA is kept as pixels")
    };
    assert_eq!(read, levels);
}

#[test]
fn blue_first_pixels_are_turned_and_the_orientation_is_told() {
    let pairs = [pair("KTXwriter", "a test"), pair("KTXorientation", "ru")].concat();
    let image = read(&ktx2(44, (1, 1), 0, &[vec![1, 2, 3, 4]], &pairs)).unwrap();
    assert_eq!(
        image.kind,
        "KTX2 R8G8B8A8 (blue first), linear colours, 1 level, the rest left to the loader, rows stored as \"ru\" (shown as stored, not turned)"
    );
    let Stored::Rgba(read) = image.stored else {
        panic!("BGRA is kept as pixels")
    };
    assert_eq!(read, [[3, 2, 1, 4]]);
    // Top row first is how a picture is shown: nothing is said of it.
    let down = read_kind(&ktx2(
        37,
        (1, 1),
        1,
        &[vec![0; 4]],
        &pair("KTXorientation", "rd"),
    ));
    assert_eq!(down, "KTX2 R8G8B8A8, linear colours, 1 level");
}

fn read_kind(bytes: &[u8]) -> String {
    read(bytes).unwrap().kind
}

#[test]
fn block_formats_keep_their_blocks() {
    for (vk, format, block, words) in [
        (131, TexFormat::Bc1, 8, "BC1, linear"),
        (134, TexFormat::Bc1, 8, "BC1, sRGB"),
        (136, TexFormat::Bc2, 16, "BC2, sRGB"),
        (137, TexFormat::Bc3, 16, "BC3, linear"),
        (139, TexFormat::Bc4, 8, "BC4, linear"),
        (141, TexFormat::Bc5, 16, "BC5, linear"),
        (146, TexFormat::Bc7, 16, "BC7, sRGB"),
    ] {
        // 8x8, 4x4, 2x2 and 1x1: 4, 1, 1 and 1 blocks.
        let levels: Vec<Vec<u8>> = [4usize, 1, 1, 1]
            .iter()
            .enumerate()
            .map(|(n, blocks)| vec![n as u8 + 1; blocks * block])
            .collect();
        let image = read(&ktx2(vk, (8, 8), 4, &levels, &[])).unwrap();
        assert!(
            image
                .kind
                .starts_with(&format!("KTX2 {words} colours, 4 levels")),
            "{}",
            image.kind
        );
        let Stored::Blocks {
            format: got,
            levels: read,
        } = image.stored
        else {
            panic!("{vk} is kept as blocks")
        };
        assert_eq!((got, read), (format, levels));
    }
}

#[test]
fn what_is_not_read_is_refused_by_name() {
    let one = |vk| ktx2(vk, (4, 4), 1, &[vec![0; 64]], &[]);
    let with = |at: usize, value: u32| {
        let mut bytes = one(37);
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        bytes
    };
    assert!(refused(b"DDS ").contains("does not start as one"));
    assert!(refused(&one(37)[..40]).contains("cut before its header ends"));
    assert!(refused(&with(44, 2)).contains("packed again with Zstandard"));
    assert!(refused(&with(44, 1)).contains("BasisLZ"));
    assert!(refused(&with(36, 6)).contains("a volume, an array or a cube map"));
    assert!(refused(&with(32, 4)).contains("a volume, an array or a cube map"));
    assert!(refused(&with(28, 2)).contains("a volume, an array or a cube map"));
    assert!(refused(&one(0)).contains("Basis Universal"));
    assert!(refused(&one(143)).contains("BC6H"));
    assert!(refused(&one(97)).contains("Vulkan format 97"));
    assert!(refused(&with(20, 0)).contains("0x4"));
    assert!(refused(&with(40, 9)).contains("9 levels are more than a picture of 4x4 has"));
    // A level of the wrong length, and one that lies past the file's end.
    assert!(refused(&with(88, 60)).contains("level 0 (4x4) holds 60 bytes where 64 are due"));
    assert!(refused(&with(80, 4000)).contains("level 0 lies past the end of the file"));
    let two = ktx2(37, (4, 4), 2, &[vec![0; 64], vec![0; 16]], &[]);
    assert!(refused(&two[..100]).contains("cut inside its list of levels"));
    // A BC7 picture that is not whole blocks.
    assert!(refused(&ktx2(145, (6, 4), 1, &[vec![0; 32]], &[])).contains("not whole blocks"));
    // Key and value data that run past the file change nothing read.
    let mut odd = ktx2(37, (1, 1), 1, &[vec![5; 4]], &pair("KTXorientation", "ru"));
    odd[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(read_kind(&odd), "KTX2 R8G8B8A8, linear colours, 1 level");
}

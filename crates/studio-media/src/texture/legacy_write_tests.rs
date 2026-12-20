//! Pictures written back in their own form ([`super::legacy_write`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::legacy_read::client_alpha;
use super::legacy_write::*;
use crate::texture::codec::decode_level;
use crate::texture::import::{Image, Stored, read_image};
use crate::texture::ktx2::{TexFormat, full_mip_count, level_size};

/// A DDS of `fourcc` (or 32-bit A8R8G8B8 when `None`) holding `mips` zeroed levels.
pub(crate) fn dds(fourcc: Option<&[u8; 4]>, width: u32, height: u32, mips: u32) -> Vec<u8> {
    let mut h = vec![0u8; 128];
    let put = |h: &mut [u8], at: usize, v: u32| h[at..at + 4].copy_from_slice(&v.to_le_bytes());
    h[..4].copy_from_slice(b"DDS ");
    put(&mut h, 4, 124);
    put(
        &mut h,
        8,
        0x1007 | 0x2_0000 | if fourcc.is_some() { 0x8_0000 } else { 0x8 },
    );
    put(&mut h, 12, height);
    put(&mut h, 16, width);
    put(&mut h, 28, mips);
    put(&mut h, 76, 32);
    let format = match fourcc {
        Some(f) => {
            put(&mut h, 80, 4);
            h[84..88].copy_from_slice(f);
            if f == b"DXT1" {
                TexFormat::Bc1
            } else {
                TexFormat::Bc3
            }
        }
        None => {
            put(&mut h, 80, 0x41);
            put(&mut h, 88, 32);
            for (at, mask) in [
                (92, 0xFF_0000),
                (96, 0xFF00),
                (100, 0xFF),
                (104, 0xFF00_0000),
            ] {
                put(&mut h, at, mask);
            }
            TexFormat::Rgba8
        }
    };
    put(
        &mut h,
        20,
        if fourcc.is_some() {
            format.level_bytes(width, height) as u32
        } else {
            width * 4
        },
    );
    put(&mut h, 108, 0x40_1008);
    for n in 0..mips {
        let (w, ht) = level_size(width, height, n);
        h.extend(std::iter::repeat_n(0, format.level_bytes(w, ht)));
    }
    h
}

/// A `width` x `height` RGBA picture: a colour ramp whose alpha runs from 0 to 255 across, so every 4-bit step shows.
pub(crate) fn picture(width: u32, height: u32) -> Image {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let a = (x * 255 / (width - 1).max(1)) as u8;
            rgba.extend_from_slice(&[(x * 8) as u8, (y * 8) as u8, 128, a]);
        }
    }
    Image {
        width,
        height,
        stored: Stored::Rgba(vec![rgba]),
        kind: "PNG".into(),
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// A DXT3 written from a picture is a DXT3 that decodes, its explicit alpha the picture's in four
/// bits and its colours close to the picture's.
#[test]
fn a_dxt3_decodes() {
    let original = dds(Some(b"DXT3"), 16, 16, 5);
    let image = picture(16, 16);
    let written = write(&original, &image).unwrap();
    assert_eq!(&written.bytes[84..88], b"DXT3");
    let back = read_image(&written.bytes, "dds").unwrap();
    let Stored::Blocks { format, levels } = back.stored else {
        panic!("a DXT3 holds blocks")
    };
    assert_eq!((format, levels.len()), (TexFormat::Bc2, 5));
    let rgba = decode_level(TexFormat::Bc2, 16, 16, &levels[0]).unwrap();
    let Stored::Rgba(want) = &image.stored else {
        unreachable!()
    };
    for (got, want) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(want[0].as_chunks::<4>().0)
    {
        assert_eq!(
            got[3],
            ((u32::from(want[3]) * 15 + 127) / 255 * 17) as u8,
            "alpha in four bits"
        );
        for c in 0..3 {
            assert!(
                got[c].abs_diff(want[c]) <= 24,
                "colour {got:?} for {want:?}"
            );
        }
    }
}

/// A DXT1 stays a DXT1 and keeps a full chain of mips at the picture's new size; a pixel under
/// half transparent is cut out, the rest stays opaque.
#[test]
fn a_dxt1_stays_dxt1_with_its_mips() {
    let original = dds(Some(b"DXT1"), 16, 16, full_mip_count(16, 16));
    let image = picture(32, 32);
    let written = write(&original, &image).unwrap();
    let bytes = &written.bytes;
    assert_eq!(&bytes[84..88], b"DXT1");
    assert_eq!((u32_at(bytes, 16), u32_at(bytes, 12)), (32, 32));
    assert_eq!(u32_at(bytes, 28), full_mip_count(32, 32));
    assert_eq!(u32_at(bytes, 20), 512, "the linear size is level 0's");
    let back = read_image(bytes, "dds").unwrap();
    let Stored::Blocks { format, levels } = back.stored else {
        panic!("a DXT1 holds blocks")
    };
    assert_eq!((format, levels.len()), (TexFormat::Bc1, 6));
    let rgba = decode_level(TexFormat::Bc1, 32, 32, &levels[0]).unwrap();
    let Stored::Rgba(want) = &image.stored else {
        unreachable!()
    };
    for (got, want) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(want[0].as_chunks::<4>().0)
    {
        assert_eq!(
            got[3],
            if want[3] < 128 { 0 } else { 255 },
            "one bit of alpha"
        );
    }
    assert!(
        written.notes.iter().any(|n| n.contains("32x32")),
        "{:?}",
        written.notes
    );
}

/// A DXT1 holding 3 of its 5 levels keeps 3.
#[test]
fn a_partial_chain_keeps_its_count() {
    let original = dds(Some(b"DXT1"), 16, 16, 3);
    let written = write(&original, &picture(16, 16)).unwrap();
    assert_eq!(u32_at(&written.bytes, 28), 3);
    assert_eq!(written.bytes.len(), original.len());
}

fn rgba0(image: &Image) -> Vec<u8> {
    match &image.stored {
        Stored::Rgba(levels) => levels[0].clone(),
        Stored::Blocks { format, levels } => {
            decode_level(*format, image.width, image.height, &levels[0]).unwrap()
        }
    }
}

/// import.rs: a BMP or a TGA named `.dds`, as 10 to 19 of each old client's are, is read by its bytes.
#[test]
fn a_bmp_or_tga_named_dds_is_read_by_its_bytes() {
    let image = picture(5, 3);
    for kind in [Own::Bmp, Own::Tga] {
        let bytes = write_new(kind, &image).unwrap().bytes;
        let back = read_image(&bytes, "dds").unwrap();
        assert_eq!(back.kind, kind.extension().to_ascii_uppercase());
        assert_eq!((back.width, back.height), (5, 3));
    }
}

fn samples() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// Calls `f` with each file of the samples' clients whose name ends in one of `ends`, read from its data.saf into
/// memory (the clients are only read). False when the samples are not set.
/// `image`, read from `bytes`, as an old client reads it ([`client_alpha`]).
fn client_read(bytes: &[u8], mut image: Image) -> Image {
    if let Stored::Rgba(levels) = &mut image.stored {
        client_alpha(bytes, &mut levels[0]);
    }
    image
}

/// `bytes` read as an old client reads them.
fn read_client(bytes: &[u8], extension: &str) -> Image {
    client_read(bytes, read_image(bytes, extension).unwrap())
}

pub(crate) fn each_sample(ends: &[&str], mut f: impl FnMut(&str, &[u8])) -> bool {
    let Some(samples) = samples() else {
        return false;
    };
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let dir = samples.join(client);
        let index = crate::sah::Sah::read(&dir.join("data.sah")).unwrap();
        let saf = crate::sah::Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            let name = String::from_utf8_lossy(&path)
                .trim_end_matches('\0')
                .to_ascii_lowercase();
            if ends.iter().any(|e| name.ends_with(e)) {
                f(
                    &format!("{client} {name}"),
                    &saf.read(entry.offset, entry.size).unwrap(),
                );
            }
        }
    }
    true
}

/// Real: every TGA and BMP of the samples (those named `.dds` too) written back from its own pixels gives the same
/// bytes, or (listed) the same pixels; the kinds not written here are listed.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_tga_and_bmp_written_back_gives_the_same_bytes_or_pixels() {
    let (mut same, mut pixels, mut refused, mut wrong) = (0, Vec::new(), Vec::new(), Vec::new());
    let ran = each_sample(&[".tga", ".bmp", ".dds"], |name, bytes| {
        let Some(kind @ (Own::Tga | Own::Bmp)) = Own::of(bytes) else {
            if !name.ends_with(".dds") {
                refused.push(format!("{name}: not a TGA or BMP written here"));
            }
            return;
        };
        let image = match read_image(bytes, kind.extension()) {
            Ok(image) => client_read(bytes, image),
            Err(e) => return refused.push(format!("{name}: {e}")),
        };
        let written = match write(bytes, &image) {
            Ok(w) => w.bytes,
            Err(e) => return refused.push(format!("{name}: {e}")),
        };
        if written == bytes {
            same += 1;
        } else if rgba0(&read_client(&written, kind.extension())) == rgba0(&image) {
            pixels.push(name.to_owned());
        } else {
            wrong.push(name.to_owned());
        }
    });
    if !ran {
        return;
    }
    println!(
        "TGA and BMP: {same} the same bytes, {} the same pixels: {pixels:?}",
        pixels.len()
    );
    println!("not written here ({}): {refused:?}", refused.len());
    assert!(wrong.is_empty(), "pixels changed: {wrong:?}");
    assert!(same > 1000, "{same}");
}

/// Real: every DDS of the samples written back from what it holds keeps its header byte for byte; a DXT keeps its
/// blocks and its trailing bytes, so the file is the same (an untouched DDS is never rewritten into something else),
/// and a 24/32-bit one keeps every level's pixels. The kinds not written here are listed.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_dds_written_back_keeps_its_header_blocks_and_pixels() {
    let (mut same, mut plain, mut refused, mut wrong) = (0, 0, Vec::new(), Vec::new());
    let ran = each_sample(&[".dds"], |name, bytes| {
        if Own::of(bytes) != Some(Own::Dds) {
            return;
        }
        let Ok(image) = read_image(bytes, "dds") else {
            return refused.push(format!("{name}: not read"));
        };
        let written = match write(bytes, &image) {
            Ok(w) => w.bytes,
            Err(e) => return refused.push(format!("{name}: {e}")),
        };
        match &image.stored {
            Stored::Blocks { .. } if written == bytes => same += 1,
            Stored::Rgba(levels)
                if written[..128] == bytes[..128]
                    && matches!(&read_image(&written, "dds").unwrap().stored, Stored::Rgba(l) if l == levels) =>
            {
                plain += 1
            }
            _ => wrong.push(name.to_owned()),
        }
    });
    if !ran {
        return;
    }
    println!("DDS: {same} DXT the same bytes, {plain} 24/32-bit the same header and pixels");
    println!("not written here ({}): {refused:?}", refused.len());
    assert!(wrong.is_empty(), "changed: {wrong:?}");
    assert!(same > 1000 && plain > 0, "{same} {plain}");
}

/// Real: DXT1, DXT3 and DXT5 files of the samples written from their decoded pixels (the first 40 of each kind in each
/// client) keep their header and length byte for byte, and come back close to the pixels (30 dB or better).
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn a_dxt_encoded_again_keeps_its_header() {
    let mut seen = std::collections::HashMap::new();
    let (mut worst, mut wrong) = (f64::INFINITY, Vec::new());
    each_sample(&[".dds"], |name, bytes| {
        let Ok(image) = read_image(bytes, "dds") else {
            return;
        };
        let Stored::Blocks { format, .. } = image.stored else {
            return;
        };
        let n = seen
            .entry((name[..3].to_owned(), format.name()))
            .or_insert(0);
        *n += 1;
        if *n > 40 {
            return;
        }
        let pixels = Image {
            stored: Stored::Rgba(vec![rgba0(&image)]),
            ..image.clone()
        };
        let written = write(bytes, &pixels).unwrap().bytes;
        let psnr = crate::texture::codec::psnr(
            &rgba0(&image),
            &rgba0(&read_image(&written, "dds").unwrap()),
        );
        worst = worst.min(psnr);
        if written[..128] != bytes[..128] || written.len() != bytes.len() || psnr < 30.0 {
            wrong.push(format!("{name}: {psnr:.1} dB"));
        }
    });
    println!("DXT encoded again: worst {worst:.1} dB over {:?}", seen);
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A TGA 2.0 file written at a new size keeps its ID and footer, and the footer's extension offset and the extension
/// area's postage stamp offset move with the pixels; a zero offset stays zero.
#[test]
fn a_tga_footer_follows_its_pixels() {
    let image = picture(4, 2);
    let mut original = write_new(Own::Tga, &image).unwrap().bytes;
    original[0] = 3;
    original.splice(18..18, *b"ID!");
    let end = original.len();
    let mut extension = vec![0u8; 495];
    extension[..2].copy_from_slice(&495u16.to_le_bytes());
    extension[486..490].copy_from_slice(&((end + 495) as u32).to_le_bytes());
    original.extend_from_slice(&extension);
    original.extend_from_slice(&[7; 4]);
    original.extend_from_slice(&(end as u32).to_le_bytes());
    original.extend_from_slice(&0u32.to_le_bytes());
    original.extend_from_slice(b"TRUEVISION-XFILE.\0");
    let written = write(&original, &picture(6, 3)).unwrap();
    let bytes = &written.bytes;
    let new_end = 18 + 3 + 6 * 3 * 4;
    assert_eq!(&bytes[18..21], b"ID!");
    let footer = bytes.len() - 26;
    assert_eq!(u32_at(bytes, footer) as usize, new_end);
    assert_eq!(u32_at(bytes, footer + 4), 0);
    assert_eq!(u32_at(bytes, new_end + 486) as usize, new_end + 495);
    assert_eq!(
        rgba0(&read_image(bytes, "tga").unwrap()),
        rgba0(&picture(6, 3))
    );
    assert!(
        written.notes.iter().any(|n| n.contains("6x3")),
        "{:?}",
        written.notes
    );
}

/// Save as: every kind is written, reads back as that kind and holds the picture (exactly where the kind is
/// lossless and keeps alpha, closely otherwise).
#[test]
fn save_as_writes_every_kind() {
    let image = picture(8, 8);
    let want = rgba0(&image);
    for kind in [Own::Dds, Own::Tga, Own::Bmp, Own::Jpg, Own::Png] {
        let written = write_new(kind, &image).unwrap();
        assert_eq!(Own::of(&written.bytes), Some(kind));
        let back = read_image(&written.bytes, kind.extension()).unwrap();
        let got = rgba0(&back);
        match kind {
            Own::Tga | Own::Png => assert_eq!(got, want, "{kind:?}"),
            Own::Cur => unreachable!("Save as makes no cursor"),
            Own::Dds => {
                assert_eq!(back.kind, "DDS DXT5");
                assert_eq!(back.stored_levels(), 4);
                assert!(crate::texture::codec::psnr(&got, &want) > 30.0);
            }
            Own::Bmp | Own::Jpg => {
                assert!(
                    written.notes.iter().any(|n| n.contains("transparency")),
                    "{kind:?}"
                );
                let opaque: Vec<u8> = want
                    .chunks(4)
                    .flat_map(|p| [p[0], p[1], p[2], 255])
                    .collect();
                if kind == Own::Bmp {
                    assert_eq!(got, opaque);
                } else {
                    assert!(crate::texture::codec::psnr(&got, &opaque) > 30.0);
                }
            }
        }
    }
}

/// Kinds the studio does not write are refused in words: a cube map, a right-to-left TGA, an 8-bit BMP and a file of no
/// picture kind.
#[test]
fn kinds_not_written_here_are_refused() {
    let image = picture(4, 4);
    let mut cube = dds(Some(b"DXT1"), 4, 4, 1);
    cube[112..116].copy_from_slice(&0xFE00u32.to_le_bytes());
    let mut mirrored = write_new(Own::Tga, &image).unwrap().bytes;
    mirrored[17] |= 0x10;
    let mut eight = write_new(Own::Bmp, &image).unwrap().bytes;
    eight[28] = 8;
    for (original, words) in [
        (cube, "cube"),
        (mirrored, "TGA of type 2"),
        (eight, "8-bit BMP"),
        (b"not a picture".to_vec(), "not a DDS, TGA, BMP"),
    ] {
        let message = write(&original, &image).unwrap_err().to_string();
        assert!(message.contains(words), "{message}");
    }
}

/// Headers whose sizes overflow (a 32-bit DDS of 0xFFFFFFFF squared, a BMP of i32::MIN squared) are refused in
/// words, in a debug build as in a release one.
#[test]
fn sizes_that_overflow_are_refused_in_words() {
    let image = picture(4, 4);
    let mut huge = dds(None, 4, 4, 1);
    huge[12..20].copy_from_slice(&[0xFF; 8]);
    let mut wide = write_new(Own::Bmp, &image).unwrap().bytes;
    wide[28] = 32;
    wide[18..26].copy_from_slice(&[0, 0, 0, 0x80, 0, 0, 0, 0x80]);
    for original in [huge, wide] {
        let message = write(&original, &image).unwrap_err().to_string();
        assert!(message.contains("too large"), "{message}");
    }
}

/// A 32-bit BMP whose high bytes vary reads them as its alpha and writes them back; one holding a single value there
/// reads opaque and keeps that value.
#[test]
fn a_bmp_high_byte_is_alpha_only_when_it_varies() {
    let image = picture(4, 2);
    let mut bmp = write_new(Own::Bmp, &image).unwrap().bytes;
    bmp[28] = 32;
    let pixels: Vec<u8> = (0..8u8).flat_map(|i| [i, i, i, i * 30]).collect();
    bmp.truncate(54);
    bmp.extend_from_slice(&pixels);
    let imported = read_image(&bmp, "bmp").unwrap();
    assert!(
        rgba0(&imported).chunks(4).all(|p| p[3] == 255),
        "the studio's import reads no alpha there, as before"
    );
    let read = read_client(&bmp, "bmp");
    let alphas: Vec<u8> = rgba0(&read).chunks(4).map(|p| p[3]).collect();
    assert_eq!(
        alphas,
        [120, 150, 180, 210, 0, 30, 60, 90],
        "the bottom row is stored first"
    );
    assert_eq!(write(&bmp, &read).unwrap().bytes, bmp);
    for p in bmp[54..].chunks_mut(4) {
        p[3] = 0xFF;
    }
    let read = read_client(&bmp, "bmp");
    assert!(rgba0(&read).chunks(4).all(|p| p[3] == 255));
    assert_eq!(write(&bmp, &read).unwrap().bytes, bmp);
}

/// Every form is written as itself, reads back at the picture's size, and says what it drops; blocks of the form chosen
/// are kept as they are.
#[test]
fn a_picture_is_written_in_the_form_chosen() {
    let original = write_new(Own::Dds, &picture(16, 8)).unwrap().bytes;
    let image = read_image(&original, "dds").unwrap();
    assert_eq!(Form::of(&original), Some(Form::Dxt5));
    for form in Form::ALL {
        let written = write_form(&original, &image, form).unwrap();
        assert_eq!(Form::of(&written.bytes), Some(form));
        let back = read_image(&written.bytes, form.kind().extension()).unwrap();
        assert_eq!((back.width, back.height), (16, 8), "{form:?}");
        let dds = form.kind() == Own::Dds;
        assert_eq!(back.stored_levels(), if dds { 5 } else { 1 }, "{form:?}");
        let notes = written.notes.join(" ");
        assert_eq!(notes.contains("mipmaps"), !dds, "{form:?}: {notes}");
        let opaque = matches!(form, Form::Dds24 | Form::Tga24 | Form::Bmp24 | Form::Jpg);
        assert_eq!(
            notes.contains("no transparency"),
            opaque,
            "{form:?}: {notes}"
        );
        assert_eq!(notes.contains("16 steps"), form == Form::Dxt3, "{notes}");
        assert_eq!(notes.contains("one bit"), form == Form::Dxt1, "{notes}");
        if form == Form::Dxt5 {
            assert_eq!(written.bytes, original);
        }
    }
    let plain = write_form(&original, &image, Form::Dds32).unwrap().bytes;
    let plain = read_image(&plain, "dds").unwrap();
    assert_eq!(rgba0(&plain), rgba0(&image), "32-bit loses nothing");
}

/// A picture of odd sides in every form but the DXT ones: its rows are padded and ordered right, its channels in place,
/// and only its alpha is lost where the form has none.
#[test]
fn every_plain_form_holds_the_pixels_of_a_5x3_picture() {
    let image = picture(5, 3);
    let want = rgba0(&image);
    let base = write_new(Own::Tga, &image).unwrap().bytes;
    for form in (Form::ALL.into_iter()).filter(|f| f.blocks().is_none()) {
        let written = write_form(&base, &image, form).unwrap().bytes;
        let back = read_image(&written, form.kind().extension()).unwrap();
        assert_eq!((back.width, back.height), (5, 3), "{form:?}");
        let alpha = matches!(form, Form::Dds32 | Form::Tga32 | Form::Png);
        let off = if form == Form::Jpg { 8 } else { 0 };
        for (n, (got, want)) in rgba0(&back).chunks(4).zip(want.chunks(4)).enumerate() {
            let near = (0..3).all(|c| got[c].abs_diff(want[c]) <= off);
            let a = if alpha { want[3] } else { 255 };
            assert!(
                near && got[3] == a,
                "{form:?} pixel {n}: {got:?} for {want:?}"
            );
        }
    }
}

/// A DDS of one level stays one of one level in another form, and a picture without mipmaps loses none.
#[test]
fn a_form_keeps_the_mip_count() {
    let one = dds(None, 8, 8, 1);
    let image = read_image(&one, "dds").unwrap();
    let written = write_form(&one, &image, Form::Dxt5).unwrap();
    let back = read_image(&written.bytes, "dds").unwrap();
    assert_eq!(back.stored_levels(), 1);
    let tga = write_new(Own::Tga, &picture(8, 8)).unwrap().bytes;
    let image = read_image(&tga, "tga").unwrap();
    let written = write_form(&tga, &image, Form::Dxt3).unwrap();
    let back = read_image(&written.bytes, "dds").unwrap();
    assert_eq!(back.stored_levels(), 1);
}

#[test]
fn a_form_refuses_what_it_cannot_hold() {
    let tga = write_new(Own::Tga, &picture(6, 8)).unwrap().bytes;
    let image = read_image(&tga, "tga").unwrap();
    let refused = write_form(&tga, &image, Form::Dxt1).unwrap_err();
    assert!(refused.to_string().contains("multiples of 4"), "{refused}");
    let huge = Image {
        width: 16384,
        height: 16384,
        ..image.clone()
    };
    let refused = write_form(&tga, &huge, Form::Tga24).unwrap_err();
    assert!(refused.to_string().contains("budget"), "{refused}");
    assert!(write_form(b"DDS cut", &image, Form::Dds32).is_err());
    let mut wide = write_new(Own::Dds, &picture(8, 8)).unwrap().bytes;
    wide[12..20].fill(0xFF);
    assert!(write_form(&wide, &picture(8, 8), Form::Dxt5).is_err());
}

/// Real: the icons of the samples, in every form, keep their size; in their own form, their levels' bytes.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_icon_is_written_in_every_form() {
    let mut seen = 0;
    each_sample(&[".dds"], |name, bytes| {
        if !name.contains("icon") {
            return;
        }
        let Some(own) = Form::of(bytes) else { return };
        let image = read_image(bytes, own.kind().extension()).unwrap();
        if image.width > 1024 || image.height > 1024 {
            return;
        }
        let whole = image.width.is_multiple_of(4) && image.height.is_multiple_of(4);
        for form in Form::ALL {
            if form.blocks().is_some() && !whole {
                continue;
            }
            let written = write_form(bytes, &image, form).unwrap().bytes;
            let back = read_image(&written, form.kind().extension()).unwrap();
            let sides = (back.width, back.height);
            assert_eq!(sides, (image.width, image.height), "{name} {form:?}");
            if form.kind() == Own::Dds && own.kind() == Own::Dds {
                assert_eq!(back.stored_levels(), image.stored_levels(), "{name}");
            }
            if form == own && own.blocks().is_some() {
                assert!(written[128..] == bytes[128..], "{name}");
            }
        }
        seen += 1;
    });
    println!("{seen} icons in every form");
}

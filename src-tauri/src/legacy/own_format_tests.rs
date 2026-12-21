//! An old client's pictures and sounds replaced and saved in their own form ([`super::own_format`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::Sah;
use studio_formats::sound::legacy_wave;
use studio_formats::sound::shape::Shape;
use studio_formats::sound::wave::pcm16_wav;
use studio_formats::texture::import::{Image, Stored, read_image};
use studio_formats::texture::legacy_write::{Form, Own, write_new};
use tauri::async_runtime::block_on;

use super::changes_tests::{copies, kept, seen};
use super::own_format::{
    Build, build_picture, listen_sound, replace_sound, replace_texture, save_sound, save_texture,
    save_texture_as, shape_sound, sound_levels,
};
use super::tests::{Saf, folder, refusal, state};
use crate::commands::legacy_open::open;
use crate::commands::sounds::{open_sound, to_pcm};
use crate::commands::texture_format::{formats, set_format};
use crate::commands::textures::{clear_replacement, open_texture};
use crate::state::AppState;

/// A `width` x `height` opaque picture, its colours a ramp moved by `shift`.
fn picture(width: u32, height: u32, shift: u8) -> Image {
    let rgba = (0..width * height)
        .flat_map(|i| [(i * 9) as u8 ^ shift, (i * 5) as u8, shift, 255])
        .collect();
    Image {
        width,
        height,
        stored: Stored::Rgba(vec![rgba]),
        kind: "PNG".into(),
    }
}

/// An 8-bit mono WAV of 5 samples with a LIST chunk after its data, as the old clients' sounds have them.
fn wav8() -> Vec<u8> {
    let mut out =
        b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x11\x2b\0\0\x11\x2b\0\0\x01\0\x08\0".to_vec();
    out.extend_from_slice(b"data\x05\0\0\0\x80\x81\x82\x83\x84\0LIST\x06\0\0\0INFOab");
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

/// A 2x2 8-bit BMP with a palette of two colours: it opens, and nothing here writes it back.
fn bmp8() -> Vec<u8> {
    let mut out = b"BM".to_vec();
    for v in [70u32, 0, 62, 40, 2, 2] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&[1, 0, 8, 0]);
    for v in [0u32, 0, 0, 0, 2, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0, 0, 1, 0, 0, 1, 0, 0, 0]);
    out
}

/// A 2x2 32-bit BMP whose high bytes vary (0, 60, 120, 180, bottom row first), as 86 of EP8's field maps are.
fn bmp32() -> Vec<u8> {
    let mut out = write_new(Own::Bmp, &picture(2, 2, 0)).unwrap().bytes;
    out[28] = 32;
    out.truncate(54);
    out.extend((0..4u8).flat_map(|i| [i, i, i, i * 60]));
    out
}

/// A mono IMA ADPCM WAV of one 36-byte block (65 samples), as each old client's `sound\ch_mdown001.wav` is.
fn ima() -> Vec<u8> {
    let mut out = b"RIFF\0\0\0\0WAVEfmt \x14\0\0\0\x11\0\x01\0\x22\x56\0\0\x11\x2b\0\0\x24\0\x04\0\x02\0\x41\0".to_vec();
    out.extend_from_slice(b"data\x24\0\0\0");
    out.extend_from_slice(&[0; 36]);
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

/// A client in `dir` holding `interface\icon\01.dds` (an 8x8 DXT1 with its mips), `interface\pic.tga` and
/// `Sound\hit.wav`.
fn client(dir: &Path) -> PathBuf {
    let mut saf = Saf::default();
    let icon = saf.file(
        b"01.dds",
        &write_new(Own::Dds, &picture(8, 8, 0)).unwrap().bytes,
    );
    let tga = saf.file(
        b"pic.tga",
        &write_new(Own::Tga, &picture(4, 4, 0)).unwrap().bytes,
    );
    let hit = saf.file(b"hit.wav", &wav8());
    let eight = saf.file(b"eight.bmp", &bmp8());
    let alpha = saf.file(b"alpha.bmp", &bmp32());
    let adpcm = saf.file(b"ima.wav", &ima());
    let interface = folder(
        b"interface",
        vec![tga, eight, alpha],
        vec![folder(b"icon", vec![icon], vec![])],
    );
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![],
            vec![interface, folder(b"Sound", vec![hit, adpcm], vec![])],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf.0).unwrap();
    dir.join("data.sah")
}

struct Opened {
    state: AppState,
    id: u64,
    /// Last: removed once what the state holds open in it is let go.
    dir: tempfile::TempDir,
}

impl Opened {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sah = client(&dir.path().join("EP"));
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        Self { dir, state, id }
    }

    fn entry(&self, name: &str) -> usize {
        let archive = self.state.archive(self.id).unwrap();
        (0..archive.pack.entries().len())
            .find(|&i| archive.pack.display_name(i).ends_with(name))
            .unwrap()
    }

    fn texture(&self, name: &str) -> u64 {
        block_on(open_texture(&self.state, self.id, self.entry(name)))
            .unwrap()
            .texture_id
    }

    /// `bytes` written as the file `name` beside the client.
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join("mine").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// The one copy the change list holds.
    fn copy(&self) -> Vec<u8> {
        let copies = copies(&self.state, self.id);
        assert_eq!(copies.len(), 1, "{copies:?}");
        std::fs::read(&copies[0]).unwrap()
    }
}

/// A save with nothing to save, from a file that changed since it was chosen, or over an index the view did not show
/// is refused, and the change list stays as it was.
#[test]
fn a_save_refuses_when_anything_moved_and_changes_nothing() {
    let c = Opened::new();
    let texture = c.texture("pic.tga");
    let seen = seen(&c.state, c.id);
    let none = refusal(block_on(save_texture(&c.state, texture, Some(&seen))));
    assert!(none.contains("no replacement"), "{none}");
    let png = c.file(
        "new.png",
        &write_new(Own::Png, &picture(4, 4, 1)).unwrap().bytes,
    );
    block_on(replace_texture(&c.state, texture, png.clone())).unwrap();
    std::fs::write(&png, write_new(Own::Png, &picture(4, 4, 2)).unwrap().bytes).unwrap();
    let moved = refusal(block_on(save_texture(&c.state, texture, Some(&seen))));
    assert!(moved.contains("not the picture it was"), "{moved}");
    block_on(replace_texture(&c.state, texture, png)).unwrap();
    let stale = refusal(block_on(save_texture(
        &c.state,
        texture,
        Some(&"0".repeat(64)),
    )));
    assert!(stale.contains("data.sah has changed"), "{stale}");
    assert!(kept(&c.state, c.id).changes.is_empty());
    assert!(copies(&c.state, c.id).is_empty());
    block_on(save_texture(&c.state, texture, Some(&seen))).unwrap();
    let tga = c.copy();
    assert_eq!(Own::of(&tga), Some(Own::Tga));
    assert_eq!(read_image(&tga, "tga").unwrap().stored_levels(), 1);
}

/// A sound of an old client replaced from a stereo 16-bit WAV is saved as 8-bit mono, its LIST chunk kept; it is heard
/// before; one whose file changed since it was chosen is refused.
#[test]
fn a_client_sound_is_saved_in_its_own_form() {
    let c = Opened::new();
    let sound = block_on(open_sound(&c.state, c.id, c.entry("hit.wav")))
        .unwrap()
        .sound_id;
    let stereo = c.file(
        "new.wav",
        &pcm16_wav(2, 22050, &[1000, 3000, -2000, -4000]).unwrap(),
    );
    let built = block_on(replace_sound(&c.state, sound, stereo.clone())).unwrap();
    assert!(
        built.notes.join(" ").contains("mixed to mono"),
        "{:?}",
        built.notes
    );
    let heard = block_on(listen_sound(&c.state, sound, true)).unwrap();
    assert_eq!(legacy_wave::read(&heard).unwrap().bits, 16);
    let seen = seen(&c.state, c.id);
    std::fs::write(&stereo, pcm16_wav(2, 22050, &[0, 0, 0, 0]).unwrap()).unwrap();
    let moved = refusal(block_on(save_sound(&c.state, sound, Some(&seen))));
    assert!(moved.contains("not the sound it was"), "{moved}");
    assert!(kept(&c.state, c.id).changes.is_empty());
    std::fs::write(
        &stereo,
        pcm16_wav(2, 22050, &[1000, 3000, -2000, -4000]).unwrap(),
    )
    .unwrap();
    block_on(save_sound(&c.state, sound, Some(&seen))).unwrap();
    let copy = c.copy();
    let wav = legacy_wave::read(&copy).unwrap();
    assert_eq!(
        (wav.channels, wav.bits, wav.sample_rate, wav.data_len),
        (1, 8, 22050, 2)
    );
    assert!(copy.ends_with(b"LIST\x06\0\0\0INFOab"));
    assert!(c.state.sounds().get(&sound).unwrap().replacement.is_none());
}

/// Save as writes every kind beside the client; the entry's own kind is written as the entry holds it; into the
/// client's folder nothing is written.
#[test]
fn save_as_writes_every_kind_but_never_into_the_client() {
    let c = Opened::new();
    let texture = c.texture("01.dds");
    let out = c.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for kind in [Own::Dds, Own::Tga, Own::Bmp, Own::Jpg, Own::Png] {
        let target = out.join(format!("icon.{}", kind.extension()));
        block_on(save_texture_as(&c.state, texture, target.clone())).unwrap();
        assert_eq!(Own::of(&std::fs::read(&target).unwrap()), Some(kind));
    }
    let entry = c
        .state
        .archive(c.id)
        .unwrap()
        .pack
        .read_entry(c.entry("01.dds"))
        .unwrap();
    assert_eq!(std::fs::read(out.join("icon.dds")).unwrap(), entry);
    let inside = c.dir.path().join("EP").join("icon.png");
    let refused = refusal(block_on(save_texture_as(&c.state, texture, inside.clone())));
    assert!(
        refused.contains("inside the old client's folder"),
        "{refused}"
    );
    assert!(!inside.exists());
}

/// The fixture lets go of what its state holds open before its folder is removed, so none of it is left.
#[test]
fn the_fixture_leaves_no_folder_behind() {
    let c = Opened::new();
    let dir = c.dir.path().to_path_buf();
    drop(c);
    assert!(!dir.exists(), "{}", dir.display());
}

fn ids(state: &AppState, texture: u64) -> (String, String, Vec<String>) {
    let f = formats(state, texture).unwrap();
    let ids = f.formats.into_iter().map(|c| c.id).collect();
    (f.own, f.chosen, ids)
}

/// A picture of an old client is written in the format chosen: built as its replacement (nothing is kept yet), taken
/// back by its own format, saved as one Replace, and read back as that format.
#[test]
fn a_client_picture_is_saved_in_the_format_chosen() {
    let c = Opened::new();
    let texture = c.texture("01.dds");
    let (own, chosen, offered) = ids(&c.state, texture);
    assert_eq!((&*own, &*chosen), ("DDS DXT1", "DDS DXT1"));
    assert_eq!((&*offered[0], offered.len()), ("DDS DXT1", 8));
    let refused = block_on(set_format(&c.state, texture, "PNG".into())).unwrap_err();
    assert!(refused.message.contains("does not read"), "{refused:?}");

    let info = block_on(set_format(&c.state, texture, "DDS 32-bit".into())).unwrap();
    let built = info.replacement.unwrap();
    // 8x8, 4x4, 2x2 and 1x1 of four bytes after the header.
    assert_eq!((built.report.size, &*built.file), (128 + 340, ""));
    assert_eq!(built.view.levels.len(), 4);
    assert_eq!(ids(&c.state, texture).1, "DDS 32-bit");
    assert!(kept(&c.state, c.id).changes.is_empty());
    let back = block_on(set_format(&c.state, texture, "DDS DXT1".into())).unwrap();
    assert!(back.replacement.is_none());

    let info = block_on(set_format(&c.state, texture, "TGA 24-bit".into())).unwrap();
    assert!(
        info.warnings.iter().any(|w| w.contains("mipmaps")),
        "{:?}",
        info.warnings
    );
    let seen = seen(&c.state, c.id);
    block_on(save_texture(&c.state, texture, Some(&seen))).unwrap();
    assert_eq!(kept(&c.state, c.id).changes.len(), 1);
    assert_eq!(read_image(&c.copy(), "tga").unwrap().stored_levels(), 1);
    assert_eq!(ids(&c.state, texture).0, "TGA 24-bit");
    assert_eq!(c.state.textures()[&texture].container, "TGA");
}

/// The format chosen holds for a file put in after it, and Discard forgets both.
#[test]
fn a_chosen_format_holds_for_the_file_replaced_with() {
    let c = Opened::new();
    let texture = c.texture("01.dds");
    let png = c.file(
        "new.png",
        &write_new(Own::Png, &picture(16, 16, 7)).unwrap().bytes,
    );
    block_on(replace_texture(&c.state, texture, png.clone())).unwrap();
    let info = block_on(set_format(&c.state, texture, "DDS DXT5".into())).unwrap();
    let built = info.replacement.unwrap();
    assert_eq!((&*built.view.format, built.view.width), ("BC3", 16));
    assert_eq!(built.file, png.display().to_string());
    let seen = seen(&c.state, c.id);
    block_on(save_texture(&c.state, texture, Some(&seen))).unwrap();
    assert_eq!(&c.copy()[84..88], b"DXT5");
    block_on(set_format(&c.state, texture, "BMP 24-bit".into())).unwrap();
    clear_replacement(&c.state, texture).unwrap();
    assert_eq!(ids(&c.state, texture).1, "DDS DXT5");
}

/// A file whose sides the chosen format cannot hold is written in the file's own format, and the message says why.
#[test]
fn a_file_the_chosen_format_cannot_hold_goes_back_to_the_files_own() {
    let c = Opened::new();
    let texture = c.texture("01.dds");
    block_on(set_format(&c.state, texture, "DDS DXT5".into())).unwrap();
    let png = c.file(
        "odd.png",
        &write_new(Own::Png, &picture(10, 6, 7)).unwrap().bytes,
    );
    let built = block_on(replace_texture(&c.state, texture, png)).unwrap();
    assert_eq!(built.chosen, None);
    let notes = built.notes.join(" ");
    assert!(
        notes.contains("DDS DXT5") && notes.contains("multiples of 4"),
        "{notes}"
    );
    assert_eq!(ids(&c.state, texture).1, "DDS DXT1");
    let seen = seen(&c.state, c.id);
    block_on(save_texture(&c.state, texture, Some(&seen))).unwrap();
    assert_eq!(read_image(&c.copy(), "dds").unwrap().width, 10);
    let missing = c.dir.path().join("none.png");
    block_on(set_format(&c.state, texture, "TGA 32-bit".into())).unwrap();
    let refused = block_on(replace_texture(&c.state, texture, missing)).unwrap_err();
    assert_eq!(refused.code, "io");
    assert_eq!(ids(&c.state, texture).1, "TGA 32-bit", "nothing changed");
}

/// Only the refusal of the format itself has the code the way back goes by; a damaged file has another.
#[test]
fn a_damaged_file_is_not_told_as_one_the_format_cannot_hold() {
    let c = Opened::new();
    let texture = c.texture("01.dds");
    let odd = write_new(Own::Png, &picture(10, 6, 7)).unwrap().bytes;
    for (name, bytes, code) in [
        ("odd.png", &odd[..], "misfit"),
        ("cut.png", &odd[..odd.len() / 2], "invalid_data"),
    ] {
        let how = Build {
            file: c.file(name, bytes),
            to: Form::from_name("DDS DXT5"),
            hotspot: None,
        };
        let refused = block_on(build_picture(&c.state, texture, how)).unwrap_err();
        assert_eq!(refused.code, code, "{refused:?}");
    }
}

/// A name the game reads no DDS under offers none, and a form that is none of those written is named as it is.
#[test]
fn only_what_the_game_reads_under_the_name_is_offered() {
    let c = Opened::new();
    let (_, _, offered) = ids(&c.state, c.texture("pic.tga"));
    assert_eq!(offered, ["TGA 24-bit", "TGA 32-bit", "BMP 24-bit"]);
    let (own, _, offered) = ids(&c.state, c.texture("alpha.bmp"));
    assert_eq!(own, "BMP 32-bit");
    assert_eq!(offered.len(), 4);
}

/// An old client's IMA ADPCM sound becomes PCM in one step, saved as one Replace; it is then replaced like any other.
#[test]
fn a_client_adpcm_sound_becomes_pcm() {
    let c = Opened::new();
    let opened = block_on(open_sound(&c.state, c.id, c.entry("ima.wav"))).unwrap();
    assert!(opened.adpcm && opened.read_only_reason.is_none());
    let sound = opened.sound_id;
    let built = block_on(to_pcm(&c.state, sound)).unwrap();
    let made = built.replacement.unwrap();
    assert_eq!((&*made.view.container, &*made.file), ("WAV", ""));
    assert!(kept(&c.state, c.id).changes.is_empty());
    let seen = seen(&c.state, c.id);
    block_on(save_sound(&c.state, sound, Some(&seen))).unwrap();
    let wav = legacy_wave::read(&c.copy()).unwrap();
    assert_eq!((wav.format_tag, wav.bits, wav.data_len), (1, 16, 130));
    let again = block_on(open_sound(&c.state, c.id, c.entry("ima.wav"))).unwrap();
    assert!(!again.adpcm && again.read_only_reason.is_none());
    let twice = block_on(to_pcm(&c.state, sound)).unwrap_err();
    assert!(twice.message.contains("not ADPCM"), "{twice:?}");
    let pcm = c.file("new.wav", &pcm16_wav(1, 22050, &[1, 2]).unwrap());
    block_on(replace_sound(&c.state, sound, pcm)).unwrap();
}

/// A sound is trimmed and levelled by a recipe: it acts on the file chosen (never on an earlier trim), taking it away
/// gives the file's sound back, and Save writes what the recipe built, in the sound's own form. The sound itself with
/// nothing done to it is no replacement.
#[test]
fn a_client_sound_is_trimmed_and_levelled_by_a_recipe() {
    let c = Opened::new();
    let sound = block_on(open_sound(&c.state, c.id, c.entry("hit.wav")))
        .unwrap()
        .sound_id;
    let frames = |c: &Opened| {
        let levels = block_on(sound_levels(&c.state, sound)).unwrap();
        (
            levels.base.frames,
            levels.built.map(|b| b.frames),
            levels.shape,
        )
    };
    assert_eq!(frames(&c), (5, None, None));

    // The sound itself, levelled: a replacement with no file; with the recipe taken away, none.
    let level = Shape {
        from_ms: 0,
        to_ms: None,
        peak_db: Some(0.0),
    };
    let built = block_on(shape_sound(&c.state, sound, Some(level))).unwrap();
    assert!(
        built.notes.join(" ").contains("louder"),
        "{:?}",
        built.notes
    );
    {
        let docs = c.state.sounds();
        let (_, report, file) = docs.get(&sound).unwrap().replacement.as_ref().unwrap();
        assert_eq!(
            (report.source.as_str(), file.as_str()),
            ("This sound, levelled", "")
        );
    }
    block_on(shape_sound(&c.state, sound, None)).unwrap();
    assert!(c.state.sounds().get(&sound).unwrap().replacement.is_none());

    // 8000 Hz: 8 frames a millisecond.
    let samples: Vec<i16> = (0..80).map(|n| (n % 8) * 1000).collect();
    let file = c.file("long.wav", &pcm16_wav(1, 8000, &samples).unwrap());
    block_on(replace_sound(&c.state, sound, file)).unwrap();
    assert_eq!(frames(&c), (80, Some(80), None));
    let cut = Shape {
        from_ms: 2,
        to_ms: Some(6),
        peak_db: Some(0.0),
    };
    let built = block_on(shape_sound(&c.state, sound, Some(cut))).unwrap();
    assert!(
        built.notes.join(" ").contains("Kept 32 of 80 samples"),
        "{:?}",
        built.notes
    );
    assert_eq!(frames(&c), (80, Some(32), Some(cut)));
    let wider = Shape {
        from_ms: 0,
        to_ms: Some(9),
        peak_db: None,
    };
    block_on(shape_sound(&c.state, sound, Some(wider))).unwrap();
    assert_eq!(frames(&c), (80, Some(72), Some(wider)));
    let nothing = Shape {
        from_ms: 50,
        to_ms: None,
        peak_db: None,
    };
    let refused = refusal(block_on(shape_sound(&c.state, sound, Some(nothing))));
    assert!(refused.contains("nothing would be left"), "{refused}");
    assert_eq!(
        frames(&c),
        (80, Some(72), Some(wider)),
        "a refusal changes nothing"
    );
    block_on(shape_sound(&c.state, sound, None)).unwrap();
    assert_eq!(frames(&c), (80, Some(80), None));

    block_on(shape_sound(&c.state, sound, Some(cut))).unwrap();
    let seen = seen(&c.state, c.id);
    block_on(save_sound(&c.state, sound, Some(&seen))).unwrap();
    let copy = c.copy();
    let wav = legacy_wave::read(&copy).unwrap();
    assert_eq!(
        (wav.channels, wav.bits, wav.sample_rate, wav.data_len),
        (1, 8, 8000, 32)
    );
    // The loudest sample is the top an 8-bit sound stores.
    assert_eq!(
        copy[wav.data_at..wav.data_at + wav.data_len].iter().max(),
        Some(&255)
    );
    assert!(copy.ends_with(b"LIST\x06\0\0\0INFOab"));
    let docs = c.state.sounds();
    let doc = docs.get(&sound).unwrap();
    assert!(doc.replacement.is_none() && doc.shape.is_none());
}

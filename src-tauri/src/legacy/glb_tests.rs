//! A row, a mesh and a clip of a made-up client to a `.glb` and back: one change that one Undo takes back, and nothing at
//! all on a dry run or a refusal, whatever step it comes at.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::texture::import::{Image, Stored};
use studio_formats::texture::legacy_write::{Own, write_new};
use tauri::async_runtime::block_on;

use super::super::changes::{self, delete, undo};
use super::super::changes_tests::{AT, copies, kept, seen, write};
use super::super::convert::tests::client;
use super::super::extract::open_folder;
use super::super::glb::{GlbExport, alpha_of, export};
use super::super::glb_forms::ModelForm;
use super::super::real_tests::{listing, samples};
use super::super::route::bytes_now;
use super::super::route::tests::{entry, state};
use super::super::save::save;
use super::*;
use crate::commands::legacy_open::open;
use crate::commands::legacy_stage::tests::{
    alt, character, character_of, clip, item_mesh, itm, list, mlt, mon,
};

#[path = "glb_fbx_tests.rs"]
pub(in crate::legacy) mod fbx;
#[path = "glb_forms_tests.rs"]
mod forms;

const PICTURE: &str = r"Monster\DDS\mob.dds";
const IDLE: &str = r"Monster\ANI\i.ANI";
const BODY: &str = r"Monster\3DC\body.3DC";
const MON: &str = r"Monster\Monster.MON";

/// An 8x8 DDS of one colour.
fn dds(colour: [u8; 4]) -> Vec<u8> {
    let image = Image {
        width: 8,
        height: 8,
        stored: Stored::Rgba(vec![colour.repeat(64)]),
        kind: String::new(),
    };
    write_new(Own::Dds, &image).unwrap().bytes
}

/// A character mesh of two bones whose first vertex follows the second.
fn two_bones() -> Vec<u8> {
    let mut out = character_of(2);
    // The second bone rests as the first does.
    out.copy_within(8..8 + 64, 8 + 64);
    // Behind the lead word, the bones, the vertex count, a position and the weight.
    out[4 + 4 + 128 + 4 + 12 + 4] = 1;
    out
}

/// [`item_mesh`] with two vertex frames.
fn moving_item() -> Vec<u8> {
    let mut out = item_mesh();
    out.extend([10u32, 2].map(u32::to_le_bytes).concat());
    for key in [0u32, 10] {
        out.extend(key.to_le_bytes());
        for _ in 0..3 {
            out.extend(
                [1.0f32, 2.0, 3.0, 0.0, 0.0, 1.0]
                    .map(f32::to_le_bytes)
                    .concat(),
            );
        }
    }
    out
}

fn files(colour: [u8; 4], idle: f32) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (MON, mon()),
        (BODY, character()),
        (r"Monster\3DC\head.3DC", character()),
        (r"Monster\3DC\big.3DC", two_bones()),
        (PICTURE, dds(colour)),
        (r"Monster\ANI\w.ANI", clip(0.0)),
        (r"Monster\ANI\r.ANI", clip(0.0)),
        (IDLE, clip(idle)),
        (r"Item\01.ITM", itm()),
        (r"Item\3DO\sword.3DO", moving_item()),
        (r"Item\DDS\sword.dds", dds(colour)),
        (r"Character\Human\humf_upper.MLT", mlt()),
        (r"Character\Human\humf_action.alt", alt()),
        (r"Character\Human\3DC\up.3DC", character()),
        (r"Character\Human\3DC\alone.3DC", character()),
        (r"Character\Human\ANI\idle.ANI", clip(5.0)),
        (r"Effect\a.3DE", vec![0; 8]),
    ]
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

struct Open {
    dir: tempfile::TempDir,
    state: AppState,
    id: u64,
}

impl Open {
    fn new(files: &[(&'static str, Vec<u8>)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &client(&dir.path().join("EP4"), files))
            .unwrap()
            .id;
        Self { dir, state, id }
    }

    fn row(&self, path: &str, name: &str, row: usize) -> Of {
        let at = entry(&self.state, self.id, path);
        let opened = crate::commands::tables::open_table(&self.state, self.id, at);
        Of::Row {
            table_id: block_on(opened).unwrap().table_id,
            list: list(name),
            row,
        }
    }

    fn file(&self, path: &str) -> Of {
        Of::File {
            archive_id: self.id,
            entry: entry(&self.state, self.id, path),
        }
    }

    fn export_to(&self, of: &Of, target: Option<&Path>) -> CommandResult<GlbExport> {
        self.export_as(of, target, ModelForm::Glb)
    }

    fn export_as(
        &self,
        of: &Of,
        target: Option<&Path>,
        form: ModelForm,
    ) -> CommandResult<GlbExport> {
        export(&self.state, of, &seen(&self.state, self.id), target, form)
    }

    fn export(&self, of: &Of) -> (PathBuf, GlbExport) {
        let target = self.dir.path().join("out").join("made.glb");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&target);
        let made = self.export_to(of, Some(&target)).unwrap();
        (target, made)
    }

    fn replace(
        &self,
        of: &Of,
        glb: &Path,
        three: bool,
        base: Option<&str>,
    ) -> CommandResult<GlbReplaced> {
        replace(
            &self.state,
            of,
            &seen(&self.state, self.id),
            glb,
            three,
            base,
        )
    }

    fn refused(&self, of: &Of, glb: &Path) -> String {
        let why = self.replace(of, glb, true, None).unwrap_err().message;
        assert!(
            kept(&self.state, self.id).changes.is_empty()
                && copies(&self.state, self.id).is_empty()
        );
        why
    }

    fn now(&self, path: &str) -> Vec<u8> {
        bytes_now(&self.state, self.id, entry(&self.state, self.id, path)).unwrap()
    }

    /// How far the client's clip at `path` moves its bone at `frame`.
    fn moved(&self, path: &str, frame: f32) -> f32 {
        let clip = ani::read(&self.now(path)).unwrap();
        studio_formats::model::anim::sample_frame(&clip, frame).joints[0].global[12]
    }
}

/// The `.glb`'s JSON changed by `edit`, in a new file.
fn edited(glb: &Path, edit: impl Fn(&mut serde_json::Value)) -> PathBuf {
    let bytes = std::fs::read(glb).unwrap();
    let size = u32::from_le_bytes(*bytes[12..].first_chunk().unwrap()) as usize;
    let mut json = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
    edit(&mut json);
    let mut text = serde_json::to_vec(&json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let rest = &bytes[20 + size..];
    let mut out = [b"glTF", &2u32.to_le_bytes()[..]].concat();
    out.extend(
        u32::try_from(20 + text.len() + rest.len())
            .unwrap()
            .to_le_bytes(),
    );
    out.extend(u32::try_from(text.len()).unwrap().to_le_bytes());
    out.extend(b"JSON");
    out.extend(text);
    out.extend(rest);
    write(&glb.with_file_name("edited.glb"), &out)
}

#[test]
fn a_model_rows_glb_replaces_its_files_as_one_change_that_one_undo_takes_back() {
    let from = Open::new(&files(RED, 5.0));
    let of = from.row(MON, "records", 0);
    // A dry run names the file and writes nothing.
    let dry = from.export_to(&of, None).unwrap();
    assert_eq!(dry.name, "body.glb");
    assert!(dry.lost.is_empty() && dry.notes.iter().any(|n| n.contains("30 fps")));
    let (glb, _) = from.export(&of);
    // Only a new file is ever written.
    assert!(from.export_to(&of, Some(&glb)).is_err());
    // Nor one of a client that is another by now: its numbers may name other files.
    let why = export(&from.state, &of, "00", None, ModelForm::Glb)
        .unwrap_err()
        .message;
    assert!(why.contains("changed since this view was read"), "{why}");

    let to = Open::new(&files(BLUE, 2.0));
    let of = to.row(MON, "records", 0);
    let dry = to.replace(&of, &glb, false, None).unwrap();
    assert!(
        dry.narrow && dry.client.is_none() && dry.lost.is_empty(),
        "{dry:?}"
    );
    assert!(
        dry.files.contains(&PICTURE.to_owned()) && dry.files.contains(&IDLE.to_owned()),
        "{dry:?}"
    );
    assert!(
        dry.notes
            .iter()
            .any(|n| n.starts_with(PICTURE) && n.contains("rows 0, 1, 2, 3")),
        "{dry:?}"
    );
    assert!(kept(&to.state, to.id).changes.is_empty());

    // Another .glb than the one the user said yes to is refused.
    assert!(to.replace(&of, &glb, true, Some(&dry.base)).is_err());
    assert!(to.replace(&of, &glb, false, Some("00")).is_err());
    assert!(kept(&to.state, to.id).changes.is_empty());

    let before = [PICTURE, IDLE, BODY].map(|p| to.now(p));
    let done = to.replace(&of, &glb, false, Some(&dry.base)).unwrap();
    assert_eq!(done.files, dry.files);
    let is = to_original::embedded(&to.now(PICTURE), "dds").unwrap();
    assert!(is.rgba[0] > 240 && is.rgba[2] < 10, "{:?}", &is.rgba[..4]);
    assert!((to.moved(IDLE, 4.0) - 5.0).abs() < 1e-3);
    assert!(!to.now(IDLE).starts_with(b"ANI_"), "the old clip's form");
    assert!(!to.now(BODY).starts_with(&444u32.to_le_bytes()));

    let last = kept(&to.state, to.id).changes.last().unwrap().id;
    undo(&to.state, to.id, last).unwrap();
    assert!(kept(&to.state, to.id).changes.is_empty());
    assert_eq!([PICTURE, IDLE, BODY].map(|p| to.now(p)), before);

    // Three weights, when the user wants them.
    let dry = to.replace(&of, &glb, true, None).unwrap();
    assert!(!dry.narrow);
    to.replace(&of, &glb, true, Some(&dry.base)).unwrap();
    assert!(to.now(BODY).starts_with(&444u32.to_le_bytes()));
}

#[test]
fn a_file_the_client_lacks_is_added_and_a_clip_the_glb_lacks_stays() {
    let from = Open::new(&files(RED, 5.0));
    let (glb, _) = from.export(&from.row(MON, "records", 0));
    let mut less = files(BLUE, 2.0);
    less.retain(|(path, _)| *path != PICTURE);
    let to = Open::new(&less);
    let of = to.row(MON, "records", 0);
    let dry = to.replace(&of, &glb, true, None).unwrap();
    to.replace(&of, &glb, true, Some(&dry.base)).unwrap();
    let list = kept(&to.state, to.id).changes;
    assert_eq!(
        list.iter()
            .filter(|c| matches!(c.change, Change::Add { .. }))
            .count(),
        1
    );

    let to = Open::new(&files(BLUE, 2.0));
    let of = to.row(MON, "records", 0);
    let fewer = edited(&glb, |json| {
        let clips = json["animations"].as_array_mut().unwrap();
        clips.retain(|clip| clip["name"] != "run");
    });
    let dry = to.replace(&of, &fewer, true, None).unwrap();
    assert!(
        dry.filled[0].contains("\"run\"") && dry.filled.len() == 1,
        "{dry:?}"
    );
    assert!(!dry.files.iter().any(|f| f.ends_with("r.ANI")));
}

#[test]
fn a_refusal_or_a_failure_at_any_step_leaves_everything_as_it_was() {
    let from = Open::new(&files(RED, 5.0));
    let (glb, _) = from.export(&from.row(MON, "records", 0));
    let to = Open::new(&files(BLUE, 2.0));
    let of = to.row(MON, "records", 0);
    let bad = |name: &str, bytes: &[u8]| write(&glb.with_file_name(name), bytes);
    let whole = std::fs::read(&glb).unwrap();
    to.refused(&of, &bad("text.glb", b"not a glb"));
    to.refused(&of, &bad("cut.glb", &whole[..whole.len() / 2]));
    to.refused(&of, &glb.with_file_name("none.glb"));
    // Never read, however much of it there is.
    let huge = bad("huge.glb", &whole);
    (std::fs::OpenOptions::new().write(true).open(&huge).unwrap())
        .set_len(MAX_GLB + 1)
        .unwrap();
    assert!(to.refused(&of, &huge).contains("larger than 128 MB"));
    // No other file is opened, and no loop followed.
    let outside = edited(&glb, |json| {
        json["buffers"][0]["uri"] = "file:///C:/secret.bin".into()
    });
    to.refused(&of, &outside);
    let picture = edited(&glb, |json| {
        json["images"][0] = serde_json::json!({ "uri": "//host/share/a.png" });
    });
    to.refused(&of, &picture);
    let looped = edited(&glb, |json| {
        for node in json["nodes"].as_array_mut().unwrap() {
            node["children"] = serde_json::json!([0]);
        }
    });
    to.refused(&of, &looped);
    // A mesh by itself, and a row of another list.
    to.refused(&to.file(r"Effect\a.3DE"), &glb);
    to.refused(
        &to.row(r"Character\Human\humf_action.alt", "actions", 1),
        &glb,
    );

    // The third file cannot be written: the first two go again.
    let dry = to.replace(&of, &glb, true, None).unwrap();
    assert!(dry.files.len() > 3, "{dry:?}");
    let archive = to.state.archive(to.id).unwrap();
    let work = changes::work_of(&to.state, &archive).unwrap();
    let first = changes::reserve(&mut changes::current(&archive, &work).unwrap());
    std::fs::create_dir_all(part_of(&work, first + 2)).unwrap();
    let before = dry.files.iter().map(|f| to.now(f)).collect::<Vec<_>>();
    to.replace(&of, &glb, true, Some(&dry.base)).unwrap_err();
    assert_eq!(copies(&to.state, to.id), [part_of(&work, first + 2)]);
    assert!(kept(&to.state, to.id).changes.is_empty());
    assert_eq!(
        dry.files.iter().map(|f| to.now(f)).collect::<Vec<_>>(),
        before
    );
}

#[test]
fn an_items_vertex_frames_are_said_before_they_are_dropped() {
    let from = Open::new(&files(RED, 5.0));
    let to = Open::new(&files(BLUE, 5.0));
    let sword = r"Item\3DO\sword.3DO";
    let row = |o: &Open| [o.row(r"Item\01.ITM", "entries", 1), o.file(sword)];
    for (of, at) in row(&from).iter().zip(row(&to)) {
        let (glb, made) = from.export(of);
        assert!(made.lost[0].starts_with("The 2 vertex frames"), "{made:?}");
        let dry = to.replace(&at, &glb, false, None).unwrap();
        assert!(dry.lost[0].starts_with("The 2 vertex frames"), "{dry:?}");
        assert_eq!(dry.files, [sword, r"Item\DDS\sword.dds"]);
        to.replace(&at, &glb, false, Some(&dry.base)).unwrap();
        // Without frames, the mesh is the same.
        assert_eq!(to.now(sword)[8..item_mesh().len()], item_mesh()[8..]);
        let last = kept(&to.state, to.id).changes.last().unwrap().id;
        undo(&to.state, to.id, last).unwrap();
    }
}

#[test]
fn a_mesh_renamed_in_the_list_keeps_the_picture_and_alpha_of_its_row() {
    let o = Open::new(&files(RED, 5.0));
    let sword = r"Item\3DO\sword.3DO";
    let of = o.file(sword);
    let Of::Row { table_id, .. } = o.row(r"Item\01.ITM", "entries", 1) else {
        unreachable!()
    };
    let seen = seen(&o.state, o.id);
    let names = [(sword.to_owned(), "blade.3DO".to_owned())];
    crate::legacy::row_files::rename_row_files(&o.state, table_id, 1, &seen, &names, true).unwrap();
    let at = entry(&o.state, o.id, sword);
    let alpha = alpha_of(&o.state, o.id, at, Reader::Item).unwrap();
    assert_eq!(alpha, Some(1));
    let (_, made) = o.export(&of);
    assert!(
        !made.lost.iter().any(|l| l.starts_with("Its picture")),
        "{made:?}"
    );
}

#[test]
fn a_worn_mesh_and_a_clip_go_out_and_back_too() {
    let o = Open::new(&files(RED, 5.0));
    let up = r"Character\Human\3DC\up.3DC";
    let idle = r"Character\Human\ANI\idle.ANI";
    let alone = r"Character\Human\3DC\alone.3DC";
    let upper = o.row(r"Character\Human\humf_upper.MLT", "entries", 0);
    let action = o.row(r"Character\Human\humf_action.alt", "actions", 0);
    for (of, path) in [
        (upper, up),
        (o.file(up), up),
        (o.file(alone), alone),
        (o.file(BODY), BODY),
        (action, idle),
        (o.file(idle), idle),
    ] {
        let (glb, made) = o.export(&of);
        // Only the mesh no row draws has no picture.
        let unknown = made
            .lost
            .iter()
            .any(|l| l.starts_with("Its picture: no row"));
        assert_eq!(
            (made.lost.len(), unknown),
            (
                usize::from(path == alone || path == BODY),
                path == alone || path == BODY
            ),
            "{path}: {made:?}"
        );
        let dry = o.replace(&of, &glb, true, None).unwrap();
        // White stands for no picture: nothing is lost.
        assert!(
            dry.lost.is_empty() && dry.files.iter().all(|f| f == path),
            "{path}: {dry:?}"
        );
        if path != idle {
            assert_eq!(dry.files, [path], "three weights");
        }
    }
    // A clip of other bones is refused.
    let (glb, _) = o.export(&o.file(r"Monster\3DC\big.3DC"));
    let why = o.refused(&o.file(BODY), &glb);
    assert!(why.contains("follows 2 bones"), "{why}");
}

/// `bytes` with the `nth` name `old` in them, behind its length, as `new`.
fn named(bytes: &[u8], nth: usize, old: &str, new: &str) -> Vec<u8> {
    let text = |t: &str| {
        let ansi = encode_ansi(t).unwrap();
        [&(ansi.len() as u32).to_le_bytes()[..], &ansi].concat()
    };
    let old = text(old);
    let at = (0..bytes.len()).filter(|at| bytes[*at..].starts_with(&old));
    let at = at.take(nth + 1).last().unwrap();
    [&bytes[..at], &text(new), &bytes[at + old.len()..]].concat()
}

/// [`files`] without the picture, the first row's two parts drawn with `pictures`.
fn with_pictures(pictures: [&str; 2]) -> Vec<(&'static str, Vec<u8>)> {
    let mut out = files(BLUE, 2.0);
    out.retain(|(path, _)| *path != PICTURE);
    let first = named(&out[0].1, 0, "mob.dds", pictures[0]);
    let again = usize::from(pictures[0] == "mob.dds");
    out[0].1 = named(&first, again, "mob.dds", pictures[1]);
    out
}

/// The .glb of [`files`]' first row, its second part blue.
fn two_pictures() -> (Open, PathBuf) {
    let mut own = with_pictures(["mob.dds", "b.dds"]);
    own.push((PICTURE, dds(RED)));
    own.push((r"Monster\DDS\b.dds", dds(BLUE)));
    let from = Open::new(&own);
    let (glb, _) = from.export(&from.row(MON, "records", 0));
    (from, glb)
}

#[test]
fn a_new_file_of_a_name_the_client_cannot_hold_is_refused_before_anything_is_made() {
    let (_from, glb) = two_pictures();
    let long = format!("{}.dds", "a".repeat(230));
    for bad in [
        "con.dds",
        r"..\..\..\a.dds",
        r"a\\b.dds",
        "a?.dds",
        "a.jpg",
        &long,
    ] {
        let to = Open::new(&with_pictures([bad, "b.dds"]));
        let of = to.row(MON, "records", 0);
        to.refused(&of, &glb);
    }
    // Two names of one hash are one file to the game.
    let to = Open::new(&with_pictures(["fire_r2.dds", "FireA02.dds"]));
    let why = to.refused(&to.row(MON, "records", 0), &glb);
    assert!(why.contains("same hash"), "{why}");
    // Another case is the same file, but only of A to Z, as the index folds its names.
    let to = Open::new(&with_pictures(["Ab.dds", "aB.dds"]));
    let why = to.refused(&to.row(MON, "records", 0), &glb);
    assert!(why.contains("Two parts of the row draw"), "{why}");
    let to = Open::new(&with_pictures(["\u{d6}b.dds", "\u{f6}B.dds"]));
    let dry = to.replace(&to.row(MON, "records", 0), &glb, true, None);
    assert_eq!(
        dry.unwrap()
            .files
            .iter()
            .filter(|f| f.ends_with(".dds"))
            .count(),
        2
    );
}

/// The folder comes with the file at Save, in a data.sah and in a folder of extracted files.
#[test]
fn a_new_file_in_a_folder_the_client_lacks_is_saved() {
    let (_from, glb) = two_pictures();
    let made = |to: &Open| {
        let of = to.row(MON, "records", 0);
        let dry = to.replace(&of, &glb, true, None).unwrap();
        assert!(dry.files.contains(&PICTURE.to_owned()), "{dry:?}");
        to.replace(&of, &glb, true, Some(&dry.base)).unwrap();
        to.state.tables.lock().unwrap().clear();
        let saved = save(&to.state, to.id, &seen(&to.state, to.id), AT).unwrap();
        assert!(saved.saved, "{saved:?}");
    };
    let to = Open::new(&with_pictures(["mob.dds", "b.dds"]));
    made(&to);
    let again = open(&to.state, &to.dir.path().join("EP4").join("data.sah")).unwrap();
    let to = Open { id: again.id, ..to };
    let is = to_original::embedded(&to.now(PICTURE), "dds").unwrap();
    assert!(is.rgba[0] > 240, "{:?}", &is.rgba[..4]);

    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Mine").join("Data");
    for (path, bytes) in with_pictures(["mob.dds", "b.dds"]) {
        let at = path
            .split('\\')
            .fold(data.clone(), |at, name| at.join(name));
        write(&at, &bytes);
    }
    let state = state(&dir.path().join("profile"));
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let to = Open { dir, state, id };
    made(&to);
    assert!(data.join("Monster").join("DDS").join("mob.dds").is_file());
}

/// An earlier change of the same file is told on the dry run, and what Undo then brings back.
#[test]
fn a_file_changed_or_added_in_the_list_already_is_told_and_read_as_it_is_there() {
    let from = Open::new(&files(RED, 5.0));
    let (glb, _) = from.export(&from.row(MON, "records", 0));
    let to = Open::new(&files(BLUE, 2.0));
    let of = to.row(MON, "records", 0);
    let green = write(
        &to.dir.path().join("in").join("green.dds"),
        &dds([0, 255, 0, 255]),
    );
    let at = entry(&to.state, to.id, PICTURE);
    super::super::import::replace(&to.state, to.id, &seen(&to.state, to.id), at, &green).unwrap();
    let told = |dry: &GlbReplaced, words: &str| {
        let said = dry
            .notes
            .iter()
            .any(|n| n.starts_with(PICTURE) && n.contains(words));
        assert!(said, "{words}: {dry:?}");
    };
    let dry = to.replace(&of, &glb, true, None).unwrap();
    told(
        &dry,
        "Undo brings back the client's own file, not that change",
    );
    to.replace(&of, &glb, true, Some(&dry.base)).unwrap();
    let last = kept(&to.state, to.id).changes.last().unwrap().id;
    undo(&to.state, to.id, last).unwrap();
    assert_eq!(to.now(PICTURE), dds(BLUE));

    // Added by the list: that file is the old one.
    let to = Open::new(&with_pictures(["mob.dds", "mob.dds"]));
    let of = to.row(MON, "records", 0);
    let dry = to.replace(&of, &glb, true, None).unwrap();
    to.replace(&of, &glb, true, Some(&dry.base)).unwrap();
    let again = to.replace(&of, &glb, true, None).unwrap();
    assert!(again.files.is_empty(), "{again:?}");
    let other = Open::new(&files([0, 255, 0, 255], 5.0));
    let (green, _) = other.export(&other.row(MON, "records", 0));
    let dry = to.replace(&of, &green, true, None).unwrap();
    assert_eq!(dry.files, [PICTURE]);
    told(
        &dry,
        "Undo takes the file away, and does not bring back that change",
    );
    to.replace(&of, &green, true, Some(&dry.base)).unwrap();
    let adds = kept(&to.state, to.id).changes;
    let adds = adds
        .iter()
        .filter(|c| matches!(c.change, Change::Add { .. }));
    assert_eq!(adds.count(), 1);
    // And an export shows it.
    let (out, made) = to.export(&of);
    assert!(made.lost.is_empty(), "{made:?}");
    let same = to.replace(&of, &out, true, None).unwrap();
    assert!(same.files.is_empty(), "{same:?}");
}

#[test]
fn every_list_that_names_a_file_is_told() {
    let from = Open::new(&files(RED, 5.0));
    let mut own = files(BLUE, 2.0);
    own.push((r"Monster\Other.MON", mon()));
    let to = Open::new(&own);
    let users = |of: &Of, (glb, _): (PathBuf, GlbExport), path: &str| {
        let dry = to.replace(of, &glb, true, None).unwrap();
        let note = dry.notes.iter().find(|n| n.starts_with(path)).cloned();
        note.unwrap_or_else(|| panic!("{path}: {dry:?}"))
    };
    let row = from.export(&from.row(MON, "records", 0));
    let said = users(&to.row(MON, "records", 0), row, PICTURE);
    assert!(
        said.contains("Monster.MON rows 0, 1, 2, 3") && said.contains("Other.MON rows 0, 1, 2, 3"),
        "{said}"
    );
    // A clip by itself.
    let said = users(&to.file(IDLE), from.export(&from.file(IDLE)), IDLE);
    assert!(
        said.contains("Monster.MON rows 0, 2") && said.contains("Other.MON rows 0, 2"),
        "{said}"
    );
}

/// What it was checked against counts, not only what it replaces.
#[test]
fn a_body_whose_idle_clip_changed_since_the_check_refuses_the_change() {
    let from = Open::new(&files(RED, 5.0));
    let up = r"Character\Human\3DC\up.3DC";
    let (glb, _) = from.export(&from.file(up));
    let dry = from.replace(&from.file(up), &glb, true, None).unwrap();
    assert_eq!(dry.files, [up]);
    let idle = write(&from.dir.path().join("in").join("idle.ANI"), &clip(6.0));
    let at = entry(&from.state, from.id, r"Character\Human\ANI\idle.ANI");
    let now = seen(&from.state, from.id);
    super::super::import::replace(&from.state, from.id, &now, at, &idle).unwrap();
    let why = from.replace(&from.file(up), &glb, true, Some(&dry.base));
    assert!(
        why.unwrap_err()
            .message
            .contains("changed since it was checked")
    );
    // The body stands elsewhere now, and that is told.
    let dry = from.replace(&from.file(up), &glb, true, None).unwrap();
    assert!(dry.lost[0].contains("stands elsewhere"), "{dry:?}");
}

#[test]
fn a_file_that_is_no_mesh_or_clip_is_never_replaced() {
    let from = Open::new(&files(RED, 5.0));
    for (of, path) in [
        ((r"Item\01.ITM", "entries", 1), r"Item\3DO\sword.3DO"),
        ((MON, "records", 0), BODY),
        ((MON, "records", 0), IDLE),
    ] {
        let (glb, _) = from.export(&from.row(of.0, of.1, of.2));
        let mut own = files(BLUE, 2.0);
        let held = own.iter_mut().find(|(name, _)| *name == path).unwrap();
        held.1 = b"a quest text, named here by mistake".to_vec();
        let to = Open::new(&own);
        let why = to.refused(&to.row(of.0, of.1, of.2), &glb);
        assert!(why.starts_with(path) && why.contains("is no "), "{why}");
        assert!(why.ends_with(MEND), "{why}");
        // What the refusal says to do works.
        let at = entry(&to.state, to.id, path);
        delete(&to.state, to.id, &seen(&to.state, to.id), &[at], &[]).unwrap();
        to.state.tables().clear(); // closed, as the save asks
        let saved = save(&to.state, to.id, &seen(&to.state, to.id), AT).unwrap();
        assert!(saved.saved, "{}", saved.message);
        let row = to.row(of.0, of.1, of.2);
        let dry = to.replace(&row, &glb, true, None).unwrap();
        to.replace(&row, &glb, true, Some(&dry.base)).unwrap();
        let changes = kept(&to.state, to.id).changes;
        let added = |c: &changes::Staged| matches!(c.change, Change::Add { .. });
        assert_eq!(changes.iter().filter(|c| added(c)).count(), 1, "{path}");
        // An empty file holds nothing to lose, and is the client's all the same.
        held_empty(&from, of, path);
    }
    held_empty(&from, (MON, "records", 0), PICTURE);
}

/// Replaces a row whose file at `path` is there with no bytes: told, and no new file.
fn held_empty(from: &Open, of: (&str, &str, usize), path: &str) {
    let (glb, _) = from.export(&from.row(of.0, of.1, of.2));
    let mut own = files(BLUE, 2.0);
    (own.iter_mut().find(|(name, _)| *name == path).unwrap().1).clear();
    let to = Open::new(&own);
    let row = to.row(of.0, of.1, of.2);
    let dry = to.replace(&row, &glb, true, None).unwrap();
    let told = |n: &String| n.starts_with(path) && n.contains("is empty");
    assert!(dry.notes.iter().any(told), "{path}: {dry:?}");
    to.replace(&row, &glb, true, Some(&dry.base)).unwrap();
    let changes = kept(&to.state, to.id).changes;
    let added = |c: &changes::Staged| matches!(c.change, Change::Add { .. });
    assert!(!changes.iter().any(added), "{path}");
    assert!(!to.now(path).is_empty(), "{path}");
}

#[test]
fn a_list_that_cannot_be_looked_through_is_named() {
    let odd = r"Other\alone.3DC";
    let mut own = files(BLUE, 2.0);
    own.push((r"Monster\Bad.MON", b"no list".to_vec()));
    let mut moved = character();
    moved[76..80].copy_from_slice(&3f32.to_le_bytes());
    own.push((odd, moved));
    let to = Open::new(&own);
    let from = Open::new(&files(RED, 5.0));
    let (glb, _) = from.export(&from.row(MON, "records", 0));
    let dry = to
        .replace(&to.row(MON, "records", 0), &glb, true, None)
        .unwrap();
    let said = |words: &str, part: &str| {
        let told = |n: &String| n.starts_with(words) && n.contains(part);
        assert!(dry.notes.iter().any(told), "{dry:?}");
    };
    said(
        &format!("Who else draws {PICTURE} was not checked: "),
        "Bad.MON does not read",
    );
    said(PICTURE, "Monster.MON rows 0, 1, 2, 3");

    // In a folder the lists do not name files of.
    let (glb, _) = to.export(&to.file(r"Monster\3DC\head.3DC"));
    let dry = to.replace(&to.file(odd), &glb, true, None).unwrap();
    let words = format!("Who else draws {odd} was not checked: ");
    assert!(dry.notes.iter().any(|n| n.starts_with(&words)), "{dry:?}");
}

/// In a folder of extracted files the change waits for Save, which keeps the old file first.
#[test]
fn an_extracted_folders_files_change_at_save() {
    let from = Open::new(&files(RED, 5.0));
    let (glb, _) = from.export(&from.row(MON, "records", 0));
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Mine").join("Data");
    for (path, bytes) in files(BLUE, 2.0) {
        write(
            &path
                .split('\\')
                .fold(data.clone(), |at, name| at.join(name)),
            &bytes,
        );
    }
    let state = state(&dir.path().join("profile"));
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let to = Open { dir, state, id };
    let of = to.row(MON, "records", 0);
    let dry = to.replace(&of, &glb, true, None).unwrap();
    to.replace(&of, &glb, true, Some(&dry.base)).unwrap();
    let picture = data.join("Monster").join("DDS").join("mob.dds");
    assert_eq!(
        std::fs::read(&picture).unwrap(),
        dds(BLUE),
        "it waits for Save"
    );
    to.state.tables.lock().unwrap().clear();
    let saved = save(&to.state, id, &seen(&to.state, id), AT).unwrap();
    assert!(saved.saved, "{saved:?}");
    assert_ne!(std::fs::read(&picture).unwrap(), dds(BLUE));
    let list = super::super::extracted::kept(&to.state, id, "").unwrap();
    let old = list.files.iter().find(|f| f.name == PICTURE).unwrap();
    let old = studio_formats::disk::below(&list.project.join("backup").join(&old.time), &old.name);
    assert_eq!(std::fs::read(old).unwrap(), dds(BLUE));
}

/// Rows of every list of the sample clients, out and back with their real pictures: nothing is lost but vertex frames,
/// and a picture comes back as the file it was.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_sample_clients_rows_go_out_and_back() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    for (name, counts) in [
        ("EP4", [31, 46, 112, 38]),
        ("EP5", [36, 46, 112, 38]),
        ("EP6", [63, 47, 112, 48]),
        ("EP8", [50, 50, 192, 44]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let sah = samples.join(name).join("data.saf");
        let id = open(&state, &sah).unwrap().id;
        let o = Open { dir, state, id };
        let archive = o.state.archive(id).unwrap();
        let titles = (0..archive.pack.entries().len()).map(|at| archive.pack.display_name(at));
        let titles: Vec<String> = titles.collect();
        let lists = [
            (".mon", "records", 37),
            (".itm", "entries", 41),
            (".mlt", "entries", 97),
            (".alt", "actions", 61),
        ];
        for ((end, field, every), count) in lists.into_iter().zip(counts) {
            let (mut back, mut refused) = (0, std::collections::BTreeMap::new());
            for title in titles
                .iter()
                .filter(|t| t.to_ascii_lowercase().ends_with(end))
            {
                let Of::Row { table_id, .. } = o.row(title, field, 0) else {
                    unreachable!()
                };
                let mut misses = 0;
                for row in (0..10_000).step_by(every) {
                    // Behind the list's end every row is refused.
                    if misses == 3 {
                        break;
                    }
                    let of = Of::Row {
                        table_id,
                        list: list(field),
                        row,
                    };
                    let glb = o.dir.path().join("a.glb");
                    let _ = std::fs::remove_file(&glb);
                    let made = match o.export_to(&of, Some(&glb)) {
                        Ok(made) => made,
                        Err(e) => {
                            misses += 1;
                            let why: String =
                                e.message.chars().filter(|c| !c.is_ascii_digit()).collect();
                            refused
                                .entry(why)
                                .or_insert_with(|| (0, format!("{title} {row}")))
                                .0 += 1;
                            continue;
                        }
                    };
                    let again = o
                        .replace(&of, &glb, true, None)
                        .unwrap_or_else(|e| panic!("{name} {title} {row}: {}", e.message));
                    let frames = |l: &String| {
                        l.contains("vertex frames") || l.contains("not in this client")
                    };
                    assert!(made.lost.iter().all(frames), "{title} {row}: {made:?}");
                    assert!(again.lost.iter().all(frames), "{title} {row}: {again:?}");
                    let picture = |f: &&String| {
                        [".dds", ".tga"]
                            .iter()
                            .any(|e| f.to_ascii_lowercase().ends_with(e))
                    };
                    assert_eq!(again.files.iter().find(picture), None, "{title} {row}");
                    (back, misses) = (back + 1, 0);
                }
            }
            println!("{name} {end}: {back} rows out and back, refused {refused:#?}");
            assert_eq!(back, count, "{name} {end}");
        }
    }
    assert_eq!(listing(&samples), before);
}

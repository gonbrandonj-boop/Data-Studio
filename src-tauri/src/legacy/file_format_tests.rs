//! A client's clip, effect, `.Seff` and mesh changed into another form: one Replace of the change list, which one Undo
//! takes back, and nothing at all on a dry run or a refusal.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::changes::undo;
use super::super::changes_tests::{AT, kept, seen, write};
use super::super::convert::tests::{client, mesh_333};
use super::super::extract::open_folder;
use super::super::extracted;
use super::super::import::replace;
use super::super::real_tests::{listing, samples};
use super::super::route::tests::{entry, state};
use super::super::save::save;
use super::*;
use crate::commands::legacy_open::open;

/// A clip of one bone without a key.
fn clip() -> Vec<u8> {
    let mut out = [0u32, 1].map(u32::to_le_bytes).concat();
    out.extend(1u16.to_le_bytes());
    out.extend((-1i32).to_le_bytes());
    for k in 0..16 {
        out.extend(if k % 5 == 0 { 1f32 } else { 0.0 }.to_le_bytes());
    }
    out.extend([0; 8]);
    out
}

/// A `.Seff` of format 7 without a record.
fn seff() -> Vec<u8> {
    let mut out = 7u32.to_le_bytes().to_vec();
    out.extend([0; 16]);
    out
}

const MESH_AT: &str = r"Character\Human\3DC\a.3DC";
const CLOAK_AT: &str = r"Cloak\Character\Human\3DC\a.3DC";

/// A file, its bytes, its form, another and the bytes the other starts with.
type Case = (&'static str, Vec<u8>, &'static str, &'static str, Vec<u8>);

fn files() -> Vec<Case> {
    let cloak = || {
        // A cloak is the mesh without its bones.
        let mesh = mesh_333();
        [&mesh[..4], &mesh[8 + 2 * 64..]].concat()
    };
    let lead = |n: u32| n.to_le_bytes().to_vec();
    let eft = [&b"EFT"[..], &[0; 16]].concat();
    vec![
        (
            r"Character\a.ANI",
            clip(),
            "ani",
            "ani_v2",
            b"ANI_V2".to_vec(),
        ),
        (r"Effect\a.EFT", eft, "EFT", "EF3", b"EF3".to_vec()),
        (r"Effect\a.Seff", seff(), "7", "5", lead(5)),
        (MESH_AT, mesh_333(), "333", "444", lead(444)),
        (CLOAK_AT, cloak(), "333", "444", lead(444)),
    ]
}

#[test]
fn a_file_changes_form_as_one_replace_that_one_undo_takes_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let all = files();
    let held: Vec<_> = all.iter().map(|f| (f.0, f.1.clone())).collect();
    let sah = client(&dir.path().join("EP6"), &held);
    let before = std::fs::read(sah.with_extension("saf")).unwrap();
    let id = open(&state, &sah).unwrap().id;
    let seen = || seen(&state, id);
    for (path, was, own, other, head) in all {
        let at = entry(&state, id, path);
        let items = menu(&state, id, at).unwrap().items;
        let ticked: Vec<_> = items.iter().filter(|i| i.current).map(|i| i.id).collect();
        assert_eq!(ticked, [own], "{path}");
        assert!(items.iter().all(|i| i.reason.is_none()), "{path}");
        // A dry run changes nothing. No file of the client has the form: said when asked.
        let dry = switch(&state, id, &seen(), at, other, None).unwrap();
        assert!(dry.client.is_none(), "{path}");
        let lacks = |form| lacking(&state, id, &seen(), at, form).unwrap();
        assert!(lacks(other).unwrap().starts_with("No "), "{path}");
        assert_eq!(lacks(own), None, "{path}");
        assert!(kept(&state, id).changes.is_empty());
        // Another base than the file's, a form it has and one it has not are refused: nothing is staged.
        for (form, base) in [
            (other, "00"),
            (own, dry.base.as_str()),
            ("x", dry.base.as_str()),
        ] {
            assert!(switch(&state, id, &seen(), at, form, Some(base)).is_err());
        }
        assert!(switch(&state, id, "00", at, other, Some(&dry.base)).is_err());
        assert!(kept(&state, id).changes.is_empty());

        let done = switch(&state, id, &seen(), at, other, Some(&dry.base)).unwrap();
        assert_eq!(done.client.unwrap().replaced, [at], "{path}");
        assert!(bytes_now(&state, id, at).unwrap().starts_with(&head));
        let list = kept(&state, id);
        assert_eq!(list.changes.len(), 1);
        // The change list is not the client.
        assert!(lacks(other).is_some(), "{path}");
        // And back: the file as it was.
        let dry = switch(&state, id, &seen(), at, own, None).unwrap();
        switch(&state, id, &seen(), at, own, Some(&dry.base)).unwrap();
        assert_eq!(bytes_now(&state, id, at).unwrap(), was, "{path}");
        while let Some(change) = kept(&state, id).changes.last() {
            undo(&state, id, change.id).unwrap();
        }
        assert_eq!(bytes_now(&state, id, at).unwrap(), was);
    }
    assert_eq!(std::fs::read(sah.with_extension("saf")).unwrap(), before);
}

#[test]
fn what_a_mesh_loses_is_said_and_a_file_without_forms_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let mut mesh = Kind::Mesh(Reader::Character)
        .made(&mesh_333(), "444")
        .unwrap()
        .bytes;
    // The first vertex's second weight, behind the lead word, two bones, the count, a position and the first weight.
    mesh[4 + 4 + 128 + 4 + 16..][..4].copy_from_slice(&0.5f32.to_le_bytes());
    let files = [
        (MESH_AT, mesh),
        (r"Effect\a.3DE", vec![0; 8]),
        (r"Effect\b.Seff", vec![9; 8]),
    ];
    let id = open(&state, &client(&dir.path().join("EP6"), &files))
        .unwrap()
        .id;
    let at = |path| entry(&state, id, path);
    let dry = switch(&state, id, &seen(&state, id), at(MESH_AT), "333", None).unwrap();
    assert!(
        dry.lost[0].starts_with("1 of 3 vertices change"),
        "{:?}",
        dry.lost
    );
    assert!(dry.filled.is_empty());
    assert!(menu(&state, id, at(r"Effect\a.3DE")).is_err());
    // A file its reader refuses: every form greyed, with the reason.
    let items = menu(&state, id, at(r"Effect\b.Seff")).unwrap().items;
    assert!(items.iter().all(|i| !i.current && i.reason.is_some()));
}

/// What was looked through once is not read again, and a client that closed is looked through no further.
#[test]
fn the_look_for_a_form_goes_on_where_it_stopped_and_ends_when_the_client_closes() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let v2 = [&b"ANI_V2"[..], &clip()].concat();
    let files = [
        (r"Character\a.ANI", clip()),
        (r"Character\b.ANI", v2),
        (r"Character\c.ANI", clip()),
    ];
    let id = open(&state, &client(&dir.path().join("EP6"), &files))
        .unwrap()
        .id;
    let archive = state.archive(id).unwrap();
    let next = || state.file_forms.lock().unwrap()[&(id, Kind::Clip)].next;
    let has = |form| any_has(&state, id, &archive, Kind::Clip, form);
    assert_eq!((has(&CLIP[0]), next()), (Some(true), 1));
    assert_eq!((has(&CLIP[1]), next()), (Some(true), 2));
    assert_eq!((has(&CLIP[0]), next()), (Some(true), 2));
    let seen = seen(&state, id);
    crate::commands::archive::close(&state, id).unwrap();
    assert_eq!(
        any_has(&state, id, &archive, Kind::Effect, &EFFECT[0]),
        None
    );
    assert_eq!(lacking(&state, id, &seen, 0, "ani_v2").unwrap(), None);
}

/// A folder of extracted files: the change waits for Save, which keeps the old file first.
#[test]
fn a_file_of_an_extracted_folder_changes_form_at_save_and_the_old_one_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let data = dir.path().join("Mine").join("Data");
    let file = write(&data.join("Character").join("a.ANI"), &clip());
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let at = entry(&state, id, r"Character\a.ANI");
    let dry = switch(&state, id, &seen(&state, id), at, "ani_v2", None).unwrap();
    switch(&state, id, &seen(&state, id), at, "ani_v2", Some(&dry.base)).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), clip(), "it waits for Save");
    assert!(save(&state, id, &seen(&state, id), AT).unwrap().saved);
    assert_eq!(
        std::fs::read(&file).unwrap(),
        [&b"ANI_V2"[..], &clip()].concat()
    );
    let list = extracted::kept(&state, id, "").unwrap();
    let old = list
        .files
        .iter()
        .find(|f| f.name == r"Character\a.ANI")
        .unwrap();
    let old = studio_formats::disk::below(&list.project.join("backup").join(&old.time), &old.name);
    assert_eq!(std::fs::read(old).unwrap(), clip());
}

/// The file as the change list has it is what changes form, and a change made after the dry run is never overwritten.
#[test]
fn a_waiting_change_is_what_changes_form_and_one_made_after_the_dry_run_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let files = [(r"Character\a.ANI", clip())];
    let id = open(&state, &client(&dir.path().join("EP6"), &files))
        .unwrap()
        .id;
    let at = entry(&state, id, r"Character\a.ANI");
    let seen = || seen(&state, id);
    // The client's clip with another last frame.
    let edited = |last: u8| {
        let mut bytes = clip();
        bytes[4] = last;
        write(&dir.path().join("mine").join("a.ANI"), &bytes);
        (dir.path().join("mine").join("a.ANI"), bytes)
    };
    let (path, nine) = edited(9);
    replace(&state, id, &seen(), at, &path).unwrap();
    let dry = switch(&state, id, &seen(), at, "ani_v2", None).unwrap();

    let (path, seven) = edited(7);
    replace(&state, id, &seen(), at, &path).unwrap();
    let list = kept(&state, id).changes.len();
    let why = switch(&state, id, &seen(), at, "ani_v2", Some(&dry.base)).unwrap_err();
    assert!(
        why.message.contains("changed since its format was checked"),
        "{}",
        why.message
    );
    assert_eq!(kept(&state, id).changes.len(), list);
    assert_eq!(bytes_now(&state, id, at).unwrap(), seven);
    assert_ne!(seven, nine);

    let dry = switch(&state, id, &seen(), at, "ani_v2", None).unwrap();
    let done = switch(&state, id, &seen(), at, "ani_v2", Some(&dry.base)).unwrap();
    let v2 = [&b"ANI_V2"[..], &seven].concat();
    assert_eq!(bytes_now(&state, id, at).unwrap(), v2);
    // As for every file replaced twice: the new change takes the waiting one's place and says so, and its Undo gives
    // back the client's file.
    let note = done.client.unwrap().note.unwrap();
    assert!(
        note.contains("takes the place of the earlier one"),
        "{note}"
    );
    let last = kept(&state, id).changes.last().unwrap().id;
    undo(&state, id, last).unwrap();
    assert_eq!(bytes_now(&state, id, at).unwrap(), clip());
}

/// The forms no file of each sample client has (D9), and every sampled file's own form ticked.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_sample_clients_lack_the_forms_the_warning_names() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let old = [
        ".EFT effect EF2",
        ".EFT effect EF3",
        "character mesh 444",
        "clip ani_v2",
        "cloak 444",
    ];
    for (name, menus, without) in [
        ("EP4", 126, &old[..]),
        ("EP5", 154, &old),
        ("EP6", 277, &old[4..]),
        ("EP8", 271, &old[4..]),
    ] {
        let id = open(&state, &samples.join(name).join("data.saf"))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let mut lacks = Vec::new();
        let (mut seen, mut plain) = (Vec::new(), 0);
        let mut times = Vec::new();
        for at in 0..archive.pack.entries().len() {
            let Some(kind) = Kind::of(&archive.pack.display_name(at)) else {
                continue;
            };
            if !seen.contains(&kind) {
                seen.push(kind);
                for form in kind.forms() {
                    let start = std::time::Instant::now();
                    let has = any_has(&state, id, &archive, kind, form).unwrap();
                    let what = format!("{} {}", kind.word(), form.0);
                    times.push(format!(
                        "{what} {:.1} ms",
                        start.elapsed().as_secs_f64() * 1e3
                    ));
                    if !has {
                        lacks.push(what);
                    }
                }
            }
            if at % 50 == 0 {
                let ticked = menu(&state, id, at).unwrap().items;
                plain += usize::from(ticked.iter().filter(|i| i.current).count() == 1);
            }
        }
        println!("{name}: {}", times.join(", "));
        lacks.sort();
        assert_eq!(plain, menus, "{name}: menus with one form ticked");
        assert_eq!(lacks, without, "{name}");
    }
    assert_eq!(listing(&samples), before);
}

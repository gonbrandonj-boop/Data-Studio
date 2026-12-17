//! A mesh saved as a new file in the other layout or scaled, never into a client;
//! an `.MLX` set drawn on its body and changed as one Replace of the change list; the rows and sets naming a file.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::legacy::Reader;
use studio_formats::legacy::mlx::SetList;
use studio_formats::sah::{Folder, Sah};
use studio_formats::tables::looks::Body;

use super::super::changes::Change;
use super::super::changes_tests::{kept, seen, write};
use super::super::route::tests::{entry, file, state};
use super::*;
use crate::commands::legacy_open::open;

/// An old client in `dir` holding `files` (each its path below the root and its bytes), folders made as the paths
/// name them.
pub(in crate::legacy) fn client(dir: &Path, files: &[(&str, Vec<u8>)]) -> PathBuf {
    fn place(folder: &mut Folder, path: &[&str], saf: &mut Vec<u8>, bytes: &[u8]) {
        match path {
            [name] => folder.files.push(file(saf, name.as_bytes(), bytes)),
            [first, rest @ ..] => {
                let named = [first.as_bytes(), b"\0"].concat();
                let at = match folder.folders.iter().position(|f| f.name == named) {
                    Some(at) => at,
                    None => {
                        folder.folders.push(Folder {
                            name: named,
                            files: Vec::new(),
                            folders: Vec::new(),
                        });
                        folder.folders.len() - 1
                    }
                };
                place(&mut folder.folders[at], rest, saf, bytes);
            }
            [] => {}
        }
    }
    let mut root = Folder {
        name: b"\0".to_vec(),
        files: Vec::new(),
        folders: Vec::new(),
    };
    let mut saf = Vec::new();
    for (path, bytes) in files {
        place(
            &mut root,
            &path.split('\\').collect::<Vec<_>>(),
            &mut saf,
            bytes,
        );
    }
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root,
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    dir.join("data.sah")
}

fn f32s(out: &mut Vec<u8>, values: &[f32]) {
    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

/// A one-triangle 333 character mesh (leading word 0) of two bones.
pub(in crate::legacy) fn mesh_333() -> Vec<u8> {
    let mut out = 0i32.to_le_bytes().to_vec();
    out.extend(2u32.to_le_bytes());
    for _ in 0..2 {
        f32s(
            &mut out,
            &[
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        );
    }
    out.extend(3u32.to_le_bytes());
    for p in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]] {
        f32s(&mut out, &p);
        f32s(&mut out, &[0.75]);
        out.extend(1u32.to_le_bytes());
        f32s(&mut out, &[0.0, 0.0, -1.0, 0.5, 1.0]);
    }
    out.extend(1u32.to_le_bytes());
    [0u16, 1, 2]
        .iter()
        .for_each(|i| out.extend(i.to_le_bytes()));
    out
}

fn counted(out: &mut Vec<u8>, text: &[u8]) {
    out.extend(((text.len() + 1) as u32).to_le_bytes());
    out.extend(text);
    out.push(0);
}

/// An MLX2 file of one set naming `upper` as its upper part's mesh, the others `l.3DC`, `f.3DC`, `h.3DC`.
pub(in crate::legacy) fn mlx(upper: &str) -> Vec<u8> {
    let mut out = b"MLX2".to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    counted(&mut out, b"");
    for mesh in [upper, "l.3DC", "f.3DC", "h.3DC"] {
        counted(&mut out, b"skin.dds");
        counted(&mut out, mesh.as_bytes());
        out.extend(1u32.to_le_bytes());
    }
    out
}

/// An `.MLT` of `rows`, each (mesh, texture) as places in the lists `meshes` and `textures`.
pub(in crate::legacy) fn mlt(meshes: &[&str], textures: &[&str], rows: &[(i32, i32)]) -> Vec<u8> {
    let mut out = b"ML2".to_vec();
    for list in [meshes, textures] {
        out.extend((list.len() as u32).to_le_bytes());
        for name in list {
            out.extend((name.len() as u32).to_le_bytes());
            out.extend(name.as_bytes());
        }
    }
    out.extend((rows.len() as u32).to_le_bytes());
    for (mesh, texture) in rows {
        out.extend(mesh.to_le_bytes());
        out.extend(texture.to_le_bytes());
        out.extend(0u32.to_le_bytes());
    }
    out
}

/// A Human fighter's client: its upper list naming `a.3DC` (rows 0 and 1) and `A.3dc`, its face list, the
/// meshes, a texture and a set list naming `a.3DC` too.
pub(in crate::legacy) fn human(dir: &Path) -> PathBuf {
    client(
        &dir.join("EP6"),
        &[
            (
                r"Character\Human\humf_upper.MLT",
                mlt(&["a.3DC", "A.3dc"], &["a.dds"], &[(0, 0), (0, 0), (1, -1)]),
            ),
            (
                r"Character\Human\humf_face.MLT",
                mlt(&["face.3DC"], &["a.dds"], &[(0, 0)]),
            ),
            (r"Character\Human\humf.MLX", mlx("a.3DC")),
            (r"Character\Human\3DC\a.3DC", mesh_333()),
            (r"Character\Human\3DC\face.3DC", mesh_333()),
            (r"Character\Human\3DC\l.3DC", mesh_333()),
            (r"Character\Human\DDS\a.dds", b"DDS ".to_vec()),
        ],
    )
}

fn pair(sah: &Path) -> (Vec<u8>, Vec<u8>) {
    (
        std::fs::read(sah).unwrap(),
        std::fs::read(sah.with_extension("saf")).unwrap(),
    )
}

#[test]
fn a_mesh_is_saved_as_a_new_file_in_the_other_layout_or_scaled_and_never_into_a_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = human(dir.path());
    let before = pair(&sah);
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Character\Human\3DC\a.3DC");
    let target = dir.path().join("out").join("a444.3DC");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    let made = mesh_save_as(&state, id, at, Reader::Character, Some(444), None, &target).unwrap();
    assert_eq!(made.changed, 0);
    let four = std::fs::read(&target).unwrap();
    assert_eq!(&four[..4], &444i32.to_le_bytes());
    assert_eq!(
        convert::layout(Reader::Character, &four, 333)
            .unwrap()
            .bytes,
        mesh_333()
    );
    let same = dir.path().join("out").join("same.3DC");
    mesh_save_as(
        &state,
        id,
        at,
        Reader::Character,
        None,
        Some([1.0; 3]),
        &same,
    )
    .unwrap();
    assert_eq!(std::fs::read(&same).unwrap(), mesh_333());
    // A file that is there already is refused and kept, whatever the Save dialog asked: a new file only.
    let over = mesh_save_as(
        &state,
        id,
        at,
        Reader::Character,
        None,
        Some([2.0; 3]),
        &same,
    )
    .unwrap_err();
    assert!(
        over.message.contains("is there already"),
        "{}",
        over.message
    );
    assert_eq!(std::fs::read(&same).unwrap(), mesh_333());
    // Into the client's own folder: refused, nothing written.
    let inside = sah.with_file_name("a444.3DC");
    assert!(mesh_save_as(&state, id, at, Reader::Character, Some(444), None, &inside).is_err());
    assert!(!inside.exists());
    // A layout for an item mesh, or neither change: refused.
    assert!(mesh_save_as(&state, id, at, Reader::Item, Some(444), None, &target).is_err());
    assert!(mesh_save_as(&state, id, at, Reader::Character, None, None, &target).is_err());
    assert_eq!(pair(&sah), before);
}

#[test]
fn an_mlx_set_opens_on_its_body_and_a_change_is_one_replace_of_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = human(dir.path());
    let before = pair(&sah);
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Character\Human\humf.MLX");
    let view = mlx_open(&state, id, at).unwrap();
    assert_eq!(
        view.form.as_deref(),
        Some("MLX2 set list (a number after each part) · 1 sets")
    );
    assert!(view.words.starts_with("No game client reads .MLX files"));
    // The page says what is inferred from the files, as no reader exists.
    assert!(
        view.words
            .contains("upper, lower, foot or hand, and the number after each part (drawn as its alpha), are inferred"),
        "{}",
        view.words
    );
    let fighter = Body {
        race: 0,
        job: 0,
        sex: 0,
    };
    assert_eq!(view.bodies, [fighter, Body { job: 1, ..fighter }]);
    // Drawn on the fighter: the face (row 0 of its list), then the set's parts the client holds; the others left out.
    let target = mlx_target(&state, id, at, 0, Some(Body { job: 1, ..fighter }), None).unwrap();
    let meshes: Vec<&str> = target.parts.iter().map(|p| p.mesh.as_str()).collect();
    assert_eq!(
        meshes,
        [
            r"Character\Human\3DC\face.3DC",
            r"Character\Human\3DC\a.3DC",
            r"Character\Human\3DC\l.3DC"
        ]
    );
    assert_eq!(target.title, "humf.MLX set 0");
    assert!(
        target
            .notes
            .iter()
            .any(|n| n.contains(r"Character\Human\3DC\f.3DC is not in this client: left out")),
        "{:?}",
        target.notes
    );
    assert!(
        mlx_target(
            &state,
            id,
            at,
            0,
            Some(Body {
                race: 1,
                job: 2,
                sex: 0
            }),
            None
        )
        .is_err()
    );
    // The page's sets, not saved, drawn instead of the file's.
    let mut draft = view.sets.clone();
    draft[0].parts[0].mesh = "l.3DC".into();
    let drawn = mlx_target(&state, id, at, 0, None, Some(&draft)).unwrap();
    assert_eq!(drawn.parts[1].mesh, r"Character\Human\3DC\l.3DC");
    // A part changed and a set added: one Replace, of only those bytes; the client is not written.
    let mut sets = view.sets.clone();
    sets[0].parts[1].mesh = "l2.3DC".into();
    let mut added = sets[0].clone();
    added.id = 1;
    sets.push(added);
    let changes = mlx_save(&state, id, &seen(&state, id), at, &view.sha256, &sets).unwrap();
    assert_eq!(changes.replaced, [at]);
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1);
    assert!(matches!(list.changes[0].change, Change::Replace { entry, .. } if entry == at));
    let staged = SetList::read(&bytes_now(&state, id, at).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(staged.sets(), sets);
    // The page's bytes are not the file's any more: refused, nothing staged.
    assert!(
        mlx_save(&state, id, &seen(&state, id), at, &view.sha256, &sets)
            .unwrap_err()
            .message
            .contains("not the file this page read")
    );
    assert_eq!(kept(&state, id).changes.len(), 1);
    assert_eq!(pair(&sah), before);
}

#[test]
fn the_rows_and_sets_naming_a_file_are_found_in_its_folders_lists() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &human(dir.path())).unwrap().id;
    let archive = state.archive(id).unwrap();
    let users = users_of(
        &state,
        &archive,
        id,
        r"Character\Human\3DC\a.3DC",
        &mut HashMap::new(),
    )
    .unwrap();
    let words: Vec<&str> = users.iter().map(|u| u.words.as_str()).collect();
    assert_eq!(
        words,
        ["humf.MLX set 0 (upper)", "humf_upper.MLT rows 0, 1, 2"]
    );
    assert_eq!(users[1].rows, [(0, 0), (1, 0), (2, 1)]);
    let users = users_of(
        &state,
        &archive,
        id,
        r"Character\Human\DDS\a.dds",
        &mut HashMap::new(),
    )
    .unwrap();
    assert_eq!(users.len(), 2);
    assert!(
        users_of(
            &state,
            &archive,
            id,
            r"Character\Human\a.3DC",
            &mut HashMap::new()
        )
        .is_err()
    );
}

#[test]
fn a_list_new_renamed_or_unreadable_in_the_change_list_does_not_stop_what_names_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &human(dir.path())).unwrap().id;
    let set_list = entry(&state, id, r"Character\Human\humf.MLX");
    let face = entry(&state, id, r"Character\Human\humf_face.MLT");
    // The set list renamed, a new one imported beside it, the face list replaced by bytes that do not read.
    changes::rename(
        &state,
        id,
        &seen(&state, id),
        changes::Target::File(set_list),
        "humf2.MLX",
    )
    .unwrap();
    let archive = state.archive(id).unwrap();
    let human_folder = (changes::folder_paths(archive.pack.client().index()).iter())
        .position(|p| p.eq_ignore_ascii_case(br"Character\Human"))
        .unwrap();
    let new = write(&dir.path().join("in").join("humm.MLX"), &mlx("a.3DC"));
    super::super::import::import(
        &state,
        id,
        &seen(&state, id),
        human_folder,
        &[new],
        &[],
        None,
    )
    .unwrap();
    let broken = write(&dir.path().join("in").join("humf_face.MLT"), b"ML2 broken");
    super::super::import::replace(&state, id, &seen(&state, id), face, &broken).unwrap();
    let users = users_of(
        &state,
        &archive,
        id,
        r"Character\Human\3DC\a.3DC",
        &mut HashMap::new(),
    )
    .unwrap();
    let words: Vec<&str> = users.iter().map(|u| u.words.as_str()).collect();
    assert_eq!(words.len(), 4, "{words:?}");
    assert_eq!(words[0], "humf2.MLX set 0 (upper)", "read by its new name");
    assert!(
        words[1].starts_with("humf_face.MLT does not read ("),
        "{}",
        words[1]
    );
    assert!(words[1].ends_with("): not looked at"), "{}", words[1]);
    assert_eq!(words[2], "humf_upper.MLT rows 0, 1, 2");
    assert_eq!(
        words[3],
        "humm.MLX is new in the change list: not looked at until the list is saved"
    );
    assert!(users[1].rows.is_empty() && users[3].rows.is_empty());
}

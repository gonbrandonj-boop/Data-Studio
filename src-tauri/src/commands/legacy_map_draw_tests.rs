//! The studio view's textures and creatures, read from small clients made here and from real ones when they are there.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::{Folder, Sah, SahFile};

use super::{GROUND_SIDE, creature_looks, ground_textures};
use crate::commands::legacy_stage::tests::{Opened, tga};
use crate::state::AppState;

/// A field of extent 2 with two layers, `grass.tga` (tile 4) and `rock.tga` (tile 2), nothing placed.
fn field() -> Vec<u8> {
    let mut w = Vec::new();
    let name = |w: &mut Vec<u8>, t: &[u8]| {
        let mut field = [0u8; 256];
        field[..t.len()].copy_from_slice(t);
        w.extend(field);
    };
    w.extend(b"FLD\0");
    w.extend(2u32.to_le_bytes());
    [0u16, 100, 200, 300]
        .iter()
        .for_each(|h| w.extend(h.to_le_bytes()));
    w.extend([0u8; 4]);
    w.extend(2u32.to_le_bytes());
    for (texture, tile) in [(&b"grass.tga"[..], 4.0f32), (b"rock.tga", 2.0)] {
        name(&mut w, texture);
        w.extend(tile.to_le_bytes());
        name(&mut w, b"");
    }
    name(&mut w, b"");
    w.extend([0u8; 7 * 8]);
    w.extend([0u8; 8]);
    name(&mut w, b"0.eft");
    w.extend([0u8; 4 + 12 + 12 * 4]);
    for _ in 0..3 {
        name(&mut w, b"");
    }
    w.extend([0u8; 9 * 4]);
    w.extend(10.0f32.to_le_bytes());
    w.extend(300.0f32.to_le_bytes());
    w
}

fn folder(
    saf: &mut Vec<u8>,
    name: &str,
    files: Vec<(&str, Vec<u8>)>,
    folders: Vec<Folder>,
) -> Folder {
    let files = files
        .into_iter()
        .map(|(n, bytes)| {
            let offset = saf.len() as u64;
            saf.extend(&bytes);
            SahFile {
                name: [n.as_bytes(), b"\0"].concat(),
                offset,
                size: u32::try_from(bytes.len()).unwrap(),
                kept: 0,
            }
        })
        .collect();
    Folder {
        name: [name.as_bytes(), b"\0"].concat(),
        files,
        folders,
    }
}

/// A client with `world\0.wld` and a 512 x 512 `grass.tga` kept outside `Terrain\detail`; no rock texture.
fn client(dir: &Path) -> PathBuf {
    let mut saf = Vec::new();
    let world = folder(&mut saf, "world", vec![("0.wld", field())], vec![]);
    let elsewhere = folder(&mut saf, "Etc", vec![("grass.tga", tga(512, 512))], vec![]);
    let root = folder(&mut saf, "", vec![], vec![world, elsewhere]);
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

fn entry(state: &AppState, id: u64, name: &str) -> usize {
    let archive = state.archive(id).unwrap();
    (0..archive.pack.entries().len())
        .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(name))
        .unwrap()
}

/// Each slot as the bytes give it: tile, width, height; and the note at the end.
fn slots(bytes: &[u8]) -> (Vec<(f32, u32, u32)>, String) {
    let u = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let mut at = 4;
    let mut out = Vec::new();
    for _ in 0..u(0) {
        let (tile, w, h) = (f32::from_bits(u(at)), u(at + 4), u(at + 8));
        out.push((tile, w, h));
        at += 12 + (w * h * 4) as usize;
    }
    (out, String::from_utf8(bytes[at..].to_vec()).unwrap())
}

#[test]
fn each_ground_slot_has_its_texture_found_by_name_and_made_small_or_says_why_not() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(dir.path().join("profile"));
    let id = crate::commands::legacy_open::open(&state, &client(&dir.path().join("EP4")))
        .unwrap()
        .id;
    let bytes = ground_textures(&state, id, entry(&state, id, r"world\0.wld")).unwrap();
    let (slots, note) = slots(&bytes);
    assert_eq!(slots, [(4.0, GROUND_SIDE, GROUND_SIDE), (2.0, 0, 0)]);
    assert_eq!(note, r"Terrain\detail\rock.dds is not in this client");
}

#[test]
fn a_server_maps_monsters_have_their_models_parts_or_say_why_not() {
    let o = Opened::new();
    let looks = creature_looks(&o.state, o.id, &[0, 1, 0, 99], &[]).unwrap();
    let first = looks.monsters[0].as_ref().unwrap();
    assert_eq!(first.parts.len(), 2);
    assert!(first.clip.is_some());
    assert!(looks.monsters[1].is_none() && looks.monsters[3].is_none());
    assert_eq!(looks.monsters[2].as_ref().unwrap().parts, first.parts);
    assert!(
        looks
            .problems
            .iter()
            .any(|p| p.contains(r"Monster\ANI\gone.ANI")),
        "{:?}",
        looks.problems
    );
    assert!(
        looks.problems.iter().any(|p| p.contains("no row 99")),
        "{:?}",
        looks.problems
    );
    assert!(looks.npcs.is_empty());
}

/// Every real client: map 1 has the texture of at least one ground slot, and its monsters have models.
#[test]
fn real_clients_maps_have_ground_textures_and_monster_models() {
    let Some(samples) = crate::legacy::real_tests::samples() else {
        return;
    };
    let mut clients: Vec<PathBuf> = ["EP4", "EP5", "EP6", "EP8"]
        .iter()
        .map(|c| samples.join(c).join("data.sah"))
        .collect();
    clients.push(samples.join("data.sah"));
    let mut checked = 0;
    for sah in clients.into_iter().filter(|p| p.is_file()) {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(dir.path().join("profile"));
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        let Some(at) = crate::legacy::client_map::world_file(&state.archive(id).unwrap().pack, 1)
        else {
            continue;
        };
        let (slots, note) = slots(&ground_textures(&state, id, at).unwrap());
        assert!(
            slots.is_empty()
                || slots
                    .iter()
                    .any(|&(_, w, h)| (1..=GROUND_SIDE).contains(&w)
                        && (1..=GROUND_SIDE).contains(&h)),
            "{}: {slots:?} {note}",
            sah.display()
        );
        let ids: Vec<u32> = (1..=40).collect();
        let looks = creature_looks(&state, id, &ids, &[]).unwrap();
        let found = looks.monsters.iter().flatten().count();
        eprintln!(
            "{}: {found} of 40 monsters have models; {:?}",
            sah.display(),
            looks.problems.iter().take(3).collect::<Vec<_>>()
        );
        assert!(
            found > 0,
            "{}: no monster has a model: {:?}",
            sah.display(),
            looks.problems
        );
        checked += 1;
    }
    eprintln!("ground textures and monster models checked in {checked} real clients");
}

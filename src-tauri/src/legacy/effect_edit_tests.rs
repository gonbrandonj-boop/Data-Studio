//! An old client's effect edited ([`crate::commands::effect_edit`]): one Replace of the change list, which one Undo takes
//! back, and nothing at all when it is refused. What plays it ([`crate::checks::effect_users`]) in the four clients.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::convert::tests::client;
use super::real_tests::{listing, samples};
use super::route::tests::state;
use crate::checks::effect_users::users;
use crate::commands::effect_edit::texture;
use crate::commands::legacy_open::open;

const EFFECT: &str = r"Effect\spark.EFT";

/// An EFT with one emitter whose every number is 0, and one sequence that starts it.
fn effect() -> Vec<u8> {
    let name = |name: &[u8]| [&(name.len() as u32).to_le_bytes()[..], name].concat();
    let one = 1u32.to_le_bytes();
    [
        b"EFT".to_vec(),
        0u32.to_le_bytes().to_vec(),
        one.to_vec(),
        name(b"fog.dds\0"),
        one.to_vec(),
        name(b"spark\0"),
        // 44 values, three empty lists of keys, four values and an empty list of textures.
        vec![0; 4 * 52],
        one.to_vec(),
        name(b"cast\0"),
        one.to_vec(),
        vec![0; 8],
    ]
    .concat()
}

#[test]
fn a_texture_is_looked_for_where_the_game_does() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client(&dir.path().join("EP6"), &[(EFFECT, effect())]);
    let id = open(&state, &sah).unwrap().id;
    let words = |name: &str| {
        let found = tauri::async_runtime::block_on(texture(&state, id, name));
        found.unwrap_err().message
    };
    assert!(words("gone.dds").contains(r"Effect\DDS\gone.dds is not in this client"));
    assert!(words("").contains("no file name"));
    assert!(words("\u{4e2d}.dds").contains("Windows-1252"));
}

/// Needs `STUDIO_LEGACY_SAMPLES`; what is found is printed.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_effects_of_the_four_clients_are_looked_for_in_their_tables() {
    let Some(samples) = samples() else {
        eprintln!("skipped: set STUDIO_LEGACY_SAMPLES");
        return;
    };
    let before = listing(&samples);
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let dir = tempfile::tempdir().unwrap();
        let state = state(dir.path());
        let id = open(&state, &samples.join(name).join("data.sah"))
            .unwrap()
            .id;
        for file in ["item_F.EFT", "CA_fire.EFT", "monster.EFT"] {
            let Some(at) = super::row_files::entry_now(
                &state,
                &state.archive(id).unwrap(),
                &format!(r"Effect\{file}"),
            ) else {
                println!("{name}: no {file}");
                continue;
            };
            let began = std::time::Instant::now();
            let found = users(&state, id, at).unwrap();
            println!("{name} {file} in {:?}", began.elapsed());
            for table in &found.tables {
                println!(
                    "  {} {}: {:?}",
                    table.title,
                    table.found,
                    &table.rows[..table.rows.len().min(3)]
                );
            }
            println!("  {:?}", found.notes);
            if file != "CA_fire.EFT" {
                assert!(!found.tables.is_empty(), "{name} {file}");
            }
        }
    }
    assert_eq!(listing(&samples), before);
}

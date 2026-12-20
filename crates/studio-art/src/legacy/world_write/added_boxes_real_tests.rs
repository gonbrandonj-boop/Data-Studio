//! Real: every `.wld` of the real clients at hand (`D:\NotoriousCaptureData` or `STUDIO_NOTORIOUS_DATA`, the EP6-era
//! client `STUDIO_EP6_DATA`, and the four of `STUDIO_LEGACY_SAMPLES`), read from its `data.saf` into memory, edited in
//! memory only. On each map the client reads, a sound zone and a named box added after the last read back as written,
//! every other row reads as before, and both taken out again give back the file byte for byte. A client folder that is
//! not there is passed over; the test only fails on a client it read.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::super::real_tests::{CLIENTS, samples};
use super::super::world::{kind_of, read_wld};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::WorldKind;

/// The client folders there are: each holds `data.sah` and `data.saf` (any case).
fn clients() -> Vec<PathBuf> {
    let env = |key: &str, or: &str| {
        std::env::var_os(key).map_or_else(|| PathBuf::from(or), PathBuf::from)
    };
    let mut out = vec![env("STUDIO_NOTORIOUS_DATA", r"D:\NotoriousCaptureData")];
    out.extend(std::env::var_os("STUDIO_EP6_DATA").map(PathBuf::from));
    if let Some(s) = samples() {
        out.extend(CLIENTS.map(|c| s.join(c)));
    }
    out.retain(|d| d.join("data.sah").is_file() && d.join("data.saf").is_file());
    out
}

/// Maps edited in `dir`.
fn run(dir: &Path) -> usize {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut maps = 0;
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        if kind_of(&path) != Some(WorldKind::World) {
            continue;
        }
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        // A map its client refuses has nothing to edit.
        let Ok(e8) = rule_for(&bytes, Some(index.version == 1)) else {
            continue;
        };
        let was = read_wld(&bytes, e8).unwrap();
        let mut copy = bytes.clone();
        let (zone, _) = add_sound_zone(
            e8,
            &mut copy,
            [1.0, 2.0, 3.0],
            [4.0, 5.0, 6.0],
            &[b"studio-new.wav"],
        )
        .unwrap();
        let area = add_named_box(
            e8,
            &mut copy,
            [1.0, 2.0, 3.0],
            [4.0, 5.0, 6.0],
            b"Studio box",
            0,
        )
        .unwrap();
        let now = read_wld(&copy, e8).unwrap();
        let new_name = i32::try_from(was.sound_assets.len()).unwrap();
        assert_eq!(now.sound_zones[zone].sounds, [new_name], "{path}");
        assert_eq!(now.named_boxes[area].name, b"Studio box", "{path}");
        assert_eq!(now.sound_zones[..zone], was.sound_zones[..], "{path}");
        assert_eq!(now.named_boxes[..area], was.named_boxes[..], "{path}");
        assert_eq!(
            now.sound_assets[..was.sound_assets.len()],
            was.sound_assets[..],
            "{path}"
        );
        assert_eq!(
            (&now.sounds, &now.music_zones, &now.portals, &now.npcs),
            (&was.sounds, &was.music_zones, &was.portals, &was.npcs),
            "{path}"
        );
        assert_eq!(
            (&now.effects, &now.objects, &now.placements),
            (&was.effects, &was.objects, &was.placements),
            "{path}"
        );
        remove_box(e8, &mut copy, "areas", area).unwrap();
        remove_box(e8, &mut copy, "soundZones", zone).unwrap();
        // The new sound's name stays in its slot: the file is the old one with it after the last name.
        let names = map(Form::World { episode8: e8 }, &copy).unwrap();
        let slots = &names.name_list("sounds").unwrap().slots;
        assert_eq!(
            slot_text(&copy, slots[slots.len() - 1]),
            b"studio-new.wav",
            "{path}"
        );
        assert_eq!(copy.len(), bytes.len() + 256, "{path}");
        // A zone of a name the map holds leaves no trace.
        if let Some(first) = was.sound_assets.first().filter(|n| !n.is_empty()) {
            let mut again = bytes.clone();
            let (zone, added) =
                add_sound_zone(e8, &mut again, [0.0; 3], [1.0; 3], &[first.as_slice()]).unwrap();
            assert_eq!(added, 0, "{path}");
            remove_box(e8, &mut again, "soundZones", zone).unwrap();
            assert_eq!(again, bytes, "{path}");
        }
        maps += 1;
    }
    maps
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_real_map_takes_a_new_sound_zone_and_named_box_and_gives_them_back() {
    for dir in clients() {
        let maps = run(&dir);
        println!("{}: {maps} maps", dir.display());
        assert!(maps > 0, "{}", dir.display());
    }
}

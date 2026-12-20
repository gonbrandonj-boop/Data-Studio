//! Real (`STUDIO_LEGACY_SAMPLES`): every `.wtr` of four real clients and every field `.wld` that names one, read
//! from each `data.saf` into memory. Each layout reads, takes another tile size in its first four bytes alone, and
//! the maps that share one are counted. Each also takes another colour, frame time and last name in their own bytes
//! alone, and is the client's file again after a frame is added and taken away. Nothing is written beside a client.
//! Ignored unless asked for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use super::super::real_tests::{CLIENTS, listing, samples};
use super::super::world_write::{self as ww, Form, WATER};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// The folder every client keeps its water layouts in, beside the textures they name.
const LAYOUTS: &str = "entity\\water\\";

#[derive(Debug, Default)]
struct Seen {
    layouts: usize,
    /// Layouts with bytes after their last name.
    longer: usize,
    frames: BTreeMap<usize, usize>,
    /// Field maps that name a layout, and that name none.
    with_water: usize,
    without: usize,
    /// Layouts named by more than one map, and the most maps one is named by.
    shared: usize,
    most_sharing: usize,
    /// Maps naming a layout the client does not hold in `World`.
    missing: usize,
    /// Layouts whose last name has a byte that is not 0 after its NUL: taken away and added again, it has none.
    stale: usize,
}

/// The layout `bytes`, read as `layout`, with each thing but the tile size changed: in its own bytes alone, read
/// back, and the client's file again when it is given what it held.
fn changed(bytes: &[u8], layout: &crate::world::scene::WaterLayout, path: &str, seen: &mut Seen) {
    let color = !layout.color;
    let colored = with_color(bytes, color).unwrap();
    assert_eq!(
        (&colored[..4], &colored[8..]),
        (&bytes[..4], &bytes[8..]),
        "{path}"
    );
    assert_eq!(read(&colored).unwrap().color, color, "{path}");
    assert_eq!(with_color(&colored, layout.color).unwrap(), bytes, "{path}");
    let interval = layout.interval.wrapping_add(7);
    let timed = with_interval(bytes, interval).unwrap();
    assert_eq!(
        (&timed[..8], &timed[12..]),
        (&bytes[..8], &bytes[12..]),
        "{path}"
    );
    assert_eq!(read(&timed).unwrap().interval, interval, "{path}");
    assert_eq!(
        with_interval(&timed, layout.interval).unwrap(),
        bytes,
        "{path}"
    );
    // A frame added after the last and taken away again.
    let more = with_frame_added(bytes, b"studio_test.tga").unwrap();
    let read_more = read(&more).unwrap();
    assert_eq!(
        read_more.textures.len(),
        layout.textures.len() + 1,
        "{path}"
    );
    assert_eq!(
        read_more.textures.last().unwrap(),
        b"studio_test.dds",
        "{path}"
    );
    assert_eq!(
        read_more.textures[..layout.textures.len()],
        layout.textures[..],
        "{path}"
    );
    assert_eq!(without_last_frame(&more).unwrap(), bytes, "{path}");
    let Some(last) = layout.textures.len().checked_sub(1) else {
        return;
    };
    // The last frame's name: its 256 bytes alone, and the file's own name back gives the name the client read.
    let at = 16 + last * 256;
    let held = stored(&bytes[at..at + 256]).to_vec();
    let named = with_name(bytes, last, b"studio_test.tga").unwrap();
    assert_eq!(
        (&named[..at], &named[at + 256..]),
        (&bytes[..at], &bytes[at + 256..]),
        "{path}"
    );
    assert_eq!(
        read(&named).unwrap().textures[last],
        b"studio_test.dds",
        "{path}"
    );
    assert_eq!(with_name(bytes, last, &held).unwrap(), bytes, "{path}");
    assert_eq!(
        read(&with_name(&named, last, &held).unwrap())
            .unwrap()
            .textures,
        layout.textures
    );
    // The last frame taken away and added again under its name: the file, but for what lay after the name's NUL.
    let fewer = without_last_frame(bytes).unwrap();
    assert_eq!(fewer[16..], bytes[16..at], "{path}");
    let again = with_frame_added(&fewer, &held).unwrap();
    let clean = bytes[at + held.len()..at + 256].iter().all(|&b| b == 0);
    seen.stale += usize::from(!clean);
    assert_eq!(again == bytes, clean, "{path}");
    assert_eq!(read(&again).unwrap().textures, layout.textures, "{path}");
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_water_layout_of_the_four_clients_reads_and_is_copied_with_another_tile_size() {
    let Some(samples) = samples() else {
        eprintln!("STUDIO_LEGACY_SAMPLES is not set: skipped");
        return;
    };
    let before = listing(&samples);
    let mut seen = Seen::default();
    for name in CLIENTS {
        let dir = samples.join(name);
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        let episode8 = name == "EP8";
        let mut held: BTreeMap<String, usize> = BTreeMap::new();
        let mut named: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (path, entry) in index.files() {
            // Episode 8 keeps the same folders under a root `data`.
            let path = decode_ansi(&path).to_ascii_lowercase();
            let path = path.strip_prefix("data\\").unwrap_or(&path);
            let folder = ["entity\\water\\", "world\\"]
                .iter()
                .find_map(|f| path.strip_prefix(f).map(|file| (*f, file)));
            let Some((folder, file)) = folder.filter(|(_, file)| !file.contains('\\')) else {
                continue;
            };
            if file.ends_with(".wtr") && folder == LAYOUTS {
                let bytes = saf.read(entry.offset, entry.size).unwrap();
                let layout = read(&bytes).unwrap_or_else(|e| panic!("{name}:{path}: {e}"));
                seen.layouts += 1;
                seen.longer += usize::from(read_length(&bytes).unwrap() != bytes.len());
                *seen.frames.entry(layout.textures.len()).or_default() += 1;
                // Another tile size changes its first four bytes alone, and the layout is as it was.
                let other = with_tile(&bytes, layout.tile.abs() + 1.5).unwrap();
                assert_eq!(other[4..], bytes[4..], "{name}:{path}");
                assert_eq!(read(&other).unwrap().textures, layout.textures);
                changed(&bytes, &layout, &format!("{name}:{path}"), &mut seen);
                held.insert(file.to_owned(), 0);
            } else if file.ends_with(".wld") && folder != LAYOUTS {
                let bytes = saf.read(entry.offset, entry.size).unwrap();
                let Ok(map) = ww::map(Form::World { episode8 }, &bytes) else {
                    continue;
                };
                let Ok(list) = map.name_list(WATER) else {
                    continue;
                };
                let water = decode_ansi(ww::slot_text(&bytes, list.slots[0])).to_ascii_lowercase();
                match water.is_empty() {
                    true => seen.without += 1,
                    false => {
                        seen.with_water += 1;
                        named.entry(water).or_default().push(file.to_owned());
                    }
                }
            }
        }
        for (water, maps) in &named {
            seen.missing += usize::from(!held.contains_key(water)) * maps.len();
            seen.shared += usize::from(maps.len() > 1);
            seen.most_sharing = seen.most_sharing.max(maps.len());
        }
        eprintln!("{name}: {} layouts; named by: {named:?}", held.len());
    }
    eprintln!("{seen:?}");
    assert_eq!(listing(&samples), before, "a client's folder changed");
    assert!(seen.layouts > 0 && seen.with_water > 0);
    // Every layout a map names is in the client, and none holds a byte the client does not read.
    assert_eq!((seen.missing, seen.longer), (0, 0), "{seen:?}");
    // Several maps do share one layout: a map's own setting needs a copy of its own.
    assert!(seen.shared > 0 && seen.most_sharing > 1, "{seen:?}");
}

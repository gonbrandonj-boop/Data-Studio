//! Real (`STUDIO_LEGACY_SAMPLES`): every coverage and light texture of the fields of four real clients, read from each
//! `data.saf` into memory. Each coverage reads; painted with its own alpha it is the same bytes; and which way a tile's
//! picture lies on the map is measured against the map's own slot grid, not assumed: the slot the grid names at a
//! sample is looked for as the top slot the coverage draws there, under four ways of laying the picture. Nothing is
//! written beside a client. Ignored unless asked for (`--ignored`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;

use super::super::real_tests::{CLIENTS, listing, samples};
use super::super::world::kind_of;
use super::super::world_write::ground::ground;
use super::super::world_write::rule_for;
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::WorldKind;

/// The ways a tile's picture could lie: as the client's draw was read (u along x, v along z), v turned over, and u and
/// v swapped. Whether the first digit of a tile's name is its row along z is measured apart, on the tiles whose two
/// digits differ.
const WAYS: [&str; 3] = ["as read", "v flipped", "u and v swapped"];

#[derive(Debug, Default, PartialEq)]
struct Seen {
    /// Fields with a coverage folder, and without.
    covered: usize,
    bare: usize,
    /// Coverage files by form and side, and how many hold mips.
    forms: BTreeMap<String, usize>,
    with_mips: usize,
    /// Tiles with no light texture among the covered fields.
    unlit: usize,
    /// Slots the map's layers give a texture that have no coverage file on a tile.
    uncovered_slots: usize,
    /// Per way: samples where the slot the grid names is the top slot the coverage draws, of those looked at.
    agree: [u64; 3],
    looked: u64,
    /// On the tiles whose two digits differ: samples looked at, those agreeing with the first digit as the row along
    /// z, and those agreeing with it as the column along x.
    digits: [u64; 3],
    /// The mean of every colour end of every coverage block, and how many are mid grey (0x8410).
    colour_sum: [u64; 3],
    colour_ends: u64,
    grey_ends: u64,
}

/// The top slot drawn at texel (`x`, `z`) of a tile: the highest whose alpha is at least half, else the lowest there.
fn top(planes: &[Option<Vec<u8>>], side: usize, x: usize, z: usize) -> Option<usize> {
    let half = (planes.iter().enumerate().rev())
        .find(|(_, p)| p.as_ref().is_some_and(|p| p[z * side + x] >= 128));
    half.or_else(|| planes.iter().enumerate().find(|(_, p)| p.is_some()))
        .map(|(slot, _)| slot)
}

fn field(
    seen: &mut Seen,
    files: &BTreeMap<String, Vec<u8>>,
    path: &str,
    bytes: &[u8],
    episode8: bool,
) {
    let Ok(episode8) = rule_for(bytes, Some(episode8)) else {
        return;
    };
    let Ok(g) = ground(episode8, bytes) else {
        return;
    };
    let (dir, map) = folder_of(path).unwrap();
    let file = |name: String| files.get(&format!("{dir}\\{name}").to_ascii_lowercase());
    let n = ((g.side - 1) * 2 / TILE_UNITS as usize).max(1) as u32;
    let any =
        (0..n * n).any(|t| (0..SLOTS).any(|s| file(file_name(&map, t / n, t % n, s)).is_some()));
    if !any {
        seen.bare += 1;
        return;
    }
    seen.covered += 1;
    // Each tile's planes under each way of naming it.
    let planes_of =
        |row: u32, col: u32, seen: &mut Seen, count: bool| -> (usize, Vec<Option<Vec<u8>>>) {
            let mut side = 0;
            let planes = (0..SLOTS)
                .map(|slot| {
                    let bytes = file(file_name(&map, row, col, slot))?;
                    let (c, plane) =
                        alpha(bytes).unwrap_or_else(|e| panic!("{path} slot {slot}: {e}"));
                    assert_eq!(c.width, c.height, "{path}");
                    side = c.width as usize;
                    if count {
                        let form = format!("{:?} {}", c.form, c.width);
                        *seen.forms.entry(form).or_default() += 1;
                        seen.with_mips += usize::from(c.levels > 1);
                        assert_eq!(
                            painted(bytes, &plane).unwrap(),
                            *bytes,
                            "{path} slot {slot}"
                        );
                        for block in bytes[HEADER..HEADER + c.len(0)].as_chunks::<BLOCK>().0 {
                            for end in [8, 10] {
                                let v = u16::from_le_bytes([block[end], block[end + 1]]);
                                let rgb = rgb565(v);
                                for (sum, c) in seen.colour_sum.iter_mut().zip(rgb) {
                                    *sum += u64::from(c);
                                }
                                seen.colour_ends += 1;
                                seen.grey_ends += u64::from(v == 0x8410);
                            }
                        }
                    }
                    Some(plane)
                })
                .collect::<Vec<_>>();
            (side, planes)
        };
    for row in 0..n {
        for col in 0..n {
            seen.unlit += usize::from(file(light_name(&map, row, col)).is_none());
            let (side, planes) = planes_of(row, col, seen, true);
            seen.uncovered_slots += (0..SLOTS.min(g.textured.len()))
                .filter(|&s| g.textured[s] && planes[s].is_none())
                .count();
            if side == 0 {
                continue;
            }
            let (_, swapped) = planes_of(col, row, seen, false);
            // A texel covers 512 / side cells of the tile; the sample at each texel's low corner is looked at.
            let step = 512 / side;
            for tz in 0..side {
                for tx in 0..side {
                    let named = usize::from(
                        g.slots[(row as usize * 512 + tz * step) * g.side
                            + col as usize * 512
                            + tx * step],
                    );
                    if named >= SLOTS || planes[named].is_none() {
                        continue;
                    }
                    seen.looked += 1;
                    let ways = [
                        top(&planes, side, tx, tz),
                        top(&planes, side, tx, side - 1 - tz),
                        top(&planes, side, tz, tx),
                    ];
                    if row != col {
                        seen.digits[0] += 1;
                        seen.digits[1] += u64::from(ways[0] == Some(named));
                        seen.digits[2] += u64::from(top(&swapped, side, tx, tz) == Some(named));
                    }
                    for (agree, way) in seen.agree.iter_mut().zip(ways) {
                        *agree += u64::from(way == Some(named));
                    }
                }
            }
        }
    }
}

fn run(dir: &Path) -> Seen {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let (mut seen, mut files, mut fields) = (Seen::default(), BTreeMap::new(), Vec::new());
    for (path, entry) in index.files() {
        let path = decode_ansi(&path).replace('/', "\\");
        let lower = path.to_ascii_lowercase();
        if lower.contains("\\field\\") && lower.ends_with(".dds") {
            files.insert(lower, saf.read(entry.offset, entry.size).unwrap());
        } else if kind_of(&path) == Some(WorldKind::World) {
            fields.push((path, saf.read(entry.offset, entry.size).unwrap()));
        }
    }
    for (path, bytes) in &fields {
        field(&mut seen, &files, path, bytes, index.version == 1);
    }
    seen
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_coverage_of_the_four_clients_reads_takes_its_alpha_back_and_lies_as_the_draw_was_read() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let seen: Vec<Seen> = std::thread::scope(|s| {
        let runs: Vec<_> = (CLIENTS.map(|name| samples.join(name)).into_iter())
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (name, s) in CLIENTS.iter().zip(&seen) {
        let percent = |n: u64| n * 1000 / s.looked.max(1);
        println!(
            "{name}: covered {} bare {} forms {:?} with mips {} unlit {} uncovered slots {}",
            s.covered, s.bare, s.forms, s.with_mips, s.unlit, s.uncovered_slots
        );
        println!(
            "{name}: of {} samples the grid's slot is the top slot drawn, per mille: {:?} {:?}",
            s.looked,
            WAYS,
            s.agree.map(percent)
        );
        println!(
            "{name}: on tiles 01 and 10, of {} samples: the first digit as the row along z {}, as the column {}",
            s.digits[0], s.digits[1], s.digits[2]
        );
        let ends = s.colour_ends.max(1);
        println!(
            "{name}: mean colour end {:?}, mid grey ends {} of {}",
            s.colour_sum.map(|c| c / ends),
            s.grey_ends,
            s.colour_ends
        );
    }
    for (name, s) in CLIENTS.iter().zip(&seen) {
        if s.looked == 0 {
            continue;
        }
        // The way the client's draw was read agrees at more than half the samples (the grid names one slot where
        // the coverage blends several, so not at all of them), and far more often than any other way.
        let read = s.agree[0];
        assert!(read * 2 > s.looked, "{name}: {read} of {}", s.looked);
        assert!(
            s.agree[1..].iter().all(|&other| other * 10 < read * 7),
            "{name}: {:?}",
            s.agree
        );
        assert!(s.digits[2] * 10 < s.digits[1] * 7, "{name}: {:?}", s.digits);
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}

//! Real (`STUDIO_LEGACY_SAMPLES`): every `.DG` of four real clients, read from each `data.saf` into memory. Which way
//! a triangle faces is measured, not assumed: what is drawn against its own stored normals, and the collision (which
//! has none) against the drawn floor or ceiling it lies on. Each file gives its floors, storeys and small maps, and
//! is written back byte for byte after. Nothing is written beside a client. Ignored unless asked for.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use super::super::super::real_tests::{CLIENTS, listing, samples};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// The side of a cell of the test's own grid, in steps.
const CELL: f32 = 4.0;
/// A collision triangle lies on a drawn one when its middle is this near it in height.
const ON: f64 = 0.6;

#[derive(Debug, Default)]
struct Seen {
    files: usize,
    by_collision: usize,
    by_drawn: usize,
    /// Drawn triangles whose stored normals agree with their winding, and those that do not.
    drawn_agree: u64,
    drawn_against: u64,
    /// Area of the collision facing up that lies on a drawn floor, and on a drawn ceiling only.
    up_on_floor: f64,
    up_on_ceiling: f64,
    /// Area of the collision facing down that lies on a drawn ceiling, and on a drawn floor only.
    down_on_ceiling: f64,
    down_on_floor: f64,
    levels: usize,
    /// Files whose collision has floors stacked over one another.
    storeyed: usize,
    /// Files where what is drawn in the nodes without collision adds a storey to the collision's.
    both_more_levels: usize,
}

type Cells = HashMap<(i32, i32), Vec<(Tri, bool)>>;

fn cell(v: f32) -> i32 {
    (v / CELL).floor() as i32
}

/// The level and near-level triangles of `tris` by the cells they reach, each with whether it faces up.
fn cells(tris: &[Tri]) -> Cells {
    let mut out = Cells::new();
    for t in tris {
        let facing = match kind_of(normal(t)) {
            Some(Kind::Flat) => true,
            Some(Kind::Ceiling) => false,
            _ => continue,
        };
        let span = |k: usize| {
            let lo = t.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min);
            let hi = t.iter().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max);
            cell(lo)..=cell(hi)
        };
        for x in span(0) {
            for z in span(2) {
                out.entry((x, z)).or_default().push((*t, facing));
            }
        }
    }
    out
}

fn file(seen: &mut Seen, path: &str, bytes: &[u8]) {
    let doc = Doc::parse(bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (collision, drawn) = (
        doc.floors(Some(FloorSource::Collision)),
        doc.floors(Some(FloorSource::Drawn)),
    );
    let auto = doc.floors(None);
    seen.files += 1;
    match auto.source {
        FloorSource::Collision => seen.by_collision += 1,
        FloorSource::Drawn => seen.by_drawn += 1,
        FloorSource::Both => panic!("{path}: both is never chosen unasked"),
    }
    // Both: the collision whole, and no fewer triangles than it.
    let both = doc.floors(Some(FloorSource::Both));
    assert!(both.triangles.len() >= collision.triangles.len(), "{path}");
    assert_eq!(
        both.triangles[..collision.triangles.len()],
        collision.triangles[..],
        "{path}"
    );
    if both.levels.len() > collision.levels.len() {
        seen.both_more_levels += 1;
    }
    assert_eq!(
        auto.source == FloorSource::Collision,
        auto.counts.collision_walkable > 0,
        "{path}"
    );
    seen.drawn_against += auto.counts.drawn_unverified as u64;
    seen.drawn_agree += (auto.counts.drawn - auto.counts.drawn_unverified) as u64;

    // The collision against the drawn floor and ceiling it lies on.
    let around = cells(&drawn.triangles);
    for (t, kind) in collision.triangles.iter().zip(&collision.kinds) {
        let up = match kind {
            Kind::Flat => true,
            Kind::Ceiling => false,
            _ => continue,
        };
        let n = normal(t);
        // Level ceilings only, as the floors are.
        if n[1] * n[1] < 0.9 * 0.9 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) {
            continue;
        }
        let mid = [0, 1, 2].map(|k| f64::from(t[0][k] + t[1][k] + t[2][k]) / 3.0);
        let (mut floor, mut ceiling) = (false, false);
        for (d, faces_up) in around
            .get(&(cell(mid[0] as f32), cell(mid[2] as f32)))
            .into_iter()
            .flatten()
        {
            if height_at(d, mid[0], mid[2]).is_some_and(|h| (h - mid[1]).abs() < ON) {
                if *faces_up {
                    floor = true
                } else {
                    ceiling = true
                }
            }
        }
        let a = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0;
        match (up, floor, ceiling) {
            (true, true, _) => seen.up_on_floor += a,
            (true, false, true) => seen.up_on_ceiling += a,
            (false, _, true) => seen.down_on_ceiling += a,
            (false, true, false) => seen.down_on_floor += a,
            _ => {}
        }
    }

    // Storeys and their small maps.
    seen.levels += auto.levels.len();
    let has_flat = auto.kinds.contains(&Kind::Flat);
    assert_eq!(auto.levels.is_empty(), !has_flat, "{path}");
    for pair in auto.levels.windows(2) {
        assert!(pair[1].floor - pair[0].floor >= STOREY, "{path}: {pair:?}");
        assert_eq!(pair[0].to, pair[1].from, "{path}");
    }
    if auto.levels.len() > 1 {
        seen.storeyed += 1;
    }
    for level in &auto.levels {
        let map = auto.minimap(level.from, level.to, 96);
        assert_eq!(map.rgba.len(), 96 * 96 * 4);
        assert!(
            map.rgba
                .iter()
                .skip(3)
                .step_by(4)
                .any(|&alpha| alpha == 255),
            "{path}: the storey at {} draws nothing",
            level.floor
        );
    }
    // Reading the floors changes nothing: the file is written back as it was.
    assert_eq!(doc.write().unwrap(), bytes, "{path}");
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_dungeon_of_the_four_clients_gives_its_floors_and_winds_as_measured() {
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
        for (path, entry) in index.files() {
            let path = decode_ansi(&path);
            if path.to_ascii_lowercase().ends_with(".dg") {
                let bytes = saf.read(entry.offset, entry.size).unwrap();
                file(&mut seen, &format!("{name}:{path}"), &bytes);
            }
        }
    }
    eprintln!("{seen:?}");
    assert_eq!(listing(&samples), before, "a client's folder changed");
    assert!(seen.files > 0);
    // What is drawn winds the way its normals point.
    let drawn = (seen.drawn_agree + seen.drawn_against) as f64;
    assert!(seen.drawn_agree as f64 >= 0.99 * drawn, "{seen:?}");
    // The collision facing up lies on drawn floors, never on ceilings alone; facing down, on ceilings.
    assert!(seen.up_on_floor > 0.0 && seen.down_on_ceiling > 0.0);
    assert!(seen.up_on_ceiling <= 0.001 * seen.up_on_floor, "{seen:?}");
    assert!(
        seen.down_on_floor <= 0.05 * seen.down_on_ceiling,
        "{seen:?}"
    );
}

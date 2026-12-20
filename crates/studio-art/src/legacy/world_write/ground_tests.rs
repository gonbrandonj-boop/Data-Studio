//! Synthetic ground edits: each changes only its own bytes, the client still reads the file, and a refused edit
//! changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::legacy::world_write::tests::field;

/// Where the synthetic field's heights begin: after the signature and the extent.
const HEIGHTS: usize = 8;
/// Its side: extent 4.
const SIDE: usize = 3;

fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// The synthetic field with a second slot, `sand.tga`.
fn two_slots() -> Vec<u8> {
    let mut bytes = field(false);
    let count = HEIGHTS + SIDE * SIDE * 3;
    bytes[count..count + 4].copy_from_slice(&2u32.to_le_bytes());
    let mut layer = vec![0u8; 516];
    layer[..8].copy_from_slice(b"sand.tga");
    layer[256..260].copy_from_slice(&4f32.to_le_bytes());
    let after = count + 4 + 516;
    bytes.splice(after..after, layer);
    read_wld(&bytes, false).unwrap();
    bytes
}

#[test]
fn a_box_of_heights_changes_only_its_bytes() {
    let before = field(false);
    let mut bytes = before.clone();
    let g = ground(false, &bytes).unwrap();
    assert_eq!(
        (g.side, g.heights[4], g.textured.clone()),
        (SIDE, 400, vec![true])
    );
    let same = Area::of(SIDE, 0, 0, 3, 9).unwrap();
    assert!(!set_heights_in(false, &mut bytes, same, &g.heights).unwrap());
    assert!(
        set_heights_in(
            false,
            &mut bytes,
            Area::of(SIDE, 1, 1, 1, 1).unwrap(),
            &[5000]
        )
        .unwrap()
    );
    let at = HEIGHTS + 4 * 2;
    assert_eq!(diff(&before, &bytes), [at, at + 1]);
    assert_eq!(ground(false, &bytes).unwrap().heights[4], 5000);
}

#[test]
fn a_box_outside_the_field_is_refused_with_nothing_changed() {
    let before = field(false);
    assert!(Area::of(SIDE, 2, 0, 2, 4).is_err());
    assert!(Area::of(SIDE, 0, 0, 0, 0).is_err());
    assert!(Area::of(SIDE, 0, 0, 2, 3).is_err());
    let mut bytes = before.clone();
    let wide = Area {
        x: 2,
        z: 0,
        w: 2,
        h: 1,
    };
    assert!(set_heights_in(false, &mut bytes, wide, &[1, 2]).is_err());
    assert!(
        set_heights_in(
            false,
            &mut bytes,
            Area {
                x: 0,
                z: 0,
                w: 2,
                h: 1
            },
            &[1]
        )
        .is_err()
    );
    assert_eq!(bytes, before);
}

#[test]
fn slots_paint_only_their_bytes_and_a_slot_without_a_texture_is_refused() {
    let before = two_slots();
    let mut bytes = before.clone();
    let all = Area::of(SIDE, 0, 0, 3, 9).unwrap();
    assert!(!set_slots_in(false, &mut bytes, all, &[KEEP; 9]).unwrap());
    assert!(!set_slots_in(false, &mut bytes, all, &[0; 9]).unwrap());
    let one = Area::of(SIDE, 2, 0, 1, 1).unwrap();
    assert!(set_slots_in(false, &mut bytes, one, &[1]).unwrap());
    assert_eq!(diff(&before, &bytes), [HEIGHTS + SIDE * SIDE * 2 + 2]);
    assert_eq!(ground(false, &bytes).unwrap().slots[2], 1);
    let mut plain = field(false);
    let words = set_slots_in(false, &mut plain, one, &[1])
        .unwrap_err()
        .to_string();
    assert!(words.contains("no ground slot 2"), "{words}");
    assert_eq!(plain, field(false));
}

/// The game marks a slot in a patch only for a value below 8 (`DRAWN_SLOTS`).
#[test]
fn a_slot_past_the_eighth_is_refused_and_one_already_stored_stays() {
    // Nine slots, each with a texture: the ninth is one the reader takes and the game never draws.
    let mut bytes = field(false);
    let count = HEIGHTS + SIDE * SIDE * 3;
    bytes[count..count + 4].copy_from_slice(&9u32.to_le_bytes());
    let mut layer = vec![0u8; 516];
    layer[..8].copy_from_slice(b"sand.tga");
    layer[256..260].copy_from_slice(&4f32.to_le_bytes());
    let after = count + 4 + 516;
    bytes.splice(after..after, layer.repeat(8));
    read_wld(&bytes, false).unwrap();
    let before = bytes.clone();
    let one = Area::of(SIDE, 1, 1, 1, 1).unwrap();
    assert!(set_slots_in(false, &mut bytes, one, &[7]).unwrap());
    let painted = bytes.clone();
    let words = set_slots_in(false, &mut bytes, one, &[8])
        .unwrap_err()
        .to_string();
    assert!(words.contains("first 8 ground slots: slot 9"), "{words}");
    assert_eq!(bytes, painted, "a refused paint changes nothing");
    // A file that already holds a 9th slot somewhere takes its own values back.
    let mut held = before.clone();
    held[HEIGHTS + SIDE * SIDE * 2 + 4] = 8;
    let all = Area::of(SIDE, 0, 0, 3, 9).unwrap();
    let own = ground(false, &held).unwrap().slots;
    assert!(!set_slots_in(false, &mut held, all, &own).unwrap());
}

/// `RawHeight = round((WorldY + 200) / 0.02)`: 0 stands at -200, 10,000 at 0, 15,000 at 100.
#[test]
fn a_level_is_stored_as_its_rounded_step_and_one_no_height_holds_is_refused() {
    for (y, raw) in [
        (-200.0, 0),
        (0.0, 10_000),
        (100.0, 15_000),
        (0.04, 10_002),
        (HIGHEST, 65_535),
    ] {
        assert_eq!(raw_height(y).unwrap(), raw, "{y}");
        assert!(
            (f32::from(raw) * STEP - 200.0 - y).abs() <= STEP / 2.0 + 1e-3,
            "{y}"
        );
    }
    for y in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let words = raw_height(y).unwrap_err().to_string();
        assert!(words.contains("must be a number"), "{words}");
    }
    // Half a step outside is outside: it is not rounded to the nearest height the ground can hold.
    for y in [-200.02, -200.009, -1000.0, 1110.709, 1110.72, 1.0e9] {
        let words = raw_height(y).unwrap_err().to_string();
        assert!(
            words.contains("its heights go from -200 to 1110.7"),
            "{words}"
        );
    }
}

#[test]
fn the_ground_height_is_read_on_the_drawn_triangles() {
    let g = ground(false, &field(false)).unwrap();
    let h = |x, z| height_at(SIDE, &g.heights, x, z).unwrap();
    assert_eq!(h(0.0, 0.0), -200.0);
    assert_eq!(h(2.0, 0.0), 100.0f32.mul_add(STEP, -200.0));
    assert_eq!(h(4.0, 4.0), 800.0f32.mul_add(STEP, -200.0));
    assert!(height_at(SIDE, &g.heights, 4.5, 0.0).is_none());
}

#[test]
fn places_on_changed_ground_keep_their_height_above_it() {
    let before = field(false);
    let mut bytes = before.clone();
    let was = ground(false, &bytes).unwrap().heights;
    let now: Vec<u16> = was.iter().map(|h| h + 500).collect();
    let all = Area::of(SIDE, 0, 0, 3, 9).unwrap();
    let moved = lift_places(false, &mut bytes, all, &was, &now).unwrap();
    let w = read_wld(&bytes, false).unwrap();
    // Three buildings and a tree stand on the field; the moving building, the effect and the object stand beyond it.
    assert_eq!(moved, 4);
    assert!((w.placements[0].rows[1].placement.position.y - 10.0).abs() < 1e-4);
    // Only the y of each.
    let m = map(Form::World { episode8: false }, &before).unwrap();
    let ys: Vec<usize> = (m.lists.iter().filter(|l| l.key.starts_with("place")))
        .flat_map(|l| l.rows.iter().map(|r| r + 8))
        .collect();
    assert!(
        diff(&before, &bytes)
            .iter()
            .all(|&i| ys.iter().any(|&y| (y..y + 4).contains(&i)))
    );
    let none = Area::of(SIDE, 0, 0, 1, 1).unwrap();
    let mut far = before.clone();
    assert_eq!(lift_places(false, &mut far, none, &was, &was).unwrap(), 0);
    assert_eq!(far, before);
}

#[test]
fn many_places_go_in_as_one_edit_and_a_place_facing_nowhere_is_refused() {
    let before = field(false);
    let mut bytes = before.clone();
    let p = |x: f32| [x, 0.0, x, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let n = add_places(
        false,
        &mut bytes,
        "place0",
        b"rock.smod",
        &[p(1.0), p(2.0), p(3.5)],
    )
    .unwrap();
    assert_eq!(n, 3);
    let w = read_wld(&bytes, false).unwrap();
    let list = &w.placements[0];
    assert_eq!(list.rows.len(), 6);
    assert_eq!(list.names.len(), 3);
    assert!(list.rows[3..].iter().all(|r| r.index == 2));
    assert_eq!(list.rows[5].placement.position.x, 3.5);
    let mut flat = before.clone();
    let nowhere = [1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    assert!(add_places(false, &mut flat, "place0", b"rock.smod", &[p(1.0), nowhere]).is_err());
    assert_eq!(flat, before);
    assert_eq!(
        add_places(false, &mut flat, "place0", b"rock.smod", &[]).unwrap(),
        0
    );
    assert_eq!(flat, before);
}

#[test]
fn a_map_takes_one_hundred_thousand_placements_and_says_why_it_takes_no_more() {
    let before = field(false);
    let had: usize = (read_wld(&before, false).unwrap().placements.iter())
        .map(|l| l.rows.len())
        .sum();
    // Up to the limit, in one edit: every place is there when the map is read again.
    let room = 100_000 - had;
    let places: Vec<[f32; 9]> = (0..room)
        .map(|i| {
            let (x, z) = ((i % 317) as f32 * 0.5, (i / 317) as f32 * 0.5);
            [x, 0.0, z, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]
        })
        .collect();
    let mut full = before.clone();
    assert_eq!(
        add_places(false, &mut full, "place2", b"tree.smod", &places).unwrap(),
        room
    );
    let w = read_wld(&full, false).unwrap();
    assert_eq!(
        w.placements.iter().map(|l| l.rows.len()).sum::<usize>(),
        100_000
    );
    let last = w.placements[2].rows.last().unwrap().placement.position;
    assert_eq!(
        (last.x, last.z),
        (
            ((room - 1) % 317) as f32 * 0.5,
            ((room - 1) / 317) as f32 * 0.5
        )
    );
    // One more, to any list, in either way of adding: refused in words that say the number, and nothing changes.
    let kept = full.clone();
    let one = [[1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]];
    let why = add_places(false, &mut full, "place0", b"rock.smod", &one)
        .unwrap_err()
        .to_string();
    assert!(
        why.contains("The map would hold 100001 placements in its lists together: the most a map takes is 100000"),
        "{why}"
    );
    assert_eq!(full, kept);
    let why = super::super::add_place(false, &mut full, "place0", b"rock.smod", one[0])
        .unwrap_err()
        .to_string();
    assert!(why.contains("100001 placements"), "{why}");
    assert_eq!(full, kept);
    // A whole edit that would pass the limit is refused whole.
    let mut two = before.clone();
    let over: Vec<[f32; 9]> = places.iter().copied().chain(one).collect();
    assert!(add_places(false, &mut two, "place2", b"tree.smod", &over).is_err());
    assert_eq!(two, before);
}

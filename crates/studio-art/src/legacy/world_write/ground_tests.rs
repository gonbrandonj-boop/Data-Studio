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

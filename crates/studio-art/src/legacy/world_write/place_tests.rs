//! A place added at a chosen spot and taken out again: the file comes back byte for byte.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::tests::field;
use super::*;
use crate::legacy::world::read_wld;

const AT: [f32; 9] = [3.0, 1.0, 2.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];

#[test]
fn a_place_added_then_taken_out_gives_back_the_same_bytes() {
    for episode8 in [false, true] {
        let before = field(episode8);
        let mut bytes = before.clone();
        // A file the list holds: no name is added.
        assert_eq!(
            add_place(episode8, &mut bytes, "place0", b"house.smod", AT).unwrap(),
            (0, false)
        );
        let last = read_wld(&bytes, episode8).unwrap().placements[0].rows.len() - 1;
        remove_place(episode8, &mut bytes, "place0", last).unwrap();
        assert_eq!(bytes, before);
    }
}

#[test]
fn a_place_in_the_middle_goes_and_the_rows_after_it_move_up() {
    let before = field(false);
    let mut bytes = before.clone();
    let was = read_wld(&before, false).unwrap().placements[0].rows.clone();
    remove_place(false, &mut bytes, "place0", 0).unwrap();
    let now = read_wld(&bytes, false).unwrap();
    assert_eq!(now.placements[0].rows.len(), was.len() - 1);
    assert_eq!(
        now.placements[0].rows[0].placement.position.x,
        was[1].placement.position.x
    );
    assert_eq!(
        now.placements[0].names.len(),
        read_wld(&before, false).unwrap().placements[0].names.len()
    );
    assert_eq!(bytes.len(), before.len() - 40);
}

#[test]
fn an_object_goes_and_lists_without_files_or_rows_out_of_range_are_refused() {
    let before = field(false);
    let mut bytes = before.clone();
    remove_place(false, &mut bytes, "objects", 0).unwrap();
    assert!(read_wld(&bytes, false).unwrap().objects.is_empty());
    let mut other = before.clone();
    assert!(remove_place(false, &mut other, "portals", 0).is_err());
    assert!(remove_place(false, &mut other, "place0", 99).is_err());
    assert_eq!(other, before);
}

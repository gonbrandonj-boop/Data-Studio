//! Undo after a save: a save's step taken back leaves the change list, its copies and the map byte for byte as they
//! were before that save, one save at a time back to the client's own file; a step refused changes nothing; the
//! history memory drops the oldest save first and never keeps one larger than itself.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::crypto::sha256;

use super::steps::{self, Keeper, NotKept};
use super::{Op, edit_view, save};
use crate::legacy::changes;
use crate::legacy::changes_tests::{copies, kept};
use crate::legacy::map_edit_tests::{opened, set};
use crate::legacy::route::bytes_now;
use crate::legacy::route::tests::entry;
use crate::legacy::tables::{Part, stage_files_swap};
use crate::state::AppState;

const WLD: &str = r"world\0.wld";
const ZON: &str = r"world\TacticsZone.zon";

fn moved(x: &str) -> Vec<Op> {
    vec![set("place0", 0, "x", x)]
}

/// Saves `ops` on the map as it is now; the save's step.
fn saved(state: &AppState, id: u64, at: usize, ops: Vec<Op>) -> u64 {
    let view = edit_view(state, id, at, None, Vec::new(), None).unwrap();
    let done = save(state, id, at, &view.seen, &view.base, ops, None).unwrap();
    done.step.expect(&done.message)
}

fn title(state: &AppState, id: u64, at: usize) -> String {
    state.archive(id).unwrap().pack.display_name(at)
}

fn back(
    state: &AppState,
    id: u64,
    at: usize,
    step: u64,
) -> crate::error::CommandResult<steps::MapBack> {
    steps::back(state, id, (at, Some(&title(state, id, at))), step)
}

#[test]
fn a_save_stepped_back_over_leaves_the_map_and_the_list_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let own = bytes_now(&state, id, at).unwrap();
    let list = kept(&state, id);

    let step = saved(&state, id, at, moved("7.5"));
    assert_ne!(
        bytes_now(&state, id, at).unwrap(),
        own,
        "the save changed the map"
    );

    let done = back(&state, id, at, step).unwrap();
    assert_eq!(
        bytes_now(&state, id, at).unwrap(),
        own,
        "byte for byte the client's own"
    );
    assert_eq!(done.base, hex::encode(sha256(&own)));
    assert!(
        done.message.contains("stepped back over the last save"),
        "{}",
        done.message
    );
    assert_eq!(
        kept(&state, id).changes,
        list.changes,
        "no change is left in the list"
    );
    assert!(
        copies(&state, id).is_empty(),
        "nor a copy: {:?}",
        copies(&state, id)
    );

    // The save's edits, made again on the map as it is now and saved, give the bytes of the first save.
    let again = saved(&state, id, at, moved("7.5"));
    assert_ne!(again, step, "a save's step is its own");
}

#[test]
fn two_saves_are_stepped_back_over_one_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let own = bytes_now(&state, id, at).unwrap();

    let first = saved(&state, id, at, moved("7.5"));
    let once = bytes_now(&state, id, at).unwrap();
    let list_once = kept(&state, id);
    let second = saved(&state, id, at, moved("9.25"));
    assert_ne!(bytes_now(&state, id, at).unwrap(), once);

    // The first save is under the second: it is not stepped back over while the second stands.
    let why = back(&state, id, at, first).unwrap_err();
    assert_eq!(why.code, "conflict", "{}", why.message);
    assert!(
        why.message.contains("Nothing was changed"),
        "{}",
        why.message
    );

    back(&state, id, at, second).unwrap();
    assert_eq!(
        bytes_now(&state, id, at).unwrap(),
        once,
        "the first save's bytes are back"
    );
    assert_eq!(
        kept(&state, id).changes,
        list_once.changes,
        "and its change, as it was"
    );
    assert_eq!(copies(&state, id).len(), 1, "with its one copy");

    back(&state, id, at, first).unwrap();
    assert_eq!(bytes_now(&state, id, at).unwrap(), own);
    assert!(kept(&state, id).changes.is_empty());
    assert!(copies(&state, id).is_empty());
}

#[test]
fn a_step_is_taken_once_and_one_not_kept_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let step = saved(&state, id, at, moved("7.5"));
    back(&state, id, at, step).unwrap();
    let (list, now) = (kept(&state, id), bytes_now(&state, id, at).unwrap());

    let why = back(&state, id, at, step).unwrap_err();
    assert_eq!(why.code, steps::GONE);
    let why = why.message;
    assert!(
        why.contains("no longer holds") && why.contains("Nothing was changed"),
        "{why}"
    );
    assert_eq!(kept(&state, id), list);
    assert_eq!(bytes_now(&state, id, at).unwrap(), now);
}

#[test]
fn a_save_whose_change_was_undone_in_the_list_is_not_stepped_back_over() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let own = bytes_now(&state, id, at).unwrap();
    let step = saved(&state, id, at, moved("7.5"));
    let change = kept(&state, id).changes[0].id;
    changes::undo(&state, id, change).unwrap();
    assert_eq!(bytes_now(&state, id, at).unwrap(), own);

    let why = back(&state, id, at, step).unwrap_err();
    assert_eq!(why.code, "conflict", "{}", why.message);
    assert_eq!(
        bytes_now(&state, id, at).unwrap(),
        own,
        "nothing was changed"
    );
    assert!(kept(&state, id).changes.is_empty());
}

#[test]
fn a_step_leaves_another_files_change_where_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let (at, zon) = (entry(&state, id, WLD), entry(&state, id, ZON));
    let own = bytes_now(&state, id, at).unwrap();
    let step = saved(&state, id, at, moved("7.5"));
    // Another file of the client saved after the map: its change stays when the map's save is stepped back over.
    let zones = saved(&state, id, zon, vec![set("zones", 0, "map", "3")]);
    let zones_now = bytes_now(&state, id, zon).unwrap();

    back(&state, id, at, step).unwrap();
    assert_eq!(bytes_now(&state, id, at).unwrap(), own);
    assert_eq!(
        bytes_now(&state, id, zon).unwrap(),
        zones_now,
        "the zones file keeps its save"
    );
    assert_eq!(kept(&state, id).changes.len(), 1);
    assert_ne!(zones, step);
}

#[test]
fn a_staging_of_two_files_is_taken_back_whole_with_the_copy_it_took_the_place_of() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let (at, zon) = (entry(&state, id, WLD), entry(&state, id, ZON));
    saved(&state, id, at, moved("7.5"));
    let (map_once, zones_own) = (
        bytes_now(&state, id, at).unwrap(),
        bytes_now(&state, id, zon).unwrap(),
    );
    let list = kept(&state, id);

    // One change of both files, as a save that writes the map and a file beside it stages them.
    let part = |entry: usize, now: &[u8], byte: u8| Part {
        entry,
        was: sha256(now),
        bytes: [now, &[byte]].concat(),
    };
    let parts = vec![part(at, &map_once, 1), part(zon, &zones_own, 2)];
    let (_, swap) = stage_files_swap(&state, id, parts, Vec::new(), None)
        .unwrap()
        .unwrap();
    let swap = swap.unwrap();
    assert_eq!(
        swap.bytes(),
        map_once.len(),
        "the copy the staging removed is held"
    );
    assert_eq!(kept(&state, id).changes.len(), 2);

    swap.back(&state, id).unwrap();
    assert_eq!(bytes_now(&state, id, at).unwrap(), map_once);
    assert_eq!(bytes_now(&state, id, zon).unwrap(), zones_own);
    assert_eq!(kept(&state, id).changes, list.changes);
    assert_eq!(copies(&state, id).len(), 1);
}

#[test]
fn the_history_memory_drops_the_oldest_save_and_keeps_none_larger_than_itself() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    // Each staging after the first holds the copy it took the place of: one byte longer each time.
    let mut swaps = Vec::new();
    for byte in 0..4u8 {
        let now = bytes_now(&state, id, at).unwrap();
        let part = Part {
            entry: at,
            was: sha256(&now),
            bytes: [&now[..], &[byte]].concat(),
        };
        let (_, swap) = stage_files_swap(&state, id, vec![part], Vec::new(), None)
            .unwrap()
            .unwrap();
        swaps.push(swap.unwrap());
    }
    let sizes: Vec<usize> = swaps.iter().map(changes::Swap::bytes).collect();
    assert_eq!(sizes[0], 0, "the first took the place of no copy");
    assert!(
        sizes[1] > 0 && sizes[2] == sizes[1] + 1 && sizes[3] == sizes[2] + 1,
        "{sizes:?}"
    );

    let mut keeper = Keeper::default();
    let budget = sizes[1] + sizes[2];
    let mut swaps = swaps.into_iter();
    let a = steps::keep_in(&mut keeper, swaps.next().unwrap(), budget).unwrap();
    let b = steps::keep_in(&mut keeper, swaps.next().unwrap(), budget).unwrap();
    let c = steps::keep_in(&mut keeper, swaps.next().unwrap(), budget).unwrap();
    assert_eq!(keeper.sizes(), vec![0, sizes[1], sizes[2]], "all three fit");
    // The fourth does not fit beside them: the oldest go until it does.
    let d = steps::keep_in(&mut keeper, swaps.next().unwrap(), budget).unwrap();
    assert_eq!(keeper.sizes(), vec![sizes[3]]);
    assert!(
        !steps::taken(&mut keeper, a)
            && !steps::taken(&mut keeper, b)
            && !steps::taken(&mut keeper, c)
    );
    assert!(steps::taken(&mut keeper, d));

    // One larger than the whole budget is not kept, and takes nothing out.
    let mut keeper = Keeper::default();
    let now = bytes_now(&state, id, at).unwrap();
    let part = Part {
        entry: at,
        was: sha256(&now),
        bytes: [&now[..], &[9]].concat(),
    };
    let (_, swap) = stage_files_swap(&state, id, vec![part], Vec::new(), None)
        .unwrap()
        .unwrap();
    let size = now.len();
    assert_eq!(
        steps::keep_in(&mut keeper, swap.unwrap(), size - 1),
        Err(NotKept::TooLarge(size, size - 1))
    );
    assert!(keeper.sizes().is_empty());
}

/// Stages the map with `byte` added at its end; what that did to the list.
fn staged(state: &AppState, id: u64, at: usize, byte: u8) -> changes::Swap {
    let now = bytes_now(state, id, at).unwrap();
    let part = Part {
        entry: at,
        was: sha256(&now),
        bytes: [&now[..], &[byte]].concat(),
    };
    let (_, swap) = stage_files_swap(state, id, vec![part], Vec::new(), None)
        .unwrap()
        .unwrap();
    swap.unwrap()
}

#[test]
fn a_history_memory_of_nothing_keeps_no_save_and_lets_go_of_those_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let mut keeper = Keeper::default();
    let first = steps::keep_in(&mut keeper, staged(&state, id, at, 1), 1 << 20).unwrap();
    assert_eq!(keeper.sizes(), vec![0], "a first save holds no copy");
    // Set to 0: the next save is not kept, also one that holds nothing, and the one kept before goes.
    assert_eq!(
        steps::keep_in(&mut keeper, staged(&state, id, at, 2), 0),
        Err(NotKept::Off)
    );
    assert!(keeper.sizes().is_empty());
    assert!(!steps::taken(&mut keeper, first));
}

#[test]
fn a_save_too_large_to_keep_lets_go_of_its_maps_older_saves() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let mut keeper = Keeper::default();
    let first = steps::keep_in(&mut keeper, staged(&state, id, at, 1), 1 << 20).unwrap();
    let second = staged(&state, id, at, 2);
    let size = second.bytes();
    assert!(size > 0, "it took the place of the first's copy");
    assert_eq!(
        steps::keep_in(&mut keeper, second, size - 1),
        Err(NotKept::TooLarge(size, size - 1))
    );
    // Its tab can step back over neither now, so the older one is not held for nothing.
    assert!(keeper.sizes().is_empty());
    assert!(!steps::taken(&mut keeper, first));
}

#[test]
fn a_step_back_that_waits_for_the_list_does_not_hold_the_saves_kept() {
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let step = saved(&state, id, at, moved("7.5"));
    let name = title(&state, id, at);
    // As a save of a client does (save.rs): the lists are held, and under that the saves kept for it are let go of.
    let held = crate::legacy::hold::lock();
    let (told, heard) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        let stepping = s.spawn(|| steps::back(&state, id, (at, Some(&name)), step));
        // Long enough for the step back to have come to where it waits for the list.
        std::thread::sleep(Duration::from_millis(300));
        s.spawn(move || {
            steps::forget(std::path::Path::new("another client"));
            told.send(()).unwrap();
        });
        let let_go = heard.recv_timeout(Duration::from_secs(10));
        drop(held);
        assert!(
            let_go.is_ok(),
            "the saves kept were held by a step back that waited for the list: each would wait for the other"
        );
        let done = stepping.join().unwrap().unwrap();
        assert!(
            done.message.starts_with("Undo stepped back"),
            "{}",
            done.message
        );
    });
}

#[test]
fn no_more_saves_are_kept_than_the_most_whatever_they_hold() {
    // A save that took no copy's place holds no bytes, so the memory's size alone would keep every one of them.
    let mut keeper = Keeper::default();
    let first = steps::keep_in(&mut keeper, changes::Swap::of_nothing(), 1).unwrap();
    for _ in 0..steps::MOST_SAVES {
        steps::keep_in(&mut keeper, changes::Swap::of_nothing(), 1).unwrap();
    }
    assert_eq!(keeper.sizes().len(), steps::MOST_SAVES);
    assert!(!steps::taken(&mut keeper, first), "the oldest went first");
}

#[test]
fn every_edit_undone_and_saved_again_gives_the_bytes_the_edits_began_on() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let own = bytes_now(&state, id, at).unwrap();
    // Two edits saved; Undo steps back over the save and takes one edit back; saved again; then the other.
    let both = vec![set("place0", 0, "x", "7.5"), set("place0", 0, "z", "3.25")];
    let step = saved(&state, id, at, both.clone());
    back(&state, id, at, step).unwrap();
    let step = saved(&state, id, at, both[..1].to_vec());
    let one = bytes_now(&state, id, at).unwrap();
    assert_ne!(one, own);
    back(&state, id, at, step).unwrap();
    assert_eq!(
        bytes_now(&state, id, at).unwrap(),
        own,
        "the original bytes"
    );
    // With no edit left there is nothing to save, and the list holds no change of the map.
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let done = save(&state, id, at, &view.seen, &view.base, Vec::new(), None).unwrap();
    assert!(done.message.contains("nothing to save"), "{}", done.message);
    assert!(done.step.is_none());
    assert!(kept(&state, id).changes.is_empty());
}

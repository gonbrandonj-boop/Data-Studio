//! An open editor and a Replace, an editor opened while the
//! list waits to be found again, and tests run through test seams.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::mpsc;
use std::time::Duration;

use super::changes::{Target, rename, view};
use super::changes_tests::Opened;
use super::import::{COPY_HOOK, import, replace};
use crate::commands::legacy_open::tree_of;

/// A Replace, and an Import over a file the client has, name the entries they give new bytes, so the UI tells
/// their open tabs and shows them anew; other changes name none.
#[test]
fn mc_a_replace_or_an_import_over_a_file_names_the_entries_it_gives_new_bytes() {
    let o = Opened::new(false);
    let s = o.seen();
    let v = replace(&o.state, o.id, &s, 3, &o.file("f.dds", b"NEW FIRE")).unwrap();
    assert_eq!(v.replaced, [3]);
    let dds = (tree_of(&o.state, o.id).unwrap().iter())
        .position(|n| n.name == "DDS")
        .unwrap();
    let files = [o.file("b.dds", b"NEW B"), o.file("new.dds", b"NEW")];
    let v = import(&o.state, o.id, &s, dds, &files, &[], None).unwrap();
    assert_eq!(v.replaced, [2]);
    let v = rename(&o.state, o.id, &s, Target::File(1), "x.dds").unwrap();
    assert!(v.replaced.is_empty());
    assert!(view(&o.state, o.id).unwrap().replaced.is_empty());
}

/// A file's copy runs outside the list's hold: a list command finishes while an import's copy waits.
#[test]
fn m5_a_list_command_finishes_while_an_import_copies() {
    let o = Opened::new(false);
    let s = o.seen();
    let file = o.file("z.bin", b"ZZ");
    let (copying, started) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let importer = scope.spawn(|| {
            COPY_HOOK.with(|h| {
                *h.borrow_mut() = Some(Box::new(move || {
                    copying.send(()).unwrap();
                    wait.recv().unwrap();
                }));
            });
            import(&o.state, o.id, &s, 0, &[file], &[], None)
        });
        started
            .recv_timeout(Duration::from_secs(30))
            .expect("the copy started");
        let (done, listed) = mpsc::channel();
        let o = &o;
        scope.spawn(move || done.send(view(&o.state, o.id).map(|v| v.rows.len())));
        let listed = listed.recv_timeout(Duration::from_secs(10));
        go.send(()).unwrap();
        assert!(
            matches!(listed, Ok(Ok(0))),
            "the list was read while the copy ran: {listed:?}"
        );
        assert!(importer.join().unwrap().is_ok());
    });
    assert_eq!(view(&o.state, o.id).unwrap().rows.len(), 1);
}

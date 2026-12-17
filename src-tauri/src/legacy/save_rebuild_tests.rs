//! A save of an old client and a rebuild of that same client exclude each other. While one runs on the client,
//! the other is refused in words, writes nothing and is never queued: once the first ends, it runs when asked again.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use super::build::{rebuild, run};
use super::build_tests::never;
use super::changes_more1_tests::work;
use super::changes_tests::{AT, Opened};
use super::import::replace;
use super::save::{AFTER_APPLY, save};

/// The client's pair and its change list, as bytes.
fn kept(o: &Opened) -> Vec<(PathBuf, Vec<u8>)> {
    let list = work(&o.state, o.id).join("changes.json");
    [o.sah.clone(), o.sah.with_extension("saf"), list]
        .into_iter()
        .map(|path| (path.clone(), std::fs::read(&path).unwrap()))
        .collect()
}

/// A save asked for while the rebuild of the client writes its new pair is refused: the client and its change list
/// stay as they were, and the rebuild ends well. Once it ended, the save runs.
#[test]
fn a_save_while_the_client_is_rebuilt_is_refused_and_writes_nothing() {
    let o = Opened::new(false);
    replace(&o.state, o.id, &o.seen(), 2, &o.file("b.dds", b"NEW B")).unwrap();
    let (seen, before) = (o.seen(), kept(&o));
    let out = tempfile::tempdir().unwrap();
    let plan = rebuild(&o.state, o.id, out.path()).unwrap();
    let mut tried = None;
    run(&plan, &never(), |_, _, _| {
        if tried.is_none() {
            tried = Some(save(&o.state, o.id, &seen, AT));
        }
    })
    .unwrap();
    let refused = match tried.expect("the rebuild wrote no file") {
        Err(e) => e.message,
        Ok(out) => panic!("the save ran beside the rebuild: {}", out.message),
    };
    assert!(refused.contains("being rebuilt"), "{refused}");
    assert!(refused.contains("Nothing was saved"), "{refused}");
    assert_eq!(kept(&o), before, "the client and its change list");
    drop(plan);
    assert!(save(&o.state, o.id, &seen, AT).unwrap().saved);
}

/// A rebuild asked for while a save of the client applies is refused: nothing is written into its folder, and the save
/// ends well. Once it ended, the rebuild starts.
#[test]
fn a_rebuild_while_the_client_is_saved_is_refused_and_writes_nothing() {
    let o = Opened::new(false);
    replace(&o.state, o.id, &o.seen(), 2, &o.file("b.dds", b"NEW B")).unwrap();
    let out = tempfile::tempdir().unwrap();
    let tried: Rc<RefCell<Option<String>>> = Rc::default();
    let (seen_by, into) = (Rc::clone(&tried), out.path().to_path_buf());
    AFTER_APPLY.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move |state, id| {
            *seen_by.borrow_mut() = Some(match rebuild(state, id, &into) {
                Ok(_) => "the rebuild started beside the save".to_owned(),
                Err(e) => e.message,
            });
            false
        }));
    });
    let saved = save(&o.state, o.id, &o.seen(), AT);
    AFTER_APPLY.with(|hook| *hook.borrow_mut() = None);
    assert!(saved.unwrap().saved);
    let refused = tried.borrow().clone().expect("the save applied");
    assert!(refused.contains("being saved"), "{refused}");
    assert!(refused.contains("Nothing was written"), "{refused}");
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
    assert!(rebuild(&o.state, o.id, out.path()).is_ok());
}

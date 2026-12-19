//! The orders and search texts views keep ([`super::view_cache`]): several orders at once, a longer word filtered within
//! the last result, and search texts that follow an edit (built again for the changed row only) and a label change.

#![allow(clippy::unwrap_used)]

use super::ROWS_LABELLED;
use super::tests::{document, path, session};
use super::{LabelSource, Session};
use crate::tables::labels::{Label, Target};

/// Names every quest `<prefix><id>`; `key` says which names they are.
struct Named(u64, &'static str);

impl LabelSource for Named {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        (target == Target::Quest).then(|| Label {
            name: format!("{}{key}", self.1),
            server: None,
            note: None,
        })
    }

    fn cache_key(&self) -> Option<u64> {
        Some(self.0)
    }
}

/// The document rows the quests' view shows.
fn rows(s: &Session, filter: &str, sort: &[(&str, bool)], labels: &dyn LabelSource) -> Vec<usize> {
    let view = s.view_sorted(&path(&["quests"]), 0, 100, filter, sort, Some(labels));
    view.unwrap().rows.iter().map(|r| r.index).collect()
}

fn labelled() -> usize {
    ROWS_LABELLED.with(std::cell::Cell::get)
}

#[test]
fn the_grids_order_outlives_a_find_and_other_sorts() {
    let s = session(document());
    let names = Named(1, "Q");
    let grid = rows(&s, "mission", &[("name", true)], &names);
    assert_eq!(grid, [2, 1, 0]);
    rows(&s, "third", &[], &names);
    rows(&s, "", &[("id", false)], &names);
    assert_eq!(s.order_builds(), 3);
    assert_eq!(rows(&s, "mission", &[("name", true)], &names), grid);
    assert_eq!(s.order_builds(), 3, "the grid's order was built again");
    // Eight orders are kept: the ninth view's pushes out the one used longest ago.
    for k in 0..8 {
        rows(
            &s,
            "",
            &[("id", k % 2 == 0), ("name", k < 4), ("#", k % 4 < 2)],
            &names,
        );
    }
    rows(&s, "mission", &[("name", true)], &names);
    assert_eq!(s.order_builds(), 12);
}

#[test]
fn a_longer_word_is_looked_for_in_the_rows_the_shorter_found() {
    let s = session(document());
    let names = Named(1, "Q");
    let sort = [("name", true)];
    let fresh = |filter: &str| rows(&session(document()), filter, &sort, &names);
    for filter in ["i", "ir", "iss", "mission", "first", "d mission", "zed"] {
        assert_eq!(rows(&s, filter, &sort, &names), fresh(filter), "{filter}");
    }
    // Not within: another word, and a word that is no longer the one before.
    assert_eq!(rows(&s, "second", &sort, &names), fresh("second"));
    assert_eq!(rows(&s, "th", &sort, &names), fresh("th"));
    assert_eq!(rows(&s, "i, third", &sort, &names), fresh("i, third"));
}

#[test]
fn an_edit_builds_the_search_text_of_its_row_alone() {
    let mut s = session(document());
    let names = Named(1, "Q");
    assert!(rows(&s, "zed", &[], &names).is_empty());
    s.set(&path(&["quests", "1", "name"]), "Zed").unwrap();
    let before = labelled();
    // No row holds the word: only the edited row's text is built again (no page rows are labelled).
    assert!(rows(&s, "nobody", &[], &names).is_empty());
    assert_eq!(labelled() - before, 1);
    assert_eq!(rows(&s, "zed", &[], &names), [1]);
    assert!(rows(&s, "second", &[], &names).is_empty());
    s.undo().unwrap();
    assert!(rows(&s, "zed", &[], &names).is_empty());
    assert_eq!(rows(&s, "second", &[], &names), [1]);
}

#[test]
fn other_names_build_the_search_texts_again() {
    let s = session(document());
    // Quest 2's previous quest is 9999, named after the label source.
    assert_eq!(rows(&s, "alpha9999", &[], &Named(1, "Alpha")), [1]);
    assert!(rows(&s, "beta9999", &[], &Named(1, "Alpha")).is_empty());
    assert_eq!(rows(&s, "beta9999", &[], &Named(2, "Beta")), [1]);
    assert!(rows(&s, "alpha9999", &[], &Named(2, "Beta")).is_empty());
}

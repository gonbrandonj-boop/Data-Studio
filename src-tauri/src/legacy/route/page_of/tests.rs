//! Which page a table takes ([`super`]): the order of who decides, by itself, without a client.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use super::*;

fn page(label: &str) -> CodePage {
    CodePage::from_label(label).unwrap()
}

fn stored(label: &str, texts: &[&str]) -> BTreeSet<Vec<u8>> {
    (texts.iter())
        .map(|t| page(label).encode_exact(t).unwrap())
        .collect()
}

const CHINESE: [&str; 8] = [
    "全能恢复药水",
    "骑士之剑",
    "守护者的铠甲",
    "精钢长戟",
    "使用后三十分钟内提高移动速度，死亡后效果消失。",
    "仓库扩展卷轴",
    "小型复活符石",
    "刺客匕首",
];

fn now(label: &str, from: PageFrom) -> PageNow {
    PageNow {
        page: page(label),
        from,
    }
}

#[test]
fn a_tables_own_texts_tell_its_page_when_nobody_chose_one() {
    let texts = stored("GBK", &CHINESE);
    for from in [PageFrom::Default, PageFrom::ClientTexts] {
        let (found, told) = of_texts(now("windows-1252", from), Some(&texts));
        assert_eq!(
            (found.label(), told.from, told.unsure),
            ("GBK", PageFrom::Texts, false)
        );
    }
}

#[test]
fn a_page_that_was_chosen_is_never_replaced_by_what_the_texts_say() {
    let texts = stored("GBK", &CHINESE);
    for from in [PageFrom::Table, PageFrom::Client, PageFrom::Project] {
        let (found, told) = of_texts(now("windows-1251", from), Some(&texts));
        assert_eq!(
            (found.label(), told.from, told.unsure),
            ("windows-1251", from, false)
        );
    }
}

#[test]
fn texts_that_settle_nothing_leave_the_page_and_say_when_they_may_be_shown_wrong() {
    // Two Chinese texts are too few to settle: the page stays, and the table says its texts may be shown wrong.
    let few = stored("GBK", &CHINESE[..2]);
    let (found, told) = of_texts(now("windows-1252", PageFrom::Default), Some(&few));
    assert_eq!(
        (found.label(), told.from, told.unsure),
        ("windows-1252", PageFrom::Default, true)
    );
    // In the page its client's large tables settled, they are shown right.
    let (found, told) = of_texts(now("GBK", PageFrom::ClientTexts), Some(&few));
    assert_eq!(
        (found.label(), told.from, told.unsure),
        ("GBK", PageFrom::ClientTexts, false)
    );
    // Plain texts, and a table without text, say nothing and are never unsure.
    let plain: BTreeSet<Vec<u8>> = BTreeSet::new();
    for texts in [Some(&plain), None] {
        let (found, told) = of_texts(now("windows-1252", PageFrom::Default), texts);
        assert_eq!(
            (found.label(), told.from, told.unsure),
            ("windows-1252", PageFrom::Default, false)
        );
    }
}

#[test]
fn a_client_that_is_not_open_has_no_page_of_its_own() {
    let state = AppState::default();
    let found = of_client(&state, 7);
    assert_eq!(
        (found.page.label(), found.from),
        ("windows-1252", PageFrom::Default)
    );
    assert!(choose(&state, 7, Some("GBK")).is_err());
}

/// Texts two pages read as two languages (Hungarian's ő is Portuguese's õ in Windows-1252) settle nothing: the table
/// keeps its page and says its texts may be shown wrong, though they read in it.
#[test]
fn texts_with_two_answers_are_said_to_be_unsure_in_the_page_they_have() {
    let texts = stored("windows-1250", &["erő", "bőr", "tőr", "őr", "kő", "nő"]);
    let advice = page_fit::advise(texts.iter().map(Vec::as_slice));
    assert!(advice.fits.len() > 1, "{:?}", advice.fits);
    assert_eq!(advice.settled(), None);
    let (found, told) = of_texts(now("windows-1252", PageFrom::Default), Some(&texts));
    assert_eq!(
        (found.label(), told.from, told.unsure),
        ("windows-1252", PageFrom::Default, true)
    );
    // Told by the client's large tables, the page is the answer that was meant.
    let (_, told) = of_texts(now("windows-1250", PageFrom::ClientTexts), Some(&texts));
    assert!(!told.unsure);
}

/// Signs every Western page has in one place ("™") tell no language: they settle nothing, in a table by itself and
/// among the tables a client's page is told from.
#[test]
fn signs_alone_settle_no_page() {
    let texts: BTreeSet<Vec<u8>> = (1..=6)
        .map(|n| [format!("Potion {n}").as_bytes(), &[0x99][..]].concat())
        .collect();
    let advice = page_fit::advise(texts.iter().map(Vec::as_slice));
    assert_eq!(advice.settled(), None, "{:?}", advice.fits);
    let (found, told) = of_texts(now("GBK", PageFrom::ClientTexts), Some(&texts));
    assert_eq!((found.label(), told.from), ("GBK", PageFrom::ClientTexts));
    assert!(told.unsure, "they do not read in the client's page");
}

/// A small table of a client whose large tables told a page: texts that mostly read in it but with several that do
/// not (more than a few of a large table) are said to be unsure, though the page is their one answer.
#[test]
fn texts_that_partly_do_not_read_in_the_clients_page_are_said_to_be_unsure() {
    let mut texts = stored("GBK", &CHINESE);
    let whole = of_texts(now("GBK", PageFrom::ClientTexts), Some(&texts)).1;
    assert!(!whole.unsure);
    // A lead byte with nothing a second byte may be behind it: text in no page of two bytes.
    texts.extend((0..3u8).map(|n| vec![b'A' + n, 0x81, 0x20, 0xFE, 0x7F]));
    let advice = page_fit::advise(texts.iter().map(Vec::as_slice));
    let fit = advice.fits.iter().find(|f| f.pages.contains(&page("GBK")));
    let (found, told) = of_texts(now("GBK", PageFrom::ClientTexts), Some(&texts));
    assert_eq!(found.label(), "GBK");
    assert!(told.unsure, "{:?}", fit.map(|f| f.unread));
}

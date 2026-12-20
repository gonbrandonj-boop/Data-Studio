//! Episode 8's BinarySData items on the real Episode 8 sample (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for with
//! `--ignored`; unset, it fails), read only from its data.sah/data.saf into memory: DBItemData
//! with its USA texts as 134 against the client's own legacy Item.SData, and the 134 written over the seven files again.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use super::change;
use crate::sdata::episode_db::LANGUAGES;
use crate::sdata::episode_item::differing;
use crate::sdata::item::ItemFile;
use crate::sdata::tests::real_files;
use crate::sdata::{Kind, envelope};

fn ep8(suffix: &str) -> Option<Vec<u8>> {
    let files = real_files(suffix.to_ascii_lowercase().as_bytes())?;
    Some(files.into_iter().find(|(c, _)| *c == "EP8").unwrap().1)
}

/// DBItemData and its six text files, named as the change wants them.
fn binary_sdata() -> Option<Vec<(String, Vec<u8>)>> {
    let mut files = vec![(
        "DBItemData.SData".to_owned(),
        ep8("\\binarysdata\\dbitemdata.sdata")?,
    )];
    for lang in LANGUAGES {
        let name = format!("DBItemText_{lang}.SData");
        files.push((name.clone(), ep8(&format!("\\binarysdata\\{name}"))?));
    }
    Some(files)
}

fn usa(files: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    vec![files[0].clone(), files[6].clone()]
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_db_items_are_its_legacy_item_sdata_where_both_have_the_item() {
    let (Some(files), Some(legacy)) = (binary_sdata(), ep8("\\item\\item.sdata")) else {
        return;
    };
    let made = change(Kind::Item, &usa(&files), "ep6", Some(false), &[]).unwrap();
    for lost in &made.lost {
        eprintln!("DB -> 134, not kept: {}", lost.line());
    }
    let db = ItemFile::parse(&made.outputs[0].bytes).unwrap();
    let legacy = ItemFile::parse(&envelope::open(&legacy).unwrap()).unwrap();
    let theirs: BTreeMap<u16, _> = legacy.keyed().collect();
    for (i, lang) in LANGUAGES.iter().enumerate() {
        let source = [files[0].clone(), files[i + 1].clone()];
        let named = change(Kind::Item, &source, "ep6", Some(false), &[]).unwrap();
        let named = ItemFile::parse(&named.outputs[0].bytes).unwrap();
        let same = named
            .keyed()
            .filter(|(k, it)| theirs.get(k).is_some_and(|o| o.texts[0] == it.texts[0]))
            .count();
        eprintln!("{lang} names the same as Item.SData's: {same}");
    }
    let (mut shared, mut same, mut named) = (0, 0, 0);
    let mut pairs = Vec::new();
    for (key, item) in db.keyed() {
        let Some(old) = theirs.get(&key) else {
            continue;
        };
        shared += 1;
        same += usize::from(item.fixed == old.fixed);
        named += usize::from(item.texts[0] == old.texts[0]);
        pairs.push((
            format!("{}:{}", key >> 8, key & 0xFF),
            old.fixed.clone(),
            item.fixed.clone(),
        ));
    }
    let other = differing(pairs);
    eprintln!(
        "DBItemData {} items, Item.SData {} items, {shared} in both: {same} with the same 134 bytes, {named} with the same name",
        db.keyed().count(),
        theirs.len()
    );
    for field in &other {
        eprintln!("other in DBItemData than in Item.SData: {}", field.line());
    }
    assert_eq!(shared, 24_990);
    assert_eq!(same, 20_218, "the shared items with the same 134 bytes");
    assert_eq!(
        shared - same,
        other_items(&other),
        "every item that differs is listed with its field"
    );
}

/// How many items `other` names, each once.
fn other_items(other: &[super::Lost]) -> usize {
    let mut rows: Vec<&String> = other.iter().flat_map(|l| &l.rows).collect();
    rows.sort();
    rows.dedup();
    rows.len()
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_db_items_as_134_and_back_are_its_files_byte_for_byte() {
    let Some(files) = binary_sdata() else {
        return;
    };
    let wide = change(Kind::Item, &usa(&files), "ep6", Some(false), &[]).unwrap();
    let source = [("Item.SData".to_owned(), wide.outputs[0].bytes.clone())];
    let back = change(Kind::Item, &source, "ep8-db", None, &files).unwrap();
    assert!(back.lost.is_empty(), "{:?}", back.lost);
    let back: Vec<(String, Vec<u8>)> = back
        .outputs
        .into_iter()
        .map(|o| (o.name, o.bytes))
        .collect();
    assert!(back == files, "DBItemData and its six texts, byte for byte");
    eprintln!("DBItemData + 6 texts -> 134 -> DBItemData + 6 texts: byte for byte");
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_legacy_item_sdata_over_its_db_files_keeps_their_texts_and_row_counts() {
    let (Some(files), Some(legacy)) = (binary_sdata(), ep8("\\item\\item.sdata")) else {
        return;
    };
    let source = [("Item.SData".to_owned(), legacy)];
    let made = change(Kind::Item, &source, "ep8-db", None, &files).unwrap();
    for lost in &made.lost {
        eprintln!("134 -> DB, not kept: {}", lost.line());
    }
    for line in &made.filled {
        eprintln!("134 -> DB, filled in: {line}");
    }
    assert_eq!(made.outputs.len(), 7);
    let again = |o: &crate::sdata::Output| (o.name.clone(), o.bytes.clone());
    let texts: Vec<_> = made.outputs[1..].iter().map(again).collect();
    for (i, lang) in LANGUAGES.iter().enumerate() {
        assert_eq!(texts[i].0, format!("DBItemText_{lang}.SData"));
    }
    // Read again as 134 with the USA texts: the legacy file's items, but what is listed.
    let usa = [again(&made.outputs[0]), again(&made.outputs[6])];
    let wide = change(Kind::Item, &usa, "ep6", Some(false), &[]).unwrap();
    assert_eq!(
        ItemFile::parse(&wide.outputs[0].bytes)
            .unwrap()
            .keyed()
            .count(),
        24_990
    );
}

//! Small-table formats on the sample clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for with
//! `--ignored`; unset, they fail), read only from their data.sah/data.saf into memory: every small table of each
//! client into each other client that has it and back, byte for byte; PriestTalk.SData the same in all four; Cash,
//! SetItem, DualLayerClothes and KillStatus to and from Episode 8's BinarySData over its own files.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use crate::sdata::cash::CashFile;
use crate::sdata::ep8::{Db, Held, texts_of};
use crate::sdata::ep8_tables::{clothes, products, sets};
use crate::sdata::episode::{base_of, change, sealed, targets};
use crate::sdata::fields::cut;
use crate::sdata::set_item::SetItemFile;
use crate::sdata::{Kind, envelope, plain};

type Entry = (&'static str, String, Vec<u8>);
/// A file's texts, by id.
type ById = HashMap<u32, Vec<Vec<u8>>>;

/// Every file of each client whose path (lower case, from its first folder: `\npc\guildhouse.sdata`) ends in `suffix`;
/// `None` when the samples are not set.
fn entries(suffix: &str) -> Option<Vec<Entry>> {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let mut out = Vec::new();
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let dir = samples.join(client);
        let index = crate::sah::Sah::read(&dir.join("data.sah")).unwrap();
        let saf = crate::sah::Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            let path = String::from_utf8_lossy(&[b"\\", &path[..]].concat()).to_ascii_lowercase();
            if path.ends_with(suffix) {
                out.push((client, path, saf.read(entry.offset, entry.size).unwrap()));
            }
        }
    }
    Some(out)
}

const LEGACY: [(Kind, &str); 6] = [
    (Kind::Cash, "\\cash.sdata"),
    (Kind::KillStatus, "\\killstatus.sdata"),
    (Kind::GuildHouse, "\\guildhouse.sdata"),
    (Kind::SetItem, "\\setitem.sdata"),
    (Kind::DualLayerClothes, "\\duallayerclothes.sdata"),
    (Kind::PriestTalk, "\\priesttalk.sdata"),
];

/// The target id of a client's file: Episode 8's BinarySData KillStatus.SData is `ep8-db`.
fn own_target(client: &str, path: &str) -> String {
    match path.contains("\\binarysdata\\") {
        true => "ep8-db".to_owned(),
        false => client.to_ascii_lowercase(),
    }
}

/// Episode 8's BinarySData files `names`, by their own names, from the sample.
fn ep8_files(names: &[String]) -> Vec<(String, Vec<u8>)> {
    let all = entries("").unwrap();
    let find = |name: &String| {
        let suffix = format!("\\binarysdata\\{}", name.to_ascii_lowercase());
        let found = all
            .iter()
            .find(|(c, p, _)| *c == "EP8" && p.ends_with(&suffix));
        (name.clone(), found.unwrap().2.clone())
    };
    names.iter().map(find).collect()
}

/// The column names of an Episode 8 table (a 0x80-byte head, a count, each name's UTF-16 units).
fn columns(body: &[u8]) -> Vec<String> {
    let count = u32::from_le_bytes(body[0x80..0x84].try_into().unwrap()) as usize;
    let mut at = 0x84;
    (0..count)
        .map(|_| {
            let units = body[at] as usize;
            let name = body[at + 1..at + 1 + 2 * units]
                .chunks(2)
                .map(|u| u16::from_le_bytes([u[0], u[1]]));
            at += 1 + 2 * units;
            String::from_utf16_lossy(&name.collect::<Vec<u16>>())
        })
        .collect()
}

/// Where each client keeps its small tables, in which envelope, and Episode 8's BinarySData columns.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn step_0_the_small_tables_of_each_client() {
    if entries("\\cash.sdata").is_none() {
        return;
    }
    for (kind, suffix) in LEGACY {
        for (client, path, bytes) in entries(suffix).unwrap() {
            let body = plain(kind, &bytes).unwrap();
            let read = super::read(kind, &body).unwrap();
            eprintln!(
                "{client} {path}: {} bytes, enveloped {}, {} bytes after what the client reads",
                bytes.len(),
                envelope::is_enveloped(&bytes),
                body.len() - read
            );
            let own = targets(kind)
                .iter()
                .find(|t| t.id == own_target(client, &path))
                .unwrap();
            let own = sealed(own.episode, own.file) && kind != Kind::GuildHouse;
            assert_eq!(
                envelope::is_enveloped(&bytes),
                own,
                "{client} {path}: as the envelope table has it"
            );
        }
    }
    for (client, _, bytes) in entries("\\cash.sdata").unwrap() {
        let file = CashFile::parse(&plain(Kind::Cash, &bytes).unwrap()).unwrap();
        let two = file
            .products
            .iter()
            .flat_map(|p| &p.texts)
            .filter(|t| t.ends_with(&[0, 0]));
        eprintln!(
            "{client} Cash.SData: {} products, {} of their texts end in two NULs",
            file.products.len(),
            two.count()
        );
    }
    for (spec, data) in [
        (products as fn() -> _, "DBItemSellData.SData"),
        (sets, "DBSetItemData.SData"),
        (clothes, "DBDualLayerClothesData.SData"),
    ] {
        let files = ep8_files(&[data.to_owned()]);
        let held = [Held::read(data.to_owned(), &files[0].1)];
        let db = Db::open(spec(), &held).unwrap();
        let cut: Vec<_> = db
            .cut_cells()
            .into_iter()
            .map(|c| (c.0, c.2.len()))
            .collect();
        let named = columns(&held[0].body);
        eprintln!(
            "{data}: {} rows, {} columns {named:?}; no legacy field reads {:?}; too large {cut:?}",
            db.records().unwrap().len(),
            named.len(),
            db.unread_columns(),
        );
    }
}

/// Every small table of each client into each other client that has it, and back: byte for byte.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_small_table_goes_to_each_client_that_has_it_and_back_byte_for_byte() {
    if entries("\\cash.sdata").is_none() {
        return;
    }
    for (kind, suffix) in LEGACY {
        let (mut changes, mut refused) = (0, 0);
        for (client, path, bytes) in entries(suffix).unwrap() {
            let source = [(kind.file_name().to_owned(), bytes.clone())];
            let own = own_target(client, &path);
            for target in targets(kind)
                .iter()
                .filter(|t| t.id != own && base_of(kind, t.id).is_empty())
            {
                let made = match change(kind, &source, target.id, None, &[]) {
                    Ok(made) => made,
                    Err(e) if e.to_string().contains("client has no") => {
                        refused += 1;
                        continue;
                    }
                    Err(e) => panic!("{client} {path} -> {}: {e}", target.id),
                };
                assert!(
                    made.same && made.lost.is_empty(),
                    "{client} {path} -> {}",
                    target.id
                );
                assert_eq!(
                    plain(kind, &made.outputs[0].bytes).unwrap(),
                    plain(kind, &bytes).unwrap()
                );
                let again = [(target.file.to_owned(), made.outputs[0].bytes.clone())];
                let back = change(kind, &again, &own, None, &[]).unwrap();
                assert_eq!(
                    back.outputs[0].bytes, bytes,
                    "{client} {path} -> {} -> back",
                    target.id
                );
                changes += 1;
            }
        }
        eprintln!(
            "{}: {changes} changes into another client and back, all byte for byte; {refused} refused in words",
            kind.file_name()
        );
        assert!(changes > 0);
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn priest_talk_is_the_same_file_in_all_four_clients() {
    let Some(all) = entries("\\npc\\priesttalk.sdata") else {
        return;
    };
    let clients: Vec<&str> = all.iter().map(|e| e.0).collect();
    assert_eq!(clients, ["EP4", "EP5", "EP6", "EP8"]);
    assert!(
        all.iter().all(|e| e.2 == all[0].2),
        "PriestTalk.SData differs between the clients"
    );
    for target in targets(Kind::PriestTalk) {
        let source = [("PriestTalk.SData".to_owned(), all[0].2.clone())];
        let made = change(Kind::PriestTalk, &source, target.id, None, &[]).unwrap();
        assert_eq!(made.outputs[0].bytes, all[0].2, "{}", target.id);
    }
    eprintln!(
        "PriestTalk.SData: {} bytes, the same in EP4, EP5, EP6 and EP8, and in each target",
        all[0].2.len()
    );
}

/// The numbers of each record of a plain legacy body, by id.
fn numbers(kind: Kind, body: &[u8]) -> Vec<(u32, Vec<u8>)> {
    match kind {
        Kind::Cash => {
            let file = CashFile::parse(body).unwrap();
            let id = |h: &[u8]| u32::from_le_bytes(h[..4].try_into().unwrap());
            file.products
                .iter()
                .map(|p| (id(&p.head), p.head.to_vec()))
                .collect()
        }
        Kind::SetItem => {
            let file = SetItemFile::parse(body).unwrap();
            let words = |s: &crate::sdata::set_item::SetRecord| {
                s.members
                    .iter()
                    .flatten()
                    .flat_map(|w| w.to_le_bytes())
                    .collect()
            };
            file.sets
                .iter()
                .map(|s| (u32::from(s.id), words(s)))
                .collect()
        }
        _ => {
            let length = super::read(kind, body).unwrap();
            let record = |r: &[u8]| (u32::from(u16::from_le_bytes([r[0], r[1]])), r.to_vec());
            body[4..length].chunks(14).map(record).collect()
        }
    }
}

/// The texts of each record of a plain legacy body as stored, by id (none for DualLayerClothes).
fn texts(kind: Kind, body: &[u8]) -> Vec<(u32, Vec<Vec<u8>>)> {
    match kind {
        Kind::Cash => CashFile::parse(body)
            .unwrap()
            .products
            .iter()
            .map(|p| {
                (
                    u32::from_le_bytes(p.head[..4].try_into().unwrap()),
                    p.texts.to_vec(),
                )
            })
            .collect(),
        Kind::SetItem => SetItemFile::parse(body)
            .unwrap()
            .sets
            .iter()
            .map(|s| {
                (
                    u32::from(s.id),
                    [&[s.name.clone()][..], &s.bonuses].concat(),
                )
            })
            .collect(),
        _ => numbers(kind, body)
            .into_iter()
            .map(|(k, _)| (k, Vec::new()))
            .collect(),
    }
}

/// Each language's text rows of Episode 8's files `base` (without the product code), by id, in `base`'s order.
fn text_rows(kind: Kind, base: &[(String, Vec<u8>)]) -> Vec<(String, ById)> {
    let spec = if kind == Kind::Cash {
        products()
    } else {
        sets()
    };
    let rows = |(name, bytes): &(String, Vec<u8>)| {
        let rows = texts_of(&Held::read(name.clone(), bytes), &spec).unwrap();
        (
            name.clone(),
            rows.into_iter().map(|(k, t)| (k[0] as u32, t)).collect(),
        )
    };
    base.iter()
        .filter(|(n, _)| n.contains("Text"))
        .map(rows)
        .collect()
}

/// The texts the legacy `body` reads back with from Episode 8's files written over `base` in USA, as the client reads
/// them: a row of the files keeps its own, and its gap where another language has it; the product code and any other
/// row are the table's.
fn texts_back(
    kind: Kind,
    body: &[u8],
    base: &[(String, Vec<u8>)],
    data: &[u32],
) -> Vec<(u32, Vec<Vec<u8>>)> {
    let rows = text_rows(kind, base);
    // DualLayerClothes has no text files, and its records no texts.
    let Some((_, usa)) = rows.iter().find(|(n, _)| n.contains("_USA")) else {
        return texts(kind, body);
    };
    let row = |(k, mine): (u32, Vec<Vec<u8>>)| {
        let own = usa.get(&k);
        let gap = data.contains(&k) && rows.iter().any(|(_, r)| r.contains_key(&k));
        let mut others = 0;
        let mut text = |(at, m): (usize, &Vec<u8>)| {
            if kind == Kind::Cash && at == 1 {
                return cut(m).to_vec();
            }
            others += 1;
            match own {
                Some(own) => cut(&own[others - 1]).to_vec(),
                None if gap => Vec::new(),
                None => cut(m).to_vec(),
            }
        };
        let texts = mine.iter().enumerate().map(&mut text).collect();
        (k, texts)
    };
    texts(kind, body).into_iter().map(row).collect()
}

/// How the records of a legacy body stand to the rows of Episode 8's files (as the legacy body made of them).
fn agreement(kind: Kind, legacy: &[u8], from_db: &[u8]) -> String {
    let (ours, theirs) = (numbers(kind, legacy), numbers(kind, from_db));
    let db: HashMap<u32, &Vec<u8>> = theirs.iter().map(|(k, v)| (*k, v)).collect();
    let both = ours.iter().filter(|(k, _)| db.contains_key(k)).count();
    let same = ours.iter().filter(|(k, v)| db.get(k) == Some(&v)).count();
    format!(
        "{} legacy records, {} rows in Episode 8's files; {both} ids in both, {same} of them with the same numbers",
        ours.len(),
        theirs.len()
    )
}

/// Cash, SetItem and DualLayerClothes to and from Episode 8's BinarySData over its own files; KillStatus as its legacy
/// file there.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_small_tables_go_to_and_from_episode_8s_binarysdata_over_its_own_files() {
    if entries("\\cash.sdata").is_none() {
        return;
    }
    for (kind, suffix) in [
        (Kind::Cash, "\\cash.sdata"),
        (Kind::SetItem, "\\setitem.sdata"),
        (Kind::DualLayerClothes, "\\duallayerclothes.sdata"),
    ] {
        let names = base_of(kind, "ep8-db");
        let base = ep8_files(&names);
        // The data file with its USA texts, as a table opened from the disk is.
        let usa = |files: &[(String, Vec<u8>)]| -> Vec<(String, Vec<u8>)> {
            let keep = |n: &str| !n.contains("Text") || n.contains("_USA");
            files.iter().filter(|(n, _)| keep(n)).cloned().collect()
        };
        let legacy = change(kind, &usa(&base), "ep8", None, &[]).unwrap();
        let lines: Vec<String> = legacy.lost.iter().map(|l| l.line()).collect();
        eprintln!(
            "{names:?} -> {}:\n  not kept {lines:?}\n  filled {:?}",
            kind.file_name(),
            legacy.filled
        );
        let again = [(kind.file_name().to_owned(), legacy.outputs[0].bytes.clone())];
        let made = change(kind, &again, "ep8-db", None, &base).unwrap();
        assert!(made.lost.is_empty(), "{:?}", made.lost);
        let made: Vec<(String, Vec<u8>)> = made
            .outputs
            .into_iter()
            .map(|o| (o.name, o.bytes))
            .collect();
        assert_eq!(
            made,
            base,
            "{}: DB -> legacy -> DB byte for byte",
            kind.file_name()
        );
        eprintln!(
            "  Episode 8's {} files -> legacy -> back: byte for byte",
            base.len()
        );

        let from_db = plain(kind, &legacy.outputs[0].bytes).unwrap();
        for (client, path, bytes) in entries(suffix).unwrap() {
            let source = [(kind.file_name().to_owned(), bytes.clone())];
            let body = plain(kind, &bytes).unwrap();
            eprintln!(
                "{client} {path} -> DB: {}",
                agreement(kind, &body, &from_db)
            );
            let made = match change(kind, &source, "ep8-db", None, &base) {
                Ok(made) => made,
                // Episode 8 keeps one text per goods_id: refused in words, nothing made, every such id counted (an id
                // of the files' text rows keeps their texts, so is none).
                Err(e) if e.to_string().contains("keeps one text for each") => {
                    let rows = text_rows(kind, &base);
                    let mut by_id: HashMap<u32, Vec<Vec<Vec<u8>>>> = HashMap::new();
                    for (k, t) in texts(kind, &body) {
                        by_id.entry(k).or_default().push(t);
                    }
                    let named = |t: &Vec<Vec<u8>>| [t[0].clone(), t[2].clone()];
                    let shared = by_id
                        .iter()
                        .filter(|(k, _)| rows.iter().all(|(_, r)| !r.contains_key(k)))
                        .filter(|(_, t)| t.iter().any(|x| named(x) != named(&t[0])))
                        .count();
                    assert!(
                        e.to_string()
                            .starts_with(&format!("{shared} unknown08 value")),
                        "{shared}: {e}"
                    );
                    eprintln!("  refused: {e}");
                    continue;
                }
                Err(e) => panic!("{client} {path}: {e}"),
            };
            let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
            eprintln!("  not kept {lines:?}\n  filled {:?}", made.filled);
            // Episode 8's files made, read again as the legacy file: the table's numbers, row for row.
            let outputs: Vec<(String, Vec<u8>)> = made
                .outputs
                .into_iter()
                .map(|o| (o.name, o.bytes))
                .collect();
            let back = change(kind, &usa(&outputs), "ep8", None, &[]).unwrap();
            let back = plain(kind, &back.outputs[0].bytes).unwrap();
            assert_eq!(
                numbers(kind, &back),
                numbers(kind, &body),
                "{client} {path}: read again"
            );
            let data: Vec<u32> = numbers(kind, &from_db)
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            let read: Vec<(u32, Vec<Vec<u8>>)> = texts(kind, &back)
                .into_iter()
                .map(|(k, t)| (k, t.iter().map(|x| cut(x).to_vec()).collect()))
                .collect();
            assert_eq!(
                read,
                texts_back(kind, &body, &base, &data),
                "{client} {path}: texts"
            );
            eprintln!(
                "  read again: every record's numbers as the legacy file has them, its USA texts the files' own or the table's"
            );
        }
    }
    let kill = entries("\\killstatus.sdata").unwrap();
    let ep8: Vec<&Entry> = kill.iter().filter(|e| e.0 == "EP8").collect();
    for (_, path, bytes) in &ep8 {
        let target = if path.contains("binarysdata") {
            "ep8"
        } else {
            "ep8-db"
        };
        let source = [("KillStatus.SData".to_owned(), bytes.clone())];
        let made = change(Kind::KillStatus, &source, target, None, &[]).unwrap();
        assert_eq!(&made.outputs[0].bytes, bytes, "{path} -> {target}");
    }
    let same = ep8.iter().all(|e| e.2 == ep8[0].2);
    eprintln!(
        "EP8 KillStatus.SData of Character and of BinarySData: each into the other as it is; the two are the same: {same}"
    );
}

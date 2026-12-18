//! What Episode 8's game leaves out of two of its own tables, said with the table's problems: products of its item mall
//! (`DBItemSellData`) whose number it never asks for, and blessing levels (`BinarySData\\KillStatus.SData`) after one
//! that ends its reading. Proven for ps0032 alone: Episodes 4, 5 and 6 read every record of KillStatus.SData (0x476518,
//! 0x47A040 and 0x4891D6), and their item mall is another file.

use std::collections::{BTreeMap, HashSet};

use super::rules::{RootRules, rules_for};
use super::session::{Session, free};
use super::text::{CodePage, show_codepage};
use super::{Issue, Step, TableDocument};
use crate::fb::Table;
use crate::sdata::Kind;
use crate::sdata::fields::{bytes_of, int_of, tables_of};
use crate::sdata::file::SDataFormat;

/// Shown above Episode 8's item mall.
const MALL_NOTE: &str = "The game shows the goods ids from 1 to the number of products, each once. After you remove a \
                         product, give the last one the number that became free, or it is not shown.";

/// The rules of an Episode 8 client's own file of `schema_id`: the table's, with what that game leaves out. `None` for a
/// table without such a check.
pub fn rules(schema_id: &[u8; 4]) -> Option<&'static RootRules> {
    static FORMS: std::sync::LazyLock<Vec<RootRules>> = std::sync::LazyLock::new(|| {
        let mall = rules_for(b"CASH").map(|base| RootRules {
            semantic: Some(products),
            // Made once and kept, like the rules beside them.
            notes: [&[MALL_NOTE], base.notes].concat().leak(),
            ..*base
        });
        let levels = rules_for(b"KILL").map(|base| RootRules {
            semantic: Some(levels),
            ..*base
        });
        let transforms = [b"TRMD", b"TRWP"]
            .into_iter()
            .filter_map(|id| rules_for(id).and_then(super::ep8_sigils::transform_form));
        mall.into_iter().chain(levels).chain(transforms).collect()
    });
    FORMS.iter().find(|r| r.schema_id.as_bytes() == schema_id)
}

/// Gives `session` the rules of the old client's file `path` it was read from: Episode 4's and 5's own form
/// ([`SDataFormat::old_rules`]), else Episode 8's own item mall and blessing table ([`rules`]). `sdata` is `None` for
/// one of Episode 8's `DB*` files. The blessing table is that episode's in `BinarySData` alone, where its game looks
/// first (ps0032 0x4C4535).
pub fn of_file(session: &mut Session, sdata: Option<SDataFormat>, path: &str) {
    let ep8 = match sdata {
        None => true,
        Some(f) => {
            let folder = path.rsplit(['/', '\\']).nth(1);
            f.kind == Kind::KillStatus
                && folder.is_some_and(|name| name.eq_ignore_ascii_case("BinarySData"))
        }
    };
    let old = sdata.and_then(|f| f.old_rules(&session.doc));
    let own = old.or_else(|| rules(&session.doc.schema_id).filter(|_| ep8));
    session.rules = own.or(session.rules);
}

fn row_path(list: &str, row: usize) -> Vec<Step> {
    vec![Step::Field(list.to_owned()), Step::Index(row)]
}

fn warning(message: String, path: Vec<Step>) -> Issue {
    Issue {
        severity: "warning",
        message,
        path,
    }
}

/// The products the item mall does not show. It asks for the goods ids 1 to the number of products (ps0032 0x589DC7,
/// 0x4282C9) and keeps the last of two with one id (0x427610).
fn products(doc: &TableDocument, _: Option<&str>) -> Vec<Issue> {
    let schema = &doc.schema;
    let Ok(rows) = tables_of(schema, &doc.root, "products") else {
        return Vec::new();
    };
    let count = rows.len() as u64;
    let ids: Vec<u64> = (rows.iter())
        .map(|row| int_of(schema, row, "unknown08").unwrap_or_default())
        .collect();
    let last: BTreeMap<u64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let free: Vec<String> = (1..=count)
        .filter(|id| !last.contains_key(id))
        .take(5)
        .map(|id| id.to_string())
        .collect();
    let free = free.join(", ");
    let name = |row: usize| {
        let code = bytes_of(schema, &rows[row], "code").unwrap_or_default();
        format!("{} (row {row})", show_codepage(&code, CodePage::default()))
    };
    let mut out = Vec::new();
    for (row, &id) in ids.iter().enumerate() {
        let why = match last[&id] {
            _ if id == 0 || id > count => {
                format!("the item mall has {count} products and shows only the ids 1 to {count}")
            }
            other if other != row => format!("{} has it too, and the last one counts", name(other)),
            _ => continue,
        };
        out.push(warning(
            format!(
                "Product {} has the goods id {id} and is not shown: {why}. Give it a free one: {free}",
                name(row)
            ),
            row_path("products", row),
        ));
    }
    out
}

/// The levels that need 0: the game stops at the first such record, for both sides (ps0032 0x47DDA1).
fn levels(doc: &TableDocument, _: Option<&str>) -> Vec<Issue> {
    let schema = &doc.schema;
    let lists = |row: &Table, list: &str| {
        tables_of(schema, row, list).map_or_else(|_| Vec::new(), <[Table]>::to_vec)
    };
    let mut out = Vec::new();
    for (side, country) in lists(&doc.root, "countries").iter().enumerate() {
        // Level 0 is in no file.
        for (slot, level) in lists(country, "levels").iter().enumerate().skip(1) {
            if int_of(schema, level, "bless_value").is_ok_and(|n| n == 0) {
                let name = ["Light", "Fury"].get(side).unwrap_or(&"Side 2");
                let path = [row_path("countries", side), row_path("levels", slot)].concat();
                out.push(warning(
                    format!(
                        "{name}, level {slot}: the blessing needed is 0, and the game stops reading there, so this level \
                         and later ones of both sides are lost. Give it the amount it needs"
                    ),
                    path,
                ));
            }
        }
    }
    out
}

/// The goods id of a new product of Episode 8's item mall beside `rows` others with the ids `taken`: one the game shows.
pub(super) fn goods_id(taken: &HashSet<u64>, rows: usize) -> Option<u64> {
    free(taken, 1, rows as u64 + 1)
}

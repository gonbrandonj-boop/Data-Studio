#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::sdata::ep8_file::Ep8Format;
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;

/// An Episode 8 data file: a zeroed 128-byte header, the column names, the rows.
fn file(columns: &[&str], rows: &[&[i64]]) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    out.extend((columns.len() as u32).to_le_bytes());
    for c in columns {
        out.push(c.len() as u8);
        out.extend(c.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((rows.len() as u32).to_le_bytes());
    for r in rows {
        out.extend(r.iter().flat_map(|v| v.to_le_bytes()));
    }
    out
}

fn doc(name: &str, bytes: &[u8]) -> TableDocument {
    let store = store().unwrap();
    let (format, _) = Ep8Format::of_name(name, CodePage::default()).unwrap();
    TableDocument::decode(&format.open(bytes, None, LAYOUT, &store).unwrap(), &store).unwrap()
}

/// Each issue as its row (from 0), its column and its words.
fn issues(rules: &RootRules, doc: &TableDocument) -> Vec<(usize, String, String)> {
    (rules.semantic.unwrap())(doc, None)
        .into_iter()
        .map(|i| {
            assert_eq!(i.severity, "error");
            let [Step::Field(_), Step::Index(row), Step::Field(column)] = &i.path[..] else {
                panic!("{:?}", i.path)
            };
            (*row, column.clone(), i.message)
        })
        .collect()
}

const SIGIL: [&str; 5] = ["sigil", "family", "familyname", "unique", "host"];
const EFFECT: [&str; 13] = [
    "id",
    "owner",
    "ownerid",
    "count",
    "cond",
    "condvalue",
    "condvalue2",
    "kind",
    "p1",
    "p2",
    "p3",
    "p4",
    "p5",
];

#[test]
fn a_sigil_the_game_refuses_is_named_with_its_words() {
    let rows: &[&[i64]] = &[
        &[1, 0, 0, 0, 1],
        &[2, 1, 7400, 1, 2],
        &[2, 0, 0, 0, 1],
        &[0, -1, 0, 2, 3],
    ];
    let found = issues(&SIGILS, &doc("DBSigilData.SData", &file(&SIGIL, rows)));
    let words: Vec<(usize, &str, &str)> = found
        .iter()
        .map(|(r, c, m)| (*r, c.as_str(), m.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            (2, "sigil", "row 3: sigil 2 repeated"),
            (3, "sigil", "row 4: bad values: the sigil is 1 to 255"),
            (3, "family", "row 4: bad values: the family is 0 or more"),
            (3, "unique", "row 4: bad values: unique is 0 or 1"),
            (
                3,
                "host",
                "row 4: host must be 1 (earring) or 2 (weapon skin)"
            ),
        ]
    );
}

#[test]
fn each_kind_of_sigil_effect_is_checked_as_the_game_does() {
    let ok: &[i64] = &[1, 1, 2, 0, 0, 0, 0, 1, 18, 5, 0, 0, 0];
    let bad = |id: i64, change: &[(usize, i64)]| -> Vec<i64> {
        let mut row = ok.to_vec();
        row[0] = id;
        for &(at, v) in change {
            row[at] = v;
        }
        row
    };
    let rows = [
        ok.to_vec(),
        bad(1, &[]),                       // id repeated
        bad(3, &[(1, 2), (2, 1), (3, 0)]), // a family needs a count
        bad(4, &[(4, 2), (5, 0)]),         // after-kill seconds
        bad(5, &[(8, 32)]),                // ability 32 is not a sigil's
        bad(
            6,
            &[(7, 3), (8, 3), (9, 155), (10, 1), (11, 0), (4, 5), (5, 50)],
        ), // a kill and the target's HP
        bad(
            7,
            &[(7, 5), (8, 713), (9, 30), (10, 1), (11, 1500), (12, -1)],
        ), // poison p3 and cooldown
        bad(8, &[(7, 9)]),
    ];
    let refs: Vec<&[i64]> = rows.iter().map(Vec::as_slice).collect();
    let found = issues(
        &SIGIL_EFFECTS,
        &doc("DBSigilEffectData.SData", &file(&EFFECT, &refs)),
    );
    let words: Vec<(usize, &str, &str)> = found
        .iter()
        .map(|(r, c, m)| (*r, c.as_str(), m.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            (1, "id", "row 2: id repeated"),
            (2, "count", "row 3: family count must be 1-18"),
            (
                3,
                "condvalue",
                "row 4: after-kill condition needs condvalue 1-3600 s"
            ),
            (4, "p1", "row 5: ability type not usable by a sigil"),
            (5, "cond", "row 6: a kill has no target HP"),
            (5, "p4", "row 6: proc chance must be 1-10000"),
            (
                6,
                "p3",
                "row 7: poison p3 must be 0 (the skill's keep time is the duration)"
            ),
            (
                7,
                "kind",
                "row 8: kind must be 1 (ability), 2 (property), 3 (proc), 4 (empowered hit), 5 (poison) or 6 (streak)"
            ),
            (6, "p5", "row 7: poison cooldown must be >= 0"),
        ]
    );
}

#[test]
fn a_weapon_skin_the_game_drops_is_named() {
    let columns = ["skin", "type", "weapon", "weapon1"];
    let rows: &[&[i64]] = &[&[1, 13, 152, 165], &[1, 13, 1, 1], &[0, 16, 70_000, 0]];
    let found = issues(
        &WEAPON_SKINS,
        &doc("DBWeaponSkinData.SData", &file(&columns, rows)),
    );
    let cells: Vec<(usize, &str)> = found.iter().map(|(r, c, _)| (*r, c.as_str())).collect();
    assert_eq!(
        cells,
        [(1, "type"), (2, "skin"), (2, "type"), (2, "weapon")]
    );
}

#[test]
fn episode_8_s_transform_tables_keep_the_last_row_of_an_id() {
    for (id, field) in [(b"TRMD", "id"), (b"TRWP", "type")] {
        let own = crate::tables::ep8_checks::rules(id).unwrap();
        assert_eq!(own.rows[0].identity, Identity::LastMatchId { field });
    }
}

#[test]
fn a_sigil_names_its_item_of_type_140() {
    use crate::tables::labels::{key_of, values_of};
    assert_eq!(key_of(Formula::TypeIdOf(140), &[7]), Some((140 << 8) | 7));
    assert_eq!(key_of(Formula::TypeIdOf(140), &[0]), None);
    assert_eq!(
        values_of(Formula::TypeIdOf(140), (141 << 8) | 7),
        None,
        "an item of another type is no sigil"
    );
}

/// The newer client's own files (`STUDIO_EP8_NEW`, a folder): none holds a row its game refuses.
#[test]
#[ignore = "needs the newer Episode 8 files"]
fn the_real_files_hold_nothing_the_game_refuses() {
    let dir = std::path::PathBuf::from(std::env::var_os("STUDIO_EP8_NEW").unwrap());
    for (name, rules) in [
        ("DBSigilData", &SIGILS),
        ("DBSigilEffectData", &SIGIL_EFFECTS),
        ("DBWeaponSkinData", &WEAPON_SKINS),
    ] {
        let d = doc(
            name,
            &std::fs::read(dir.join(format!("{name}.SData"))).unwrap(),
        );
        assert_eq!(issues(rules, &d), [], "{name}");
    }
}

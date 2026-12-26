//! The tables the coverage is taken of: each kind of table in every format that is one file, made from one made-up
//! table by the Format menu's own change ([`episode::change`]), and opened and saved the way the window does it.

use super::super::more_tables::{ep8, npc_quests};
use super::super::pages::files_of;
use super::super::*;
use crate::sdata::ep8::Spec;
use crate::sdata::ep8_file::Ep8Format;
use crate::sdata::ep8_tables;
use crate::sdata::episode;
use crate::sdata::monster_ex::{BODY, ExRecord, MonsterExFile};
use crate::sdata::priest_talk::{PriestTalkEntry, PriestTalkFile};

/// How a case's files are read and written.
pub(super) enum Io {
    /// One file, in the form it is found in ([`file::open`]).
    SData,
    /// Episode 8's data file, and its text file where it has one.
    Ep8(Ep8Format),
}

/// A table in one format.
pub(super) struct Case {
    /// The table's file name in the older clients.
    pub family: &'static str,
    pub format: String,
    pub names: Vec<String>,
    /// Where the first file is in its client: a table takes some rules by its folder.
    pub path: String,
    pub files: Vec<Vec<u8>>,
    pub io: Io,
    /// The bytes a number takes in the file when that is not its type's own (Episode 8's cells of 8 bytes).
    pub cell: Option<usize>,
}

impl Case {
    pub fn open(&self, files: &[Vec<u8>]) -> Result<Session> {
        let (store, page) = (layouts(), CodePage::default());
        let (table, form) = match &self.io {
            Io::SData => {
                let (table, form) = file::open(&self.names[0], &files[0], LAYOUT, &store, page)?;
                (table, Some(form))
            }
            Io::Ep8(format) => {
                let texts = files.get(1).map(Vec::as_slice);
                (format.open(&files[0], texts, LAYOUT, &store)?, None)
            }
        };
        let mut session = Session::open(&table, &store, page)?;
        // As the window opens a client's table (`session_of` in `src-tauri/src/legacy/route.rs`): an older form's file
        // takes that form's rules.
        crate::tables::ep8_checks::of_file(&mut session, form, &self.path);
        Ok(session)
    }

    /// The case's files with the session's values, as a save in the window makes them (`own_bytes` in
    /// `src-tauri/src/legacy/changes_table.rs`): the table checked and encoded, read again, and written in the form
    /// its file was read in.
    pub fn save(&self, session: &Session) -> Result<Vec<Vec<u8>>> {
        let (store, page) = (layouts(), CodePage::default());
        let doc = TableDocument::decode(&session.save_bytes(&store)?, &store)?;
        let (was, mut notes) = (&self.files, Vec::new());
        match &self.io {
            Io::SData => {
                let (_, format) = file::open(&self.names[0], &was[0], LAYOUT, &store, page)?;
                Ok(vec![format.write(&doc, &was[0], &store, &mut notes)?])
            }
            Io::Ep8(format) => {
                let texts = was.get(1).map(Vec::as_slice);
                let (data, texts) = format.write(&doc, &was[0], texts, &store, &mut notes)?;
                Ok(std::iter::once(data).chain(texts).collect())
            }
        }
    }

    /// Each file without its envelope: where a changed byte is can be told.
    pub fn bodies(&self, files: &[Vec<u8>]) -> Vec<Vec<u8>> {
        let plain = |(bytes, name): (&Vec<u8>, &String)| {
            file::unsealed_as(name, bytes).unwrap_or_else(|_| bytes.clone())
        };
        files.iter().zip(&self.names).map(plain).collect()
    }
}

const TEXTS: [&[u8]; 9] = [
    b"Sword", b"Shield", b"Potion", b"Helmet", b"Dagger", b"Scroll", b"Stone", b"Armor", b"Lance",
];

/// A monsterEx record whose every column has another value, with the nine drop places its reader asks for.
fn ex_record(id: u32, name: &[u8]) -> ExRecord {
    const PLACES_AT: usize = 110;
    let mut body: [u8; BODY] =
        std::array::from_fn(|i| (i as u8).wrapping_mul(7).wrapping_add(id as u8));
    body[PLACES_AT..PLACES_AT + 4].copy_from_slice(&9u32.to_le_bytes());
    ExRecord {
        id,
        name: [name, &[0]].concat(),
        body,
    }
}

/// The tables no other test file makes: a plain body of each, as its file stores it.
fn small() -> Vec<(&'static str, Vec<u8>)> {
    let mut kills = 2u32.to_le_bytes().to_vec();
    for country in [0, 1] {
        let mut record = [0u8; 25];
        (record[0], record[1], record[7], record[8]) = (country, 3, 4, 20);
        kills.extend_from_slice(&record);
    }
    let mut clothes = 2u32.to_le_bytes().to_vec();
    for row in [[1u16, 10, 11, 12, 13, 0, 14], [2, 20, 21, 22, 23, 0, 24]] {
        clothes.extend(row.iter().flat_map(|w| w.to_le_bytes()));
    }
    let talk = |value, light: &[u8], fury: &[u8]| PriestTalkEntry {
        value,
        light_text: light.to_vec(),
        fury_text: fury.to_vec(),
    };
    let priest = PriestTalkFile {
        sections: vec![vec![
            talk(1, b"Light\0", b"Fury\0"),
            talk(2, b"Dawn\0", b"Dusk\0"),
        ]],
    };
    let ex = MonsterExFile {
        monsters: vec![ex_record(1, b"Wolf"), ex_record(2, b"Bear")],
        colours: None,
    };
    vec![
        ("KillStatus.SData", kills),
        ("GuildHouse.SData", (0..=255u8).cycle().take(648).collect()),
        ("DualLayerClothes.SData", clothes),
        ("PriestTalk.SData", priest.write()),
        ("monsterEx.SData", ex.write()),
    ]
}

/// The made-up table of every kind, as its file of the older clients.
fn sources() -> Vec<(&'static str, Vec<u8>)> {
    let texts: Vec<Vec<u8>> = TEXTS.iter().map(|t| t.to_vec()).collect();
    let made = files_of(&texts).into_iter();
    let made = made.filter(|(name, _)| *name != "Item-old.SData");
    made.chain(small()).collect()
}

fn kind(name: &str, bytes: &[u8]) -> Kind {
    file::kind_of(name, bytes).unwrap_or_else(|| panic!("{name}: no kind"))
}

/// Every kind of table in each of its formats that is one file. With them, the formats that could not be made of the
/// made-up table and why (a client that has no such file).
pub(super) fn single_files() -> (Vec<Case>, Vec<String>) {
    let (mut cases, mut none) = (Vec::new(), Vec::new());
    for (name, bytes) in sources() {
        let kind = kind(name, &bytes);
        let source = [(name.to_owned(), bytes)];
        for format in episode::formats(kind) {
            let (target, label) = (format[0], episode::label_of(&format));
            // A format of several files is written over a client's own files: [`episode_8`].
            if !episode::base_of(kind, target.id).is_empty() {
                continue;
            }
            match episode::change(kind, &source, target.id, None, &[]) {
                Ok(change) => cases.extend(change.outputs.into_iter().map(|output| Case {
                    family: name,
                    format: label.clone(),
                    path: output.name.clone(),
                    names: vec![output.name],
                    files: vec![output.bytes],
                    io: Io::SData,
                    cell: None,
                })),
                Err(e) => none.push(format!("{name}: {e}")),
            }
        }
    }
    (cases, none)
}

/// The columns of an Episode 8 file of `spec`: its keys, then its record's fields or its texts, each once. A mall
/// product's code is a text of its data file (`cash_columns` in `episode_small/tests.rs`).
fn columns(spec: &Spec, texts: bool) -> Vec<String> {
    const CODE: &str = "ProductCode";
    let fields = spec.fields.iter().map(|f| f.0.clone());
    let own: Vec<String> = match texts {
        true => (spec.texts.iter().filter(|t| *t != CODE).cloned()).collect(),
        false => fields
            .chain(spec.texts.iter().filter(|t| *t == CODE).cloned())
            .collect(),
    };
    let mut out: Vec<String> = Vec::new();
    for name in spec.keys.iter().map(|k| (*k).to_owned()).chain(own) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// An Episode 8 file of these columns that holds no row.
fn empty(columns: &[String]) -> Vec<u8> {
    let names: Vec<&str> = columns.iter().map(String::as_str).collect();
    ep8(&names, &[])
}

/// Episode 8's table of a kind the older clients have too, where it is kept in `DB*` files.
fn spec_of(kind: Kind) -> Option<Spec> {
    Some(match kind {
        Kind::Item => ep8_tables::items(),
        Kind::Monster => ep8_tables::monsters(),
        Kind::Skill => ep8_tables::skills(false),
        Kind::NpcSkill => ep8_tables::skills(true),
        Kind::SetItem => ep8_tables::sets(),
        Kind::Cash => ep8_tables::products(),
        Kind::DualLayerClothes => ep8_tables::clothes(),
        _ => return None,
    })
}

/// Episode 8's own files of every kind that has them: the made-up table written, by the Format menu's change, over
/// files that have every column of the table and no row. A number is a cell of 8 bytes there.
pub(super) fn episode_8() -> (Vec<Case>, Vec<String>) {
    const CELL: usize = 8;
    let (mut cases, mut none) = (Vec::new(), Vec::new());
    for (name, bytes) in sources() {
        let kind = kind(name, &bytes);
        let Some(spec) = spec_of(kind) else { continue };
        let source = [(name.to_owned(), bytes)];
        for format in episode::formats(kind) {
            let (target, label) = (format[0], episode::label_of(&format));
            let base: Vec<(String, Vec<u8>)> = episode::base_of(kind, target.id)
                .into_iter()
                .map(|file| {
                    let texts = !file.starts_with(spec.data);
                    let made = empty(&columns(&spec, texts));
                    (file, made)
                })
                .collect();
            if base.is_empty() {
                continue;
            }
            let made = match episode::change(kind, &source, target.id, None, &base) {
                Ok(change) => change.outputs,
                Err(e) => {
                    none.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let data = made.iter().find(|o| o.name.starts_with(spec.data));
            let texts = made.iter().find(|o| o.name.contains("_USA"));
            let Some(data) = data else {
                none.push(format!("{name}, {label}: no {} was made", spec.data));
                continue;
            };
            let files: Vec<_> = std::iter::once(data).chain(texts).collect();
            let Some((io, _)) = Ep8Format::of_name(&data.name, CodePage::default()) else {
                none.push(format!("{name}, {label}: {} is no table", data.name));
                continue;
            };
            cases.push(Case {
                family: name,
                format: label,
                path: data.name.clone(),
                names: files.iter().map(|o| o.name.clone()).collect(),
                files: files.iter().map(|o| o.bytes.clone()).collect(),
                io: Io::Ep8(io),
                cell: Some(CELL),
            });
        }
    }
    cases.extend(only_episode_8());
    cases.extend(quests_and_blessings());
    (cases, none)
}

/// The rows of a table of numbers only Episode 8 has: those its rules take for the sigils, their effects and the
/// weapon skins (as `ep8_numbers_tests.rs` has them), else three rows with another number in every cell.
fn number_rows(data: &str, columns: i64) -> Vec<Vec<i64>> {
    match data {
        "DBSigilData" => vec![vec![1, 0, 0, 0, 1], vec![2, 1, 7400, 1, 1]],
        "DBSigilEffectData" => vec![
            vec![1, 1, 2, 0, 0, 0, 0, 1, 18, 5, 0, 0, 0],
            vec![2, 2, 1, 2, 0, 0, 0, 2, 4, 3, 0, 0, 0],
        ],
        "DBWeaponSkinData" => vec![vec![1, 13, 152, 165], vec![2, 8, 141, 154]],
        _ => {
            let cell = |r: i64, c: i64| if c == 0 { r + 1 } else { 10 * (c + 1) + r };
            let row = |r: i64| (0..columns).map(|c| cell(r, c)).collect();
            (0..3).map(row).collect()
        }
    }
}

/// The tables of numbers only Episode 8 has.
fn only_episode_8() -> Vec<Case> {
    const TABLES: [&str; 5] = [
        "DBTransformModelData",
        "DBTransformWeaponModelData",
        "DBSigilData",
        "DBSigilEffectData",
        "DBWeaponSkinData",
    ];
    let case = |data: &'static str| {
        let (spec, ..) = ep8_tables::numbers_table(data)?;
        let columns = columns(&spec, false);
        let names: Vec<&str> = columns.iter().map(String::as_str).collect();
        let rows = number_rows(data, names.len() as i64);
        let rows: Vec<&[i64]> = rows.iter().map(Vec::as_slice).collect();
        let file = format!("{data}.SData");
        let (io, _) = Ep8Format::of_name(&file, CodePage::default())?;
        Some(Case {
            family: data,
            format: "Episode 8, BinarySData (no older client has this table)".to_owned(),
            path: file.clone(),
            names: vec![file],
            files: vec![ep8(&names, &rows)],
            io: Io::Ep8(io),
            cell: Some(8),
        })
    };
    TABLES.into_iter().filter_map(case).collect()
}

/// Episode 8's quests, kept as a file of numbers and a file of texts, and its blessing table, which is the older
/// clients' file under that episode's own rules when it lies in `BinarySData`.
fn quests_and_blessings() -> Vec<Case> {
    let (body, trans) = npc_quests().write_ep8();
    let data = envelope::seal(&body).unwrap_or_else(|e| panic!("{e}"));
    let quests = "NpcQuest.SData";
    let io = Ep8Format::of_name(quests, CodePage::default()).map(|(io, _)| io);
    let quests = io.map(|io| Case {
        family: quests,
        format: "Episode 8 (NpcQuest.SData with a text file for each language)".to_owned(),
        path: quests.to_owned(),
        names: vec![quests.to_owned(), "NpcQuestTrans_USA.SData".to_owned()],
        files: vec![data, trans],
        io: Io::Ep8(io),
        cell: None,
    });
    let kills = small()
        .into_iter()
        .find(|(name, _)| *name == "KillStatus.SData");
    let kills = kills.map(|(name, bytes)| Case {
        family: name,
        format: "Episode 8, BinarySData (KillStatus.SData, under that episode's rules)".to_owned(),
        path: format!("BinarySData/{name}"),
        names: vec![name.to_owned()],
        files: vec![bytes],
        io: Io::SData,
        cell: None,
    });
    quests.into_iter().chain(kills).collect()
}

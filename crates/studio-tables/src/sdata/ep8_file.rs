//! An Episode 8 table's files on the disk as a document of the grid, and back: its data file, and one language's texts
//! beside it. The rows become the
//! legacy file they stand for, and that becomes the table.

use std::collections::HashMap;

use super::envelope::MAX_FILE;
use super::ep8::{Db, Held, Record, Spec};
use super::fields::{fill, int_of, new_row, object_of, set, set_int, tables_mut};
use super::file::{OTHER_TEXTS, nothing_lost};
use super::item::EP64_RECORD;
use super::npc_quest::{NpcQuestFile, Places};
use super::skill::TAIL;
use super::{Kind, ep8_columns, ep8_tables, to_doc_read};
use crate::error::{FormatError, Result};
use crate::fb::{Value, Vector};
use crate::tables::legacy_layout::LAYOUT;
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, TableDocument};

/// The tables by their data file, and how the names of its text files start.
const FILES: &[(&str, Option<&str>)] = &[
    ("DBItemData", Some("DBItemText")),
    ("DBMonsterData", Some("DBMonsterText")),
    ("DBSkillData", Some("DBSkillText")),
    ("DBNpcSkillData", Some("DBNpcSkillText")),
    ("DBSetItemData", Some("DBSetItemText")),
    ("DBItemSellData", Some("DBItemSellText")),
    ("DBDualLayerClothesData", None),
    ("DBTransformModelData", None),
    ("DBTransformWeaponModelData", None),
    ("DBSigilData", None),
    ("DBSigilEffectData", None),
    ("DBWeaponSkinData", None),
    ("NpcQuest", Some("NpcQuestTrans")),
];

/// What [`Ep8Format::data`] is of a table the studio has no form for, opened by the columns its own file names
/// ([`super::ep8_own`]): no file's name, and the words for such a table.
pub const OWN_COLUMNS: &str = "a table by its own columns";

/// The Episode 8 table a file is of.
#[derive(Debug, Clone, Copy)]
pub struct Ep8Format {
    /// Its data file's name, without `.SData`.
    pub data: &'static str,
    /// How the names of its text files start, when it has texts.
    pub texts: Option<&'static str>,
    /// The code page its names are read and written in.
    pub page: CodePage,
}

impl Ep8Format {
    /// The table of the file `name`, and whether that is one of its text files. A name counts up to its first sign that is
    /// no letter or digit (`DBItemText_USA.SData`, `DBItemData (2).SData`).
    pub fn of_name(name: &str, page: CodePage) -> Option<(Self, bool)> {
        let word = name.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
        FILES.iter().find_map(|&(data, texts)| {
            let text = texts.is_some_and(|t| t.eq_ignore_ascii_case(word));
            let format = Self { data, texts, page };
            (text || data.eq_ignore_ascii_case(word)).then_some((format, text))
        })
    }

    /// The format of the file `name` of bytes `bytes` when no table goes by that name, old or new, and the file is an
    /// Episode 8 table that names its own columns, each cell a number: it is opened by those ([`OWN_COLUMNS`]).
    pub fn of_bytes(name: &str, bytes: &[u8], page: CodePage) -> Option<Self> {
        let known =
            Self::of_name(name, page).is_some() || super::file::kind_of(name, bytes).is_some();
        (!known && super::ep8_own::is(name, bytes)).then_some(Self {
            data: OWN_COLUMNS,
            texts: None,
            page,
        })
    }

    /// Whether the table is one opened by its own columns ([`Self::of_bytes`]).
    pub fn own_columns(self) -> bool {
        self.data == OWN_COLUMNS
    }

    /// The half of the skill table this one fills.
    pub fn half(self) -> Option<Kind> {
        match self.data {
            "DBSkillData" => Some(Kind::Skill),
            "DBNpcSkillData" => Some(Kind::NpcSkill),
            _ => None,
        }
    }

    fn files(self, data: &[u8], texts: Option<&[u8]>) -> Vec<Held> {
        let held = |name: &str, bytes| Held::read(format!("{name}.SData"), bytes);
        let texts = self.texts.zip(texts).map(|(name, bytes)| held(name, bytes));
        std::iter::once(held(self.data, data))
            .chain(texts)
            .collect()
    }

    /// The table document, in `layout`. Without `texts` the names are empty.
    pub fn open(
        self,
        data: &[u8],
        texts: Option<&[u8]>,
        layout: u32,
        layouts: &LayoutStore,
    ) -> Result<Vec<u8>> {
        let files = self.files(data, texts);
        let rows = |spec: Spec| Db::open(spec, &files)?.held();
        // Encoded and read back already: only a table changed after this is encoded again.
        let made = |kind: Kind, body: Vec<u8>| {
            let (made, docs) = to_doc_read(&[(kind, body)], layout, layouts, self.page)?;
            let at = (docs.iter()).position(|d| Kind::of_table(d.schema_id).contains(&kind));
            let refused = || FormatError::invalid(made.refused.join("; "));
            let at = at.ok_or_else(refused)?;
            Ok::<_, FormatError>((made.outputs, docs, at))
        };
        let as_doc = |kind, body| {
            let (mut outputs, _, at) = made(kind, body)?;
            Ok(outputs.swap_remove(at).bytes)
        };
        // The document the conversion read back from its bytes.
        let legacy = |kind, body| {
            let (_, mut docs, at) = made(kind, body)?;
            Ok::<_, FormatError>(docs.swap_remove(at))
        };
        let doc = match self.data {
            "DBItemData" => {
                let rows = rows(ep8_tables::items())?;
                let mut doc = legacy(Kind::Item, ep8_tables::item_file(&rows).write())?;
                cast_times(&mut doc, &rows)?;
                doc
            }
            "DBMonsterData" => {
                let file = ep8_tables::monster_file(&rows(ep8_tables::monsters())?)?.write();
                // A game's layout is another program's: only the built-in one takes the file's other columns.
                if layout == LAYOUT {
                    let (data, own) = ep8_columns::extend(&files[0], layout, layouts)?;
                    let mut doc = legacy(Kind::Monster, file)?;
                    ep8_columns::fill(&mut doc, &data, &own)?;
                    doc
                } else {
                    legacy(Kind::Monster, file)?
                }
            }
            "DBSkillData" | "DBNpcSkillData" => {
                let npc = self.data == "DBNpcSkillData";
                let rows = rows(ep8_tables::skills(npc))?;
                let kind = if npc { Kind::NpcSkill } else { Kind::Skill };
                let mut doc = legacy(kind, ep8_tables::skill_file(&rows)?.write())?;
                zone_bounds(&mut doc, npc, &rows)?;
                doc
            }
            "DBSetItemData" => {
                let file = ep8_tables::set_file(&rows(ep8_tables::sets())?);
                return as_doc(Kind::SetItem, file.write()?);
            }
            "DBItemSellData" => {
                let file = ep8_tables::cash_file(&rows(ep8_tables::products())?)?;
                return as_doc(Kind::Cash, file.write()?);
            }
            "DBDualLayerClothesData" => {
                let rows = rows(ep8_tables::clothes())?;
                let mut body = super::fields::word_count(rows.len())?.to_vec();
                body.extend(rows.iter().flat_map(|r| &r.fixed));
                return as_doc(Kind::DualLayerClothes, body);
            }
            "NpcQuest" => {
                let texts = files.get(1).ok_or_else(|| {
                    FormatError::invalid(
                        "an Episode 8 NpcQuest.SData needs a NpcQuestTrans file beside it",
                    )
                })?;
                let (file, _) = NpcQuestFile::parse_ep8(files[0].legacy(), texts.legacy())?;
                return as_doc(Kind::NpcQuest, file.write());
            }
            OWN_COLUMNS => super::ep8_own::open(&files[0], layout, layouts)?,
            other => numbers_table(other, &files, layout, layouts)?,
        };
        doc.encode_verified(layouts)
    }

    /// Why `texts` do not fit `data`, as [`Self::open`] says it, of quests that open with other texts. Only reading the
    /// pair, and the size of both together, can refuse a quest's texts: their bytes become text whatever they are.
    pub fn quest_texts_fit(
        self,
        data: &[u8],
        texts: &[u8],
        layout: u32,
        layouts: &LayoutStore,
    ) -> Result<()> {
        if let ("NpcQuest", [quests, trans]) = (self.data, &self.files(data, Some(texts))[..]) {
            let (file, _) = NpcQuestFile::parse_ep8(quests.legacy(), trans.legacy())?;
            if file.write().len() <= MAX_FILE {
                return Ok(());
            }
        }
        self.open(data, Some(texts), layout, layouts).map(drop)
    }

    /// The files again with `doc`'s values; one nothing changed in comes back byte for byte. Refused when the files, read
    /// again, do not give every value of `doc`.
    pub fn write(
        self,
        doc: &TableDocument,
        data: &[u8],
        texts: Option<&[u8]>,
        layouts: &LayoutStore,
        notes: &mut Vec<String>,
    ) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
        let files = self.files(data, texts);
        let (schema, root) = (&*doc.schema, &doc.root);
        // A skill document opened from one data file holds only that file's half.
        let made = match self.data {
            OWN_COLUMNS => vec![super::ep8_own::write(doc, &files[0])?],
            "DBSkillData" => ep8_tables::skill_tables(schema, root, false, &files, notes)?,
            "DBNpcSkillData" => ep8_tables::skill_tables(schema, root, true, &files, notes)?,
            _ => ep8_tables::from_doc(doc, &files, self.page, notes)?,
        };
        let mut made = made.into_iter().map(|o| o.bytes);
        let data = made
            .next()
            .ok_or_else(|| FormatError::invalid("no file was made"))?;
        let texts = made.next();
        let table = self.open(&data, texts.as_deref(), doc.layout_id, layouts)?;
        let file = match &texts {
            _ if self.own_columns() => "The file".to_owned(),
            None if self.texts.is_some() => format!("{}.SData without a text file", self.data),
            _ => format!("{}.SData", self.data),
        };
        nothing_lost(&file, doc, &table, layouts, self.page)?;
        if self.data == "NpcQuest"
            && places(&files)? != places(&self.files(&data, texts.as_deref()))?
        {
            notes.push(format!(
                "NPCs or quests were added, removed or renumbered: a {OTHER_TEXTS} still has the old ones, and the game \
                 does not start with it until it gets the same change"
            ));
        }
        Ok((data, texts))
    }
}

/// The NPCs and quests of an Episode 8 `NpcQuest.SData` by their place: its text files have their texts in that order.
fn places(files: &[Held]) -> Result<Places> {
    let [data, texts] = files else {
        return Ok(Default::default());
    };
    let file = NpcQuestFile::parse_ep8(data.legacy(), texts.legacy())?.0;
    Ok(file.places())
}

/// Episode 8's cast times, which the legacy record has no place for.
fn cast_times(doc: &mut TableDocument, rows: &[Record]) -> Result<()> {
    let time = |r: &Record| {
        (
            (r.key[0] << 8 | r.key[1]) as u64,
            read(&r.fixed, EP64_RECORD, 4),
        )
    };
    let times: HashMap<u64, u64> = rows.iter().map(time).collect();
    let schema = doc.schema.clone();
    for row in tables_mut(&schema, &mut doc.root, "items")? {
        let time = times.get(&int_of(&schema, row, "key")?).copied();
        if let Some(time) = time.filter(|&t| t != 0) {
            set_int(&schema, row, "cast_time", time)?;
        }
    }
    Ok(())
}

/// Episode 8's tactic zone bounds, which the legacy record has no place for.
fn zone_bounds(doc: &mut TableDocument, npc: bool, rows: &[Record]) -> Result<()> {
    let schema = doc.schema.clone();
    let list = if npc { "npc_skills" } else { "skills" };
    let groups = tables_mut(&schema, &mut doc.root, list)?;
    for r in rows {
        let bound = read(&r.fixed, TAIL, 1);
        let Some(group) = groups.get_mut(r.key[0] as usize - 1) else {
            continue;
        };
        let levels = tables_mut(&schema, group, "levels")?;
        if let Some(level) = levels.get_mut(r.key[1] as usize - 1)
            && (bound != 0 || super::fields::is_set(&schema, level, "tactic_zone_bound")?)
        {
            set_int(&schema, level, "tactic_zone_bound", bound)?;
        }
    }
    Ok(())
}

fn read(fixed: &[u8], at: usize, width: usize) -> u64 {
    super::fields::read_int(fixed, at, width)
}

/// A table of numbers only Episode 8 has (the transform models and weapons, sigils, their effects, weapon skins).
fn numbers_table(
    data: &str,
    files: &[Held],
    layout: u32,
    layouts: &LayoutStore,
) -> Result<TableDocument> {
    let (spec, slots, id, name) = ep8_tables::numbers_table(data)
        .ok_or_else(|| FormatError::invalid(format!("{data} is no table of numbers")))?;
    let schema = layouts.get(layout)?;
    let record = object_of(&schema, name)?;
    let row = |r: &Record| {
        let mut row = new_row(&schema, record)?;
        fill(&schema, &mut row, &r.fixed, slots)?;
        Ok(row)
    };
    let rows = Db::open(spec, files)?.held()?;
    let rows = rows.iter().map(row).collect::<Result<Vec<_>>>()?;
    let table = object_of(&schema, &format!("{name}Table"))?;
    let mut root = new_row(&schema, table)?;
    set(
        &schema,
        &mut root,
        "records",
        Value::Vector(Vector::Tables(rows)),
    )?;
    TableDocument::from_root(id, layout, layouts, root)
}

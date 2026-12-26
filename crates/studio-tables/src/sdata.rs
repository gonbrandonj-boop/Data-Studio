//! Legacy `.SData` tables and their conversion to and from table documents: every table an original client reads from a
//! legacy file. Each table's layout follows the original client's own decoder. SData is read plain or enveloped and
//! written enveloped, as the original client requires it (GuildHouse.SData has no envelope, nor PriestTalk.SData, which
//! no client reads: `priest_talk.rs`). PriestTalk's and monsterEx's tables are the studio's own.

pub mod cash;
mod ep8;
pub(crate) mod ep8_columns;
pub mod ep8_file;
mod ep8_languages;
pub mod ep8_monsters;
mod ep8_own;
pub(crate) mod ep8_tables;
pub(crate) mod ep8_texts;
pub mod ep8_translations;
pub mod episode;
mod episode_db;
mod episode_fields;
mod episode_item;
mod episode_monster;
mod episode_monster_ex;
mod episode_quest;
mod episode_skill;
mod episode_small;
pub mod file;
mod item_ep5;
pub mod kill_status;
pub mod monster;
pub mod monster_ex;
pub mod named;
pub mod npc_quest;
mod npc_quest_old;
mod plain_tables;
pub mod priest_talk;
pub mod set_item;
pub mod skill;
mod skill_old;
mod unknown;

pub use studio_base::sdata::{envelope, seed};
pub use studio_document::sdata::fields;
pub use studio_document::sdata::item;

use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};
use crate::table_kind::fourcc_text;
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, TableDocument};

/// Builds a root in the output's schema, from a base's schema and root when there is one, adding notes.
type Build<'a> = &'a dyn Fn(&Schema, Option<(&Schema, &Table)>, &mut Vec<String>) -> Result<Table>;

const ITEM: [u8; 4] = *b"ITEM";
const MONS: [u8; 4] = *b"MONS";
const SKIL: [u8; 4] = *b"SKIL";
const CASH: [u8; 4] = *b"CASH";
const SETI: [u8; 4] = *b"SETI";
const KILL: [u8; 4] = *b"KILL";
const DLCL: [u8; 4] = *b"DLCL";
const GILD: [u8; 4] = *b"GILD";
const NPCQ: [u8; 4] = *b"NPCQ";
const TRMD: [u8; 4] = *b"TRMD";
const TRWP: [u8; 4] = *b"TRWP";
const SIGL: [u8; 4] = *b"SIGL";
const SIGE: [u8; 4] = *b"SIGE";
const WSKN: [u8; 4] = *b"WSKN";
const COLS: [u8; 4] = *b"COLS";
const PRST: [u8; 4] = *b"PRST";
const MONX: [u8; 4] = *b"MONX";

/// Which SData table a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Item,
    Monster,
    Skill,
    NpcSkill,
    Cash,
    SetItem,
    KillStatus,
    DualLayerClothes,
    GuildHouse,
    NpcQuest,
    PriestTalk,
    MonsterEx,
}

impl Kind {
    pub const ALL: [Self; 12] = [
        Self::Item,
        Self::Monster,
        Self::Skill,
        Self::NpcSkill,
        Self::Cash,
        Self::SetItem,
        Self::KillStatus,
        Self::DualLayerClothes,
        Self::GuildHouse,
        Self::NpcQuest,
        Self::PriestTalk,
        Self::MonsterEx,
    ];

    /// A file's kind by its name, as the client names it (any case).
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.file_name().eq_ignore_ascii_case(name))
    }

    /// A table's kind by its file's name (any case): the client's names, and Episode 6's `Skill4.SData` and
    /// `Skill5.SData`, Episode 4's and 5's skills in its own form, and the names shStudio gives its monsterEx.SData
    /// ([`monster_ex::is_named`]).
    pub fn of_file(name: &str) -> Option<Self> {
        if monster_ex::is_named(name) {
            return Some(Self::MonsterEx);
        }
        let old = |n: &&str| name.eq_ignore_ascii_case(&format!("{n}.SData"));
        let skills = skill_old::EP6_NAMES.iter().any(old);
        Self::of_name(name).or(skills.then_some(Self::Skill))
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Self::Item => "Item.SData",
            Self::Monster => "Monster.SData",
            Self::Skill => "Skill.SData",
            Self::NpcSkill => "NpcSkill.SData",
            Self::Cash => "Cash.SData",
            Self::SetItem => "SetItem.SData",
            Self::KillStatus => "KillStatus.SData",
            Self::DualLayerClothes => "DualLayerClothes.SData",
            Self::GuildHouse => "GuildHouse.SData",
            Self::NpcQuest => "NpcQuest.SData",
            Self::PriestTalk => "PriestTalk.SData",
            Self::MonsterEx => "monsterEx.SData",
        }
    }

    /// The SData files a table document is written to.
    pub(crate) fn of_table(schema_id: [u8; 4]) -> &'static [Self] {
        match schema_id {
            ITEM => &[Self::Item],
            MONS => &[Self::Monster],
            SKIL => &[Self::Skill, Self::NpcSkill],
            CASH => &[Self::Cash],
            SETI => &[Self::SetItem],
            KILL => &[Self::KillStatus],
            DLCL => &[Self::DualLayerClothes],
            GILD => &[Self::GuildHouse],
            NPCQ => &[Self::NpcQuest],
            PRST => &[Self::PriestTalk],
            MONX => &[Self::MonsterEx],
            _ => &[],
        }
    }
}

/// A file a conversion made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conversion {
    pub outputs: Vec<Output>,
    /// What the conversion could not carry over, or took from a base, per output.
    pub notes: Vec<String>,
    /// The tables that could not be converted, each with the reason. They do not stop the others.
    pub refused: Vec<String>,
}

impl Conversion {
    /// The conversion, or its refusals when it made nothing and has nothing else to say.
    fn checked(self) -> Result<Self> {
        if self.outputs.is_empty() && !self.refused.is_empty() {
            return Err(FormatError::invalid(self.refused.join("; ")));
        }
        Ok(self)
    }
}

/// `body`, the plain form of `file`, when the reader (with the client's limits) gives `file` back from it.
fn written<T: PartialEq>(
    file: &T,
    body: Vec<u8>,
    parse: fn(&[u8]) -> Result<T>,
) -> Result<Vec<u8>> {
    if parse(&body)? != *file {
        return Err(FormatError::invalid(
            "the SData cannot hold this table: it does not read back as written",
        ));
    }
    Ok(body)
}

/// Refuses two bases of one table: only one could be used. `bases` are their file names.
fn one_base_each(bases: impl Iterator<Item = String>) -> Result<()> {
    let mut seen = Vec::new();
    for name in bases {
        if seen.contains(&name) {
            return Err(FormatError::invalid(format!(
                "the base {name} was chosen twice: choose one"
            )));
        }
        seen.push(name);
    }
    Ok(())
}

/// Why a file of `kind` cannot be made again from its table alone.
fn not_kept(kind: Kind) -> String {
    let why = match kind {
        Kind::Monster => " (a table has no place for the HP)",
        Kind::Skill | Kind::NpcSkill => {
            " (a table has no place for the server's damage, heal, defence and HP limit)"
        }
        Kind::NpcQuest => " (the client reads a stored maximum level of 60 or 70 as 80)",
        _ => "",
    };
    format!(
        "{} cannot be made again from this table alone{why}. Keep the file, and give it as the base when you convert back",
        kind.file_name()
    )
}

/// The parsed table of `kind` in `files`, its errors naming the file.
fn parsed<T>(
    files: &[(Kind, Vec<u8>)],
    kind: Kind,
    parse: impl Fn(&[u8]) -> Result<T>,
) -> Result<Option<T>> {
    let Some((_, bytes)) = files.iter().find(|(k, _)| *k == kind) else {
        return Ok(None);
    };
    plain(kind, bytes)
        .and_then(|body| parse(&body))
        .map(Some)
        .map_err(|e| FormatError::invalid(format!("{}: {e}", kind.file_name())))
}

/// A file's plain body. The client reads GuildHouse.SData raw.
fn plain(kind: Kind, file: &[u8]) -> Result<Vec<u8>> {
    if kind == Kind::GuildHouse {
        return Ok(file.to_vec());
    }
    Ok(envelope::open(file)?.to_vec())
}

/// Table documents of SData files. Monster.SData makes a monster table and an NPC placement table, NpcQuest.SData an NPC
/// quest table and an NPC actor table, Skill.SData and NpcSkill.SData together one skill table, any other file one
/// table. An output with a base of its table (a table document in `bases`) is in the base's layout and takes from it
/// what the SData does not hold; any other output is in `layout`, else in the first base's. Names are read in
/// `page`, the client's code page. Each output is decoded again and checked before it is returned, and a note says
/// when the table alone cannot make its file again.
pub fn to_doc(
    inputs: &[(Kind, Vec<u8>)],
    bases: &[TableDocument],
    layout: Option<u32>,
    layouts: &LayoutStore,
    page: CodePage,
) -> Result<Conversion> {
    Ok(convert(inputs, bases, layout, layouts, page, true)?.0)
}

/// [`to_doc`] for a table only read, and each output as the document read back from its bytes: without the notes on
/// whether each table makes its file again, which an open shows nowhere (writing the file again from a big table took
/// as long as reading it).
pub(crate) fn to_doc_read(
    inputs: &[(Kind, Vec<u8>)],
    layout: u32,
    layouts: &LayoutStore,
    page: CodePage,
) -> Result<(Conversion, Vec<TableDocument>)> {
    convert(inputs, &[], Some(layout), layouts, page, false)
}

/// [`to_doc`], the notes on making each file again only when `again`, and each output read back.
fn convert(
    inputs: &[(Kind, Vec<u8>)],
    bases: &[TableDocument],
    layout: Option<u32>,
    layouts: &LayoutStore,
    page: CodePage,
    again: bool,
) -> Result<(Conversion, Vec<TableDocument>)> {
    one_base_each(bases.iter().map(|b| table_file(b.schema_id)))?;
    let mut out = Conversion::default();
    let mut docs = Vec::new();
    let mut used = Vec::new();
    let mut emit = |kinds: &[Kind], schema_id: [u8; 4], build: Build<'_>| {
        if !inputs.iter().any(|(k, _)| kinds.contains(k)) {
            return;
        }
        let name = table_file(schema_id);
        let twice = |kind: &&Kind| inputs.iter().filter(|(k, _)| k == *kind).count() > 1;
        if let Some(kind) = kinds.iter().find(twice) {
            let file = kind.file_name();
            out.refused
                .push(format!("{name}: {file} was chosen twice: choose one"));
            return;
        }
        let base = bases.iter().find(|b| b.schema_id == schema_id);
        let made = || -> Result<(Vec<u8>, TableDocument, Vec<String>)> {
            let layout_id = base
                .map(|b| b.layout_id)
                .or(layout)
                .or_else(|| bases.first().map(|b| b.layout_id))
                .ok_or_else(|| {
                    FormatError::invalid(format!("choose a layout or give a base {name}"))
                })?;
            let schema = layouts.get(layout_id)?;
            let mut notes = Vec::new();
            let root = build(&schema, base.map(|b| (&*b.schema, &b.root)), &mut notes)?;
            let doc = TableDocument::from_root(schema_id, layout_id, layouts, root)?;
            let (bytes, read) = doc.encode_read_again(layouts, &[])?;
            for (kind, file) in inputs.iter().filter(|_| again) {
                if !Kind::of_table(schema_id).contains(kind) {
                    continue;
                }
                let back = body_of(*kind, &doc, &[], page, &mut Vec::new());
                let same = |body: Vec<u8>| plain(*kind, file).is_ok_and(|was| was == body);
                if !back.is_ok_and(same) {
                    notes.push(not_kept(*kind));
                }
            }
            if base.is_some() && layout.is_some_and(|l| l != layout_id) {
                notes.insert(0, format!("written in the base's layout {layout_id:08X}"));
            }
            Ok((bytes, read, notes))
        };
        used.extend(base.map(|b| b.schema_id));
        match made() {
            Ok((bytes, read, notes)) => {
                docs.push(read);
                out.notes
                    .extend(notes.into_iter().map(|n| format!("{name}: {n}")));
                out.outputs.push(Output { name, bytes });
            }
            Err(e) => out.refused.push(format!("{name}: {e}")),
        }
    };
    let monsters = || needed(parsed(inputs, Kind::Monster, monster::MonsterFile::parse));
    let npcs = || {
        needed(parsed(
            inputs,
            Kind::NpcQuest,
            npc_quest::NpcQuestFile::parse,
        ))
    };
    emit(&[Kind::Item], ITEM, &|s, b, n| {
        let file = needed(parsed(inputs, Kind::Item, item::ItemFile::parse))?;
        item::to_doc(&file, s, b, page, n)
    });
    emit(&[Kind::Monster], MONS, &|s, b, n| {
        monster::to_doc(&monsters()?, s, b, page, n)
    });
    emit(&[Kind::Skill, Kind::NpcSkill], SKIL, &|s, b, n| {
        let skills = parsed(inputs, Kind::Skill, skill::SkillFile::parse)?;
        let npc = parsed(inputs, Kind::NpcSkill, skill::SkillFile::parse)?;
        skill::to_doc(skills.as_ref(), npc.as_ref(), s, b, n)
    });
    emit(&[Kind::Cash], CASH, &|s, _, _| {
        let file = needed(parsed(inputs, Kind::Cash, cash::CashFile::parse))?;
        cash::to_doc(&file, s)
    });
    emit(&[Kind::SetItem], SETI, &|s, _, _| {
        let file = needed(parsed(inputs, Kind::SetItem, set_item::SetItemFile::parse))?;
        set_item::to_doc(&file, s)
    });
    emit(&[Kind::KillStatus], KILL, &|s, _, _| {
        let file = parsed(inputs, Kind::KillStatus, kill_status::KillStatusFile::parse);
        kill_status::to_doc(&needed(file)?, s)
    });
    emit(&[Kind::DualLayerClothes], DLCL, &|s, _, _| {
        needed(parsed(inputs, Kind::DualLayerClothes, |plain| {
            plain_tables::clothes_to_doc(plain, s)
        }))
    });
    emit(&[Kind::GuildHouse], GILD, &|s, _, _| {
        needed(parsed(inputs, Kind::GuildHouse, |file| {
            plain_tables::guild_to_doc(file, s)
        }))
    });
    emit(&[Kind::NpcQuest], NPCQ, &|s, _, _| {
        npc_quest::to_doc(&npcs()?, s, page)
    });
    emit(&[Kind::PriestTalk], PRST, &|s, _, _| {
        let file = parsed(inputs, Kind::PriestTalk, priest_talk::PriestTalkFile::parse);
        priest_talk::to_doc(&needed(file)?, s, page)
    });
    emit(&[Kind::MonsterEx], MONX, &|s, _, _| {
        let file = parsed(inputs, Kind::MonsterEx, monster_ex::MonsterExFile::parse);
        monster_ex::to_doc(&needed(file)?, s, page)
    });
    for base in bases {
        if !used.contains(&base.schema_id) {
            out.notes.push(format!(
                "a base {} table was given but no SData of that table, so it was not used",
                fourcc_text(&base.schema_id)
            ));
        }
    }
    Ok((out.checked()?, docs))
}

fn needed<T>(file: Result<Option<T>>) -> Result<T> {
    file?.ok_or_else(|| FormatError::invalid("no SData of this table was given"))
}

/// The name a table document has as a file.
fn table_file(schema_id: [u8; 4]) -> String {
    format!("{} table", fourcc_text(&schema_id).to_ascii_lowercase())
}

/// The plain body of the file `kind` made from the table document `doc`.
fn body_of(
    kind: Kind,
    doc: &TableDocument,
    bases: &[(Kind, Vec<u8>)],
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<Vec<u8>> {
    let (schema, root) = (&*doc.schema, &doc.root);
    match kind {
        Kind::Item => {
            let base = parsed(bases, kind, item::ItemFile::parse)?;
            let file = item::from_doc(schema, root, base.as_ref(), page, notes)?;
            written(&file, file.write(), item::ItemFile::parse)
        }
        Kind::Monster => {
            let base = parsed(bases, kind, monster::MonsterFile::parse)?;
            let file = monster::from_doc(schema, root, base.as_ref(), page, notes)?;
            written(&file, file.write(), monster::MonsterFile::parse)
        }
        Kind::Skill | Kind::NpcSkill => {
            let base = parsed(bases, kind, skill::SkillFile::parse)?;
            let npc = kind == Kind::NpcSkill;
            let file = skill::from_doc(schema, root, npc, base.as_ref(), notes)?;
            written(&file, file.write(), skill::SkillFile::parse)
        }
        Kind::Cash => {
            let base = parsed(bases, kind, cash::CashFile::parse)?;
            let file = cash::from_doc(schema, root, base.as_ref(), notes)?;
            written(&file, file.write()?, cash::CashFile::parse)
        }
        Kind::SetItem => {
            let base = parsed(bases, kind, set_item::SetItemFile::parse)?;
            let file = set_item::from_doc(schema, root, base.as_ref())?;
            written(&file, file.write()?, set_item::SetItemFile::parse)
        }
        Kind::KillStatus => {
            let base = parsed(bases, kind, kill_status::KillStatusFile::parse)?;
            Ok(kill_status::from_doc(schema, root, base.as_ref(), notes)?.write())
        }
        Kind::DualLayerClothes => plain_tables::clothes_from_doc(schema, root),
        Kind::GuildHouse => plain_tables::guild_from_doc(schema, root),
        Kind::NpcQuest => {
            let base = parsed(bases, kind, npc_quest::NpcQuestFile::parse)?;
            let file = npc_quest::from_doc(schema, root, base.as_ref(), page, notes)?;
            written(&file, file.write(), npc_quest::NpcQuestFile::parse)
        }
        Kind::PriestTalk => {
            let base = parsed(bases, kind, priest_talk::PriestTalkFile::parse)?;
            let file = priest_talk::from_doc(schema, root, base.as_ref(), page, notes)?;
            written(&file, file.write(), priest_talk::PriestTalkFile::parse)
        }
        Kind::MonsterEx => {
            let base = parsed(bases, kind, monster_ex::MonsterExFile::parse)?;
            let file = monster_ex::from_doc(schema, root, base.as_ref(), page, notes)?;
            written(&file, file.write(), monster_ex::MonsterExFile::parse)
        }
    }
}

#[cfg(test)]
mod ep8_numbers_tests;
#[cfg(test)]
mod ep8_own_tests;
#[cfg(test)]
mod open_real_tests;
pub mod profiles;
#[cfg(test)]
mod tests;

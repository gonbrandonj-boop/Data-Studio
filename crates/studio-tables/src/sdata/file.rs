//! One `.SData` file as a document of the grid, and back into the format it was in.

use super::cash::CashFile;
use super::item::{self, EP54_RECORD, ItemFile};
use super::kill_status::KillStatusFile;
use super::monster::MonsterFile;
use super::monster_ex::{self, MonsterExFile};
use super::npc_quest::{self, NpcQuestFile};
use super::priest_talk::PriestTalkFile;
use super::set_item::SetItemFile;
use super::skill::SkillFile;
use super::{
    Kind, body_of, envelope, episode_item, fields, item_ep5, npc_quest_old, plain, plain_tables,
    skill_old, to_doc_read,
};
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::rules::{self, RootRules};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, TableDocument};

/// The format a file is in, which it is saved in again.
#[derive(Debug, Clone, Copy)]
pub struct SDataFormat {
    pub kind: Kind,
    /// In the envelope the original client requires (GuildHouse.SData never is).
    pub sealed: bool,
    /// An item file of 81-byte records.
    pub ep54: bool,
    /// The code page its names were read in. A table keeps some of them as Unicode, so they are written in the same one.
    pub page: CodePage,
    /// Opened in Episode 4's or 5's form ([`old_table`]): the old client's levels a skill or results a quest, as the
    /// file held them. Set only when opened; no edit changes it.
    pub old: Option<usize>,
}

/// Which table the file `name` is, whose bytes are `bytes`. Its name says it: its first word is one of
/// [`Kind::file_name`]'s (`NpcQuest-old.SData`, `Item (2).SData`). A monsterEx.SData is known by what it holds first, as
/// shStudio names it after the monster list it was made beside ([`monster_ex::is_named`]).
pub fn kind_of(name: &str, bytes: &[u8]) -> Option<Kind> {
    if monster_ex::is_named(name) || MonsterExFile::is(bytes) {
        return Some(Kind::MonsterEx);
    }
    let word = name.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
    Kind::of_file(&format!("{word}.SData"))
}

/// Whether the body `plain` holds NPCs and quests: Episode 5's and 6's, Episode 4's, or Episode 8's, whose texts are in
/// another file.
pub fn is_npc_quest(plain: &[u8]) -> bool {
    let whole = NpcQuestFile::parse(plain).is_ok();
    whole || npc_quest_old::is_old(plain) || NpcQuestFile::is_ep8(plain)
}

/// `bytes` as a table document in `layout`, the table [`kind_of`] says it is.
pub fn open(
    name: &str,
    bytes: &[u8],
    layout: u32,
    layouts: &LayoutStore,
    page: CodePage,
) -> Result<(Vec<u8>, SDataFormat)> {
    let kind = kind_of(name, bytes).ok_or_else(|| {
        FormatError::invalid(format!(
            "{name}: a table is known by its file name, which starts as one of {}. This file is {}.",
            Kind::ALL.map(Kind::file_name).join(", "),
            super::unknown::words(name, bytes)
        ))
    })?;
    let body = plain(kind, bytes)?;
    // shStudio's Episode 6 items of 132 bytes open as Episode 6.4's 134, `word24` 0.
    let studio = match kind {
        Kind::Item => episode_item::studio_as_wide(&body).map(|(file, _)| file.write()),
        _ => None,
    };
    // Episode 4's and 5's items open with every field at its place in their 81 bytes.
    if kind == Kind::Item
        && studio.is_none()
        && let Ok(file) = ItemFile::parse(&body)
        && file.record == EP54_RECORD
    {
        let format = SDataFormat {
            kind,
            sealed: envelope::is_enveloped(bytes),
            ep54: true,
            page,
            old: None,
        };
        return Ok((item_ep5::open(&file, layout, layouts, page)?, format));
    }
    let input = studio.unwrap_or_else(|| bytes.to_vec());
    let (made, docs) = match to_doc_read(&[(kind, input)], layout, layouts, page) {
        Ok(made) => made,
        Err(e) => {
            let Some((table, len)) = old_table(kind, &body, layout, layouts, page)? else {
                return Err(e);
            };
            let sealed = envelope::is_enveloped(bytes);
            let format = SDataFormat {
                kind,
                sealed,
                ep54: false,
                page,
                old: Some(len),
            };
            return Ok((table, format));
        }
    };
    // Each output and the document read back from it.
    for (output, doc) in made.outputs.into_iter().zip(docs) {
        // Monster.SData and NpcQuest.SData also make a second reading, which no file is written from.
        if Kind::of_table(doc.schema_id).contains(&kind) {
            let format = SDataFormat {
                kind,
                sealed: kind != Kind::GuildHouse && envelope::is_enveloped(bytes),
                ep54: false,
                page,
                old: None,
            };
            return Ok((output.bytes, format));
        }
    }
    Err(FormatError::invalid(made.refused.join("; ")))
}

/// Episode 4's and 5's skills and quests, which the readers of [`super::to_doc`] refuse (`skill_old.rs`, `npc_quest_old.rs`):
/// the table document and its levels a skill or results a quest, `None` when `body` is not one.
fn old_table(
    kind: Kind,
    body: &[u8],
    layout: u32,
    layouts: &LayoutStore,
    page: CodePage,
) -> Result<Option<(Vec<u8>, usize)>> {
    match kind {
        Kind::Skill | Kind::NpcSkill => {
            skill_old::open(kind == Kind::NpcSkill, body, layout, layouts)
        }
        Kind::NpcQuest => npc_quest_old::open(body, layout, layouts, page),
        _ => Ok(None),
    }
}

/// The plain body of `was`, an Episode 4 or 5 file of `kind`, with `doc`'s values; `None` when `was` is not one.
fn old_body(
    kind: Kind,
    doc: &TableDocument,
    was: &[u8],
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<Option<Vec<u8>>> {
    match kind {
        Kind::Skill | Kind::NpcSkill => skill_old::body(kind == Kind::NpcSkill, doc, was, notes),
        Kind::NpcQuest => npc_quest_old::body(doc, was, page, notes),
        _ => Ok(None),
    }
}

impl SDataFormat {
    /// The rules for the session of `doc` (its schema id only), when this file was opened in Episode 4's or 5's form
    /// ([`SDataFormat::old`]): 3 or 9 levels a skill, 3 results a quest ([`rules::old_form`]), where the studio's
    /// own rules would refuse every row. `None` for any other file, whatever rows an edit leaves. Only a save back
    /// to this file may take them: a copy in the studio's own format or a stage keeps the studio's rules.
    pub fn old_rules(&self, doc: &TableDocument) -> Option<&'static RootRules> {
        rules::old_form(&doc.schema_id, self.old?)
    }
}

/// What the notes say about values the table does not hold.
pub(super) const NOT_KEPT: &str = "the table does not keep";
/// What the notes say about the text files of other languages.
pub const OTHER_TEXTS: &str = "NpcQuestTrans file of another language";
/// What the notes say about a product with another code than its goods id had.
pub(super) const OLD_PRICE: &str = "keeps the old second price";

/// Whether a writer's note is about the file just saved: values that are 0 or another row's, or files that no longer fit.
pub fn on_save(note: &str) -> bool {
    [NOT_KEPT, OTHER_TEXTS, OLD_PRICE]
        .iter()
        .any(|told| note.contains(told))
}

impl SDataFormat {
    /// The file again with `doc`'s values: `original` (the file as it was opened) gives everything a table does not hold,
    /// and comes back itself when no value in it changes. Refused when the file, read again, does not
    /// give every value of `doc`: a value it has no place for would be lost.
    pub fn write(
        self,
        doc: &TableDocument,
        original: &[u8],
        layouts: &LayoutStore,
        notes: &mut Vec<String>,
    ) -> Result<Vec<u8>> {
        let (kind, page) = (self.kind, self.page);
        let was = plain(kind, original)?;
        let filled = if self.ep54 {
            item_ep5::with_records(doc)?
        } else {
            None
        };
        let doc = filled.as_ref().unwrap_or(doc);
        let studio = match kind {
            Kind::Item if !self.ep54 => episode_item::studio_as_wide(&was),
            _ => None,
        };
        let mut body = if self.ep54 {
            item_ep5::write(doc, &ItemFile::parse(&was)?, page, notes)?.write()
        } else if let Some((wide, _)) = &studio {
            // shStudio's 132 bytes: written as Episode 6.4's 134, then without bytes 30-31.
            let base = [(kind, wide.write())];
            episode_item::wide_as_studio(&body_of(kind, doc, &base, page, notes)?)?
        } else if let Some(body) = old_body(kind, doc, &was, page, notes)? {
            body
        } else {
            let base = [(kind, original.to_vec())];
            let body = body_of(kind, doc, &base, page, notes)?;
            if kind == Kind::NpcQuest {
                npc_quest::room(&NpcQuestFile::parse(&body)?, &NpcQuestFile::parse(&was)?)?;
            }
            body
        };
        // Bytes after the last record are nobody's that we know of, so they stay.
        let length = match &studio {
            Some((_, end)) => *end,
            None => read_length(kind, &was)?,
        };
        body.extend_from_slice(was.get(length..).unwrap_or_default());
        let bytes = if body == was {
            original.to_vec()
        } else if self.sealed {
            envelope::seal(&body)?
        } else {
            body
        };
        let file = kind.file_name();
        let (table, _) = open(file, &bytes, doc.layout_id, layouts, page)?;
        nothing_lost(file, doc, &table, layouts, page).map_err(|lost| {
            // A mall name the client would cut: the refusal says which, the limit and the way out.
            match super::cash::too_long(notes, page).filter(|_| kind == Kind::Cash) {
                Some(why) => FormatError::invalid(format!("{lost}. Why: {why}")),
                None => lost,
            }
        })?;
        Ok(bytes)
    }
}

/// Refuses a file that, read again as `table`, does not give every value of `doc`.
pub(super) fn nothing_lost(
    file: &str,
    doc: &TableDocument,
    table: &[u8],
    layouts: &LayoutStore,
    page: CodePage,
) -> Result<()> {
    let again = TableDocument::decode(table, layouts)?;
    let mut lost = Vec::new();
    differences(&doc.schema, &doc.root, &again.root, "", &mut lost)?;
    if lost.is_empty() {
        return Ok(());
    }
    let names = lost
        .iter()
        .any(|l| l.ends_with(" name") || l.ends_with(" name_text"));
    let why = if names && doc.schema_id == super::ITEM {
        format!(
            " (an item has one name there: make name and name_text the same, in {})",
            page.label()
        )
    } else {
        String::new()
    };
    Err(FormatError::invalid(format!(
        "{file} cannot hold these values, so nothing was saved: {}. Undo them, or use Save in another format{why}",
        item::sample(&lost)
    )))
}

/// The places where `b` has another value than `a`. An absent value is the default.
pub(crate) fn differences(
    schema: &Schema,
    a: &Table,
    b: &Table,
    at: &str,
    out: &mut Vec<String>,
) -> Result<()> {
    for (field, (x, y)) in schema
        .object(a.object)?
        .fields
        .iter()
        .zip(a.fields.iter().zip(&b.fields))
    {
        let blank = |v: &Option<Value>| match v {
            None => true,
            Some(Value::Scalar(s)) => s.equals_default(field.default_integer, field.default_real),
            Some(Value::String(s)) => s.is_empty(),
            Some(Value::Vector(v)) => v.len(1) == 0,
            Some(_) => false,
        };
        if x == y || blank(x) && blank(y) {
            continue;
        }
        let place = format!("{at}{}", field.name);
        match (x, y) {
            (Some(Value::Table(x)), Some(Value::Table(y))) => {
                differences(schema, x, y, &format!("{place} "), out)?;
            }
            (Some(Value::Vector(Vector::Tables(x))), Some(Value::Vector(Vector::Tables(y))))
                if x.len() == y.len() =>
            {
                for (i, (x, y)) in x.iter().zip(y).enumerate() {
                    let row = match fields::int_of(schema, x, "key") {
                        Ok(key) if field.name == "items" => {
                            format!("item {}:{} ", key >> 8, key & 0xFF)
                        }
                        _ => format!("{place}[{i}] "),
                    };
                    differences(schema, x, y, &row, out)?;
                }
            }
            (Some(Value::Vector(Vector::Tables(x))), y) => {
                let held = match y {
                    Some(Value::Vector(v)) => v.len(1),
                    _ => 0,
                };
                out.push(format!("{place}: {} rows (the file holds {held})", x.len()));
            }
            _ => out.push(place),
        }
    }
    Ok(())
}

/// The tables Episode 8's client reads through its own envelope: every other enveloped SData
/// is in the legacy one.
const OWN_ENVELOPE: [&str; 4] = [
    "DBItemData",
    "DBMonsterData",
    "DBNpcSkillData",
    "DBSkillData",
];

/// Whether a file named `name` is in Episode 8's own envelope when it has one: its first word, as [`open`] takes it, is
/// one of [`OWN_ENVELOPE`]'s (so the sample's copy `DBMonsterData_.SData` is too).
pub fn own_envelope(name: &str) -> bool {
    let word = name.split(|c: char| !c.is_ascii_alphanumeric()).next();
    word.is_some_and(|w| OWN_ENVELOPE.iter().any(|t| t.eq_ignore_ascii_case(w)))
}

/// `plain` sealed in the envelope a file named `name` takes: Episode 8's ([`own_envelope`]), else the legacy one
/// ([`envelope::seal`]). Some files are sealed though the client reads them raw: `GuildHouse`
/// and Episode 8's DB tables but `DBItemData`'s kind; a sealed copy of those is for one's own use.
pub fn sealed_as(name: &str, plain: &[u8]) -> Result<Vec<u8>> {
    if !own_envelope(name) {
        return envelope::seal(plain);
    }
    // As `ep8.rs` `Held::with_table`: the CRC32 of the body at 44, its length padded to whole blocks at 48 (the only
    // header word the client reads), the rest 0; the padded body encrypted where it lies.
    let mut body = plain.to_vec();
    body.resize(plain.len().next_multiple_of(16), 0);
    let length = u32::try_from(body.len())
        .map_err(|_| FormatError::invalid("the table is larger than 4 GiB"))?;
    let mut out = envelope::SIGNATURE.to_vec();
    out.resize(envelope::HEADER, 0);
    let at = envelope::DB_LENGTH;
    out[at - 4..at].copy_from_slice(&envelope::crc32(plain).to_le_bytes());
    out[at..at + 4].copy_from_slice(&length.to_le_bytes());
    envelope::encrypt(&mut body);
    out.extend_from_slice(&body);
    Ok(out)
}

/// The plain body of the enveloped `bytes` of a file named `name`: the envelope its name says first, then the other;
/// refused, with the first one's reason, when neither opens.
pub fn unsealed_as(name: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    type Open = fn(&[u8]) -> Result<Vec<u8>>;
    let (first, second): (Open, Open) = if own_envelope(name) {
        (envelope::open_db, envelope::open)
    } else {
        (envelope::open, envelope::open_db)
    };
    first(bytes).or_else(|e| second(bytes).map_err(|_| e))
}

/// How much of a plain body its reader reads.
fn read_length(kind: Kind, body: &[u8]) -> Result<usize> {
    Ok(match kind {
        Kind::Item => ItemFile::parse(body)?.write().len(),
        Kind::Monster => MonsterFile::parse(body)?.write().len(),
        Kind::Skill | Kind::NpcSkill => match SkillFile::parse(body) {
            Ok(file) => file.write().len(),
            // An Episode 4 or 5 file is read to its last byte.
            Err(_) if skill_old::is_old(body) => body.len(),
            Err(e) => return Err(e),
        },
        Kind::Cash => CashFile::parse(body)?.write()?.len(),
        Kind::SetItem => SetItemFile::parse(body)?.write()?.len(),
        Kind::KillStatus => KillStatusFile::parse(body)?.write().len(),
        Kind::NpcQuest => match NpcQuestFile::parse(body) {
            Ok(file) => file.write().len(),
            Err(_) if npc_quest_old::is_old(body) => body.len(),
            Err(e) => return Err(e),
        },
        Kind::DualLayerClothes => plain_tables::clothes_length(body)?,
        Kind::GuildHouse => body.len(),
        Kind::PriestTalk => PriestTalkFile::parse(body)?.write().len(),
        Kind::MonsterEx => MonsterExFile::parse(body)?.write().len(),
    })
}

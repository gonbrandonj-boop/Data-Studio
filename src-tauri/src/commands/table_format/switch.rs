//! The open table's format changed in place, as shStudio's Tools > Format menu does.
//! The table, as its save writes it with its edits ([`super::source`]), goes through the change
//! ([`episode::change`], with its read-back and promise), keeping its file's envelope; the file that change
//! gives is read again and taken by the session as one edit ([`Session::reread`]): nothing is written, the tab shows
//! unsaved, one Undo gives back the table exactly and Redo takes the change again. Save then writes the new form by the
//! paths that exist: over the disk file, kept first, or as one Replace in the client's change list.
//!
//! In place only when the target is the table's own one file: a target of other or several files (Episode 8's
//! BinarySData) is made by Save a copy.
//!
//! [`Session::reread`]: studio_formats::tables::Session::reread

use std::sync::Arc;

use serde::Serialize;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::episode::{self, Target};
use studio_formats::sdata::{Kind, envelope, file as sdata_file};
use studio_formats::tables::{
    Base, LayoutStore, Session, TableDocument, ep8_checks, legacy_layout, rules,
};
use tauri::State;

use super::{Source, invalid, source};
use crate::commands::table_files::FileFormat;
use crate::commands::tables::{TableState, state_of, with_doc};
use crate::error::CommandResult;
use crate::legacy::{changes_table, save};
use crate::state::{AppState, TableDoc};

/// How a format of the menu is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    /// The open table changes into it.
    Here,
    /// Save a copy makes it: its files are not the table's own one file.
    Copy,
}

/// A format of the menu: one or several targets whose files are the same bytes ([`episode::formats`]), sent back as its
/// first one's id.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuItem {
    pub id: &'static str,
    pub label: String,
    pub note: Option<&'static str>,
    /// The table is in this form now.
    pub current: bool,
    pub how: How,
    /// Several files (Episode 8's BinarySData).
    pub several: bool,
    /// Why it cannot be chosen: the entry is greyed.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatMenu {
    pub items: Vec<MenuItem>,
    /// Whether the table's file is in the envelope, which a change here keeps; `None` when its file is not known.
    pub sealed: Option<bool>,
}

/// What a change of format in place did, or on a dry run would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Switched {
    /// What the format cannot hold, a line each (33a's list).
    pub lost: Vec<String>,
    pub filled: Vec<String>,
    /// What becomes of each field of a record, the worst first; none where the table has no such account.
    pub fields: Vec<super::FieldFared>,
    /// The table is in that form already: nothing changes.
    pub same: bool,
    /// The table's revision the check saw: the change is taken only while it is the same.
    pub revision: u64,
    /// After the change; none on a dry run.
    pub state: Option<TableState>,
    /// What Save will say: the client reads its file in another form ([`client_warning`]).
    pub warning: Option<String>,
    /// The SHA-256 of the file the rest was filled in from, which the change itself must find again.
    pub base: Option<String>,
}

/// Said for a form whose rules go with it.
const OLD_RULES: &str = "this table's rules go with its format: use Save a copy for another one";

/// Said when the table changed between the check and the change.
pub(super) const CHANGED: &str = "the table changed since its format was checked: nothing was changed, so choose the format again";

fn leaf(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or_default()
}

/// The small table Episode 8's BinarySData file `data` is.
pub(super) fn small_db(data: &str) -> Option<Kind> {
    match data {
        "DBItemSellData" => Some(Kind::Cash),
        "DBSetItemData" => Some(Kind::SetItem),
        "DBDualLayerClothesData" => Some(Kind::DualLayerClothes),
        _ => None,
    }
}

/// The kind of table Episode 8's BinarySData data file of `format` holds: DBItemData, DBSkillData, DBNpcSkillData,
/// DBMonsterData, NpcQuest, DBItemSellData, DBSetItemData or DBDualLayerClothesData.
pub(super) fn ep8_kind(format: Ep8Format) -> Option<Kind> {
    match format.data {
        "DBItemData" => Some(Kind::Item),
        "DBMonsterData" => Some(Kind::Monster),
        "NpcQuest" => Some(Kind::NpcQuest),
        data => format.half().or(small_db(data)),
    }
}

/// The name of Episode 8's BinarySData data file an old client's table `doc` is (`DBItemData.SData`), as
/// `legacy/exact.rs` names it in the client's code page; `None` for any other table.
fn client_ep8(doc: &TableDoc) -> Option<(&str, Ep8Format)> {
    if doc.file.is_some() || doc.session.doc.layout_id != legacy_layout::LAYOUT {
        return None;
    }
    let name = leaf(&doc.title);
    match Ep8Format::of_name(name, doc.session.code_page)? {
        (format, false) if format.data != "NpcQuest" => Some((name, format)),
        _ => None,
    }
}

/// The kind of table `doc` is when it has other episodes' formats: an `.SData` or one of Episode 8's BinarySData tables
/// ([`ep8_kind`]) opened from the disk, or an old client's table read through the built-in layout, Episode 8's
/// BinarySData tables there too.
pub(crate) fn kind_of(doc: &TableDoc) -> Option<Kind> {
    let kind = match &doc.file {
        Some(file) => match file.format {
            FileFormat::SData(f) => Some(f.kind),
            FileFormat::Ep8(f) => ep8_kind(f),
            _ => None,
        },
        // A client's quests have the menu, every other form made by Save a copy ([`format_menu`]).
        None if doc.session.doc.layout_id == legacy_layout::LAYOUT => {
            let ep8 = client_ep8(doc).and_then(|(_, format)| ep8_kind(format));
            Kind::of_file(leaf(&doc.title)).or(ep8)
        }
        None => None,
    }?;
    (!episode::targets(kind).is_empty()).then_some(kind)
}

/// The table's one file and its name, as [`super::source`] gives it, and for a client's table the entry's bytes;
/// refused for a table of several files.
fn one_file(source: Source) -> CommandResult<(String, Vec<u8>, Option<Vec<u8>>)> {
    match source {
        Source::Client { file, was, own } => Ok((leaf(&file).to_owned(), own, Some(was))),
        Source::File { mut files } if files.len() == 1 => {
            let (name, bytes) = files.remove(0);
            Ok((name, bytes, None))
        }
        Source::File { .. } => Err(invalid(
            "this table is several files (Episode 8's BinarySData): use Save a copy for another format",
        )),
    }
}

/// The open table `table_id`'s Format menu: every format of its kind, those of the same bytes as one, its own ticked
/// (one), each changed here or by Save a copy, greyed with the reason when it cannot be chosen.
#[tauri::command]
pub async fn table_format_menu(
    state: State<'_, AppState>,
    table_id: u64,
) -> CommandResult<FormatMenu> {
    format_menu(&state, table_id)
}

pub(crate) fn format_menu(state: &AppState, table_id: u64) -> CommandResult<FormatMenu> {
    let (kind, why, old, ep8, name) = with_doc(state, table_id, |doc| {
        let why = doc.older.clone().or_else(|| {
            (!doc.session.editable()).then(|| "this table is shown read-only".to_owned())
        });
        let ep8 = client_ep8(doc).map(|(name, _)| name.to_owned());
        Ok((
            kind_of(doc),
            why,
            old_rules(&doc.session),
            ep8,
            leaf(&doc.title).to_owned(),
        ))
    })?;
    // A client's quests read as Episode 8's pair tick that form, as the table was read; a pair
    // that cannot be told ticks nothing, and `source` below greys every item with its reason.
    let paired = kind == Some(Kind::NpcQuest)
        && matches!(changes_table::read_as_pair(state, table_id), Ok(true));
    let ep8 = ep8.or(paired.then_some(name));
    let Some(kind) = kind else {
        return super::raw::menu(state, table_id, why);
    };
    let (files, why) = match source(state, table_id) {
        Ok((_, Source::Client { file, own, .. })) => (vec![(leaf(&file).to_owned(), own)], why),
        Ok((_, Source::File { files })) => (files, why),
        Err(e) => (Vec::new(), Some(e.message)),
    };
    let form = episode::form(kind, &files);
    let one = match &files[..] {
        [(name, bytes)] => Some((name.as_str(), envelope::is_enveloped(bytes))),
        _ => None,
    };
    let formats = episode::formats(kind);
    // The formats of the table's form; a client's Episode 8 table, its quests' pair too, also by its name, which
    // ticks it when its files cannot be read as a source.
    let alike = |f: &[&Target]| {
        form.as_ref()
            .is_some_and(|form| form.targets.contains(&f[0].id))
            || ep8.as_deref().is_some_and(|name| {
                let base = episode::base_of(kind, f[0].id);
                base.first()
                    .is_some_and(|data| data.eq_ignore_ascii_case(name))
            })
    };
    // One is the table's, of its form's the one of its file's envelope (a plain 81-byte Item.SData is
    // Episode 4's, a sealed one Episode 5's), else the first.
    let envelope = one.map(|(_, sealed)| sealed);
    let of_envelope = |f: &[&Target]| envelope == Some(episode::sealed(f[0].episode, f[0].file));
    let mine = (formats.iter().position(|f| alike(f) && of_envelope(f)))
        .or_else(|| formats.iter().position(|f| alike(f)));
    let items = formats.iter().enumerate().map(|(at, f)| {
        let t = f[0];
        let current = mine == Some(at);
        let several = !episode::base_of(kind, t.id).is_empty();
        // A form whose rules go with it (Episode 4's and 5's skills), to or from, changes by Save a copy.
        let own_rules = !old && !episode::old_rules(kind, t.id);
        // Another envelope of the table's form is Save a copy's: a change here keeps the envelope.
        let here = one.is_some_and(|(name, _)| name.eq_ignore_ascii_case(t.file))
            && !several
            && own_rules
            && (current || !alike(f));
        MenuItem {
            id: t.id,
            label: episode::label_of(f),
            note: f.iter().find_map(|t| t.note),
            current,
            how: if here { How::Here } else { How::Copy },
            several,
            reason: why.clone(),
        }
    });
    Ok(FormatMenu {
        items: items.collect(),
        sealed: one.map(|(_, sealed)| sealed),
    })
}

/// The open table `table_id` changed into the format `target` in place; with `dry`, nothing changes and the result
/// says what the format cannot hold. `seen`: the revision a dry run gave, refused when the table changed since.
#[tauri::command]
pub async fn table_switch_format(
    state: State<'_, AppState>,
    table_id: u64,
    target: String,
    dry: bool,
    seen: Option<u64>,
) -> CommandResult<Switched> {
    switch_format(&state, table_id, &target, dry, seen)
}

pub(crate) fn switch_format(
    state: &AppState,
    table_id: u64,
    target: &str,
    dry: bool,
    seen: Option<u64>,
) -> CommandResult<Switched> {
    let (revision, old) = with_doc(state, table_id, |doc| {
        Ok((doc.session.revision(), old_rules(&doc.session)))
    })?;
    if seen.is_some_and(|seen| seen != revision) {
        return Err(invalid(CHANGED));
    }
    if let Some(raw) = super::raw::of(state, table_id)? {
        return super::raw::switch(state, table_id, raw, target, dry, revision);
    }
    let (kind, source) = source(state, table_id)?;
    // Refused before any list is shown, as the menu sends such a form to Save a copy.
    if old || episode::old_rules(kind, target) {
        return Err(invalid(OLD_RULES));
    }
    let (name, own, was) = one_file(source)?;
    let found = episode::targets(kind).iter().find(|t| t.id == target);
    if let Some(t) = found
        && (!t.file.eq_ignore_ascii_case(&name) || !episode::base_of(kind, target).is_empty())
    {
        return Err(invalid(format!(
            "{} is written as {} and this table is {name}: use Save a copy for it",
            t.label,
            episode::base_of(kind, target)
                .first()
                .map_or(t.file, String::as_str)
        )));
    }
    // The file keeps its own envelope, as a Replace keeps its entry's.
    let sealed = Some(envelope::is_enveloped(&own));
    let change = episode::change(kind, &[(name.clone(), own)], target, sealed, &[])?;
    let mut shown = Switched {
        lost: change.lost.iter().map(episode::Lost::line).collect(),
        filled: change.filled.clone(),
        fields: super::fared(&change.fields),
        same: change.same,
        revision,
        state: None,
        warning: None,
        base: None,
    };
    if dry {
        return Ok(shown);
    }
    let [out] = &change.outputs[..] else {
        return Err(invalid(
            "this format is not one file: use Save a copy for it",
        ));
    };
    let bytes: Arc<[u8]> = out.bytes.clone().into();
    let now = with_doc(state, table_id, |doc| {
        if let Some(why) = &doc.older {
            return Err(invalid(why.clone()));
        }
        if doc.session.revision() != revision {
            return Err(invalid(CHANGED));
        }
        if !change.same {
            take(doc, &name, bytes, was)?;
        }
        Ok(state_of(&doc.session))
    })?;
    shown.state = Some(now);
    // The change is made: a check that fails says so (Save then asks), never that the change failed.
    shown.warning = said(state, table_id);
    Ok(shown)
}

/// The table `doc` read again from `bytes`, its file `name` in the new form, as one edit; `was`, an old client's entry,
/// is the file its save started from before a first change (a disk file's is kept by the file itself).
fn take(
    doc: &mut TableDoc,
    name: &str,
    bytes: Arc<[u8]>,
    was: Option<Vec<u8>>,
) -> CommandResult<()> {
    let session = &doc.session;
    let (layout, page) = (session.doc.layout_id, session.code_page);
    let layouts: Arc<LayoutStore> = match &doc.file {
        Some(file) => file.layouts.clone(),
        None => Arc::new(legacy_layout::store()?),
    };
    let read = |file: Arc<[u8]>| -> CommandResult<(TableDocument, Base)> {
        let (table, format) = sdata_file::open(name, &file, layout, &layouts, page)?;
        Ok((
            TableDocument::decode(&table, &layouts)?,
            Base {
                file,
                format: Some(format),
            },
        ))
    };
    let (table, base) = read(bytes)?;
    // Episode 4's and 5's skills and quests are edited under their form's own rules, which a change here would
    // keep or miss: such a table changes by Save a copy (the menu sends it there first).
    if base.format.is_some_and(|f| f.old.is_some()) || old_rules(session) {
        return Err(invalid(OLD_RULES));
    }
    let was = match was.filter(|_| session.base().is_none()) {
        Some(was) => Some(read(was.into())?.1),
        None => None,
    };
    Ok(doc.session.reread(table, Some(base), was)?)
}

/// Whether `session` is edited under its form's own rules (Episode 4's and 5's skills and quests).
fn old_rules(session: &Session) -> bool {
    let id = &session.doc.schema_id;
    let own = session.rules.map(std::ptr::from_ref);
    // Episode 8's checks of its own files only tell: the form is the same.
    let ep8 = ep8_checks::rules(id).map(std::ptr::from_ref);
    own != rules::rules_for(id).map(std::ptr::from_ref) && (own.is_none() || own != ep8)
}

/// What Save says before an old client's table goes into its change list in a form its client does not read its file
/// in: a client whose index is Episode 8's ([`save::episode_of`]) reads that episode's form and is named so;
/// any other reads the form of its own entry in data.saf; none is guessed. `None` for a table of no client, or in the
/// client's form. A check that fails gives words that say so: Save asks then too.
#[tauri::command]
pub async fn table_format_warning(
    state: State<'_, AppState>,
    table_id: u64,
) -> CommandResult<Option<String>> {
    Ok(said(&state, table_id))
}

/// [`client_warning`], or the words of a check that failed.
pub(crate) fn said(state: &AppState, table_id: u64) -> Option<String> {
    client_warning(state, table_id).unwrap_or_else(|e| {
        Some(format!(
            "The studio could not check which format this client reads ({}).",
            e.message
        ))
    })
}

pub(crate) fn client_warning(state: &AppState, table_id: u64) -> CommandResult<Option<String>> {
    // A client's Episode 8 table never changes form in place: it is saved in its own, so nothing is asked.
    let client = with_doc(state, table_id, |doc| {
        let kind = kind_of(doc).filter(|_| client_ep8(doc).is_none());
        Ok(kind.zip(changes_table::client_table(state, doc)))
    })?;
    // Quests have no row length to tell a form by, and Episode 8's pair is saved in its own.
    if let Some((Kind::NpcQuest, _)) = client {
        return Ok(None);
    }
    let Some((kind, (archive_id, entry))) = client else {
        return super::raw::client_warning(state, table_id);
    };
    let (_, Source::Client { file, own, .. }) = source(state, table_id)? else {
        return Ok(None);
    };
    let archive = state.archive(archive_id)?;
    let named = save::episode_of(archive.pack.client().index());
    let name = leaf(&file);
    // The bytes a row and, for skills, the levels: Episode 4's and 5's skills have rows of one length.
    let shape = |bytes: Vec<u8>| {
        let form = episode::form(kind, &[(name.to_owned(), bytes)])?;
        Some((form.row?, form.levels))
    };
    // An episode named by its index reads its own form, whatever its data.saf holds now.
    let read = |e: u32| {
        let target = format!("ep{e}");
        Some((
            episode::row_of(kind, &target)?,
            episode::levels_of(kind, &target),
        ))
    };
    let theirs = match named.and_then(read) {
        Some(shape) => Some(shape),
        None => shape(archive.pack.read_entry(entry)?),
    };
    let (Some(theirs), Some(ours)) = (theirs, shape(own)) else {
        return Ok(None);
    };
    let what = match (theirs, ours) {
        ((theirs, _), (ours, _)) if theirs != ours => {
            format!("as {theirs} bytes a row; you are saving {ours} bytes a row")
        }
        ((_, Some(theirs)), (_, Some(ours))) if theirs != ours => {
            format!("with {theirs} levels a skill; you are saving {ours}")
        }
        _ => return Ok(None),
    };
    let client = named.map_or_else(
        || "This client".to_owned(),
        |e| format!("This EP{e} client"),
    );
    Ok(Some(format!("{client} reads {name} {what}.")))
}

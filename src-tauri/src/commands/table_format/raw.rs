//! An old client's character file in its other formats: a `.MON` model
//! list as MO2 or MO4 (an MO3 one is a source only), an `.ITM` weapon list as ITM or IT2 (a pandaIT2 one is a source
//! only). Every format is made from the table's own save, its edits included ([`raw_file::write_over`]).
//!
//! Save in another format ([`super::format_targets`], [`super::change_format`]) writes it as a new file or as one
//! Replace of its client's entry. IT2 takes where each body holds each weapon from Episode 8's file of the same name, in
//! a folder the user chooses: a row that file does not hold alike refuses the change by name.
//!
//! The Format menu changes the open table into any other format in place ([`switch`]): the table is
//! read again from the file that dialog makes, as one edit, and its save starts from that file (`Session::base`, whose
//! format is `None` for these files). IT2 needs Episode 8's file, so the menu sends it to the dialog.

use std::path::Path;
use std::sync::Arc;

use studio_formats::sdata::Output;
use studio_formats::sdata::episode::{Change, Lost};
use studio_formats::tables::legacy_layout::{self, LAYOUT};
use studio_formats::tables::{Base, LayoutStore, TableDocument, raw_file};

use super::switch::{CHANGED, FormatMenu, How, MenuItem, Switched, said};
use super::{FormatResult, FormatTarget, FormatTargets, FormatTo, invalid, shown, write_new};
use crate::commands::table_files::FileFormat;
use crate::commands::tables::{state_of, with_doc};
use crate::error::CommandResult;
use crate::legacy::changes_table::{self, ClientBytes};
use crate::state::{AppState, TableDoc};

/// A character file's format: its table, what the dialog sends back, the file's signature, its label and its note.
pub(super) type Format = (
    [u8; 4],
    &'static str,
    &'static [u8],
    &'static str,
    &'static str,
);

pub(super) const FORMATS: [Format; 4] = [
    (
        *b"MON_",
        "mo2",
        b"MO2",
        "Model list (.MON, MO2)",
        "Without effect file 5",
    ),
    (
        *b"MON_",
        "mo4",
        b"MO4",
        "Model list (.MON, MO4)",
        "With room for effect file 5",
    ),
    (
        *b"ITM_",
        "itm",
        b"ITM",
        "Model list (.ITM, ITM)",
        "Without where each body holds the weapon",
    ),
    (
        *b"ITM_",
        "it2",
        b"IT2",
        "Model list (.ITM, IT2)",
        "Held where Episode 8's file of this name holds each weapon",
    ),
];

/// The formats a character file becomes, by its signature: MO3 and pandaIT2 are sources only, and IT2 is made from ITM.
const OTHERS: [(&[u8], &[&str]); 6] = [
    (b"MO2", &["mo4"]),
    (b"MO3", &["mo2", "mo4"]),
    (b"MO4", &["mo2"]),
    (b"ITM", &["it2"]),
    (b"IT2", &["itm"]),
    (b"pandaIT2", &["itm"]),
];

/// A character file open as a table.
pub(super) struct Raw {
    /// The file's name (`01.ITM`).
    name: String,
    schema_id: [u8; 4],
    /// The table's own save, its edits in it, in the form its save writes now: a file of that form.
    own: Vec<u8>,
    /// An old client's file: its name in the client and the entry's bytes ([`changes_table::client_bytes`]).
    client: Option<ClientBytes>,
    /// The table changed format in place: its save starts from that file.
    switched: bool,
}

/// Whether `doc` is a `.MON` or `.ITM` file: one on the disk, or an old client's read through the built-in layout.
pub(crate) fn has_formats(doc: &TableDoc) -> bool {
    let raw = matches!(&doc.session.doc.schema_id, b"MON_" | b"ITM_");
    let own = match &doc.file {
        Some(file) => matches!(file.format, FileFormat::Raw),
        None => doc.session.doc.layout_id == LAYOUT,
    };
    raw && own
}

/// The table `table_id` when it is a `.MON` or `.ITM` file of the disk or of an old client; `None` for any other.
pub(super) fn of(state: &AppState, table_id: u64) -> CommandResult<Option<Raw>> {
    let found = with_doc(state, table_id, |doc| {
        if !has_formats(doc) {
            return Ok(None);
        }
        let session = &doc.session;
        let (schema_id, switched) = (session.doc.schema_id, session.base().is_some());
        let disk = match &doc.file {
            // As its Save writes it (`table_files::own_bytes`).
            Some(file) => {
                let from = file.now(session).1;
                let own = raw_file::write_as(&session.doc, &from, None, &mut Vec::new())?;
                let name = file.data.path.file_name().unwrap_or_default();
                Some((name.to_string_lossy().into_owned(), own))
            }
            None if changes_table::client_table(state, doc).is_some() => None,
            None => return Ok(None),
        };
        Ok(Some((schema_id, switched, disk)))
    })?;
    let Some((schema_id, switched, disk)) = found else {
        return Ok(None);
    };
    let raw = |name, own, client| Raw {
        name,
        schema_id,
        own,
        client,
        switched,
    };
    Ok(match disk {
        Some((name, own)) => Some(raw(name, own, None)),
        None => changes_table::client_bytes(state, table_id)?.map(|client| {
            let name = client.file.rsplit(['\\', '/']).next().unwrap_or_default();
            raw(name.to_owned(), client.own.clone(), Some(client))
        }),
    })
}

/// The signature of a character file: `pandaIT2`, else its first three bytes.
fn signature(bytes: &[u8]) -> &[u8] {
    let length = if bytes.starts_with(b"panda") { 8 } else { 3 };
    &bytes[..length.min(bytes.len())]
}

/// The formats a file in the form of `own` becomes.
fn others(own: &[u8]) -> impl Iterator<Item = &'static Format> {
    let found = OTHERS.iter().find(|(s, _)| *s == signature(own));
    let ids = found.map_or(&[][..], |(_, ids)| *ids);
    FORMATS.iter().filter(move |f| ids.contains(&f.1))
}

/// The signature of the format `target`, one the table becomes; refused for any other.
fn target_of(raw: &Raw, target: &str) -> CommandResult<&'static [u8]> {
    match others(&raw.own).find(|f| f.1 == target) {
        Some(&(_, _, signature, _, _)) => Ok(signature),
        None => Err(invalid(format!(
            "{} cannot be changed into the format \"{target}\" here",
            raw.name
        ))),
    }
}

pub(super) fn targets(raw: Raw) -> FormatTargets {
    let target = |&(schema_id, id, _, label, note): &Format| FormatTarget {
        id,
        label: label.to_owned(),
        file: if schema_id == *b"MON_" {
            ".MON"
        } else {
            ".ITM"
        },
        note: Some(note),
        base: match id {
            "it2" => vec![raw.name.clone()],
            _ => Vec::new(),
        },
        replaces: None,
        sealed: None,
    };
    FormatTargets {
        targets: others(&raw.own).map(target).collect(),
        client: raw.client.map(|c| c.file),
    }
}

/// Episode 8's file `name` in `dir`, which an IT2 file takes each row's places from.
fn base_file(dir: &Path, name: &str) -> CommandResult<Vec<u8>> {
    std::fs::read(studio_formats::disk::below(dir, name)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => invalid(format!(
            "{} has no {name}: choose the folder of Episode 8's {name}",
            dir.display()
        )),
        _ => invalid(format!("{name} cannot be read: {e}")),
    })
}

/// What the format fills in that the file has none of, with its value and why.
fn filled(raw: &Raw, signature: &[u8]) -> Vec<String> {
    match signature {
        b"MO4" if raw.own.starts_with(b"MO2") => vec![
            "Effect file 5: an empty name (none) in every model, as each model of an MO4 file has one".to_owned(),
        ],
        b"IT2" => vec![format!(
            "Where each body holds each weapon: the places of the same row in Episode 8's {}, which names the same \
             mesh and texture",
            raw.name
        )],
        _ => Vec::new(),
    }
}

/// `own`, a whole file of the table `schema_id`, read through the built-in layout.
fn read(schema_id: [u8; 4], own: &[u8], store: &LayoutStore) -> CommandResult<TableDocument> {
    let table = raw_file::open(schema_id, own, LAYOUT, store)?;
    Ok(TableDocument::decode(&table, store)?)
}

/// The table's own save `own` in the format `signature` (over `base` for IT2), and what that format leaves out: what
/// Save in another format writes, and what a change in place reads again.
fn made(
    schema_id: [u8; 4],
    own: &[u8],
    signature: &[u8],
    base: Option<&[u8]>,
) -> CommandResult<(Vec<u8>, Vec<String>)> {
    let store = legacy_layout::store()?;
    let mut notes = Vec::new();
    let doc = read(schema_id, own, &store)?;
    let bytes = raw_file::write_over(&doc, own, signature, base, &mut notes)?;
    Ok((bytes, notes))
}

/// Whether the file `made`, read again, holds every value of the table whose own save is `own`.
fn holds_all(schema_id: [u8; 4], own: &[u8], made: &[u8]) -> CommandResult<bool> {
    let store = legacy_layout::store()?;
    Ok(read(schema_id, own, &store)?.root == read(schema_id, made, &store)?.root)
}

/// The character file `raw`, open as `table_id`, in the format `target`, written `to` a new file or its client.
pub(super) fn change(
    state: &AppState,
    table_id: u64,
    raw: Raw,
    target: &str,
    to: &FormatTo,
    dry: bool,
) -> CommandResult<FormatResult> {
    let signature = target_of(&raw, target)?;
    let dir = match to {
        FormatTo::NewFile { base, .. } => base.as_deref(),
        FormatTo::ClientOver { base } => Some(base.as_path()),
        FormatTo::Client => None,
    };
    let base = match (signature, dir) {
        (b"IT2", Some(dir)) => Some(base_file(dir, &raw.name)?),
        (b"IT2", None) => {
            return Err(invalid(format!(
                "choose the folder of Episode 8's {}: it says where each body holds each weapon",
                raw.name
            )));
        }
        _ => None,
    };
    let (bytes, notes) = made(raw.schema_id, &raw.own, signature, base.as_deref())?;
    let lost = |what| Lost {
        what,
        count: 0,
        rows: Vec::new(),
        unit: "row",
    };
    let change = Change {
        outputs: vec![Output {
            name: raw.name.clone(),
            bytes,
        }],
        lost: notes.into_iter().map(lost).collect(),
        filled: filled(&raw, signature),
        same: false,
        fields: Vec::new(),
    };
    if let FormatTo::NewFile { dir, .. } = to {
        let Some(dir) = dir.as_deref().filter(|_| !dry) else {
            return Ok(shown(&change, Vec::new(), None));
        };
        let written = write_new(state, &change, dir)?;
        return Ok(shown(&change, written, None));
    }
    if raw.client.is_none() {
        return Err(invalid(
            "this table is a file on the disk, not a client's: save it as a new file",
        ));
    }
    if dry {
        return Ok(shown(&change, Vec::new(), None));
    }
    let (schema_id, switched) = (raw.schema_id, raw.switched);
    let staged = changes_table::stage_converted(state, table_id, |_, own| {
        // Made from the table as it is when it is staged.
        let (bytes, _) = made(schema_id, own, signature, base.as_deref())?;
        // A file that holds every value of the table is the table's own from now on; after a change in
        // place the table keeps the file its save starts from.
        let taken = !switched && holds_all(schema_id, own, &bytes)?;
        Ok((bytes, taken))
    })?;
    Ok(shown(&change, Vec::new(), staged))
}

/// The character file `raw`, open as `table_id`, changed into `target` in
/// place: the table read again from the file Save in another format makes of it, as one edit (one Undo), its save
/// starting from that file. With `dry`, nothing changes and the result lists what the format leaves out and fills in.
/// `revision`: the table's when the menu's command started; refused when it changed since.
pub(super) fn switch(
    state: &AppState,
    table_id: u64,
    raw: Raw,
    target: &str,
    dry: bool,
    revision: u64,
) -> CommandResult<Switched> {
    let signature = target_of(&raw, target)?;
    if signature == b"IT2" {
        return Err(invalid(format!(
            "an IT2 file takes where each body holds each weapon from Episode 8's {}: use Save in another format for it",
            raw.name
        )));
    }
    let (bytes, lost) = made(raw.schema_id, &raw.own, signature, None)?;
    let mut shown = Switched {
        lost,
        filled: filled(&raw, signature),
        fields: Vec::new(),
        same: false,
        revision,
        state: None,
        warning: None,
        base: None,
    };
    if dry {
        return Ok(shown);
    }
    let now = with_doc(state, table_id, |doc| {
        if let Some(why) = &doc.older {
            return Err(invalid(why.clone()));
        }
        if doc.session.revision() != revision {
            return Err(invalid(CHANGED));
        }
        // Read as the table was: with its layouts and its layout.
        let layouts: Arc<LayoutStore> = match &doc.file {
            Some(file) => file.layouts.clone(),
            None => Arc::new(legacy_layout::store()?),
        };
        let layout = doc.session.doc.layout_id;
        let table = raw_file::open(raw.schema_id, &bytes, layout, &layouts)?;
        let table = TableDocument::decode(&table, &layouts)?;
        // A client's entry is the file its save started from before a first change; a disk file keeps its own.
        let first = doc.session.base().is_none();
        let was = raw.client.as_ref().filter(|_| first).map(|c| Base {
            file: c.was.clone().into(),
            format: None,
        });
        let base = Base {
            file: bytes.into(),
            format: None,
        };
        doc.session.reread(table, Some(base), was)?;
        Ok(state_of(&doc.session))
    })?;
    shown.state = Some(now);
    // The change is made: a check that fails says so (Save then asks), never that the change failed.
    shown.warning = said(state, table_id);
    Ok(shown)
}

/// What Save says before a client's character file goes into its change list in another format than the client's own
/// file in data.saf: the two formats, none guessed. `None` when they are the same, and for any other
/// table.
pub(super) fn client_warning(state: &AppState, table_id: u64) -> CommandResult<Option<String>> {
    let client = with_doc(state, table_id, |doc| {
        Ok(changes_table::client_table(state, doc).filter(|_| has_formats(doc)))
    })?;
    let Some((archive_id, entry)) = client else {
        return Ok(None);
    };
    let Some(raw) = of(state, table_id)? else {
        return Ok(None);
    };
    let theirs = state.archive(archive_id)?.pack.read_entry(entry)?;
    let (theirs, ours) = (signature(&theirs), signature(&raw.own));
    if theirs == ours {
        return Ok(None);
    }
    let text = |s: &[u8]| String::from_utf8_lossy(s).into_owned();
    Ok(Some(format!(
        "This client's data.saf holds {} as {}; you are saving {}.",
        raw.name,
        text(theirs),
        text(ours)
    )))
}

/// The Format menu of a character file `table_id`: its formats, its own ticked, each other one changed here
/// but IT2, which Save in another format makes; `why` greys them all.
pub(super) fn menu(
    state: &AppState,
    table_id: u64,
    why: Option<String>,
) -> CommandResult<FormatMenu> {
    let schema_id = with_doc(state, table_id, |doc| {
        Ok(has_formats(doc).then_some(doc.session.doc.schema_id))
    })?;
    let Some(schema_id) = schema_id else {
        return Ok(FormatMenu::default());
    };
    let (own, why) = match of(state, table_id) {
        Ok(raw) => (raw.map(|r| r.own).unwrap_or_default(), why),
        Err(e) => (Vec::new(), Some(e.message)),
    };
    let items = FORMATS.iter().filter(|f| f.0 == schema_id).map(|f| {
        let (_, id, form, label, note) = *f;
        let current = signature(&own) == form;
        let made = current || others(&own).any(|o| o.1 == id);
        MenuItem {
            id,
            label: label.to_owned(),
            note: Some(note),
            current,
            how: if id == "it2" { How::Copy } else { How::Here },
            several: false,
            reason: why.clone().or_else(|| {
                (!made).then(|| format!("{label} is not made from this file's format"))
            }),
        }
    });
    Ok(FormatMenu {
        items: items.collect(),
        sealed: None,
    })
}

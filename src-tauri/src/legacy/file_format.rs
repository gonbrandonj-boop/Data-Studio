//! A client's clip, effect, `.Seff`, character mesh or cloak in another form of its format (plan 2026-12-15, T4): the
//! forms, and the file made in one as one Replace of the client's change list, where it is taken back too. Nothing is
//! held open: each call reads the file as the change list has it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::legacy::respell::{self, Respelled};
use studio_formats::legacy::{Reader, convert, reader_of};
use tauri::AppHandle;

use super::changes::{self, ClientChanges};
use super::route::bytes_now;
use crate::commands::table_format::switch::{FormatMenu, How, MenuItem};
use crate::error::{CommandError, CommandResult};
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// What the game reads a file as, by its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Clip,
    Effect,
    Seff,
    Mesh(Reader),
}

/// A form: its id, its label, its note, and whether a file that starts with these bytes has it.
struct Form(
    &'static str,
    &'static str,
    Option<&'static str>,
    fn(&[u8]) -> bool,
);

/// As many of a file's first bytes as tell its form.
const HEAD: usize = 8;

fn lead(head: &[u8]) -> i32 {
    head.first_chunk().map_or(-1, |b| i32::from_le_bytes(*b))
}

const CLIP: &[Form] = &[
    Form("ani", "Clip (.ANI, no signature)", None, |h| {
        !h.starts_with(b"ANI_")
    }),
    Form("ani_v2", "Clip (.ANI, ANI_V2)", None, |h| {
        h.starts_with(b"ANI_V2")
    }),
];
const EFFECT: &[Form] = &[
    Form("EFT", "Effect (.EFT, EFT)", None, |h| h.starts_with(b"EFT")),
    Form("EF2", "Effect (.EFT, EF2)", Some("Read as EFT is"), |h| {
        h.starts_with(b"EF2")
    }),
    Form(
        "EF3",
        "Effect (.EFT, EF3)",
        Some("A record can be drawn on the ground, and a mesh can hide what is behind it"),
        |h| h.starts_with(b"EF3"),
    ),
];
const SEFF: &[Form] = &[
    Form("5", "Effect (.Seff, format 5)", None, |h| lead(h) == 5),
    Form(
        "7",
        "Effect (.Seff, format 7)",
        Some("One more word in each emitter, which the client does not use"),
        |h| lead(h) == 7,
    ),
];
const MESH: &[Form] = &[
    Form(
        "333",
        "Mesh (.3DC, 333)",
        Some("One weight in each vertex"),
        |h| (0..=333).contains(&lead(h)),
    ),
    Form(
        "444",
        "Mesh (.3DC, 444)",
        Some("Three weights in each vertex"),
        |h| lead(h) == 444,
    ),
];

impl Kind {
    fn of(path: &str) -> Option<Self> {
        let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
        Some(match (ext.as_str(), reader_of(path)) {
            ("ani", _) => Self::Clip,
            ("eft", _) => Self::Effect,
            ("seff", _) => Self::Seff,
            (_, Some(r @ (Reader::Character | Reader::Cloth))) => Self::Mesh(r),
            _ => return None,
        })
    }

    fn forms(self) -> &'static [Form] {
        match self {
            Self::Clip => CLIP,
            Self::Effect => EFFECT,
            Self::Seff => SEFF,
            Self::Mesh(_) => MESH,
        }
    }

    /// Its files in words.
    fn word(self) -> &'static str {
        match self {
            Self::Clip => "clip",
            Self::Effect => ".EFT effect",
            Self::Seff => ".Seff effect",
            Self::Mesh(Reader::Cloth) => "cloak",
            Self::Mesh(_) => "character mesh",
        }
    }

    /// Its form `id`.
    fn form(self, id: &str) -> CommandResult<&'static Form> {
        (self.forms().iter().find(|f| f.0 == id))
            .ok_or_else(|| refuse(format!("A {} has no format \"{id}\" here", self.word())))
    }

    /// `bytes` in the form `id`, one of its own.
    fn made(self, bytes: &[u8], id: &str) -> CommandResult<Respelled> {
        Ok(match self {
            Self::Clip => respell::clip(bytes, id == "ani_v2")?,
            Self::Effect => respell::eft(bytes, id)?,
            Self::Seff => respell::seff(bytes, if id == "5" { 5 } else { 7 })?,
            Self::Mesh(reader) => {
                let three = id == "444";
                let made = convert::layout(reader, bytes, if three { 444 } else { 333 })?;
                let filled = "The second and third weight of every vertex, as the client works them out from the first";
                Respelled {
                    bytes: made.bytes,
                    lost: made.notes,
                    filled: three.then(|| filled.to_owned()).into_iter().collect(),
                    notes: Vec::new(),
                }
            }
        })
    }
}

/// The kind of the file at `entry` of the open client `archive`.
fn kind_at(archive: &OpenArchive, entry: usize) -> CommandResult<Kind> {
    let title = archive.pack.display_name(entry);
    Kind::of(&title).ok_or_else(|| refuse(format!("{title} has no other format")))
}

/// The forms of the file at `entry` of the client `archive_id`, its own ticked, one it cannot become greyed with the
/// reason.
#[tauri::command]
pub async fn file_format_menu(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<FormatMenu> {
    on_state(&app, move |state| menu(state, archive_id, entry)).await
}

/// [`file_format_menu`] on the app state.
pub(crate) fn menu(state: &AppState, archive_id: u64, entry: usize) -> CommandResult<FormatMenu> {
    let archive = state.archive(archive_id)?;
    let kind = kind_at(&archive, entry)?;
    let bytes = bytes_now(state, archive_id, entry)?;
    let items = kind.forms().iter().map(|&Form(id, label, note, has)| {
        let current = has(&bytes);
        let why = (!current).then(|| kind.made(&bytes, id).err()).flatten();
        MenuItem {
            id,
            label: label.to_owned(),
            note,
            current,
            how: How::Here,
            several: false,
            reason: why.map(|e| e.message),
        }
    });
    Ok(FormatMenu {
        items: items.collect(),
        sealed: None,
    })
}

/// What a change of a file's form did, or on a dry run would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSwitched {
    pub lost: Vec<String>,
    pub filled: Vec<String>,
    pub notes: Vec<String>,
    /// The SHA-256 of the file it was made from, which the change itself must find again.
    pub base: String,
    /// The change list after the change; none on a dry run.
    pub client: Option<ClientChanges>,
}

/// The file at `entry` of the client `archive_id` in the form `target`, as one Replace of its change list. `seen`: the
/// index the view shows; `base`: the one a dry run gave, refused when the file is another by now. Without `base`, a dry
/// run: nothing changes.
#[tauri::command]
pub async fn file_format_switch(
    app: AppHandle,
    archive_id: u64,
    seen: String,
    entry: usize,
    target: String,
    base: Option<String>,
) -> CommandResult<FileSwitched> {
    on_state(&app, move |state| {
        switch(state, archive_id, &seen, entry, &target, base.as_deref())
    })
    .await
}

/// [`file_format_switch`] on the app state. Refused, nothing is staged.
pub(crate) fn switch(
    state: &AppState,
    archive_id: u64,
    seen: &str,
    entry: usize,
    target: &str,
    base: Option<&str>,
) -> CommandResult<FileSwitched> {
    let archive = changes::client_seen(state, archive_id, seen)?;
    let kind = kind_at(&archive, entry)?;
    kind.form(target)?;
    let Some(base) = base else {
        let was = bytes_now(state, archive_id, entry)?;
        return Ok(shown(kind.made(&was, target)?, &was, None));
    };
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, archive_id, seen)?;
    let was = bytes_now(state, archive_id, entry)?;
    if hex::encode(sha256(&was)) != base {
        return Err(refuse(format!(
            "{} changed since its format was checked: nothing was changed, so choose the format again",
            archive.pack.display_name(entry)
        )));
    }
    let made = kind.made(&was, target)?;
    let client =
        super::own_format::replace_in_list(&work, &archive, archive_id, entry, &made.bytes)?;
    Ok(shown(made, &was, Some(client)))
}

fn shown(made: Respelled, was: &[u8], client: Option<ClientChanges>) -> FileSwitched {
    FileSwitched {
        lost: made.lost,
        filled: made.filled,
        notes: made.notes,
        base: hex::encode(sha256(was)),
        client,
    }
}

/// The warning about a file changed into the form `target` when no file of its kind in the client `archive_id` itself
/// (not its change list) has that form (said, not refused). Asked after the change, which never waits for it: it
/// can read the start of every such file. Nothing to say once the client is closed or shows another index than `seen`.
#[tauri::command]
pub async fn file_format_lacking(
    app: AppHandle,
    archive_id: u64,
    seen: String,
    entry: usize,
    target: String,
) -> CommandResult<Option<String>> {
    on_state(&app, move |state| {
        lacking(state, archive_id, &seen, entry, &target)
    })
    .await
}

/// [`file_format_lacking`] on the app state.
pub(crate) fn lacking(
    state: &AppState,
    archive_id: u64,
    seen: &str,
    entry: usize,
    target: &str,
) -> CommandResult<Option<String>> {
    let Ok(archive) = changes::client_seen(state, archive_id, seen) else {
        return Ok(None);
    };
    let kind = kind_at(&archive, entry)?;
    let form = kind.form(target)?;
    Ok(
        (any_has(state, archive_id, &archive, kind, form) == Some(false)).then(|| {
            format!(
                "No {} of this client is in the format {}: its game may not read it.",
                kind.word(),
                form.1
            )
        }),
    )
}

/// How far the files of one kind in an open client were looked through, and the forms found so far.
#[derive(Clone)]
pub(crate) struct Looked {
    archive: Weak<OpenArchive>,
    next: usize,
    found: Vec<&'static str>,
}

/// What was looked through, by client and kind ([`AppState::file_forms`]).
pub(crate) type FileForms = Mutex<HashMap<(u64, Kind), Looked>>;

/// Whether a file of `kind` in the client itself (not its change list) has the form `id`.
pub(super) fn has_form(
    state: &AppState,
    archive_id: u64,
    archive: &Arc<OpenArchive>,
    kind: Kind,
    id: &str,
) -> CommandResult<bool> {
    any_has(state, archive_id, archive, kind, kind.form(id)?).ok_or_else(|| {
        refuse("The client was closed or opened again meanwhile: nothing was changed")
    })
}

/// Whether a file of `kind` in the client itself has `form`, going on where the last look stopped; `None` when the
/// client was closed or opened again meanwhile. A file that cannot be read has none.
fn any_has(
    state: &AppState,
    id: u64,
    archive: &Arc<OpenArchive>,
    kind: Kind,
    form: &Form,
) -> Option<bool> {
    let all = || (state.file_forms.lock()).unwrap_or_else(PoisonError::into_inner);
    let mut looked = (all().get(&(id, kind)).cloned())
        .filter(|l| std::ptr::eq(l.archive.as_ptr(), Arc::as_ptr(archive)))
        .unwrap_or_else(|| Looked {
            archive: Arc::downgrade(archive),
            next: 0,
            found: Vec::new(),
        });
    while !looked.found.contains(&form.0) && looked.next < archive.pack.entries().len() {
        if !(state.archive(id)).is_ok_and(|now| Arc::ptr_eq(&now, archive)) {
            return None;
        }
        let entry = looked.next;
        looked.next += 1;
        if Kind::of(&archive.pack.display_name(entry)) != Some(kind) {
            continue;
        }
        if let Ok(head) = archive.pack.read_entry_prefix(entry, HEAD) {
            let forms = kind.forms().iter().filter(|f| f.3(&head)).map(|f| f.0);
            let new: Vec<_> = forms.filter(|f| !looked.found.contains(f)).collect();
            looked.found.extend(new);
        }
    }
    let has = looked.found.contains(&form.0);
    all().insert((id, kind), looked);
    Some(has)
}

#[cfg(test)]
#[path = "file_format_tests.rs"]
mod tests;

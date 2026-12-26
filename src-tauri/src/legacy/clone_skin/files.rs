//! A look's new files: their names, checked, and their copies, each once.

use studio_formats::legacy::uses::mask_of;
use studio_formats::tables::characters::bad_name;

use super::lists::Kind;
use super::refuse;
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::{self, ChangeList};
use crate::legacy::glb_replace;
use crate::legacy::rebase::{added_copy, refuse_deleted};
use crate::legacy::route::bytes_now;
use crate::legacy::row_files::entry_now;
use crate::state::{AppState, OpenArchive};

/// The most bytes of one file that is copied: the copy is kept with the action, so that Redo can put it back.
pub(super) const MOST_COPIED: usize = 64 << 20;
/// The numbers tried for a name not taken yet: `sword_2.dds` to `sword_99.dds`.
pub(super) const MOST_TRIED: u32 = 99;

/// The file's own name of a path of the client.
pub(super) fn file_of(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

pub(super) fn folder_of(path: &str) -> &str {
    path.rsplit_once('\\').map_or("", |(folder, _)| folder)
}

/// Whether the client, with its change list as it is, has a file at `path`.
pub(super) fn there(state: &AppState, archive: &OpenArchive, id: u64, path: &str) -> bool {
    entry_now(state, archive, path).is_some() || added_copy(state, id, path).is_some()
}

/// A name beside `path` that neither the client nor the list `names` has: `sword_2.dds`.
pub(super) fn free_name(
    state: &AppState,
    archive: &OpenArchive,
    id: u64,
    path: &str,
    names: &[String],
) -> String {
    let name = file_of(path);
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let dot = if ext.is_empty() { "" } else { "." };
    let free = |new: &String| {
        !names.iter().any(|n| n.eq_ignore_ascii_case(new))
            && !there(state, archive, id, &format!("{}\\{new}", folder_of(path)))
    };
    (2..=MOST_TRIED)
        .map(|n| format!("{stem}_{n}{dot}{ext}"))
        .find(free)
        .unwrap_or_else(|| format!("{stem}_copy{dot}{ext}"))
}

/// `name` with `ending` before its extension: `plate.dds` with `2` is `plate_2.dds`.
pub(super) fn with_ending(name: &str, ending: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}_{ending}.{ext}"),
        None => format!("{name}_{ending}"),
    }
}

/// The name of a copy of the file at `old`, as `typed` asks: a weapon's is the name typed, an armour's or a costume's its
/// own with the ending typed.
pub(super) fn named(kind: Kind, old: &str, typed: &str) -> String {
    match kind {
        Kind::Weapon => typed.trim().to_owned(),
        Kind::Armour | Kind::Costume if typed.trim().is_empty() => String::new(),
        Kind::Armour | Kind::Costume => with_ending(file_of(old), typed.trim()),
    }
}

/// The new name `new` for a copy of the file `old`, checked: `kind` is "texture" or "model".
pub(super) fn new_name(
    kind: &str,
    old: &str,
    new: &str,
    names: &[String],
) -> CommandResult<String> {
    let new = new.trim();
    let old = file_of(old);
    if new.is_empty() {
        return Err(refuse(format!("Type a name for the copy's {kind} file")));
    }
    // A list keeps a name as bytes the game reads; plain characters are the same bytes in every code page.
    if !new.is_ascii() {
        return Err(refuse(format!(
            "\"{new}\": use plain letters, digits and signs for a file name"
        )));
    }
    if let Some(why) = bad_name(new.as_bytes()) {
        return Err(refuse(format!("\"{new}\" {why}")));
    }
    changes::name_bytes(new)?;
    let ext = |name: &str| name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match (ext(old), ext(new)) {
        (Some(was), is) if is.as_ref() != Some(&was) => {
            return Err(refuse(format!(
                "\"{new}\" must end in .{was}, as {old} does: the game reads a file by its ending"
            )));
        }
        _ => {}
    }
    if names.iter().any(|n| n.eq_ignore_ascii_case(new)) {
        return Err(refuse(format!(
            "The list names {new} already: choose another name for the copy's {kind} file"
        )));
    }
    Ok(new.to_owned())
}

/// The bytes of the file at `path` as the client has it now, its staged copy if it has one.
pub(super) fn bytes_at(
    state: &AppState,
    archive: &OpenArchive,
    id: u64,
    path: &str,
) -> CommandResult<Vec<u8>> {
    let bytes = match entry_now(state, archive, path) {
        Some(entry) => bytes_now(state, id, entry)?,
        None => {
            let copy = added_copy(state, id, path).ok_or_else(|| {
                refuse(format!(
                    "{path} is not in this client: there is no file to copy"
                ))
            })?;
            std::fs::read(&copy)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", copy.display())))?
        }
    };
    if bytes.len() > MOST_COPIED {
        return Err(refuse(format!(
            "{path} is larger than {} MB: copy it in the client's files instead",
            MOST_COPIED >> 20
        )));
    }
    Ok(bytes)
}

/// The client a copy's files are made in, its change list held and read.
pub(super) struct Client<'a> {
    pub(super) state: &'a AppState,
    pub(super) archive: &'a OpenArchive,
    pub(super) id: u64,
    pub(super) before: &'a ChangeList,
}

impl Client<'_> {
    /// Whether the client, with its change list as it is, has a file at `path`.
    pub(super) fn has(&self, path: &str) -> bool {
        there(self.state, self.archive, self.id, path)
    }

    /// A copy of the file `old` named `new` beside it: its path as the lists name it, its path in the index and, when
    /// `read`, its bytes. Refused where the client or its change list has such a file, or none to copy.
    pub(super) fn copied(
        &self,
        kind: &str,
        old: &str,
        new: &str,
        read: bool,
    ) -> CommandResult<(String, Vec<u8>, Vec<u8>)> {
        let Self {
            state,
            archive,
            id,
            before,
        } = *self;
        let to = format!("{}\\{new}", folder_of(old));
        if there(state, archive, id, &to) {
            return Err(refuse(format!(
                "{to} is there already: choose another name for the copy's {kind} file"
            )));
        }
        let index = archive.pack.client().index();
        let path = glb_replace::new_path(index, &to)?;
        refuse_deleted(&before.changes, index, &path, None)?;
        changes::refuse_added_twin(index, changes::added(&before.changes), &path)?;
        let bytes = match read {
            true => bytes_at(state, archive, id, old)?,
            false if there(state, archive, id, old) => Vec::new(),
            false => {
                return Err(refuse(format!(
                    "{old} is not in this client: there is no file to copy"
                )));
            }
        };
        Ok((to, path, bytes))
    }
}

/// The files and the words a look gathers, list by list.
#[derive(Default)]
pub(super) struct Gathered {
    pub(super) files: Vec<(String, Vec<u8>, Vec<u8>)>,
    pub(super) lines: Vec<String>,
    /// The kinds of file ("model", "texture") a list had one of to copy.
    pub(super) kinds: Vec<&'static str>,
}

impl Gathered {
    /// The copy named `new` of the file at `old`, once however many lists name it; an armour's texture takes its
    /// colour mask with it where the game reads one. Its name is checked against `taken`, the list's names.
    pub(super) fn copy(
        &mut self,
        client: &Client<'_>,
        (kind, masked): (&str, bool),
        (old, new): (&str, &str),
        taken: &[String],
        read: bool,
    ) -> CommandResult<String> {
        let new = new_name(kind, old, new, taken)?;
        // `plate_M.dds` beside `plate.dds` is what the game reads as its colour mask, whatever is in it.
        if masked && mask_of(old).is_some_and(|m| file_of(&m).eq_ignore_ascii_case(&new)) {
            return Err(refuse(format!(
                "{new} is the name the game reads as the colour mask of {}: choose another ending",
                file_of(old)
            )));
        }
        let to = format!("{}\\{new}", folder_of(old));
        if self.files.iter().any(|f| f.0.eq_ignore_ascii_case(&to)) {
            return Ok(new);
        }
        let mask = mask_of(old).filter(|m| masked && client.has(m));
        // A file that is already where the game looks for the copy's mask would colour it, though the original
        // has none.
        if masked && mask.is_none() && mask_of(&to).is_some_and(|m| client.has(&m)) {
            return Err(refuse(format!(
                "The client has a file already that the game would read as the colour mask of {new}: choose another \
                 name for the copy's {kind} file"
            )));
        }
        self.add(client, kind, old, &new, read)?;
        if let Some((mask, to)) = mask.zip(mask_of(&to)) {
            self.add(client, "colour mask", &mask, file_of(&to), read)?;
        }
        Ok(new)
    }

    pub(super) fn add(
        &mut self,
        client: &Client<'_>,
        kind: &str,
        old: &str,
        new: &str,
        read: bool,
    ) -> CommandResult<()> {
        let (to, path, bytes) = client.copied(kind, old, new, read)?;
        self.lines.push(format!(
            "{old} is copied as {to}: a new file in the client's change list."
        ));
        self.files.push((to, path, bytes));
        Ok(())
    }
}

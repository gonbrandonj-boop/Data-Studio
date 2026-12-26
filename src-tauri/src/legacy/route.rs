//! How an old client's table opens in the table editor: each open route makes one call
//! here, which picks the layouts store, the bytes and the layout; and what a table read through the built-in layout
//! refuses. Such a table is edited in an old client's archive, saved in the form it was read in
//! ([`Form`]) into the client's change list (`changes_table.rs`), and in a file on the disk; it is read only anywhere
//! else, and never saved nor copied through its table document.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use studio_formats::archive::ClientArchive;
use studio_formats::crypto::sha256;
use studio_formats::file_name::{encode_ansi, name_problem};
use studio_formats::sah::{self, Sah, name_hash, name_text};
use studio_formats::sdata::file::SDataFormat;
use studio_formats::sdata::{self, Kind, ep8_file::Ep8Format};
use studio_formats::tables::legacy_layout::{self, LAYOUT};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{LayoutStore, Session, TableDocument, ep8_checks, raw_file};

use super::built_in;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, TableDoc};

pub(crate) mod file_pages;
pub(crate) mod page_of;
pub(crate) mod pages;

#[cfg(test)]
pub(super) mod ep8_tests;
#[cfg(test)]
mod index_tests;
#[cfg(test)]
mod speed_tests;
#[cfg(test)]
pub(crate) mod tests;

/// Whether the archive path `name` is a table the built-in layout opens: an `.SData`, a character list
/// (`.MON`, `.ITM`, `.MLT`, `.ALT`) or a cloak list (`.pc`, `.CTL`, `cloak\emblem\*.dat`, [`raw_file::schema_of_path`]).
pub(super) fn is_table(name: &str) -> bool {
    let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
    extension.eq_ignore_ascii_case("sdata") || raw_file::schema_of_path(name).is_some()
}

/// How an entry of an archive opens: a client's table ([`is_table`]), through the built-in layout.
pub(crate) struct Entry {
    archive: Arc<OpenArchive>,
    entry: usize,
    store: LayoutStore,
    /// The page it opens in, and where that came from, before its own texts are asked ([`page_of`]).
    page: page_of::PageNow,
    /// The files beside it that its table reads with it, as the client's change list keeps them now.
    staged: Vec<(usize, std::path::PathBuf)>,
}

impl Entry {
    /// The route of entry `entry` of `archive` (open as `id`), picked before its bytes are read.
    pub(crate) fn of(
        state: &AppState,
        id: u64,
        archive: &Arc<OpenArchive>,
        entry: usize,
    ) -> CommandResult<Self> {
        Self::with(state, id, archive, entry, &|e| {
            state.staged_replacement(id, e)
        })
    }

    /// [`Entry::of`], the copies the change list keeps of the files beside it given by `staged`.
    pub(crate) fn with(
        state: &AppState,
        id: u64,
        archive: &Arc<OpenArchive>,
        entry: usize,
        staged: &dyn Fn(usize) -> Option<std::path::PathBuf>,
    ) -> CommandResult<Self> {
        let title = archive.pack.display_name(entry);
        if !is_table(&title) {
            return Err(no_table(&title));
        }
        // A pair that cannot be told here is refused, in its words, when the entry is read. Which files it is of does
        // not hang on the page.
        let beside = pair_of(&archive.pack, entry, CodePage::default())
            .ok()
            .flatten();
        let page = page_of::of_texts_entry(state, id, archive, texts_of(beside.as_ref(), entry));
        let staged = (beside.iter().flat_map(Pair::entries))
            .filter_map(|e| Some((e, staged(e)?)))
            .collect();
        Ok(Self {
            archive: archive.clone(),
            entry,
            store: legacy_layout::store()?,
            page,
            staged,
        })
    }

    /// The entry, whose bytes are `bytes`, as a document, and the form it was read in.
    pub(crate) fn open(self, bytes: Vec<u8>) -> CommandResult<(Session, Form)> {
        let (session, form, _) = self.open_told(bytes)?;
        Ok((session, form))
    }

    /// [`Entry::open`], and what the table says of the page it opened in. When nobody chose a page, its own texts are
    /// asked first ([`page_of::of_texts`]): an `.SData`, whose names are decoded as it opens, is read in Windows-1252,
    /// which keeps every byte, and read again in the page its texts settle; any other table keeps its texts as bytes
    /// and only shows them in that page.
    pub(crate) fn open_told(self, bytes: Vec<u8>) -> CommandResult<(Session, Form, page_of::Told)> {
        let store = self.store;
        let pack = &self.archive.pack;
        let read = |at: usize| match self.staged.iter().find(|(e, _)| *e == at) {
            Some((_, source)) => crate::file_io::read_source(source),
            None => Ok(pack.read_entry(at)?),
        };
        let path = pack.display_name(self.entry);
        let read_in = |page: CodePage| -> CommandResult<(Session, Form)> {
            let (table, form) = open_table(pack, self.entry, &bytes, &store, page, &read)?;
            Ok((session_of(&table, &store, page, form, &path)?, form))
        };
        let now = self.page;
        let decoded = path.to_ascii_lowercase().ends_with(".sdata");
        if !now.from.told() {
            let (session, form) = read_in(now.page)?;
            let told = page_of::Told {
                from: now.from,
                unsure: false,
            };
            return Ok((session, form, told));
        }
        if !decoded {
            let (mut session, form) = read_in(now.page)?;
            let (page, told) = page_of::of_texts(now, session.page_texts(None).as_ref());
            session.code_page = page;
            return Ok((session, form, told));
        }
        let raw = CodePage::default();
        let (session, form) = read_in(raw)?;
        let (page, told) = page_of::of_texts(now, session.page_texts(Some(raw)).as_ref());
        if page == raw {
            return Ok((session, form, told));
        }
        let (session, form) = read_in(page)?;
        Ok((session, form, told))
    }
}

/// What the client's save checks still holds for a table opened as `form` from bytes whose SHA-256 is `sha`
/// Both files of a pair ([`Form::Paired`]), else the entry's own bytes.
pub(crate) fn on_disk(form: Form, sha: Option<[u8; 32]>) -> Option<[u8; 32]> {
    match form {
        Form::Paired(pair) if sha.is_some() => Some(pair),
        _ => sha,
    }
}

/// The form an old client's table was read in, which its save writes again.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Form {
    /// A character list (`.MON`, `.ITM`, `.MLT`, `.ALT`).
    Raw,
    SData(SDataFormat),
    /// Episode 8's data file with no text file beside it.
    Ep8(Ep8Format),
    /// Episode 8's data file and its texts, two entries, saved together into a client ([`super::tables`]);
    /// the SHA-256 of the two as read ([`super::tables::pair_sha`]).
    Paired([u8; 32]),
    /// Episode 8's quests with a text file beside them that does not fit them (the damaged set), read with the
    /// first that fits; read only ([`super::tables::DAMAGED`]).
    Damaged,
}

/// Why an Episode 8 table read with its text file is never written as one file alone.
pub(crate) const PAIRED: &str = "This table keeps its texts in a second file beside it, so the two are saved \
     together, as one change, never one alone";

/// What a table read through the built-in layout refuses when it would be saved or copied through
/// its table document.
pub(crate) const OWN_FORM: &str =
    "An old client's table is saved only in its own form, into its client or its file";

impl Form {
    /// The file `original` again with `doc`'s values, in this form: refused when, read again, it would not give every
    /// value of `doc`.
    pub(crate) fn write(
        self,
        doc: &TableDocument,
        original: &[u8],
        store: &LayoutStore,
        notes: &mut Vec<String>,
    ) -> CommandResult<Vec<u8>> {
        Ok(match self {
            Self::Raw => raw_file::write_as(doc, original, None, notes)?,
            Self::SData(f) => f.write(doc, original, store, notes)?,
            Self::Ep8(f) => f.write(doc, original, None, store, notes)?.0,
            Self::Paired(_) => return Err(CommandError::new("invalid_input", PAIRED)),
            Self::Damaged => {
                return Err(CommandError::new("invalid_input", super::tables::DAMAGED));
            }
        })
    }
}

/// The document of `table`, read in `form` from the client's file `path`: an `.SData` read in Episode 4's or 5's form
/// takes that form's rules, by the file as opened, and Episode 8's item mall and blessing table theirs
/// ([`ep8_checks`]).
fn session_of(
    table: &[u8],
    store: &LayoutStore,
    page: CodePage,
    form: Form,
    path: &str,
) -> CommandResult<Session> {
    let mut session = Session::open(table, store, page)?;
    match form {
        Form::SData(f) => ep8_checks::of_file(&mut session, Some(f), path),
        Form::Ep8(_) | Form::Paired(_) => ep8_checks::of_file(&mut session, None, path),
        Form::Raw | Form::Damaged => {}
    }
    // A cloak list read from its own file takes its rules.
    if let Form::Raw = form {
        let list = studio_formats::tables::legacy_lists::rules_of(&session.doc.schema_id);
        session.rules = session.rules.or(list);
    }
    Ok(session)
}

/// Why a table opened from an archive is read only. Read through the built-in layout (`form`), it is edited in an old
/// client (`client`), whose saves go into its change list, but for [`Form::Damaged`]; in any other archive it is
/// read only ([`super::BUILT_IN`]).
pub(crate) fn read_only(client: bool, form: Form) -> Option<String> {
    match form {
        Form::Damaged => Some(super::tables::DAMAGED.to_owned()),
        _ if client => None,
        _ => Some(super::BUILT_IN.to_owned()),
    }
}

/// How the table file `path` opens: through the built-in layout. The store, and the page it opens in before its own
/// texts are asked ([`page_of::of_file`]).
pub(crate) fn file(
    state: &AppState,
    path: &Path,
) -> CommandResult<(Arc<LayoutStore>, page_of::PageNow)> {
    let name = path.file_name().map(|n| n.to_string_lossy());
    match name.filter(|n| !is_table(n)) {
        Some(name) => Err(no_table(&name)),
        None => Ok((Arc::new(legacy_layout::store()?), page_of::of_file(state))),
    }
}

fn no_table(name: &str) -> CommandError {
    CommandError::new(
        "invalid_input",
        format!(
            "{name} is no table the studio opens: an .SData, .MON, .ITM, .MLT or .ALT, or a cloak list"
        ),
    )
}

/// What the format of the table `doc` says when it was read from an archive through the built-in layout.
pub(crate) fn format_text(doc: &TableDoc) -> String {
    let extension = doc.title.rsplit_once('.').map_or("", |(_, e)| e);
    // Episode 8's BinarySData data files are named so (its quests' name is also the old clients').
    let name = doc.title.rsplit(['\\', '/']).next().unwrap_or_default();
    let ep8 = Ep8Format::of_name(name, doc.session.code_page)
        .is_some_and(|(f, text)| !text && f.data != "NpcQuest");
    match ep8 {
        true => format!(".{extension} of an old client, Episode 8's BinarySData"),
        false => format!(".{extension} of an old client"),
    }
}

/// The kind of table `doc` is, for the list the window shows first: a file's own, else [`npc_skills`].
pub(crate) fn list_kind(doc: &TableDoc) -> Option<Kind> {
    (doc.file.as_ref().and_then(|f| f.format.kind())).or_else(|| npc_skills(doc))
}

/// `NpcSkill` when the old client's table `doc`, opened from its archive, is its `NpcSkill.SData` (or Episode 8's
/// `DBNpcSkillData`): that file fills the skill table's second list, which the window then shows first.
fn npc_skills(doc: &TableDoc) -> Option<Kind> {
    if doc.file.is_some() || doc.session.doc.layout_id != LAYOUT {
        return None;
    }
    let name = doc.title.rsplit('\\').next()?;
    let word = name.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
    let npc = word.eq_ignore_ascii_case("NpcSkill")
        || Ep8Format::of_name(name, CodePage::default()).and_then(|(f, _)| f.half())
            == Some(Kind::NpcSkill);
    npc.then_some(Kind::NpcSkill)
}

/// Whether the table is an `.SData` file on the disk, which keeps the code page it was opened with.
fn keeps_page(doc: &TableDoc) -> bool {
    doc.file.as_ref().is_some_and(|f| f.format.page().is_some())
}

/// Whether the table is an old client's `.SData` in its archive, whose names were decoded when it opened.
fn archived_sdata(doc: &TableDoc) -> bool {
    let extension = doc.title.rsplit_once('.').map_or("", |(_, e)| e);
    doc.file.is_none()
        && built_in(&doc.session).is_some()
        && extension.eq_ignore_ascii_case("sdata")
}

/// The session read again (with the SHA-256 of the bytes it was read from) in the place of the document's own, with
/// what was set on that one since it opened. Its edits are lost: only for a document without any ([`pages`]).
fn take_place(doc: &mut TableDoc, (mut session, sha): (Session, [u8; 32])) {
    session.entry_name = doc.session.entry_name.take();
    session.kept_keys = std::mem::take(&mut doc.session.kept_keys);
    doc.session = session;
    // The form kept from the opening holds the old page.
    doc.read_as = None;
    // What an old client's save checks it writes over (`changes_table.rs`), as a folder's write does.
    if doc.on_disk.is_some() {
        doc.on_disk = Some(sha);
    }
}

/// Entry `entry` of the open archive `archive_id`, as staged now or else in its pack: in a client, its replacement in
/// the change list.
pub(crate) fn bytes_now(state: &AppState, archive_id: u64, entry: usize) -> CommandResult<Vec<u8>> {
    match state.staged_replacement(archive_id, entry) {
        Some(source) => crate::file_io::read_source(&source),
        None => Ok(state.archive(archive_id)?.pack.read_entry(entry)?),
    }
}

/// Entry `entry` of the open archive `archive_id` ([`bytes_now`]), read through the built-in layout in `page`, and the
/// SHA-256 its save checks ([`on_disk`]).
pub(crate) fn read_again(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    page: CodePage,
) -> CommandResult<(Session, [u8; 32])> {
    let archive = state.archive(archive_id)?;
    let bytes = bytes_now(state, archive_id, entry)?;
    let store = legacy_layout::store()?;
    let now = |at: usize| bytes_now(state, archive_id, at);
    let (table, form) = open_table(&archive.pack, entry, &bytes, &store, page, &now)?;
    let sha = match form {
        Form::Paired(pair) => pair,
        _ => sha256(&bytes),
    };
    let path = archive.pack.display_name(entry);
    Ok((session_of(&table, &store, page, form, &path)?, sha))
}

/// An Episode 8 table's files in one folder of an archive, each the copy the game reads ([`Game`]): its data
/// file, and its text files, the one it opens with first.
pub(crate) struct Pair {
    pub(crate) format: Ep8Format,
    /// Whether the entry asked about is one of its text files.
    pub(crate) is_text: bool,
    pub(crate) data: usize,
    /// For a data file: its text files, English first, then the one without a language, then by name; none for a copy
    /// (`DBItemData (2).SData`) beside the real file. For a text file: it, then the others in that order.
    pub(crate) texts: Vec<usize>,
}

impl Pair {
    /// Its data file and every text file of it.
    pub(crate) fn entries(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.data).chain(self.texts.iter().copied())
    }
}

/// The entry the texts of the table opened from `entry` are in, `pair` its Episode 8 table if it is of one: the
/// language file a data file opens with, else the entry itself.
fn texts_of(pair: Option<&Pair>, entry: usize) -> usize {
    match pair {
        Some(pair) if !pair.is_text => pair.texts.first().copied().unwrap_or(entry),
        _ => entry,
    }
}

/// [`texts_of`] for entry `entry` of `pack`. A pair that cannot be told gives the entry itself.
pub(crate) fn texts_entry(pack: &ClientArchive, entry: usize) -> usize {
    let pair = pair_of(pack, entry, CodePage::default()).ok().flatten();
    texts_of(pair.as_ref(), entry)
}

/// The Episode 8 table of entry `entry` of `pack`, by its name; `None` for a file of no Episode 8 table. Refused in words
/// when the copy the game reads cannot be told ([`Game`]), or a text file has no data file beside it.
pub(crate) fn pair_of(
    pack: &ClientArchive,
    entry: usize,
    page: CodePage,
) -> CommandResult<Option<Pair>> {
    let path = pack.display_name(entry);
    let (folder, name) = path.rsplit_once('\\').unwrap_or(("", &path));
    let Some((format, is_text)) = Ep8Format::of_name(name, page) else {
        return Ok(None);
    };
    let wrong = |e: String| CommandError::new("invalid_data", format!("{name}: {e}"));
    let game = Game::of(pack, entry).map_err(wrong)?;
    // Only its folder's entries are looked at: scanning a client of 50,000 files once per table took seconds.
    let in_folder = pack.in_folder(split(pack.entry_name_bytes(entry).unwrap_or_default()).0);
    // The entries of its table in its folder, data or texts, that the game reads: those of `first` (names without
    // `.SData`) in that order, then by name.
    let beside = |text: bool, first: &[String]| -> CommandResult<Vec<usize>> {
        let mut found = Vec::new();
        for &i in in_folder {
            let other = pack.display_name(i);
            let (dir, other) = other.rsplit_once('\\').unwrap_or(("", &other));
            let Some(stem) = other
                .to_ascii_lowercase()
                .strip_suffix(".sdata")
                .map(str::to_owned)
            else {
                continue;
            };
            let rank = first.iter().position(|f| f.eq_ignore_ascii_case(&stem));
            let fits = Ep8Format::of_name(&stem, page).is_some_and(|(of, is)| {
                dir.eq_ignore_ascii_case(folder) && of.data == format.data && is == text
            });
            if fits && game.reads(i).map_err(wrong)? {
                found.push(((rank.unwrap_or(first.len()), stem), i));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found.into_iter().map(|(_, i)| i).collect())
    };
    let first = |t: &str| [format!("{t}_USA"), t.to_owned()];
    let exact = format!("{}.SData", format.data);
    if is_text {
        let data = *(beside(false, &[format.data.to_owned()])?.first())
            .ok_or_else(|| wrong(format!("it holds only texts, and no {exact} is beside it")))?;
        // The other languages' text files: quests' must fit them too ([`Form::Damaged`]), and a save that adds or
        // removes rows writes them all.
        let others = match format.texts {
            Some(t) => beside(true, &first(t))?,
            None => Vec::new(),
        };
        let texts = std::iter::once(entry).chain(others.into_iter().filter(|&i| i != entry));
        return Ok(Some(Pair {
            format,
            is_text,
            data,
            texts: texts.collect(),
        }));
    }
    // A copy (`DBItemData (2).SData`) beside the real file does not take the real one's texts.
    let real = if folder.is_empty() {
        exact.clone()
    } else {
        format!("{folder}\\{exact}")
    };
    let copy = !name.eq_ignore_ascii_case(&exact) && game.holds(&real).map_err(wrong)?;
    let texts = match format.texts.filter(|_| !copy) {
        Some(t) => beside(true, &first(t))?,
        None => Vec::new(),
    };
    Ok(Some(Pair {
        format,
        is_text,
        data: entry,
        texts,
    }))
}

/// Entry `entry` of the old client `pack` (its bytes `bytes`, a table by [`is_table`]) as a table document in the
/// built-in layout `store`, read as `table_files.rs` `open_sdata` and `ep8_files` read the same file on disk: a
/// character list by its extension; Episode 8's data file with the text file beside it (English, else the one without
/// a language, else the first by name) and a text file with its data file ([`pair_of`]), the other entry read by
/// `read` (as the client's change list keeps it); `NpcQuest.SData` as Episode 8's when its texts are beside it and
/// they fit (read only when one of them does not: [`Form::Damaged`]), else as the old file; any other `.SData` by its
/// name, and one no table goes by, which names its own columns, by those (`Ep8Format::of_bytes`).
pub(crate) fn open_table(
    pack: &ClientArchive,
    entry: usize,
    bytes: &[u8],
    store: &LayoutStore,
    page: CodePage,
    read: &dyn Fn(usize) -> CommandResult<Vec<u8>>,
) -> CommandResult<(Vec<u8>, Form)> {
    let path = pack.display_name(entry);
    let (_, name) = path.rsplit_once('\\').unwrap_or(("", &path));
    let wrong = |e: String| CommandError::new("invalid_data", format!("{name}: {e}"));
    if let Some(schema_id) = raw_file::schema_of_path(&path) {
        let table =
            raw_file::open(schema_id, bytes, LAYOUT, store).map_err(|e| wrong(e.to_string()));
        return Ok((table?, Form::Raw));
    }
    let mut newer = None;
    if let Some(pair) = pair_of(pack, entry, page)? {
        let format = pair.format;
        let bytes_of = |at: usize| match at == entry {
            true => Ok(bytes.to_vec()),
            false => read(at),
        };
        let data = bytes_of(pair.data)?;
        let texts = pair.texts.first().map(|&at| bytes_of(at)).transpose()?;
        let quests = format.data == "NpcQuest";
        if !quests || texts.is_some() {
            let form = match &texts {
                None => Form::Ep8(format),
                Some(texts) => Form::Paired(super::tables::pair_sha(&data, texts)),
            };
            let opened = format.open(&data, texts.as_deref(), LAYOUT, store);
            // Quests whose texts in another language beside them do not fit are the damaged set: read only.
            let others = match quests {
                true => super::tables::others_fit(&pair, &data, store, &bytes_of)?,
                false => Vec::new(),
            };
            match opened {
                Ok(table) if others.iter().all(Result::is_ok) => return Ok((table, form)),
                Ok(table) => return Ok((table, Form::Damaged)),
                Err(e) if quests => match (others.into_iter().flatten())
                    .find_map(|t| format.open(&data, Some(&t), LAYOUT, store).ok())
                {
                    Some(table) => return Ok((table, Form::Damaged)),
                    None if !pair.is_text => newer = Some(e.to_string()),
                    None => return Err(wrong(e.to_string())),
                },
                Err(e) => return Err(wrong(e.to_string())),
            }
        }
    }
    // A file no table goes by, which names its own columns: Episode 8's form, by those.
    if let Some(format) = Ep8Format::of_bytes(name, bytes, page) {
        let table = format.open(bytes, None, LAYOUT, store);
        return Ok((table.map_err(|e| wrong(e.to_string()))?, Form::Ep8(format)));
    }
    match sdata::file::open(name, bytes, LAYOUT, store, page) {
        Ok((table, format)) => Ok((table, Form::SData(format))),
        Err(e) => Err(wrong(match newer {
            Some(newer) => format!("as an Episode 8 file: {newer}; as an older one: {e}"),
            None => e.to_string(),
        })),
    }
}

/// What the game reads in the folder of entry `entry` of an old client:
/// a folder's files are keyed by the hash of their names, a name the game cannot use is skipped, a later file
/// takes the place of an earlier one with the same hash, and `Find` looks a name up by its folder and hash.
/// The studio's index lists every copy as its own entry. A pack or a folder of files
/// holds each name once: there every entry is read.
struct Game<'a> {
    pack: &'a ClientArchive,
    /// Of each name's hash in the folder, the entry the game reads; `None` outside an old client.
    read: Option<HashMap<u32, usize>>,
}

impl<'a> Game<'a> {
    /// Refused when the client's index lists the folder, or one above it, more than once: the game then keeps only the
    /// files of the last listing (`:211-217`), which the studio's index does not follow, so which copy it reads is not
    /// known here.
    fn of(pack: &'a ClientArchive, entry: usize) -> Result<Self, String> {
        let client = pack.client();
        let Some(path) = pack.entry_name_bytes(entry) else {
            return Ok(Self { pack, read: None });
        };
        let (folder, _) = split(path);
        if let Some(twice) = listed_twice(client.index(), folder) {
            return Err(format!(
                "data.sah lists the folder {twice} more than once, and the game reads only the files of its last \
                 listing, which the studio does not follow here; nothing was opened"
            ));
        }
        let mut read = HashMap::new();
        for &i in pack.in_folder(folder) {
            let Some(other) = pack.entry_name_bytes(i) else {
                continue;
            };
            let (dir, file) = split(other);
            if dir.eq_ignore_ascii_case(folder) && name_problem(other).is_none() {
                read.insert(name_hash(file), i);
            }
        }
        Ok(Self {
            pack,
            read: Some(read),
        })
    }

    /// Whether the game reads entry `i` (of the folder) under its own name: not when it is an earlier copy of the name,
    /// or a name it cannot use. Refused when the game reads another file under that name, whose name has the same hash.
    fn reads(&self, i: usize) -> Result<bool, String> {
        let (Some(read), Some(path)) = (&self.read, self.pack.entry_name_bytes(i)) else {
            return Ok(true);
        };
        let Some(&at) = read.get(&name_hash(split(path).1)) else {
            return Ok(false);
        };
        let Some(other) = self.pack.entry_name_bytes(at).filter(|_| at != i) else {
            return Ok(true);
        };
        if other.eq_ignore_ascii_case(path) {
            return Ok(false);
        }
        let (this, that) = (self.pack.display_name(i), self.pack.display_name(at));
        Err(format!(
            "under the name {this} the game reads {that}, whose name has the same hash, so the file beside it is not \
             known here; nothing was opened"
        ))
    }

    /// Whether the game reads a file under the archive path `path` (any case).
    fn holds(&self, path: &str) -> Result<bool, String> {
        let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
        // Every name is ANSI: a folder that is not holds no entry.
        let Some(folder) = encode_ansi(folder) else {
            return Ok(false);
        };
        for &i in (self.pack.in_folder(&folder).iter())
            .filter(|&&i| self.pack.display_name(i).eq_ignore_ascii_case(path))
        {
            if self.reads(i)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// `path` at its last `\`: its folder and its file's name.
fn split(path: &[u8]) -> (&[u8], &[u8]) {
    match path.iter().rposition(|&b| b == b'\\') {
        Some(at) => (&path[..at], &path[at + 1..]),
        None => (&[], path),
    }
}

/// The first folder, at or above `folder` (an entry's folder in the index), that `index` lists more than once. A folder
/// whose name the game cannot use counts too: that is refused, not guessed.
fn listed_twice(index: &Sah, folder: &[u8]) -> Option<String> {
    fn walk(at: &sah::Folder, prefix: &[u8], seen: &mut HashMap<Vec<u8>, usize>) {
        for child in &at.folders {
            let inner = [prefix, name_text(&child.name), b"\\"].concat();
            *seen.entry(inner.to_ascii_uppercase()).or_default() += 1;
            walk(child, &inner, seen);
        }
    }
    let root = name_text(&index.root.name);
    let mut seen = HashMap::new();
    walk(
        &index.root,
        &if root.is_empty() {
            Vec::new()
        } else {
            [root, b"\\"].concat()
        },
        &mut seen,
    );
    let wanted = [folder, b"\\"].concat().to_ascii_uppercase();
    let twice = seen
        .into_iter()
        .filter(|(p, n)| *n > 1 && wanted.starts_with(p));
    let first = twice.map(|(p, _)| p).min_by_key(Vec::len)?;
    Some(String::from_utf8_lossy(&first[..first.len() - 1]).into_owned())
}

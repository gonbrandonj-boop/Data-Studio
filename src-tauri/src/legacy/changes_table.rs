//! A table opened from an old client's archive through the built-in layout is saved as one
//! Replace of its entry in the client's change list, in the form the file was read in ([`route::Form`]). Nothing
//! is written into data.sah or data.saf here: only the list's own save does that ([`super::save`]), and Undo of the
//! change takes the client's earlier bytes back. Like the list's other changes, the stage holds the list ([`hold`]):
//! no save or other change of it runs meanwhile, and it writes nothing of the client, so it takes no claim.

use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;
use studio_formats::sah::name_text;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::tables::legacy_layout;
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Base, Issue, LayoutStore, Session, TableDocument};

use super::changes::{self, Change, Imported, Which};
use super::hold::part_of;
use super::route;
use crate::commands::tables::{StageResult, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, TableDoc};

/// The archive and entry of the table `doc` when it is an old client's, read through the built-in layout.
pub(crate) fn client_table(state: &AppState, doc: &TableDoc) -> Option<(u64, usize)> {
    let client = state.archive(doc.archive_id).is_ok();
    let own = doc.file.is_none() && super::built_in(&doc.session).is_some();
    (client && own).then_some((doc.archive_id, doc.entry))
}

/// What [`TableDoc::read_as`] keeps of a table read in `form` from bytes of SHA-256 `sha`: only a form those bytes and
/// their path decide alone (an Episode 8 table's depends on the text files beside it too).
pub(crate) fn kept_form(sha: [u8; 32], form: route::Form) -> Option<([u8; 32], route::Form)> {
    matches!(form, route::Form::Raw | route::Form::SData(_)).then_some((sha, form))
}

/// The form [`TableDoc::read_as`] keeps for bytes of SHA-256 `sha` read in `page`: an `.SData` form writes its names in
/// the page it was read in, so one of another page is read again.
pub(super) fn kept_for(doc: &TableDoc, sha: [u8; 32]) -> Option<route::Form> {
    let page = doc.session.code_page;
    match doc.read_as {
        Some((at, route::Form::SData(f))) if at == sha && f.page != page => None,
        Some((at, form)) if at == sha => Some(form),
        _ => None,
    }
}

fn refuse(message: String) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// Saves the table `table_id` into its old client's change list, when it is one of an old client's tables read through
/// the built-in layout ([`client_table`]); `None` for any other table, saved as before. Refused, nothing is staged and
/// the edits stay in the table.
pub(crate) fn stage(state: &AppState, table_id: u64) -> CommandResult<Option<StageResult>> {
    // Asked first: a table with nothing to save reads no file and holds no list.
    let clean = with_doc(state, table_id, |doc| {
        Ok(client_table(state, doc).is_some() && !doc.session.dirty())
    })?;
    if clean {
        return Err(refuse("this table has no edits to save".to_owned()));
    }
    replace(state, table_id, true, |session, was, form, store| {
        let (bytes, notes) = own_bytes(session, was, form, store)?;
        Ok((bytes, notes, true))
    })
}

/// The entry's file `was` with the session's values, in the form it was read in, and the notes about that file.
pub(super) fn own_bytes(
    session: &Session,
    was: &[u8],
    form: &route::Form,
    store: &LayoutStore,
) -> CommandResult<(Vec<u8>, Vec<String>)> {
    let table = session.save_bytes(store)?;
    let mut notes = Vec::new();
    let base = session.base().cloned();
    let doc = TableDocument::decode(&table, store)?;
    let bytes = match &base {
        // A table whose format was changed in place is saved in that format, from the file it was read from.
        Some(Base {
            file,
            format: Some(format),
        }) => format.write(&doc, file, store, &mut notes)?,
        // A character file changed in place is saved from that file, in its form.
        _ => form.write(
            &doc,
            base.as_ref().map_or(was, |b| &b.file[..]),
            store,
            &mut notes,
        )?,
    };
    // As a save to the file keeps them: a character list's notes all, an SData file's those about this file.
    if !matches!(form, route::Form::Raw) {
        notes.retain(|n| studio_formats::sdata::file::on_save(n));
    }
    Ok((bytes, notes))
}

/// The file of the client's table at `entry`, which is open in no tab, after `edit`: what its save would write, from
/// the bytes the change list has for it now (else the client's). Nothing is staged here. A table kept in two files,
/// or read only, refuses in its own words ([`route::Form::write`]).
pub(crate) fn edited(
    state: &AppState,
    id: u64,
    archive: &std::sync::Arc<OpenArchive>,
    entry: usize,
    edit: impl FnOnce(&mut Session) -> studio_formats::error::Result<()>,
) -> CommandResult<Vec<u8>> {
    let was = route::bytes_now(state, id, entry)?;
    let name = archive.pack.display_name(entry);
    let (mut session, form) = route::Entry::of(state, id, archive, entry)?.open(was.clone())?;
    edit(&mut session).map_err(|e| refuse(format!("{name}: {e}")))?;
    let store = legacy_layout::store()?;
    Ok(own_bytes(&session, &was, &form, &store)?.0)
}

/// An old client's table, its file as the change list shows it (`Item\Item.SData`), the entry's bytes and the
/// table's own with its edits (as its save would write them).
pub(crate) struct ClientBytes {
    pub file: String,
    pub was: Vec<u8>,
    pub own: Vec<u8>,
    /// An Episode 8 table read with its text file ([`route::Form::Paired`]): that text file's name and its
    /// bytes as the table's save writes them, `own` being its data file's; none
    /// for any other table.
    pub texts: Option<(String, Vec<u8>)>,
}

/// The files an Episode 8 table read with its text file was read from, as they are now: its format, its
/// data file's bytes, and its text file's name and bytes.
struct PairFiles {
    format: Ep8Format,
    data: Vec<u8>,
    text: (String, Vec<u8>),
}

/// The [`PairFiles`] of entry `entry`, as [`pair_now`] reads them; `None` for a table opened from a text file, or of no
/// such pair.
fn pair_files(
    state: &AppState,
    id: u64,
    archive: &OpenArchive,
    entry: usize,
    page: CodePage,
) -> CommandResult<Option<PairFiles>> {
    let Some(pair) = route::pair_of(&archive.pack, entry, page)?.filter(|p| !p.is_text) else {
        return Ok(None);
    };
    let Some(&text) = pair.texts.first() else {
        return Ok(None);
    };
    let name = archive.pack.display_name(text);
    let name = name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_owned();
    Ok(Some(PairFiles {
        format: pair.format,
        data: route::bytes_now(state, id, pair.data)?,
        text: (name, route::bytes_now(state, id, text)?),
    }))
}

/// The pair `pair` with the table `doc`'s values, its data file and its text file, as its save writes them (
/// a text file the write leaves is kept as it is).
fn pair_bytes(
    session: &Session,
    pair: &PairFiles,
    store: &LayoutStore,
) -> CommandResult<(Vec<u8>, Vec<u8>)> {
    let table = TableDocument::decode(&session.save_bytes(store)?, store)?;
    let (_, was) = &pair.text;
    let (data, texts) =
        (pair.format).write(&table, &pair.data, Some(was), store, &mut Vec::new())?;
    Ok((data, texts.unwrap_or_else(|| was.clone())))
}

/// Whether `doc` was opened from the entry's bytes `was` as they are now: their SHA-256, or for an Episode 8 table read
/// with its text file, `pair`, the pair's as it is now ([`pair_now`], [`route::on_disk`]).
pub(super) fn opened_from(doc: &TableDoc, was: &[u8], pair: Option<[u8; 32]>) -> bool {
    doc.on_disk
        .is_some_and(|sha| sha == sha256(was) || Some(sha) == pair)
}

/// The SHA-256 an Episode 8 table of entry `entry` read with its text file holds ([`super::tables::pair_sha`]),
/// of its data file and that text file as they are now; `None` for a file of no such pair. Read without opening the
/// table, so a replacement that does not open is still named as one.
fn pair_now(
    state: &AppState,
    id: u64,
    archive: &OpenArchive,
    entry: usize,
    page: CodePage,
) -> CommandResult<Option<[u8; 32]>> {
    let Some(pair) = route::pair_of(&archive.pack, entry, page)? else {
        return Ok(None);
    };
    let Some(&text) = pair.texts.first() else {
        return Ok(None);
    };
    let now = |at: usize| route::bytes_now(state, id, at);
    Ok(Some(super::tables::pair_sha(&now(pair.data)?, &now(text)?)))
}

/// Whether the old client's table `table_id` was read as Episode 8's pair, by the
/// fingerprint it holds ([`opened_from`]); not a one-file table with stray text files beside it.
pub(crate) fn read_as_pair(state: &AppState, table_id: u64) -> CommandResult<bool> {
    let found = with_doc(state, table_id, |doc| {
        let read = (doc.on_disk, doc.session.code_page);
        Ok(client_table(state, doc).map(|at| (at, read)))
    })?;
    let Some(((id, entry), (on_disk, page))) = found else {
        return Ok(false);
    };
    let archive = state.archive(id)?;
    let pair = pair_now(state, id, &archive, entry, page)?;
    Ok(pair.is_some() && on_disk == pair)
}

/// The [`ClientBytes`] of the table `table_id`; `None` for a table of no old client. Refused when the entry is not the
/// one the table was opened from any more, and for an Episode 8 table opened from its text file. Read with its text file,
/// an Episode 8 table gives both files (as the same files from the disk do).
pub(crate) fn client_bytes(state: &AppState, table_id: u64) -> CommandResult<Option<ClientBytes>> {
    let Some((id, entry)) = with_doc(state, table_id, |doc| Ok(client_table(state, doc)))? else {
        return Ok(None);
    };
    let archive = state.archive(id)?;
    let index = archive.pack.client().index();
    let path = (index.files().get(entry).map(|(path, _)| path.clone()))
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let was = route::bytes_now(state, id, entry)?;
    let shown = changes::shown(index, &path);
    let store = legacy_layout::store()?;
    let page = with_doc(state, table_id, |doc| Ok(doc.session.code_page))?;
    let pair = pair_now(state, id, &archive, entry, page)?;
    let same = |doc: &TableDoc| match opened_from(doc, &was, pair) {
        true => Ok(()),
        false => Err(refuse(format!(
            "{shown} is not the file this table was opened from any more: close the table and open it again"
        ))),
    };
    // The table as it is now, encoded without the tables' lock held.
    let session = with_doc(state, table_id, |doc| {
        same(doc)?;
        Ok(doc.session.for_save())
    })?;
    let now = |at: usize| route::bytes_now(state, id, at);
    let (_, form) = route::open_table(&archive.pack, entry, &was, &store, page, &now)?;
    let pair = match form {
        route::Form::Paired(_) => match pair_files(state, id, &archive, entry, page)? {
            Some(pair) => Some(pair),
            None => {
                let name = shown.rsplit(['\\', '/']).next().unwrap_or_default();
                return Err(refuse(format!(
                    "{shown} is read with its text file and saved with it, as one change: another episode's format \
                     takes Episode 8's tables from files on the disk only (open {name} with its text file from the disk)"
                )));
            }
        },
        _ => None,
    };
    let (own, texts) = match &pair {
        Some(pair) => {
            let (data, texts) = pair_bytes(&session, pair, &store)?;
            (data, Some((pair.text.0.clone(), texts)))
        }
        None => (own_bytes(&session, &was, &form, &store)?.0, None),
    };
    // Made without the lock: a save meanwhile replaced the file these bytes were made against.
    with_doc(state, table_id, |doc| same(doc))?;
    Ok(Some(ClientBytes {
        file: shown,
        was,
        own,
        texts,
    }))
}

/// A file of an old client a format of several files goes over: its name, its entry, its path as the change
/// list shows it and its bytes now.
pub(crate) struct ClientFile {
    pub name: String,
    pub entry: usize,
    pub shown: String,
    pub bytes: Vec<u8>,
}

/// The old client of a table, the table's entry, the episode its index is known as ([`super::save::episode_of`])
/// and its files of a format of several.
pub(crate) struct ClientSet {
    pub id: u64,
    pub entry: usize,
    pub episode: Option<u32>,
    pub files: Vec<ClientFile>,
}

/// The files `names` of the folder `folder` (below the root) of the old client of the table `table_id`, each the copy the
/// game reads ([`changes::find_file`]) with its bytes as the change list has them; `None` for a table of no old client.
/// Refused, naming it, for the first file the client lacks: `why` says what that means.
pub(crate) fn client_files(
    state: &AppState,
    table_id: u64,
    folder: &str,
    names: &[String],
    why: &str,
) -> CommandResult<Option<ClientSet>> {
    let Some((id, entry)) = with_doc(state, table_id, |doc| Ok(client_table(state, doc)))? else {
        return Ok(None);
    };
    let archive = state.archive(id)?;
    let index = archive.pack.client().index();
    let listed = index.files();
    let folder = changes::join(name_text(&index.root.name), folder.as_bytes());
    let mut files = Vec::new();
    for name in names {
        let path = changes::join(&folder, name.as_bytes());
        let shown = changes::shown(index, &path);
        let Some(at) = changes::find_file(&listed, &path) else {
            return Err(refuse(format!("this client has no {shown}: {why}")));
        };
        files.push(ClientFile {
            name: name.clone(),
            entry: at,
            shown,
            bytes: route::bytes_now(state, id, at)?,
        });
    }
    Ok(Some(ClientSet {
        id,
        entry,
        episode: super::save::episode_of(index),
        files,
    }))
}

/// The entry of the old client's table `table_id` replaced by `make`'s bytes (given the entry's and the
/// table's own with its edits), staged as one change by [`stage`]'s steps. The table keeps its rows, its edits and the
/// fingerprint of the file it was opened from, so its own Save is refused afterwards; unless `make` says the bytes hold
/// the table as it is: then the table takes them as its own file, as its own Save does. `None`
/// for any other table; the flags say whether a change was added (not when `make` gives the entry's own bytes: the
/// warnings say so) and whether the table took the file.
pub(crate) fn stage_converted(
    state: &AppState,
    table_id: u64,
    make: impl FnOnce(&[u8], &[u8]) -> CommandResult<(Vec<u8>, bool)>,
) -> CommandResult<Option<(StageResult, bool, bool)>> {
    let (mut added, mut took) = (false, false);
    // A converted file is in another form than the one the table was read in.
    let staged = replace(state, table_id, false, |session, was, form, store| {
        let (own, _) = own_bytes(session, was, form, store)?;
        let (bytes, taken) = make(was, &own)?;
        // The same test `replace` makes before it adds a change.
        added = bytes != was;
        took = taken;
        Ok((bytes, Vec::new(), taken))
    })?;
    Ok(staged.map(|staged| (staged, added, took)))
}

/// The client table `table_id`'s entry replaced by `make`'s file, as one Replace of its change list, the list
/// held meanwhile. `make` gives the file, its notes and `own`: the file is the table's own (its Save), which marks it
/// saved and takes the staged file as the one it has. `save`: the table's own Save, refused without edits, whose file is
/// in the form the table was read in.
/// The file is made from a copy of the table without the tables' lock held, so other tables (and this one) can be
/// edited meanwhile: an edit made then stays unsaved.
fn replace(
    state: &AppState,
    table_id: u64,
    save: bool,
    make: impl FnOnce(
        &Session,
        &[u8],
        &route::Form,
        &LayoutStore,
    ) -> CommandResult<(Vec<u8>, Vec<String>, bool)>,
) -> CommandResult<Option<StageResult>> {
    let Some((id, entry)) = with_doc(state, table_id, |doc| Ok(client_table(state, doc)))? else {
        return Ok(None);
    };
    let archive = state.archive(id)?;
    let work = changes::work_of(state, &archive)?;
    // The list first, then the documents: the order the list's save and Undo take them in.
    let _held = changes::hold(&work)?;
    let mut list = changes::current(&archive, &work)?;
    let index = archive.pack.client().index();
    let path = (index.files().get(entry).map(|(path, _)| path.clone()))
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let was = route::bytes_now(state, id, entry)?;
    let shown = changes::shown(index, &path);
    let page = with_doc(state, table_id, |doc| Ok(doc.session.code_page))?;
    // A table read with its text file holds the pair's SHA-256; its form refuses a one-file Replace below.
    let pair = pair_now(state, id, &archive, entry, page)?;
    let same = |doc: &TableDoc| match opened_from(doc, &was, pair) {
        true => Ok(()),
        false => Err(refuse(format!(
            "{shown} is not the file this table was opened from any more (the client's change list replaced it or \
             took its replacement back). Nothing was staged, and your edits stay here: close the table, open it again \
             and make them again."
        ))),
    };
    let sha = sha256(&was);
    // Checked before the bytes are read as a table, so a replacement that does not open says so in these words. The
    // list is held from here on, and every change of the file the table was read from holds it too.
    let (session, kept) = with_doc(state, table_id, |doc| {
        same(doc)?;
        // The copy keeps no undo steps, so it cannot tell.
        if save && !doc.session.dirty() {
            return Err(refuse("this table has no edits to save".to_owned()));
        }
        Ok((doc.session.for_save(), kept_for(doc, sha)))
    })?;
    let store = legacy_layout::store()?;
    let form = match kept {
        Some(form) => form,
        None => {
            let now = |at: usize| route::bytes_now(state, id, at);
            route::open_table(&archive.pack, entry, &was, &store, page, &now)?.1
        }
    };
    let (bytes, notes, own) = make(&session, &was, &form, &store)?;
    let mut warnings: Vec<Issue> = match own {
        true => session.validate(),
        false => Vec::new(),
    };
    warnings.retain(|i| i.severity != "error");
    let note = |message| Issue {
        severity: "warning",
        message,
        path: Vec::new(),
    };
    let staged = bytes != was;
    if staged {
        // Said in the table's journal before the bytes are written: a studio that stops after them knows which of its
        // steps they hold.
        if own {
            state
                .journals
                .saving(table_id, sha256(&bytes), session.revision());
        }
        let n = changes::reserve(&mut list);
        let copy = copy(&work, n, &bytes)?;
        let which = Which::at(&index.files(), entry);
        let change = Change::Replace {
            entry,
            path,
            copy: copy.clone(),
            which,
        };
        let view = changes::commit(&work, &archive, id, list, vec![(n, change)], &[copy.file])?;
        warnings.extend(view.note.map(note));
    } else {
        warnings.push(note(format!(
            "{shown} holds these values already: nothing was added to the change list."
        )));
    }
    warnings.splice(0..0, notes.into_iter().map(note));
    tracing::info!(
        "table staged in the old client's change list: {shown} ({} bytes)",
        bytes.len()
    );
    let size = bytes.len();
    // A table changed into another format in place is saved in that one, not in `form`.
    let switched = session.base().is_some_and(|b| b.format.is_some());
    let done = with_doc(state, table_id, |doc| {
        if own && staged {
            let sha = sha256(&bytes);
            doc.on_disk = Some(sha);
            doc.from_staged = true;
            if save {
                doc.read_as = kept_form(sha, form).filter(|_| !switched);
            }
        }
        // An edit made while the file was made is not in it: the table stays unsaved.
        if own && !doc.session.mark_saved_at(session.revision()) {
            doc.session.mark_unsaved();
        }
        Ok(state_of(&doc.session))
    });
    let state_now = match done {
        Ok(state_now) => state_now,
        // Closed while its file was made: the change is staged all the same.
        Err(e) if e.code == "not_found" => {
            warnings.push(note(
                "The table was closed while it was saved: its file is staged all the same."
                    .to_owned(),
            ));
            // The copy has no edits of its own.
            state_of(&session)
        }
        Err(e) => return Err(e),
    };
    Ok(Some(StageResult {
        state: state_now,
        size,
        warnings,
        files: Vec::new(),
        tables: Vec::new(),
    }))
}

/// The copy of change `n`, `bytes` (the file in its own form), written as `<n>.part` while the list is held:
/// [`changes::commit`] makes it `<n>.copy`, or removes it when the change is refused.
pub(super) fn copy(work: &std::path::Path, n: u64, bytes: &[u8]) -> CommandResult<Imported> {
    write_atomically(&part_of(work, n), bytes)?;
    Ok(Imported {
        file: format!("{n}.copy"),
        size: bytes.len() as u64,
        sha256: hex::encode(sha256(bytes)),
        from: None,
        sealed: false,
        opened: false,
        paired: None,
    })
}

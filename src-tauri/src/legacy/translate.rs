//! A table's texts as a translator's sheet in an open client: every language the table has, beside each other, and
//! texts typed there put into the client's change list as one change. The client's message file is such a sheet too
//! ([`messages`]).
//!
//! A language is read the way its table opens in the window ([`route::Entry::open_told`]): an Episode 8 table with
//! one of its text files, an older table from its one file, each in the page the window would read it in. A typed
//! text is set in that table ([`Session::set`]) and written the way its save writes it, so every rule of a save
//! holds here too. Before anything is staged the new file is read again: a text that would come back cut, or with
//! another letter, refuses the whole change, and so does any other text that would not come back as it was. An
//! Episode 8 language changes its text file alone; a change that would reach the table's data file is refused.
//! Nothing is staged unless every text of every language was taken.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::config::legacy_text::{
    decode_legacy_text, encode_legacy_text, read_in_page, text_lens,
};
use studio_formats::crypto::sha256;
use studio_formats::tables::text::CodePage;
use studio_formats::tables::text_sheet::{self, Facts, SheetCell};
use studio_formats::tables::{Session, TableDocument, legacy_layout};
use tauri::AppHandle;

use super::changes::ClientChanges;
use super::changes_table::{client_table, own_bytes};
use super::route::{self, Form};
use super::tables::{Part, language, stage_files};
use super::translate_messages as messages;
use crate::commands::tables::client_page;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// What a language's texts are read from and written through.
enum Source {
    /// A table, as its window opens it.
    Table { session: Box<Session>, form: Form },
    /// The client's message file, as its text.
    Messages {
        text: String,
        read_only: Option<String>,
    },
}

/// One language of a table, as read now.
struct Read {
    /// The entry it is written through: its text file, or the table's own file.
    entry: usize,
    file: String,
    source: Source,
    /// The code page its texts are read and written in, and how the sheet names their encoding.
    page: CodePage,
    page_words: String,
    /// Its texts have letters past ASCII and nothing settled the page they are shown in.
    unsure: bool,
    /// Where a table's page came from ([`route::page_of`]); `None` for a message file, which is no table.
    from: Option<route::page_of::PageFrom>,
    /// The files it was read from: its own, or the data file and then its text file.
    was: Vec<Vec<u8>>,
    cells: Vec<SheetCell>,
}

impl Read {
    /// What tells these files, read in this page, from any others, as hex. The page is part of it where it is what
    /// reads the texts: the same bytes read in another page are other texts, and what was typed beside the first
    /// reading is not put into the second. A message file that says its own encoding (a byte order mark, UTF-8) is
    /// the same texts whatever the client's page is.
    fn seen(&self) -> String {
        let by_page = match &self.source {
            Source::Table { .. } => true,
            Source::Messages { .. } => read_in_page(&self.was[0], self.page),
        };
        let page = if by_page { self.page.label() } else { "" };
        let files = self.was.iter().flat_map(|bytes| sha256(bytes));
        let each: Vec<u8> = files.chain(page.bytes()).collect();
        hex::encode(sha256(&each))
    }

    fn read_only(&self) -> Option<String> {
        match &self.source {
            Source::Table { form, .. } => route::read_only(true, *form),
            Source::Messages { read_only, .. } => read_only.clone(),
        }
    }

    /// What each of `texts` is in this language's file: its bytes there, the letters the file cannot hold, its marks.
    fn facts(&self, texts: &[&str]) -> Vec<Facts> {
        match &self.source {
            Source::Table { .. } => {
                (texts.iter().map(|t| text_sheet::facts(t, self.page))).collect()
            }
            Source::Messages { .. } => {
                let lens = text_lens(&self.was[0], self.page, texts);
                let one = |(len, text): (Result<usize, Vec<char>>, &&str)| Facts {
                    bytes: *len.as_ref().unwrap_or(&0),
                    unheld: len.err().unwrap_or_default(),
                    marks: text_sheet::marks(text),
                };
                lens.into_iter().zip(texts).map(one).collect()
            }
        }
    }
}

/// A text's name in the sheet: the same in every language.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetName {
    pub id: String,
    pub record: String,
    pub field: String,
}

/// One language's column of the sheet; its lists are by the place of [`Sheet::cells`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLanguage {
    /// As its file's name ends (`USA`); empty for a table of one language.
    pub language: String,
    pub file: String,
    pub entry: usize,
    /// The code page its texts are read and written in, and whether that is unsure.
    pub page: String,
    pub page_unsure: bool,
    /// Where the page came from, for a language that is a table's file: its own page can be chosen for that file alone
    /// (`legacy_table_page_set` with `entry`), and `table` says one was. `None` for a message file.
    pub page_from: Option<route::page_of::PageFrom>,
    pub read_only: Option<String>,
    /// What it was read from: a change is taken only for the files this names.
    pub seen: String,
    /// `None` where this language's table has no such text.
    pub texts: Vec<Option<String>>,
    /// Each text's bytes in the file, without an ending NUL.
    pub bytes: Vec<u32>,
    /// Why a text cannot be typed into, where it cannot.
    pub locked: BTreeMap<usize, String>,
    /// The letters the page cannot hold, and the marks, of the texts that have any.
    pub unheld: BTreeMap<usize, String>,
    pub marks: BTreeMap<usize, Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub table: String,
    pub cells: Vec<SheetName>,
    pub languages: Vec<SheetLanguage>,
}

/// A text typed in the sheet.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    pub entry: usize,
    pub id: String,
    pub text: String,
}

/// One text as a change would leave it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextChange {
    pub entry: usize,
    pub id: String,
    pub before: String,
    pub after: String,
    pub bytes_before: usize,
    pub bytes_after: usize,
    /// The marks of the text as typed ([`text_sheet::marks`]).
    pub marks: Vec<String>,
}

/// Why a typed text is not taken; `id` is `None` for what refuses a whole language.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub entry: usize,
    pub id: Option<String>,
    pub why: String,
}

/// What a set of typed texts would do. With any refusal nothing of it is staged.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub changes: Vec<TextChange>,
    pub refused: Vec<Refusal>,
    /// What each file's writer says of the file it would write.
    pub notes: Vec<String>,
    /// The files that would change, as the change list names them.
    pub files: Vec<String>,
    /// The change list once the texts are in it; `None` for a check, and when nothing changed.
    pub staged: Option<ClientChanges>,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// The entries the table of `entry` is read through, one a language: its text files for an Episode 8 table (asked by
/// its data file or by any of them), else the entry itself.
fn entries(
    state: &AppState,
    id: u64,
    archive: &OpenArchive,
    entry: usize,
) -> CommandResult<Vec<usize>> {
    let page = client_page(state, id);
    let Some(pair) = route::pair_of(&archive.pack, entry, page)? else {
        return Ok(vec![entry]);
    };
    // Asked by a text file, its languages are listed from the data file: English first, as everywhere.
    let texts = match pair.is_text {
        true => route::pair_of(&archive.pack, pair.data, page)?.map(|p| p.texts),
        false => Some(pair.texts),
    };
    Ok(match texts {
        Some(texts) if !texts.is_empty() => texts,
        _ => vec![entry],
    })
}

fn read(
    state: &AppState,
    id: u64,
    archive: &Arc<OpenArchive>,
    entry: usize,
) -> CommandResult<Read> {
    let file = archive.pack.display_name(entry);
    let bytes = route::bytes_now(state, id, entry)?;
    if messages::is_messages(&file) {
        // The page of the client's text files, as its text tab reads this file: not the page its tables tell.
        let page = super::text::page_of(state, archive);
        let shown = decode_legacy_text(&bytes, page);
        // Read in a page nobody chose, with letters past ASCII: another page would show other letters.
        let unsure = super::text::page_set(state, archive).is_none()
            && read_in_page(&bytes, page)
            && !shown.text.is_ascii();
        return Ok(Read {
            entry,
            file,
            cells: messages::cells(&shown.text),
            source: Source::Messages {
                text: shown.text,
                read_only: shown.read_only,
            },
            page,
            page_words: shown.encoding,
            unsure,
            from: None,
            was: vec![bytes],
        });
    }
    let opened = route::Entry::of(state, id, archive, entry)?.open_told(bytes.clone());
    let (session, form, told) = opened?;
    let was = match form {
        Form::Paired(read_as) => {
            let pair = route::pair_of(&archive.pack, entry, session.code_page)?;
            let data = pair.ok_or_else(|| refuse(format!("{file} has no table beside it now")))?;
            let data = route::bytes_now(state, id, data.data)?;
            if super::tables::pair_sha(&data, &bytes) != read_as {
                return Err(refuse(format!(
                    "{file} changed while it was read. Read the sheet again."
                )));
            }
            vec![data, bytes]
        }
        _ => vec![bytes],
    };
    let cells = text_sheet::cells(&session)?;
    Ok(Read {
        entry,
        file,
        page: session.code_page,
        page_words: session.code_page.label().to_owned(),
        source: Source::Table {
            session: Box::new(session),
            form,
        },
        unsure: told.unsure,
        from: Some(told.from),
        was,
        cells,
    })
}

fn column(read: &Read, names: &[SheetName]) -> SheetLanguage {
    let texts: Vec<&str> = read.cells.iter().map(|c| c.text.as_str()).collect();
    let facts = read.facts(&texts);
    let by_id: HashMap<&str, usize> = (read.cells.iter().enumerate())
        .map(|(i, c)| (c.id.as_str(), i))
        .collect();
    let whole = read.read_only();
    let tag = match read.source {
        Source::Table { .. } => language(&read.file),
        Source::Messages { .. } => String::new(),
    };
    let mut out = SheetLanguage {
        language: tag,
        file: read.file.clone(),
        entry: read.entry,
        page: read.page_words.clone(),
        page_unsure: read.unsure,
        page_from: read.from,
        read_only: whole.clone(),
        seen: read.seen(),
        texts: Vec::with_capacity(names.len()),
        bytes: Vec::with_capacity(names.len()),
        locked: BTreeMap::new(),
        unheld: BTreeMap::new(),
        marks: BTreeMap::new(),
    };
    for (at, name) in names.iter().enumerate() {
        let Some(&found) = by_id.get(name.id.as_str()) else {
            out.texts.push(None);
            out.bytes.push(0);
            continue;
        };
        let (cell, facts) = (&read.cells[found], &facts[found]);
        let doubled = cell.doubled.then(|| DOUBLED.to_owned());
        if let Some(why) = whole.clone().or_else(|| cell.locked.clone()).or(doubled) {
            out.locked.insert(at, why);
        }
        if !facts.unheld.is_empty() {
            out.unheld.insert(at, facts.unheld.iter().collect());
        }
        if !facts.marks.is_empty() {
            out.marks.insert(at, facts.marks.clone());
        }
        out.texts.push(Some(cell.text.clone()));
        out.bytes
            .push(u32::try_from(facts.bytes).unwrap_or(u32::MAX));
    }
    out
}

/// What is said of a text whose row cannot be told from another.
const DOUBLED: &str = "Two rows of this table are found by the same numbers, so the sheet cannot tell which one a \
     text typed here is for. Change it in the table itself.";

pub(super) fn sheet(state: &AppState, id: u64, entry: usize) -> CommandResult<Sheet> {
    let archive = state.archive(id)?;
    let mut reads = Vec::new();
    for at in entries(state, id, &archive, entry)? {
        reads.push(read(state, id, &archive, at)?);
    }
    // A text the table only shows from elsewhere (a skill's first level's name beside the skill) is typed into
    // where it is kept, and that cell is in the sheet: the mirror is left out.
    // A line of the message file that cannot be typed into is no mirror: it is shown, with why.
    let shown = |r: &Read, cell: &SheetCell| {
        cell.locked.is_none() || matches!(r.source, Source::Messages { .. })
    };
    let typed: HashSet<&str> = (reads.iter())
        .flat_map(|r| r.cells.iter().filter(move |cell| shown(r, cell)))
        .map(|cell| cell.id.as_str())
        .collect();
    // Every language's texts under one list of names: the first language's, then what only another has.
    let mut names: Vec<SheetName> = Vec::new();
    let mut known: HashMap<String, ()> = HashMap::new();
    for cell in reads.iter().flat_map(|r| &r.cells) {
        if typed.contains(cell.id.as_str()) && known.insert(cell.id.clone(), ()).is_none() {
            names.push(SheetName {
                id: cell.id.clone(),
                record: cell.record.clone(),
                field: cell.field.clone(),
            });
        }
    }
    Ok(Sheet {
        table: archive.pack.display_name(entry),
        languages: reads.iter().map(|r| column(r, &names)).collect(),
        cells: names,
    })
}

/// The open tables of the client's entries `of` that have edits not saved yet, by their titles.
fn unsaved(state: &AppState, id: u64, of: &[usize]) -> Vec<String> {
    let tables = state.tables();
    let open = tables.values().filter(|doc| doc.session.dirty());
    let theirs = open
        .filter(|doc| client_table(state, doc).is_some_and(|(a, e)| a == id && of.contains(&e)));
    theirs.map(|doc| doc.title.clone()).collect()
}

/// The file a language's typed texts make, with what its writer says of it; an error is why they make none.
fn made(
    state: &AppState,
    id: u64,
    read: &Read,
    typed: &[(&TextEdit, SheetCell)],
) -> CommandResult<(Vec<u8>, Vec<String>)> {
    let (session, form) = match &read.source {
        Source::Messages { text, .. } => {
            let by_number = typed.iter().map(|(e, _)| (e.id.as_str(), e.text.as_str()));
            let new = messages::with(text, &by_number.collect())
                .ok_or_else(|| refuse("These texts cannot be written into the message file."))?;
            return Ok((
                encode_legacy_text(&read.was[0], read.page, &new)?,
                Vec::new(),
            ));
        }
        Source::Table { session, form } => (session, form),
    };
    let store = legacy_layout::store()?;
    if !matches!(form, Form::Paired(_)) {
        return own_bytes(session, &read.was[0], form, &store);
    }
    let pair = route::pair_of(&state.archive(id)?.pack, read.entry, read.page)?;
    let pair = pair.ok_or_else(|| refuse("the table has no data file beside it now"))?;
    let doc = TableDocument::decode(&session.save_bytes(&store)?, &store)?;
    let mut notes = Vec::new();
    let (data, texts) =
        (pair.format).write(&doc, &read.was[0], Some(&read.was[1]), &store, &mut notes)?;
    if data != read.was[0] {
        return Err(refuse(
            "These texts would change the table's own file too, and a language is saved into its text file \
             alone. Change them in the table itself.",
        ));
    }
    Ok((texts.unwrap_or_else(|| read.was[1].clone()), notes))
}

/// The texts of the file `bytes`, read the way `read` was.
fn reread(state: &AppState, id: u64, read: &Read, bytes: &[u8]) -> CommandResult<Vec<SheetCell>> {
    if matches!(read.source, Source::Messages { .. }) {
        return Ok(messages::cells(&decode_legacy_text(bytes, read.page).text));
    }
    let archive = state.archive(id)?;
    let store = legacy_layout::store()?;
    let other = |at: usize| match (at == read.entry, read.was.len()) {
        (true, _) => Ok(bytes.to_vec()),
        (false, 2) => Ok(read.was[0].clone()),
        (false, _) => route::bytes_now(state, id, at),
    };
    let (table, _) =
        route::open_table(&archive.pack, read.entry, bytes, &store, read.page, &other)?;
    Ok(text_sheet::cells(&Session::open(
        &table, &store, read.page,
    )?)?)
}

/// One language's typed texts set in its table and written: the file that changes with its new bytes, or nothing
/// when no text differs from what is there. What is refused is added to `out`.
fn written(
    state: &AppState,
    id: u64,
    mut read: Read,
    edits: &[&TextEdit],
    out: &mut Checked,
) -> CommandResult<Option<Part>> {
    let entry = read.entry;
    let mut no = |id: Option<&str>, why: String| {
        out.refused.push(Refusal {
            entry,
            id: id.map(str::to_owned),
            why,
        });
    };
    if let Some(why) = read.read_only() {
        no(None, why);
        return Ok(None);
    }
    // One text, one value: of two sent for it, neither is picked.
    let mut sent = HashSet::new();
    if let Some(twice) = edits.iter().find(|e| !sent.insert(e.id.as_str())) {
        no(
            Some(&twice.id),
            "This text was sent twice in one change. Nothing was written: put it in once."
                .to_owned(),
        );
        return Ok(None);
    }
    let by_id: HashMap<String, SheetCell> =
        (read.cells.iter().map(|c| (c.id.clone(), c.clone()))).collect();
    let mut typed: Vec<(&TextEdit, SheetCell)> = Vec::new();
    for &edit in edits {
        let Some(cell) = by_id.get(&edit.id) else {
            no(
                Some(&edit.id),
                "This table has no such text now. Read the sheet again.".to_owned(),
            );
            continue;
        };
        if edit.text == cell.text {
            continue;
        }
        let unheld = std::mem::take(&mut read.facts(&[&edit.text])[0].unheld);
        let why = match (&cell.locked, cell.doubled) {
            (Some(why), _) => Some(why.clone()),
            (None, true) => Some(DOUBLED.to_owned()),
            (None, false) if !unheld.is_empty() => {
                let letters: String = unheld.iter().collect();
                Some(format!(
                    "{} has no bytes for {letters}, so the text would not be saved as typed",
                    read.page_words
                ))
            }
            (None, false) => match &mut read.source {
                Source::Table { session, .. } => {
                    (session.set(&cell.path, &edit.text).err()).map(|e| e.to_string())
                }
                Source::Messages { .. } => messages::unfit(&edit.text).map(str::to_owned),
            },
        };
        match why {
            Some(why) => no(Some(&edit.id), why),
            None => typed.push((edit, cell.clone())),
        }
    }
    if typed.is_empty() {
        return Ok(None);
    }
    let (bytes, notes) = match made(state, id, &read, &typed) {
        Ok(own) => own,
        Err(why) => {
            no(None, why.message);
            return Ok(None);
        }
    };
    // Read again from the files it would leave: what comes back is what was typed, letter for letter, and every
    // other text that can be typed into is what it was.
    let again = match reread(state, id, &read, &bytes) {
        Ok(cells) => cells,
        Err(why) => {
            no(
                None,
                format!(
                    "The file these texts make does not open again: {}",
                    why.message
                ),
            );
            return Ok(None);
        }
    };
    let back: HashMap<&str, &str> =
        (again.iter().map(|c| (c.id.as_str(), c.text.as_str()))).collect();
    let before = out.refused.len();
    let mine: HashSet<&str> = typed.iter().map(|(e, _)| e.id.as_str()).collect();
    let others = read
        .cells
        .iter()
        .filter(|c| c.locked.is_none() && !c.doubled);
    let moved = (others.filter(|c| !mine.contains(c.id.as_str())))
        .find(|c| back.get(c.id.as_str()) != Some(&c.text.as_str()));
    if let Some(cell) = moved {
        out.refused.push(Refusal {
            entry,
            id: None,
            why: format!(
                "Saved, another text would change too ({} {}), which was not typed here. Nothing was put in.",
                cell.record, cell.field
            ),
        });
    }
    let texts: Vec<&str> = (typed.iter())
        .flat_map(|(e, c)| [c.text.as_str(), e.text.as_str()])
        .collect();
    let facts = read.facts(&texts);
    for (at, (edit, cell)) in typed.iter().enumerate() {
        match back.get(edit.id.as_str()) {
            Some(text) if *text == edit.text => out.changes.push(TextChange {
                entry,
                id: edit.id.clone(),
                before: cell.text.clone(),
                after: edit.text.clone(),
                bytes_before: facts[2 * at].bytes,
                bytes_after: facts[2 * at + 1].bytes,
                marks: facts[2 * at + 1].marks.clone(),
            }),
            Some(text) => out.refused.push(Refusal {
                entry,
                id: Some(edit.id.clone()),
                why: format!("Saved, the file would hold {text:?} there, not what was typed"),
            }),
            None => out.refused.push(Refusal {
                entry,
                id: Some(edit.id.clone()),
                why: "Saved, the file would not hold this text any more".to_owned(),
            }),
        }
    }
    if out.refused.len() > before || bytes == *read.was.last().unwrap_or(&Vec::new()) {
        return Ok(None);
    }
    out.notes.extend(notes);
    out.files.push(read.file.clone());
    let was = sha256(read.was.last().map_or(&[][..], Vec::as_slice));
    Ok(Some(Part { entry, was, bytes }))
}

/// What `edits` would do to the table of `entry`, each language read as it is now; `seen` is what the sheet showed of
/// each language ([`SheetLanguage::seen`]). With `stage`, and nothing refused, the changed files go into the change
/// list as one change.
pub(super) fn apply(
    state: &AppState,
    id: u64,
    entry: usize,
    edits: &[TextEdit],
    seen: &BTreeMap<usize, String>,
    stage: bool,
) -> CommandResult<Checked> {
    let archive = state.archive(id)?;
    let (mut out, mut parts) = (Checked::default(), Vec::new());
    let known = entries(state, id, &archive, entry)?;
    for edit in edits.iter().filter(|e| !known.contains(&e.entry)) {
        out.refused.push(Refusal {
            entry: edit.entry,
            id: Some(edit.id.clone()),
            why: "This table has no such language now. Read the sheet again.".to_owned(),
        });
    }
    for &at in &known {
        let own: Vec<&TextEdit> = edits.iter().filter(|e| e.entry == at).collect();
        if own.is_empty() {
            continue;
        }
        let read = read(state, id, &archive, at)?;
        let mut no = |why: String| {
            out.refused.push(Refusal {
                entry: at,
                id: None,
                why,
            });
        };
        if seen.get(&at) != Some(&read.seen()) {
            no(format!(
                "{} changed since the sheet read it. Read the sheet again: what you typed stays here.",
                read.file
            ));
            continue;
        }
        let pair = route::pair_of(&archive.pack, at, read.page).ok().flatten();
        let files: Vec<usize> = std::iter::once(at).chain(pair.map(|p| p.data)).collect();
        let open = unsaved(state, id, &files);
        if !open.is_empty() {
            no(format!(
                "{} is open with changes that are not saved. Save or close it first: a text put in from here \
                 would leave that table unable to save.",
                open.join(", ")
            ));
            continue;
        }
        parts.extend(written(state, id, read, &own, &mut out)?);
    }
    if !out.refused.is_empty() {
        out.files.clear();
        out.notes.clear();
        return Ok(out);
    }
    if stage && !parts.is_empty() {
        out.staged = stage_files(state, id, parts)?;
    }
    Ok(out)
}

/// The texts of the table of entry `entry`, every language beside the others.
#[tauri::command]
pub async fn legacy_text_sheet(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Sheet> {
    crate::state::on_state(&app, move |state| sheet(state, archive_id, entry)).await
}

/// What the typed texts `edits` would change, with nothing staged.
#[tauri::command]
pub async fn legacy_text_sheet_check(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    edits: Vec<TextEdit>,
    seen: BTreeMap<usize, String>,
) -> CommandResult<Checked> {
    crate::state::on_state(&app, move |state| {
        apply(state, archive_id, entry, &edits, &seen, false)
    })
    .await
}

/// Puts the typed texts `edits` into the client's change list as one change, or nothing when any is refused.
#[tauri::command]
pub async fn legacy_text_sheet_apply(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    edits: Vec<TextEdit>,
    seen: BTreeMap<usize, String>,
) -> CommandResult<Checked> {
    crate::state::on_state(&app, move |state| {
        apply(state, archive_id, entry, &edits, &seen, true)
    })
    .await
}

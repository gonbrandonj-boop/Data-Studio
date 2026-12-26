//! An old client's tables, and Episode 8's two sets of them. The game's own are
//! `BinarySData`'s `DB*` files with their text files beside them, one per language; the older `.SData` files are "also
//! shipped" and stay editable; the quests the game opens are `Npc\`'s. A quest set whose text files do not all fit it
//! is damaged: the game refuses to start with such a pair in `Npc\`, so it opens read only ([`DAMAGED`]).
//!
//! A table read with its text file is saved as one change of the client's list: a Replace of each file that
//! changed, staged together ([`stage_files`]), and Undo takes them back together.
//! Both files are checked against what the table was read from ([`pair_sha`]), and a refused save stages nothing. A save
//! that adds or removes rows writes them into the other languages' text files in the same change
//! ([`other_languages`]): a new row gets the saved language's texts there, and the rows each language had keep its own.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use serde::Serialize;
use studio_formats::archive::extract::write_checked;
use studio_formats::crypto::sha256;
use studio_formats::file_name::fold;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::file;
use studio_formats::tables::legacy_layout::{self, LAYOUT};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Issue, LayoutStore, TableDocument};
use studio_formats::tables::{legacy_lists, raw_file};
use tauri::AppHandle;

use super::changes::{self, Change, ChangeList, ClientChanges, Imported, Which};
use super::hold::part_of;
use super::route::{self, Pair};
use crate::commands::tables::{StageResult, client_page, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, TableDoc};

/// Why a damaged quest set opens read only. The game opens `Npc\`'s pair and never `BinarySData`'s.
pub(crate) const DAMAGED: &str = "These quests' text files do not all fit them: at least one NpcQuestTrans file holds \
     another number of rows than the NpcQuest.SData beside it. The game refuses to start when the pair in Npc\\ does \
     not fit; it never reads the older pair in BinarySData. They open read only, with the texts of the file they were \
     opened by, or of the first language that fits when that one does not; the client's tables page names each \
     language that does not fit";

/// What a quest save refused for a text file of another language that would not fit them after it says: `{}` is the
/// file. A save writes every language's rows ([`Ep8Format::other_language`]), so this is the last check before staging.
const OTHER_LANGUAGE: &str = "would not fit these quests after this save: every language's NpcQuestTrans file repeats \
     their NPCs and quests, and the game refuses to start when one holds another number of them";

/// The SHA-256 a table read with its texts is saved against: of both files' SHA-256s, so a change to either refuses it.
pub(crate) fn pair_sha(data: &[u8], texts: &[u8]) -> [u8; 32] {
    sha256(&[sha256(data), sha256(texts)].concat())
}

/// Of each text file of the quests `pair` after the one it opens with, whether it fits their data file `data`: its
/// bytes, or why not. Each file is read by `bytes_of`.
pub(super) fn others_fit(
    pair: &Pair,
    data: &[u8],
    store: &LayoutStore,
    bytes_of: &dyn Fn(usize) -> CommandResult<Vec<u8>>,
) -> CommandResult<Vec<Result<Vec<u8>, String>>> {
    let fits = |&at: &usize| {
        let texts = bytes_of(at)?;
        let fits = pair.format.quest_texts_fit(data, &texts, LAYOUT, store);
        Ok(fits.map(|()| texts).map_err(|e| e.to_string()))
    };
    pair.texts.iter().skip(1).map(fits).collect()
}

/// Of each of `texts`, the table `data` makes with it or why it makes none, read side by side.
fn fit_all(
    format: Ep8Format,
    data: &[u8],
    texts: &[impl AsRef<[u8]> + Sync],
    store: &LayoutStore,
) -> Vec<Result<Vec<u8>, String>> {
    std::thread::scope(|s| {
        let reads: Vec<_> = (texts.iter())
            .map(|t| s.spawn(move || format.open(data, Some(t.as_ref()), LAYOUT, store)))
            .collect();
        (reads.into_iter())
            .map(|r| match r.join() {
                Ok(read) => read.map_err(|e| e.to_string()),
                Err(_) => Err("reading it failed".to_owned()),
            })
            .collect()
    })
}

/// Refused, by name, when the list `list` of the client `archive` (open as `id`) would leave an Episode 8
/// table with a text file that does not fit it, the same check as staging's ([`fit_all`]): of quests, the game refuses to
/// start. Checked language by language, so a text file the client holds not
/// fitting already is left to be mended file by file, and every other must still fit. Run while the list is held,
/// before the save writes anything.
pub(crate) fn fit_after_save(
    state: &AppState,
    id: u64,
    archive: &OpenArchive,
    list: &ChangeList,
) -> CommandResult<()> {
    let (pack, page) = (&archive.pack, client_page(state, id));
    let mut checked: Vec<usize> = Vec::new();
    let replaced = || {
        (list.changes.iter().filter(|s| s.lost.is_none())).filter_map(|s| match &s.change {
            Change::Replace { entry, .. } => Some(*entry),
            _ => None,
        })
    };
    for entry in replaced() {
        let name = pack.display_name(entry);
        if checked.contains(&entry) || Ep8Format::of_name(file_name(&name), page).is_none() {
            continue;
        }
        // A file the studio cannot pair never opened as a table, so no save of it made a set.
        let Ok(Some(pair)) = route::pair_of(pack, entry, page) else {
            continue;
        };
        checked.extend(pair.texts.iter().chain([&pair.data]));
        let store = legacy_layout::store()?;
        let reads = |bytes_of: &dyn Fn(usize) -> CommandResult<Vec<u8>>| -> CommandResult<_> {
            let texts: Vec<Vec<u8>> = (pair.texts.iter())
                .map(|&at| bytes_of(at))
                .collect::<CommandResult<_>>()?;
            Ok(fit_all(pair.format, &bytes_of(pair.data)?, &texts, &store))
        };
        let after = reads(&|at| route::bytes_now(state, id, at))?;
        if after.iter().all(Result::is_ok) {
            continue;
        }
        let before = reads(&|at| Ok(pack.read_entry(at)?))?;
        let lost = (pair.texts.iter().zip(after).zip(before)).find_map(|((&at, after), before)| {
            match (after, before) {
                (Err(why), Ok(_)) => Some((at, why)),
                _ => None,
            }
        });
        let Some((at, why)) = lost else {
            continue;
        };
        let game = match pair.format.data {
            "NpcQuest" => " The game refuses to start with quests whose texts do not fit them.",
            _ => "",
        };
        // The set's files this list replaces: one of their changes is the one to undo (m-c).
        let undo: Vec<String> = ([at, pair.data].into_iter())
            .filter(|&e| replaced().any(|r| r == e))
            .map(|e| file_name(&pack.display_name(e)).to_owned())
            .collect();
        let undo = match undo.is_empty() {
            true => String::new(),
            false => format!(" of {}", undo.join(" or ")),
        };
        return Err(refuse(format!(
            "{} would not fit {} after this save: {why}.{game} Nothing was saved, and the change list keeps every \
             change: undo the change{undo} that leaves it so, then save again.",
            file_name(&pack.display_name(at)),
            file_name(&pack.display_name(pair.data))
        )));
    }
    Ok(())
}

/// The set a table of an old client is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableSet {
    /// The tables the game reads: Episode 8's `BinarySData`, and the quests and the guild house in `Npc\`; any other client's `.SData`.
    Game,
    /// Episode 8's older `.SData` files, shipped beside its own and still editable.
    Shipped,
    /// Character and model lists (`.MON`, `.ITM`, `.MLT`, `.ALT`).
    Other,
    /// The cloak lists (`.pc` profiles, `.CTL` cloth textures, `cloak\emblem\*.dat` emblems).
    Cloak,
}

/// A text file of an Episode 8 table.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFile {
    /// The language its name ends with (`USA`, `GER`, `GERMANY`); empty for one without.
    pub language: String,
    pub entry: usize,
    /// Why it does not fit its quests.
    pub misfit: Option<String>,
}

/// A table of an old client, the copy the game reads.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientTable {
    /// As the client's tree shows it (`Data\BinarySData\DBItemData.SData`).
    pub path: String,
    pub entry: usize,
    pub set: TableSet,
    /// Episode 8's text files beside it, the one it opens with first.
    pub texts: Vec<TextFile>,
    /// Why it opens read only: its quest texts do not all fit it.
    pub damaged: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientTables {
    /// An Episode 8 client: its `BinarySData` holds the game's tables.
    pub ep8: bool,
    pub tables: Vec<ClientTable>,
    /// The client's message file (`sysmsg-uni.txt`), when it has one: its texts open as a sheet
    /// ([`super::translate`]).
    pub messages: Option<usize>,
}

/// The tables of the old client open as `id`, by path: each the copy the game reads (`changes::find_file`), Episode
/// 8's text files listed with their tables.
pub(crate) fn list(state: &AppState, id: u64) -> CommandResult<ClientTables> {
    let archive = state.archive(id)?;
    let page = client_page(state, id).label();
    // Read before the list is made: a change staged meanwhile makes the next list again.
    let copies = super::rebase::staged_copies(state, id);
    let kept = || KEPT_LISTS.lock().unwrap_or_else(PoisonError::into_inner);
    let of_it = |k: &KeptList| std::ptr::eq(k.archive.as_ptr(), Arc::as_ptr(&archive));
    if let Some(k) = (kept().iter()).find(|k| of_it(k) && k.page == page && k.copies == copies) {
        return Ok(k.tables.clone());
    }
    let tables = list_read(state, id, &|at| route::bytes_now(state, id, at))?;
    #[cfg(test)]
    LISTS_MADE.with(|made| made.set(made.get() + 1));
    let mut kept = kept();
    kept.retain(|k| k.archive.strong_count() > 0 && !of_it(k));
    kept.push(KeptList {
        archive: Arc::downgrade(&archive),
        page,
        copies,
        tables: tables.clone(),
    });
    Ok(tables)
}

/// A list of an old client's tables ([`list`]) and what it was made of: the open archive, whose entries never change
/// (a change opens it again), the code page and the copies the change list puts in place of entries. The Tables page
/// asks on every visit, and Quick edit on every open: an Episode 8 folder of 50,000 files took a second each time.
struct KeptList {
    archive: Weak<OpenArchive>,
    page: &'static str,
    copies: HashMap<usize, std::path::PathBuf>,
    tables: ClientTables,
}

/// The last list of each open client.
static KEPT_LISTS: Mutex<Vec<KeptList>> = Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// How many lists this thread made rather than found kept.
    pub(super) static LISTS_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// [`list`], the quest texts counted from the bytes `bytes_of` gives of an entry (Check client: data.saf's).
pub(crate) fn list_read(
    state: &AppState,
    id: u64,
    bytes_of: &dyn Fn(usize) -> CommandResult<Vec<u8>>,
) -> CommandResult<ClientTables> {
    let archive = state.archive(id)?;
    let (pack, page) = (&archive.pack, client_page(state, id));
    let index = archive.pack.client().index();
    let files = index.files();
    // Of each name, the copy `changes::find_file` finds: the later one.
    let last: HashMap<Vec<u8>, usize> = (files.iter().enumerate())
        .map(|(i, (name, _))| (fold(name), i))
        .collect();
    let read = (0..files.len()).filter(|&i| {
        let name = pack.display_name(i);
        let text = Ep8Format::of_name(file_name(&name), page).is_some_and(|(_, text)| text);
        route::is_table(&name) && !text && last.get(&fold(&files[i].0)) == Some(&i)
    });
    let read: Vec<usize> = read.collect();
    let ep8 = read.iter().any(|&i| {
        let name = pack.display_name(i);
        folder_is(&name, "BinarySData") && Ep8Format::of_name(file_name(&name), page).is_some()
    });
    let store = legacy_layout::store()?;
    let mut tables = Vec::with_capacity(read.len());
    for entry in read {
        let name = pack.display_name(entry);
        // A pair the studio cannot tell says why when it is opened.
        let pair = route::pair_of(pack, entry, page).ok().flatten();
        let texts = pair.as_ref().map_or_else(Vec::new, |p| p.texts.clone());
        let quests = pair
            .as_ref()
            .filter(|p| p.format.data == "NpcQuest" && !p.texts.is_empty());
        let misfits = match quests {
            Some(p) => misfits(bytes_of, p, &store)?,
            None => vec![None; texts.len()],
        };
        let sdata = name.to_ascii_lowercase().ends_with(".sdata");
        let cloak =
            raw_file::schema_of_path(&name).is_some_and(|id| legacy_lists::rules_of(&id).is_some());
        let set = match (ep8, sdata) {
            _ if cloak => TableSet::Cloak,
            (_, false) => TableSet::Other,
            (false, true) => TableSet::Game,
            (true, true) if folder_is(&name, "BinarySData") || !texts.is_empty() => TableSet::Game,
            // The guild house has no newer file: the game reads this one (ps0032 0x57A500).
            (true, true)
                if folder_is(&name, "Npc")
                    && file_name(&name).eq_ignore_ascii_case("GuildHouse.SData") =>
            {
                TableSet::Game
            }
            (true, true) => TableSet::Shipped,
        };
        let texts: Vec<TextFile> = (texts.iter().zip(misfits))
            .map(|(&at, misfit)| TextFile {
                language: language(&pack.display_name(at)),
                entry: at,
                misfit,
            })
            .collect();
        let damaged = damaged(pack, &texts);
        tables.push(ClientTable {
            path: changes::shown(index, &files[entry].0),
            entry,
            set,
            texts,
            damaged,
        });
    }
    tables.sort_by_key(|t| t.path.to_ascii_lowercase());
    let messages = super::client_map::entry_named(&archive.pack, super::translate_messages::FILE);
    Ok(ClientTables {
        ep8,
        tables,
        messages,
    })
}

/// The client's tables ([`list`]).
#[tauri::command]
pub async fn legacy_client_tables(app: AppHandle, id: u64) -> CommandResult<ClientTables> {
    crate::state::on_state(&app, move |state| list(state, id)).await
}

/// Of each text file of the quests `pair`, its bytes and the quests' as `read` gives them, why it does not fit them.
fn misfits(
    read: &dyn Fn(usize) -> CommandResult<Vec<u8>>,
    pair: &Pair,
    store: &LayoutStore,
) -> CommandResult<Vec<Option<String>>> {
    let data = read(pair.data)?;
    let texts: Vec<Vec<u8>> =
        (pair.texts.iter().map(|&at| read(at))).collect::<CommandResult<_>>()?;
    let fits = |t: &Vec<u8>| (pair.format.quest_texts_fit(&data, t, LAYOUT, store)).err();
    let mut why: Vec<_> = texts.iter().map(|t| Some(fits(t)?.to_string())).collect();
    // After its texts are read, a table is made of the quests alike in every language: one says it for all that fit.
    if let Some(at) = why.iter().position(Option::is_none)
        && let Err(e) = pair.format.open(&data, Some(&texts[at]), LAYOUT, store)
    {
        for fitting in why.iter_mut().filter(|w| w.is_none()) {
            *fitting = Some(e.to_string());
        }
    }
    Ok(why)
}

/// A data file and one language's text file, by their bytes.
type Bytes<'a> = (&'a [u8], &'a [u8]);

/// The text files `others` (entry and bytes) of the other languages of the table `format`, made to fit its save from
/// `saved.0` to `saved.1` (each the data file and the saved language's texts, [`Ep8Format::other_language`]): a [`Part`]
/// of each that changes, and its name (`shown`). Refused, with the file's name, when one cannot take the rows the save
/// added or removed, or, of quests, would not fit them after it. `typed_in` is the page the saved table's texts were
/// typed in, and `page_of` the page each other file is read in: a new row's texts are written in that file's own page,
/// and the save is refused when it has no letters for one.
fn other_languages(
    format: Ep8Format,
    saved: (Bytes<'_>, Bytes<'_>),
    others: &[(usize, Vec<u8>)],
    (typed_in, page_of): (CodePage, &dyn Fn(usize) -> CodePage),
    store: &LayoutStore,
    shown: &dyn Fn(usize) -> String,
) -> CommandResult<(Vec<Part>, Vec<String>)> {
    let (mut parts, mut grown) = (Vec::new(), Vec::new());
    for (at, bytes) in others {
        let pages = (typed_in, page_of(*at));
        let made = format.other_language_in(saved.0, saved.1, bytes, pages).map_err(|e| {
            refuse(format!(
                "{} cannot take the rows this save adds or removes: {e}. Nothing was staged, and your edits stay here.",
                shown(*at)
            ))
        })?;
        if let Some(made) = made.filter(|made| made != bytes) {
            grown.push(shown(*at));
            parts.push(Part {
                entry: *at,
                was: sha256(bytes),
                bytes: made,
            });
        }
    }
    if format.data == "NpcQuest" {
        let finals: Vec<&[u8]> = (others.iter())
            .map(|(at, bytes)| {
                let made = parts.iter().find(|p| p.entry == *at);
                made.map_or(bytes.as_slice(), |p| p.bytes.as_slice())
            })
            .collect();
        let fits = fit_all(format, saved.1.0, &finals, store);
        if let Some(at) = fits.iter().position(Result::is_err) {
            return Err(refuse(format!(
                "{} {OTHER_LANGUAGE}. Nothing was staged, and your edits stay here.",
                shown(others[at].0)
            )));
        }
    }
    Ok((parts, grown))
}

/// The languages (each its name, and its text file before and after a save
/// that added or removed rows) of the table `format`, whose texts are found by their key, that lacked texts for some of
/// its rows (`data`: the data file before and after) already: those rows still lack them.
fn kept_gap(
    format: Ep8Format,
    data: (&[u8], &[u8]),
    languages: &[(String, &[u8], &[u8])],
) -> Option<String> {
    let gaps = |data: &[u8], after: bool| {
        let texts: Vec<&[u8]> = (languages.iter())
            .map(|l| if after { l.2 } else { l.1 })
            .collect();
        format.rows_without_texts(data, &texts).ok().flatten()
    };
    let (before, after) = (gaps(data.0, false)?, gaps(data.1, true)?);
    let gapped: Vec<usize> = (0..languages.len()).filter(|&i| before[i] > 0).collect();
    if gapped.is_empty() {
        return None;
    }
    // Each language once: its count now, and the one before only when the save changed it (m-d).
    let each = gapped.iter().map(|&i| match before[i] == after[i] {
        true => format!("{} {}", languages[i].0, after[i]),
        false => format!("{} {} ({} before)", languages[i].0, after[i], before[i]),
    });
    Some(format!(
        "some text files had no row for some of the table's rows already, and those rows still have none there: {}",
        each.collect::<Vec<_>>().join(", ")
    ))
}

/// [`ClientTable::damaged`]: each text file that does not fit, by name, and why.
fn damaged(pack: &studio_formats::archive::ClientArchive, texts: &[TextFile]) -> Option<String> {
    let misfits: Vec<String> = (texts.iter())
        .filter_map(|t| {
            let why = t.misfit.as_deref()?;
            Some(format!("{}: {why}", file_name(&pack.display_name(t.entry))))
        })
        .collect();
    (!misfits.is_empty()).then(|| format!("{DAMAGED}. {}.", misfits.join("; ")))
}

fn file_name(path: &str) -> &str {
    path.rsplit_once('\\').map_or(path, |(_, name)| name)
}

/// Whether the folder of the archive path `path` is named `folder`.
pub(super) fn folder_is(path: &str, folder: &str) -> bool {
    let dir = path.rsplit_once('\\').map_or("", |(dir, _)| dir);
    file_name(dir).eq_ignore_ascii_case(folder)
}

/// The language a text file's name ends with (`DBItemText_GER.SData`: `GER`); empty for one without.
pub(super) fn language(path: &str) -> String {
    let name = file_name(path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    stem.split_once('_').map_or("", |(_, l)| l).to_owned()
}

/// `names` as a sentence lists them: `A`, `A and B`, `A, B and C`.
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn refuse(message: String) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// One file of a change staged with others as one ([`stage_files`]): entry `entry` of the client, whose bytes were
/// read with the SHA-256 `was`, becomes `bytes`.
pub(crate) struct Part {
    pub(crate) entry: usize,
    pub(crate) was: [u8; 32],
    pub(crate) bytes: Vec<u8>,
}

/// One new file of a change staged with others as one ([`stage_files_added`]): the client gets `bytes` at `path`, a
/// path it does not hold. Read again from the disk, the copy must pass `check`.
pub(crate) struct AddedPart {
    pub(crate) path: Vec<u8>,
    pub(crate) bytes: Vec<u8>,
    pub(crate) check: fn(&[u8]) -> studio_formats::error::Result<()>,
}

/// Stages `parts` into the change list of the old client open as `id` as one change, which Undo takes back whole: a
/// Replace of each file `bytes` change. Refused, with nothing staged, when any file is not as `was` says any more (the
/// list replaced it, or took its replacement back). `None` when no part changes its file. Episode 8's
/// data and text files and a world file's edits (`map_edit::save`) are staged through this.
pub(crate) fn stage_files(
    state: &AppState,
    id: u64,
    parts: Vec<Part>,
) -> CommandResult<Option<ClientChanges>> {
    stage_files_checked(state, id, parts, None)
}

/// What a staged copy must pass when it is read again, by the entry it replaces ([`stage_files_checked`]).
pub(crate) type Check<'a> = &'a dyn Fn(usize, &[u8]) -> studio_formats::error::Result<()>;

/// [`stage_files`], each copy passing `check` when it is read again from the disk: before the list names it, where
/// one that fails is removed and nothing is staged; and once the list names it, read through the list as every
/// reader reads it, where one that fails (or holds other bytes) has the list written as it was again.
pub(crate) fn stage_files_checked(
    state: &AppState,
    id: u64,
    parts: Vec<Part>,
    check: Option<Check<'_>>,
) -> CommandResult<Option<ClientChanges>> {
    let archive = state.archive(id)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let list = changes::current(&archive, &work)?;
    stage_held(state, id, &archive, &work, list, (parts, Vec::new()), check)
}

/// [`stage_files_checked`] with the new files `added` in the same change: each an Add of a path the client does not
/// hold (one the list already adds at that path is taken the place of). Refused, nothing is staged and no copy is
/// left: a new file is in the list only with every file of its change.
#[cfg(test)]
pub(crate) fn stage_files_added(
    state: &AppState,
    id: u64,
    parts: Vec<Part>,
    added: Vec<AddedPart>,
    check: Option<Check<'_>>,
) -> CommandResult<Option<ClientChanges>> {
    Ok(stage_files_swap(state, id, parts, added, check)?.map(|(view, _)| view))
}

/// [`stage_files_added`], answering with the staged list what the staging did to it ([`changes::Swap`]), so it can be
/// taken back whole later: beside the list, why not, when a copy the staging removed could not be kept.
pub(crate) fn stage_files_swap(
    state: &AppState,
    id: u64,
    parts: Vec<Part>,
    added: Vec<AddedPart>,
    check: Option<Check<'_>>,
) -> CommandResult<Option<(ClientChanges, Result<changes::Swap, String>)>> {
    let archive = state.archive(id)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let list = changes::current(&archive, &work)?;
    let entries: Vec<usize> = parts.iter().map(|p| p.entry).collect();
    let paths: Vec<Vec<u8>> = added.iter().map(|a| a.path.clone()).collect();
    // Not kept, the save goes on all the same: it is only not stepped back over.
    let before = changes::Before::of(&work, &list, &entries, &paths).map_err(|e| e.message);
    let Some(view) = stage_held(state, id, &archive, &work, list, (parts, added), check)? else {
        return Ok(None);
    };
    let swap = before.and_then(|b| {
        let now = changes::read(&work).map_err(|e| e.message)?;
        b.to(&work, &now)
    });
    Ok(Some((view, swap)))
}

/// [`stage_files`] while the list `list` is held.
pub(super) fn stage_held(
    state: &AppState,
    id: u64,
    archive: &OpenArchive,
    work: &Path,
    mut list: ChangeList,
    (parts, added): (Vec<Part>, Vec<AddedPart>),
    check: Option<Check<'_>>,
) -> CommandResult<Option<ClientChanges>> {
    let index = archive.pack.client().index();
    let files = index.files();
    // A new file's path is free in the client: no file or folder has it, nor a name the game takes for it.
    for new in &added {
        changes::refuse_twin(index, &new.path, None, true)?;
    }
    let mut changed = Vec::new();
    for part in parts {
        let path = (files.get(part.entry).map(|(path, _)| path.clone()))
            .ok_or_else(|| CommandError::not_found(format!("entry {}", part.entry)))?;
        let now = route::bytes_now(state, id, part.entry)?;
        if sha256(&now) != part.was {
            return Err(refuse(format!(
                "{} is not the file it was read from any more (the client's change list replaced it or took its \
                 replacement back). Nothing was staged.",
                changes::shown(index, &path)
            )));
        }
        if part.bytes != now {
            changed.push((part, path));
        }
    }
    if changed.is_empty() && added.is_empty() {
        return Ok(None);
    }
    let (mut made, mut staged): (Vec<String>, _) = (Vec::new(), Vec::new());
    let mut saved = Vec::new();
    let mut saved_new = Vec::new();
    for (part, path) in changed {
        let n = changes::reserve(&mut list);
        let reads = |back: &[u8]| check.map_or(Ok(()), |check| check(part.entry, back));
        saved.push((
            part.entry,
            sha256(&part.bytes),
            changes::shown(index, &path),
        ));
        let copy = copy(work, n, &part.bytes, &reads).inspect_err(|_| {
            let parts: Vec<String> = made.iter().map(|c| c.replace(".copy", ".part")).collect();
            changes::remove_copies(work, &parts);
        })?;
        made.push(copy.file.clone());
        let which = Which::at(&files, part.entry);
        let entry = part.entry;
        staged.push((
            n,
            Change::Replace {
                entry,
                path,
                copy,
                which,
            },
        ));
    }
    for new in added {
        let n = changes::reserve(&mut list);
        let shown = changes::shown(index, &new.path);
        let copy = copy(work, n, &new.bytes, &new.check).inspect_err(|_| {
            let parts: Vec<String> = made.iter().map(|c| c.replace(".copy", ".part")).collect();
            changes::remove_copies(work, &parts);
        })?;
        made.push(copy.file.clone());
        let at = studio_formats::file_name::decode_ansi(&new.path);
        saved_new.push((at, shown, sha256(&new.bytes), new.check));
        let path = new.path;
        staged.push((n, Change::Add { path, copy }));
    }
    // The last look: each new file read through the list that now adds it, then each replaced one with `check`.
    let read = || {
        for (at, shown, sha, check) in &saved_new {
            let back = super::rebase::added_copy(state, id, at)
                .ok_or_else(|| "the change list does not add it".to_owned())
                .and_then(|copy| std::fs::read(copy).map_err(|e| e.to_string()));
            let why = match back {
                Ok(now) if sha256(&now) != *sha => {
                    "it holds other bytes than were saved".to_owned()
                }
                Ok(now) => match check(&now) {
                    Ok(()) => continue,
                    Err(e) => e.to_string(),
                },
                Err(why) => why,
            };
            return Err(CommandError::new(
                "io",
                format!("{shown} was staged, but read again through the change list: {why}."),
            ));
        }
        let Some(check) = check else { return Ok(()) };
        for (entry, sha, shown) in &saved {
            let why = match route::bytes_now(state, id, *entry) {
                Ok(now) if sha256(&now) != *sha => {
                    "it holds other bytes than were saved".to_owned()
                }
                Ok(now) => match check(*entry, &now) {
                    Ok(()) => continue,
                    Err(e) => e.to_string(),
                },
                Err(e) => e.message,
            };
            return Err(CommandError::new(
                "io",
                format!("{shown} was staged, but read again through the change list: {why}."),
            ));
        }
        Ok(())
    };
    changes::commit_read(work, archive, id, list, staged, (&made, &read), true).map(Some)
}

/// The copy of change `n`, `bytes`, written as `<n>.part` while the list is held: [`changes::commit_as`] makes it
/// `<n>.copy`, or removes it when the change is refused. Read again from the disk before and after it takes that
/// name, it must hold `bytes` and pass `check`; one that does not is not left there.
fn copy(
    work: &Path,
    n: u64,
    bytes: &[u8],
    check: &dyn Fn(&[u8]) -> studio_formats::error::Result<()>,
) -> CommandResult<Imported> {
    write_checked(&part_of(work, n), bytes, check).map_err(|e| {
        // One that failed in its place and could not be removed there: once more, or it is logged.
        if !e.as_it_was {
            changes::remove_copies(work, &[format!("{n}.part")]);
        }
        e.why
    })?;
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

/// The archive and entry of the table `doc` when it is an old client's, read through the built-in layout and not read
/// only.
fn client_table(state: &AppState, doc: &TableDoc) -> Option<(u64, usize)> {
    let client = state.archive(doc.archive_id).is_ok();
    let own = doc.file.is_none() && doc.older.is_none() && super::built_in(&doc.session).is_some();
    (client && own).then_some((doc.archive_id, doc.entry))
}

/// Why the page another language's text file is read in may be wrong.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Guess {
    /// Nobody chose one, and its own texts do not settle one.
    Untold,
    /// A page may be kept for it by hand, and that could not be read.
    Unread,
    /// Its own texts settle the page, and some of them look written in another.
    Mixed,
}

impl Guess {
    fn of(told: route::page_of::Told, unread: bool) -> Option<Self> {
        told.unsure.then_some(match told.from {
            _ if unread => Self::Unread,
            route::page_of::PageFrom::Texts => Self::Mixed,
            _ => Self::Untold,
        })
    }

    /// What a save that changed the rows of `files` says of their page. It may only have removed some, so it does not
    /// say that a text was written.
    fn said(self, files: &str) -> String {
        let why = match self {
            Self::Untold => "is a guess: nothing chose one, and its own texts do not tell one",
            Self::Unread => {
                "is a guess: a page may be chosen for it by hand, and that choice could not be read"
            }
            Self::Mixed => {
                "may be wrong for some of its texts: they tell that page, but some of them look written in another"
            }
        };
        format!(
            "The code page of {files} {why}. The texts of new rows go into it in that page: open it and see that they \
             read right"
        )
    }
}

/// Saves the table `table_id` when it is an Episode 8 table read from an old client with its text file: its data file,
/// that text file, and each other language's text file the rows it added or removed reach ([`other_languages`]), staged as
/// one change ([`stage_held`]); `None` for any other table, and for one whose files are not
/// those it was read from any more (the stage refuses that in its words). Refused, nothing is staged and the edits
/// stay in the table.
pub(crate) fn stage(state: &AppState, table_id: u64) -> CommandResult<Option<StageResult>> {
    // A table with nothing to save reads no file: [`changes_table::stage`] refuses it.
    let of = |doc: &TableDoc| client_table(state, doc).filter(|_| doc.session.dirty());
    let Some((id, entry)) = with_doc(state, table_id, |doc| Ok(of(doc)))? else {
        return Ok(None);
    };
    let archive = state.archive(id)?;
    let work = changes::work_of(state, &archive)?;
    let page = with_doc(state, table_id, |doc| Ok(doc.session.code_page))?;
    // The page each other language's file is read in, which its own texts may tell, and why it may be wrong: asked before the list is held, since it reads those files as the list has them. One whose page could not be
    // asked is left as it is by a save that would not change it, and refuses one that would (below): its page is not
    // known, and a new row's texts are never written into it as this table's bytes.
    type Asked = Result<(CodePage, Option<Guess>), String>;
    let other_pages: HashMap<usize, Asked> = match route::pair_of(&archive.pack, entry, page) {
        Ok(Some(pair)) => (pair.texts.iter().skip(1))
            .map(|&at| {
                let unread = route::page_of::choice_unread(state, id, at);
                let asked = route::page_of::opens_in(state, id, at);
                let asked = asked.map(|(page, told)| (page, Guess::of(told, unread)));
                (at, asked.map_err(|e| e.message))
            })
            .collect(),
        _ => HashMap::new(),
    };
    let page_of_other = |at: usize| match other_pages.get(&at) {
        Some(Ok((page, _))) => *page,
        _ => page,
    };
    // The list first, then the documents: the order the list's save and Undo take them in.
    let _held = changes::hold(&work)?;
    let Some(pair) = route::pair_of(&archive.pack, entry, page)? else {
        return Ok(None);
    };
    let Some(&text) = pair.texts.first() else {
        return Ok(None);
    };
    let data_now = route::bytes_now(state, id, pair.data)?;
    let texts_now = route::bytes_now(state, id, text)?;
    let was = pair_sha(&data_now, &texts_now);
    if with_doc(state, table_id, |doc| Ok(doc.on_disk != Some(was)))? {
        return Ok(None);
    }
    // The other languages' text files, which get the rows a save adds or removes.
    let others: Vec<(usize, Vec<u8>)> = (pair.texts.iter().skip(1))
        .map(|&at| Ok((at, route::bytes_now(state, id, at)?)))
        .collect::<CommandResult<_>>()?;
    let store = legacy_layout::store()?;
    let list = changes::current(&archive, &work)?;
    let shown = |at: usize| {
        let name = archive.pack.display_name(at);
        file_name(&name).to_owned()
    };
    // The table as it is now: its files are made without the tables' lock held, so other tables (and this one) can be
    // edited meanwhile. The list is held, and every change of the files the table was read from holds it too.
    let session = with_doc(state, table_id, |doc| {
        if doc.on_disk != Some(was) {
            return Err(refuse(format!(
                "{} or its texts changed while this save waited. Nothing was staged, and your edits stay here.",
                shown(pair.data)
            )));
        }
        if !doc.session.dirty() {
            return Err(refuse("this table has no edits to save".to_owned()));
        }
        // A table saved with its text file is saved in its own format only.
        if doc.session.base().is_some() {
            return Err(refuse(format!(
                "{} was changed into another format here, and a table saved with its text file is saved only in its \
                 own. Nothing was staged, and your edits stay here: undo the change of format, or use Save a copy.",
                shown(pair.data)
            )));
        }
        Ok(doc.session.for_save())
    })?;
    let (revision, mut warnings) = (session.revision(), session.validate());
    // What the table says if it is closed before its files are staged (the copy has no edits of its own).
    let closed = state_of(&session);
    let table = session.into_save_bytes(&store)?;
    let mut notes = Vec::new();
    let table_doc = TableDocument::decode(&table, &store)?;
    let (data, texts) =
        pair.format
            .write(&table_doc, &data_now, Some(&texts_now), &store, &mut notes)?;
    let texts = texts.unwrap_or_else(|| texts_now.clone());
    let before = (data_now.as_slice(), texts_now.as_slice());
    let (more, grown) = other_languages(
        pair.format,
        (before, (data.as_slice(), texts.as_slice())),
        &others,
        (page, &page_of_other),
        &store,
        &shown,
    )?;
    // A file this save would change, whose page could not be asked: refused by its name, before anything is staged.
    for part in &more {
        if let Some(Err(why)) = other_pages.get(&part.entry) {
            return Err(refuse(format!(
                "{} would get the rows this save adds or removes, but the code page it is written in could not be \
                 told ({why}). Nothing was staged, and your edits stay here.",
                shown(part.entry)
            )));
        }
    }
    // The files this save changed in a page that may be wrong, by why it may be: said with their names.
    let guessed = |why: Guess| -> Vec<String> {
        (more.iter())
            .filter_map(|part| match other_pages.get(&part.entry) {
                Some(Ok((page, Some(of)))) if *of == why => {
                    Some(format!("{} ({})", shown(part.entry), page.label()))
                }
                _ => None,
            })
            .collect()
    };
    // Said before anything else: a window that has room for one warning shows the first.
    let guesses: Vec<String> = [Guess::Untold, Guess::Unread, Guess::Mixed]
        .into_iter()
        .filter_map(|why| {
            let files = guessed(why);
            (!files.is_empty()).then(|| why.said(&and_list(&files)))
        })
        .collect();
    let pair_files = [(pair.data, &data, &data_now), (text, &texts, &texts_now)];
    let changed: Vec<_> = pair_files
        .iter()
        .filter(|(_, new, now)| new != now)
        .collect();
    let files: Vec<String> = (changed.iter())
        .map(|(at, ..)| shown(*at))
        .chain(grown.clone())
        .collect();
    // the bytes of the files this change gives new bytes, not of those it leaves.
    let size = (changed.iter().map(|(_, new, _)| new.len()))
        .chain(more.iter().map(|p| p.bytes.len()))
        .sum();
    let languages: Vec<(String, &[u8], &[u8])> =
        std::iter::once((text, texts_now.as_slice(), texts.as_slice()))
            .chain(others.iter().map(|(at, was)| {
                let made = more.iter().find(|p| p.entry == *at);
                (
                    *at,
                    was.as_slice(),
                    made.map_or(was.as_slice(), |p| p.bytes.as_slice()),
                )
            }))
            .map(|(at, was, now)| (language(&archive.pack.display_name(at)), was, now))
            .collect();
    let gap = match grown.is_empty() {
        true => None,
        false => kept_gap(pair.format, (&data_now, &data), &languages),
    };
    let mut parts = vec![
        Part {
            entry: pair.data,
            was: sha256(&data_now),
            bytes: data.clone(),
        },
        Part {
            entry: text,
            was: sha256(&texts_now),
            bytes: texts.clone(),
        },
    ];
    parts.extend(more);
    warnings.retain(|i| i.severity != "error");
    let note = |message| Issue {
        severity: "warning",
        message,
        path: Vec::new(),
    };
    notes.retain(|n| file::on_save(n) && (others.is_empty() || !n.contains(file::OTHER_TEXTS)));
    if !grown.is_empty() {
        notes.push(format!(
            "{} got the rows this save added or removed, each new one with the texts of {} until it is translated",
            and_list(&grown),
            shown(text)
        ));
        notes.extend(gap);
    }
    // Said in the table's journal before the files are written (`crate::table_journal`).
    state
        .journals
        .saving(table_id, pair_sha(&data, &texts), revision);
    let (files, staged) =
        match stage_held(state, id, &archive, &work, list, (parts, Vec::new()), None)? {
            None => {
                warnings.push(note(format!(
                    "{} and {} hold these values already: nothing was added to the change list.",
                    shown(pair.data),
                    shown(text)
                )));
                (Vec::new(), None)
            }
            Some(view) => {
                warnings.extend(view.note.map(note));
                (files, Some(pair_sha(&data, &texts)))
            }
        };
    warnings.splice(0..0, guesses.into_iter().chain(notes).map(note));
    tracing::info!(
        "table staged with its texts in the old client's change list as one change: {}",
        files.join(", ")
    );
    let done = with_doc(state, table_id, |doc| {
        if let Some(sha) = staged {
            doc.on_disk = Some(sha);
            doc.from_staged = true;
        }
        // An edit made while the files were made is not in them: the table stays unsaved.
        if !doc.session.mark_saved_at(revision) {
            doc.session.mark_unsaved();
        }
        Ok(state_of(&doc.session))
    });
    let state_now = match done {
        Ok(state_now) => state_now,
        // Closed while its files were made: the change is staged all the same.
        Err(e) if e.code == "not_found" => {
            warnings.push(note(
                "The table was closed while it was saved: its files are staged all the same."
                    .to_owned(),
            ));
            closed
        }
        Err(e) => return Err(e),
    };
    Ok(Some(StageResult {
        state: state_now,
        size,
        warnings,
        files,
        tables: Vec::new(),
    }))
}

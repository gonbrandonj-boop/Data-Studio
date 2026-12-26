//! The names an old game's map shows come from that game's own tables, never
//! from the open project (the label index is the project's) nor from a server's own files.
//!
//! - A client's map: its monsters from the monster table the game reads (Episode 8's `BinarySData\DBMonsterData.SData`,
//!   else `Monster\Monster.SData`, as the models pick it), its NPCs from `NPC\NpcQuest.SData`, each as the game
//!   reads it now: an open table as it is, else the change list's copy, else the archive's ([`client_table`]).
//! - A linked old server's map: its NPCs from the server's own `NpcQuest.SData`. Its monsters come from its
//!   database, which the studio does not read.
//!
//! Anything they do not name shows its number, and no model is drawn.
//!
//! The ids in a client's tables are named, and a pick by name finds its rows, the same way ([`naming`]). Each table's
//! names are read once and kept for the whole client while what they were read from stands ([`KeptNames`]). Reading them
//! takes 0.6-1.9 s in a release build, so a page shows what is kept ([`OwnNames::now`]) and says when that is late;
//! the UI then has them read behind it ([`OwnNames::read`], `table_read_names`).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use studio_formats::legacy::looks::{EP8_MONSTERS, MONSTERS};
use studio_formats::tables::icons::item_category;
use studio_formats::tables::labels::{Label, LabelSource, Target};
use studio_formats::tables::text::CodePage;

use crate::commands::legacy_models::entry_at;
use crate::commands::legacy_stage::table_told;
use crate::commands::table_files::read_table;
use crate::commands::tables::client_page;
use crate::labels::{Table, names_by_target, stored};
use crate::server_maps::find_named;
use crate::state::{AppState, OpenArchive};

use super::rebase::staged_copies;
use super::route::pair_of;

/// The old server's NPCs lie at the top of its Data folder.
const SERVER_NPCS: &str = "NpcQuest.SData";

/// What a client's map shows the names of.
const ON_MAPS: [Target; 2] = [Target::Monster, Target::Npc];

/// The table of an old client that names `target`, and its file: the first the client has, as the game reads Episode 8's
/// `BinarySData` before the older one. `None` for what no table of an old client names.
pub(crate) fn naming(target: Target) -> Option<(Table, &'static [&'static str])> {
    Some(match target {
        Target::Item => (
            Table::Item,
            &[r"BinarySData\DBItemData.SData", r"Item\Item.SData"],
        ),
        Target::Monster => (Table::Mons, &[EP8_MONSTERS, MONSTERS]),
        Target::Npc | Target::Quest => (Table::Npcq, &[r"NPC\NpcQuest.SData"]),
        Target::PlayerSkill => (
            Table::Skil,
            &[r"BinarySData\DBSkillData.SData", r"Character\Skill.SData"],
        ),
        Target::NpcSkill => (
            Table::Skil,
            &[
                r"BinarySData\DBNpcSkillData.SData",
                r"Monster\NpcSkill.SData",
            ],
        ),
        Target::Set => (
            Table::Seti,
            &[r"BinarySData\DBSetItemData.SData", r"Item\SetItem.SData"],
        ),
        _ => return None,
    })
}

type Names = HashMap<Target, HashMap<u64, String>>;

/// Where what a search shows of a table is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    /// The client's file, as it is saved.
    Saved,
    /// The copy the change list holds: not in the client yet.
    Listed,
    /// A table that is open with edits not saved.
    Unsaved,
}

/// What one table names, as it was read. `serial` is another one once the names are others.
pub(crate) struct Read {
    serial: u64,
    names: Arc<Names>,
    /// Why the last reading failed: the names are those read before it, if any were.
    failed: Option<String>,
}

impl Read {
    fn new(names: Result<Names, String>, before: Option<&Self>) -> Arc<Self> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let (names, failed) = match names {
            Ok(names) => (Arc::new(names), None),
            Err(e) => {
                tracing::warn!("the names of an old game's table were not read: {e}");
                (
                    before.map_or_else(Arc::default, |b| b.names.clone()),
                    Some(e),
                )
            }
        };
        let same = before.filter(|b| b.names == names);
        let serial = same.map_or_else(|| SERIAL.fetch_add(1, Ordering::Relaxed), |b| b.serial);
        Arc::new(Self {
            serial,
            names,
            failed,
        })
    }
}

/// Why `file` names nothing, or nothing new.
fn unread(file: &str, why: &str) -> String {
    format!("{file} could not be read ({})", why.trim_end_matches('.'))
}

/// The change list's copies by the entry they replace.
type Copies = HashMap<usize, PathBuf>;

/// How each file of a table stands: its change list copy, and the open document of it with its count of edits and
/// the code page its texts are shown in (a table read again in another page counts no edit).
type Stand = Vec<(Option<PathBuf>, Option<(u64, u64, &'static str)>)>;

/// One table of one client whose names are kept.
struct Slot {
    archive: Weak<OpenArchive>,
    page: &'static str,
    /// Its entry and, for an Episode 8 table, its text files' ([`pair_of`]): a rename changes only a text file. None
    /// when the client has no such table.
    entries: Vec<usize>,
    /// Held while it is read: whoever asks meanwhile waits for that reading, and no second one starts.
    reading: Mutex<()>,
    kept: Mutex<Option<(Stand, Arc<Read>)>>,
}

/// The names last read for each open client, by archive id and the first of the table's paths ([`naming`]).
#[derive(Default)]
pub struct KeptNames(Mutex<HashMap<(u64, &'static str), Arc<Slot>>>);

/// The lock, also after a panic under it: what it guards is whole between any two statements.
fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl KeptNames {
    fn get(
        &self,
        of: (u64, &'static str),
        archive: &Arc<OpenArchive>,
        page: &str,
    ) -> Option<Arc<Slot>> {
        let slot = lock(&self.0).get(&of)?.clone();
        (slot.page == page && slot.archive.as_ptr() == Arc::as_ptr(archive)).then_some(slot)
    }

    /// [`KeptNames::get`], made when there is none. Finding a table's text files goes over the client's whole index.
    fn made(
        &self,
        id: u64,
        paths: &'static [&'static str],
        archive: &Arc<OpenArchive>,
        page: CodePage,
    ) -> Arc<Slot> {
        let of = (id, paths[0]);
        if let Some(slot) = self.get(of, archive, page.label()) {
            return slot;
        }
        let entries = paths.iter().find_map(|path| entry_at(archive, path));
        let entries = entries.map_or_else(Vec::new, |at| {
            let pair = pair_of(&archive.pack, at, page).ok().flatten();
            pair.map_or_else(|| vec![at], |pair| pair.entries().collect())
        });
        let mut slots = lock(&self.0);
        // Another may have made it meanwhile: one slot, so one reading.
        let made = (slots.get(&of))
            .filter(|s| s.page == page.label() && s.archive.as_ptr() == Arc::as_ptr(archive));
        if let Some(slot) = made {
            return slot.clone();
        }
        let slot = Arc::new(Slot {
            archive: Arc::downgrade(archive),
            page: page.label(),
            entries,
            reading: Mutex::default(),
            kept: Mutex::default(),
        });
        slots.retain(|_, s| s.archive.strong_count() > 0);
        slots.insert(of, slot.clone());
        slot
    }

    /// How the table that names `target` stands in the open client `id`; `None` when its names were never read.
    pub(crate) fn standing(&self, state: &AppState, id: u64, target: Target) -> Option<Standing> {
        let (_, paths) = naming(target)?;
        let archive = state.archive(id).ok()?;
        let slot = self.get((id, paths[0]), &archive, client_page(state, id).label())?;
        let open = |entry: &usize| {
            let tables = state.tables();
            let mut docs = tables.values();
            docs.any(|d| d.archive_id == id && d.entry == *entry && d.session.dirty())
        };
        if slot.entries.iter().any(open) {
            return Some(Standing::Unsaved);
        }
        let listed = |entry: &usize| state.staged_replacement(id, *entry).is_some();
        Some(match slot.entries.iter().any(listed) {
            true => Standing::Listed,
            false => Standing::Saved,
        })
    }

    /// The client `id` was closed.
    pub(crate) fn forget(&self, id: u64) {
        lock(&self.0).retain(|(of, _), _| *of != id);
    }

    /// A table of the client `id` is opened: what did not read is read again, though its files did not change.
    pub(crate) fn retry(&self, id: u64) {
        for (_, slot) in lock(&self.0).iter().filter(|((of, _), _)| *of == id) {
            if let Some((stand, read)) = &mut *lock(&slot.kept)
                && read.failed.is_some()
            {
                stand.clear();
            }
        }
    }
}

impl Slot {
    /// `copies`: what the change list keeps now ([`staged_copies`], which reads it from the disk).
    fn stand(&self, state: &AppState, id: u64, copies: &Copies) -> Stand {
        let open: Vec<_> = {
            let tables = state.tables();
            let of = |e: usize| {
                let mut docs = tables.iter();
                docs.find(|(_, d)| d.archive_id == id && d.entry == e)
                    .map(|(&table, d)| (table, d.session.revision(), d.session.code_page.label()))
            };
            self.entries.iter().map(|&e| of(e)).collect()
        };
        let staged = self.entries.iter().map(|e| copies.get(e).cloned());
        staged.zip(open).collect()
    }

    /// What is kept, and whether it is what would be read now.
    fn now(&self, state: &AppState, id: u64, copies: &Copies) -> (Option<Arc<Read>>, bool) {
        let stand = self.stand(state, id, copies);
        let kept = lock(&self.kept);
        let current = kept.as_ref().is_some_and(|(was, _)| *was == stand);
        (kept.as_ref().map(|(_, read)| read.clone()), current)
    }

    fn read(
        &self,
        state: &AppState,
        id: u64,
        archive: &Arc<OpenArchive>,
        table: Table,
    ) -> Arc<Read> {
        let copies = staged_copies(state, id);
        if let (Some(read), true) = self.now(state, id, &copies) {
            return read;
        }
        // The table is read whole: a few clients at a time ([`crate::turns`]). The turn is taken before the hold on
        // this reading, so whoever holds a reading has a turn and goes on.
        let _turn = crate::turns::take();
        let _one = lock(&self.reading);
        if let (Some(read), true) = self.now(state, id, &copies) {
            return read;
        }
        // Taken before the reading: a change during it makes the names late again.
        let stand = self.stand(state, id, &copies);
        let names = self.load(state, id, archive, table).map_err(|e| {
            let file = self.entries.first().map(|&e| archive.pack.display_name(e));
            unread(&file.unwrap_or_default(), &e)
        });
        let mut kept = lock(&self.kept);
        let read = Read::new(names, kept.as_ref().map(|(_, read)| &**read));
        *kept = Some((stand, read.clone()));
        read
    }

    /// The table as the game reads it: an open one as it is now, else the change list's copy, else the archive's.
    fn load(
        &self,
        state: &AppState,
        id: u64,
        archive: &Arc<OpenArchive>,
        table: Table,
    ) -> Result<Names, String> {
        let Some(&at) = self.entries.first() else {
            return Ok(Names::new());
        };
        // An Episode 8 table opened from the text file the game reads has the same rows.
        let open = self.entries.iter().take(2).find_map(|&e| {
            let tables = state.tables();
            let doc = (tables.values()).find(|d| d.archive_id == id && d.entry == e)?;
            Some((stored(&doc.session.doc, table), doc.session.code_page))
        });
        // Named in the page the table itself is shown in: an open one's own, else the one it opens in.
        let (rows, page) = match open {
            Some((rows, page)) => (rows?, page),
            None => {
                let (doc, page) = table_told(state, archive, id, at)?;
                (stored(&doc, table)?, page)
            }
        };
        Ok(names_by_target(rows, page))
    }
}

/// The tables an old game's map or table takes its names from, that game's own only.
pub(crate) enum OwnNames {
    /// The open old client `archive_id`'s, and what of it they name.
    Client(u64, Vec<Target>),
    /// The linked old server's whose Data folder this is; read once, while its map is open.
    Server(PathBuf, OnceLock<Arc<Read>>),
}

impl OwnNames {
    /// A client's map.
    pub(crate) fn client(archive_id: u64) -> Self {
        Self::Client(archive_id, ON_MAPS.to_vec())
    }

    /// A linked old server's map; `data` is its Data folder.
    pub(crate) fn server(data: PathBuf) -> Self {
        Self::Server(data, OnceLock::new())
    }

    /// The names kept, at once; [`LabelSource::late`] when one is not read yet, or its table changed since.
    pub(crate) fn now(&self, state: &AppState) -> Named {
        self.named(state, false)
    }

    /// The names as they are, read when they are late. Never under the table-documents lock: a table of them may be open.
    pub(crate) fn read(&self, state: &AppState) -> Named {
        self.named(state, true)
    }

    fn named(&self, state: &AppState, read: bool) -> Named {
        let mut out = Named::default();
        match self {
            Self::Server(data, names) => {
                if read {
                    names.get_or_init(|| Read::new(server_names(state, data), None));
                }
                out.late = names.get().is_none();
                let of = naming(Target::Npc).map(|(_, paths)| paths[0]);
                out.tables.extend(of.zip(names.get().cloned()));
            }
            Self::Client(id, targets) => {
                let Ok(archive) = state.archive(*id) else {
                    return out;
                };
                let page = client_page(state, *id);
                let copies = if read {
                    Copies::new()
                } else {
                    staged_copies(state, *id)
                };
                let mut seen = Vec::new();
                for (table, paths) in targets.iter().filter_map(|t| naming(*t)) {
                    if seen.contains(&paths[0]) {
                        continue;
                    }
                    seen.push(paths[0]);
                    let (names, current) = if read {
                        let slot = state.map_names.made(*id, paths, &archive, page);
                        (Some(slot.read(state, *id, &archive, table)), true)
                    } else {
                        let slot = state.map_names.get((*id, paths[0]), &archive, page.label());
                        slot.map_or((None, false), |slot| slot.now(state, *id, &copies))
                    };
                    out.late |= !current;
                    out.tables.extend(names.map(|names| (paths[0], names)));
                }
            }
        }
        out
    }
}

/// The names of the old server's own `NpcQuest.SData`.
// shortcut: as it is on the disk, not an open table's unsaved edits; read an open one first if that is ever wanted.
fn server_names(state: &AppState, data: &std::path::Path) -> Result<Names, String> {
    let path = data.join(SERVER_NPCS);
    if !path.is_file() {
        return Ok(Names::new());
    }
    let (session, _) = read_table(state, &path).map_err(|e| unread(SERVER_NPCS, &e.message))?;
    let rows = stored(&session.doc, Table::Npcq).map_err(|e| unread(SERVER_NPCS, &e))?;
    Ok(names_by_target(rows, session.code_page))
}

/// An old game's names as they were at one moment ([`OwnNames`]), by the first path of the table they come from.
#[derive(Default)]
pub(crate) struct Named {
    tables: Vec<(&'static str, Arc<Read>)>,
    late: bool,
}

impl Named {
    /// The names of `target`, from the table that names it only: a skill table has an (empty) list of the other kind.
    fn of(&self, target: Target) -> Option<&HashMap<u64, String>> {
        let (_, paths) = naming(target)?;
        let (_, read) = self.tables.iter().find(|(of, _)| *of == paths[0])?;
        read.names.get(&target)
    }

    /// Every name of `target` that is kept, with its key (Find's search of a client's records).
    pub(crate) fn all(&self, target: Target) -> impl Iterator<Item = (u64, &str)> + '_ {
        let names = self.of(target).into_iter();
        names.flat_map(|of| of.iter().map(|(key, name)| (*key, name.as_str())))
    }

    /// The rows of `target` whose name holds `query`, which is lower case ([`find_named`]); `category`: only items of it.
    pub(crate) fn find(
        &self,
        target: Target,
        category: Option<u8>,
        query: &str,
        most: usize,
    ) -> Vec<(u64, String)> {
        let keys = self.of(target).into_iter().flat_map(|m| m.keys().copied());
        let of = |key: &u64| category.is_none_or(|c| item_category((key >> 8) as u32) == c);
        find_named(self, target, keys.filter(of), query, most)
    }
}

impl LabelSource for Named {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        Some(Label {
            name: self.of(target)?.get(&key)?.clone(),
            server: None,
            note: None,
        })
    }

    fn covers(&self, target: Target) -> bool {
        self.of(target).is_some()
    }

    fn cache_key(&self) -> Option<u64> {
        let mut key = DefaultHasher::new();
        for (_, read) in &self.tables {
            read.serial.hash(&mut key);
        }
        Some(key.finish())
    }

    fn late(&self) -> bool {
        self.late
    }

    fn failed(&self) -> Option<String> {
        let (_, read) = self.tables.iter().find(|(_, read)| read.failed.is_some())?;
        let shown = match read.names.is_empty() {
            true => "the ids it names show their numbers",
            false => "its names show as they were read before",
        };
        Some(format!(
            "{}, so {shown}. It is read again once it changes, or when this table is opened again.",
            read.failed.as_deref()?
        ))
    }
}

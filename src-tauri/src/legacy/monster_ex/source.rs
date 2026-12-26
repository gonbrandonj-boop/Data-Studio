//! One monster of a client's list with what that list does not hold (stats, money, EXP, drops), from one source: for
//! Episode 8's list its own DBMonsterData.SData, whose other columns the list itself has; an open connection to the old server's
//! database; or a monsterEx.SData or DBMonsterData.SData open in the studio, in the same client, beside the list on the
//! disk, or chosen. Read only, for that one monster; the source chosen is kept with the client's setup.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::ep8_monsters::{self, Ep8Monsters};
use studio_formats::sdata::monster_ex::{self as ex, MonsterExFile};
use studio_formats::sdata::named;
use studio_formats::server_link::{Held, agrees};
use studio_formats::tables::Step;
use studio_formats::tables::text::CodePage;

use super::{EX, MONSTERS, file_of, read, refuse, unmatched};
use crate::commands::table_files::{self, FileFormat};
use crate::commands::tables::with_doc;
use crate::error::CommandResult;
use crate::legacy::changes::{self, Change};
use crate::legacy::db::{self, browse, edit};
use crate::legacy::setup::{self, ConnectionState, MonsterSource as Source};
use crate::legacy::{built_in, changes_table, route};
use crate::state::{AppState, TableDoc};

/// What shStudio and shStudio2 name the file, then Episode 8's own.
const NAMES: [&str; 3] = [
    "monsterex.sdata",
    "dbmonsterdataex.sdata",
    "dbmonsterdata.sdata",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Choice {
    pub source: Source,
    pub label: String,
    /// The open list's own file.
    pub own: bool,
}

/// The server's values of one monster, and the sources there are.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FromServer {
    pub sources: Vec<Choice>,
    /// The source read, in `sources`; `None`: there is none.
    pub chosen: Option<usize>,
    /// Why the source kept for this client is not the one read.
    pub waits: Option<String>,
    /// The monster's number in the source.
    pub mob: usize,
    /// By the columns of a monsterEx.SData; a null is the database's.
    pub values: BTreeMap<String, Option<String>>,
    /// Those the client's own file holds too, beside its own, by the client's column.
    pub held: Vec<Held>,
    /// The monster's name there, when it is another.
    pub named: Option<String>,
    /// The monster's row in a monsterEx.SData, and that file's entry in the client.
    pub row: Option<usize>,
    pub entry: Option<usize>,
    /// The source is a DBMonsterData.SData.
    pub ep8: bool,
    /// The columns no server's table is known to have, of the source and of the open list, under their own names.
    pub others: Vec<String>,
    /// Why the source gave nothing.
    pub problem: Option<String>,
}

/// The client's list, as far as a source needs it.
struct List {
    /// The open table, and the revision of its edits the rest is of.
    at: (u64, u64),
    /// Its client, when it is an entry of one.
    client: Option<(u64, usize)>,
    path: Option<PathBuf>,
    page: CodePage,
    rows: Vec<ex::ClientRow>,
    /// The row's own values the server has too.
    own: Vec<ex::Copied>,
    /// The columns of Episode 8's data file that the list itself has.
    columns: Vec<String>,
    /// Episode 8's list: its data file, and the row's number in it as it was last saved, which is the monster's id; none
    /// for a row that is not in it yet.
    file: Option<OwnFile>,
    saved: Option<usize>,
    /// The language of its text file, by that file's name; `None`: it names none.
    language: Option<String>,
}

/// The DBMonsterData.SData an Episode 8 list was opened from, as its last save left it.
enum OwnFile {
    Disk(PathBuf, Arc<[u8]>),
    /// An entry of an archive, and its name.
    Entry(u64, usize, String),
}

impl OwnFile {
    /// `None`: `doc` is another list.
    fn of(state: &AppState, doc: &TableDoc) -> Option<Self> {
        if let Some(f) = &doc.file {
            let ep8 = matches!(f.format, FileFormat::Ep8(e) if e.data == "DBMonsterData");
            return ep8.then(|| Self::Disk(plain(&f.data.path), f.data.original.clone()));
        }
        let archive = state.archive(doc.archive_id).ok()?;
        let pair = route::pair_of(&archive.pack, doc.entry, doc.session.code_page).ok()??;
        let name = archive.pack.display_name(pair.data);
        (pair.format.data == "DBMonsterData").then_some(Self::Entry(
            doc.archive_id,
            pair.data,
            name,
        ))
    }

    fn source(&self) -> Source {
        match self {
            Self::Disk(path, _) => Source::File { path: path.clone() },
            Self::Entry(_, _, name) => Source::Client { name: name.clone() },
        }
    }

    fn bytes(&self, state: &AppState) -> CommandResult<Arc<[u8]>> {
        match self {
            Self::Disk(_, bytes) => Ok(bytes.clone()),
            Self::Entry(id, at, _) => Ok(route::bytes_now(state, *id, *at)?.into()),
        }
    }
}

/// The language of the text file the Episode 8 list `doc` is open with.
fn language_of(state: &AppState, doc: &TableDoc) -> Option<String> {
    let name = match &doc.file {
        Some(f) => f.texts.as_ref()?.path.to_string_lossy().into_owned(),
        None => {
            let archive = state.archive(doc.archive_id).ok()?;
            let pair = route::pair_of(&archive.pack, doc.entry, doc.session.code_page).ok()??;
            archive.pack.display_name(*pair.texts.first()?)
        }
    };
    language(&name)
}

/// The language the text file `path` of Episode 8's monsters is in, by its name.
fn language(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let (format, _) = Ep8Format::of_name(name, CodePage::default())?;
    named::language(name, &format).map(|l| l.to_ascii_uppercase())
}

fn list_of(state: &AppState, id: u64, row: usize) -> CommandResult<List> {
    with_doc(state, id, |doc| {
        let s = &doc.session;
        let file = (s.doc.schema_id == MONSTERS)
            .then(|| OwnFile::of(state, doc))
            .flatten();
        if s.doc.schema_id != MONSTERS || (built_in(s).is_none() && file.is_none()) {
            return Err(refuse("This is not an old client's monster list"));
        }
        // A project's own layout, in which a file of the disk may be open, has no column for the server's numbers.
        let own = match built_in(s) {
            Some(_) => ex::copied(&s.doc, row)?
                .ok_or_else(|| refuse("That monster is no longer in the list"))?,
            None => Vec::new(),
        };
        let saved = match &file {
            Some(_) => s.saved_row(&[Step::Field(ex::LIST.to_owned())], row)?,
            None => None,
        };
        Ok(List {
            at: (id, s.revision()),
            client: changes_table::client_table(state, doc),
            path: doc.file.as_ref().map(|f| f.data.path.clone()),
            page: s.code_page,
            rows: ex::client_rows(&s.doc)?,
            own,
            columns: s.doc.schema.columns.clone(),
            language: file.as_ref().and_then(|_| language_of(state, doc)),
            file,
            saved,
        })
    })
}

/// Monster `row` of the open list `id` as its source has it. `from`: the source chosen; `keep`: just now, so the client
/// keeps it.
pub(crate) fn from_server(
    state: &AppState,
    id: u64,
    row: usize,
    from: Option<Source>,
    keep: bool,
) -> CommandResult<FromServer> {
    let list = list_of(state, id, row)?;
    let from = from.map(|s| match s {
        Source::File { path } => Source::File { path: plain(&path) },
        other => other,
    });
    let client = list.client.map(|(id, _)| id);
    let wanted = match (client, from) {
        (Some(client), from) => {
            let work = setup::work_of(state, client)?;
            let kept = setup::read(&work)?.monster_source;
            if keep && from.is_some() && from != kept {
                setup::change(&work, |s| {
                    s.monster_source.clone_from(&from);
                    Ok(())
                })?;
            }
            from.or(kept)
        }
        (None, from) => from,
    };
    let sources = sources(state, &list, wanted.as_ref())?;
    let at = (wanted.as_ref()).and_then(|w| sources.iter().position(|s| &s.source == w));
    let waits = (wanted.as_ref().filter(|_| at.is_none())).map(|w| match w {
        Source::Database { connection } => format!("{} is not connected", connection.database),
        Source::Client { name } => format!("{name} is not in this client any more"),
        Source::File { path } => format!("{} is not there any more", path.display()),
    });
    let mut out = FromServer {
        chosen: at.or((!sources.is_empty()).then_some(0)),
        waits,
        mob: row,
        ..FromServer::default()
    };
    let source = out.chosen.map(|at| sources[at].source.clone());
    out.sources = sources;
    let read = match &source {
        Some(source) if list.file.as_ref().is_some_and(|f| &f.source() == source) => {
            match list.columns.is_empty() {
                true => own_file(state, &list, &mut out),
                // The list has them all, with what is typed in it.
                false => {
                    out.ep8 = true;
                    Ok(())
                }
            }
        }
        Some(Source::Database { connection }) => {
            database(state, client, connection, &list, row, &mut out)
        }
        Some(source) => file(state, client, source, &list, row, &mut out),
        None => Ok(()),
    };
    out.problem = read.err().map(|e| e.message);
    let own: Vec<_> = ep8_monsters::others(&list.columns)
        .map(str::to_owned)
        .collect();
    out.others.retain(|c| !own.contains(c));
    out.others.splice(0..0, own);
    Ok(out)
}

/// A file's one path, however it was written, without Windows' `\\?\`; as it is when there is no such file.
fn plain(path: &Path) -> PathBuf {
    let whole = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    PathBuf::from(crate::file_io::shown(&whole))
}

/// The sources there are: Episode 8's own file, the open databases, then the files open in the studio, in the client,
/// beside the list, and the one chosen.
fn sources(state: &AppState, list: &List, wanted: Option<&Source>) -> CommandResult<Vec<Choice>> {
    let mut out: Vec<Choice> = Vec::new();
    let mut add = |source: Source, label: String| {
        if !out.iter().any(|c| c.source == source) {
            // Only Episode 8's own file can be there before the others, and it is added first.
            let own = out.is_empty() && list.file.as_ref().is_some_and(|f| f.source() == source);
            out.push(Choice { source, label, own });
        }
    };
    if let Some(own) = list.file.as_ref().map(OwnFile::source) {
        let label = match &own {
            Source::Client { name } => name.clone(),
            Source::File { path } => path.display().to_string(),
            Source::Database { connection } => connection.database.clone(),
        };
        add(own, label);
    }
    let file = |path: &Path| {
        let path = plain(path);
        (
            Source::File { path: path.clone() },
            path.display().to_string(),
        )
    };
    if let Some((id, _)) = list.client {
        for c in setup::setup_of(state, id)?.connections {
            if c.state != ConnectionState::Offline {
                let label = c.connection.database.clone();
                add(
                    Source::Database {
                        connection: c.connection,
                    },
                    label,
                );
            }
        }
    }
    let mut entries = Vec::new();
    for doc in state.tables().values() {
        if doc.session.doc.schema_id != EX {
            continue;
        }
        match (&doc.file, list.client) {
            (Some(f), _) => {
                let (source, label) = file(&f.data.path);
                add(source, label);
            }
            (None, Some((id, _))) if doc.archive_id == id => entries.push(doc.entry),
            _ => {}
        }
    }
    if let Some((id, _)) = list.client {
        let archive = state.archive(id)?;
        for at in entries {
            if let Some(row) = archive.rows.get(at) {
                let name = row.name.clone();
                add(Source::Client { name: name.clone() }, name);
            }
        }
        let rank = |name: &String| {
            let file = name.rsplit('\\').next().unwrap_or(name);
            NAMES.iter().position(|n| file.eq_ignore_ascii_case(n))
        };
        let added = added(state, id)?.into_iter().map(|(name, _)| name);
        let here = archive.rows.iter().map(|r| r.name.clone());
        let mut found: Vec<_> = (here.chain(added))
            .filter_map(|n| Some((rank(&n)?, n)))
            .collect();
        // shStudio's two in the client's order, then Episode 8's.
        found.sort_by_key(|(rank, _)| *rank == 2);
        for (_, name) in found {
            add(Source::Client { name: name.clone() }, name);
        }
    }
    if let Some(folder) = list.path.as_deref().and_then(Path::parent) {
        let beside = NAMES.map(|name| studio_formats::disk::below(folder, name));
        // `Monster\Monster.SData` of a client's extracted files.
        let binary = folder.parent().map(|f| {
            studio_formats::disk::below(&studio_formats::disk::below(f, "BinarySData"), NAMES[2])
        });
        // shStudio saves an old list as DBMonsterData.SData too: the list itself is no source.
        let other = |path: &PathBuf| {
            path.is_file() && (list.path.as_deref()).is_none_or(|own| plain(own) != plain(path))
        };
        for path in beside.into_iter().chain(binary).filter(other) {
            let (source, label) = file(&path);
            add(source, label);
        }
    }
    if let Some(Source::File { path }) = wanted
        && path.is_file()
    {
        let label = path.display().to_string();
        add(Source::File { path: path.clone() }, label);
    }
    Ok(out)
}

/// The files the client's change list adds, by name, with the studio's copy of each.
fn added(state: &AppState, id: u64) -> CommandResult<Vec<(String, PathBuf)>> {
    let archive = state.archive(id)?;
    let work = changes::work_of(state, &archive)?;
    let list = changes::looked_at(&archive, &work)?;
    let live = list.changes.iter().filter(|s| s.lost.is_none());
    Ok(live
        .filter_map(|s| match &s.change {
            Change::Add { path, copy } => Some((
                studio_formats::file_name::decode_ansi(path),
                work.join(changes::COPIES).join(&copy.file),
            )),
            _ => None,
        })
        .collect())
}

/// Puts what the client's file holds too beside the values of `out`, and the name `there` when it is another; one with a
/// letter the studio cannot read is not compared.
fn compare(list: &List, row: usize, there: Option<&str>, out: &mut FromServer) {
    let held = |grid: &str, text: &str, agrees, low| Held {
        grid: grid.to_owned().into(),
        part: None,
        at: None,
        text: text.to_owned(),
        agrees,
        low,
    };
    let here = list.rows.get(row).map_or("", |r| r.name.trim_end());
    let read = |s: &&str| !s.contains(char::REPLACEMENT_CHARACTER);
    let there = there.map(str::trim_end).filter(read);
    if let Some(there) = there.filter(|_| read(&here)) {
        out.held
            .push(held(ex::CLIENT[0].1, there, here == there, false));
        out.named = (here != there).then(|| there.to_owned());
    }
    for own in &list.own {
        let Some(value) = out.values.get(&*own.server) else {
            continue;
        };
        let text = value.as_deref().unwrap_or_default();
        // An AI is one byte in an older list and on a server; Episode 8's file has some above 255.
        let byte = own.server == "ai" && list.columns.iter().all(|c| c != "ai");
        let low = own.low || (byte && text.parse().is_ok_and(|n: i64| n > 255));
        let same = agrees(low, &own.value.to_string(), text);
        out.held.push(held(&own.client, text, same, low));
    }
}

/// The number of the list's first row in the database of connection `index`. All of `Mobs` is read for it once for each
/// edit of the list ([`db::Session::first`]).
fn first_in(state: &AppState, id: u64, index: usize, list: &List) -> CommandResult<usize> {
    first_known(state, id, index, list)?.ok_or_else(|| unmatched("the database"))
}

/// [`first_in`], with `None` when the database proves neither number.
fn first_known(
    state: &AppState,
    id: u64,
    index: usize,
    list: &List,
) -> CommandResult<Option<usize>> {
    let (_, session) = db::opened(state, id, index)?;
    let session = &mut db::lock(&session);
    Ok(match session.first {
        Some((at, first)) if at == list.at => first,
        _ => {
            let first = first_of(session, &list.rows)?;
            session.first = Some((list.at, first));
            first
        }
    })
}

/// The number of the first row of the open client's monster list `id`: as the database of connection `index` proves
/// it, when one is given; without one, as the list itself tells ([`first_by_itself`]). `None` when nothing proves it:
/// a row may then be its neighbour's monster.
pub(crate) fn first_row(
    state: &AppState,
    id: u64,
    index: Option<usize>,
) -> CommandResult<Option<usize>> {
    let list = list_of(state, id, 0)?;
    match (list.client, index) {
        (Some((client, _)), Some(index)) => first_known(state, client, index, &list),
        _ => Ok(first_by_itself(&list.rows)),
    }
}

/// The number of a list's first row with no database to tell: 0 when that row is no monster a map holds, level 0 and
/// no HP, as the game's own lists begin (their monster 0: "Error Monster" in the official files, or an empty row).
/// `None` for a list that begins with a monster: it may be one written without monster 0, whose rows count from 1.
fn first_by_itself(rows: &[ex::ClientRow]) -> Option<usize> {
    let [level, hp] = [0, 1].map(|at| rows.first().and_then(|r| r.told[at]));
    (!rows.is_empty() && level.unwrap_or(0) == 0 && hp.unwrap_or(0) == 0).then_some(0)
}

/// [`ex::first_number`] of `list` beside all of `Mobs`.
fn first_of(session: &mut db::Session, list: &[ex::ClientRow]) -> CommandResult<Option<usize>> {
    let table = browse::table_of(session, "Mobs")?;
    let all = browse::columns(session, &table)?;
    let mob = browse::column(&all, "MobID")
        .ok_or_else(|| refuse(format!("{table} has no column MobID")))?;
    let more = std::iter::once("MobName").chain(ex::TOLD_BY.map(|(column, _)| column));
    let more: Vec<_> = more.map(|c| browse::column(&all, c)).collect();
    let read: Vec<_> = (std::iter::once(mob).chain(more.iter().copied().flatten()))
        .cloned()
        .collect();
    let rows = browse::rows(session, &table, &read)?;
    let known = rows.iter().filter_map(|r| {
        let mut values = r.iter().map(Option::as_deref);
        let id = values.next()??.parse().ok()?;
        // In the order read; a column `Mobs` lacks has no place in the row.
        let mut value = |at: usize| more[at].and_then(|_| values.next().flatten());
        Some(ex::Known {
            id,
            name: value(0).unwrap_or_default().as_bytes(),
            told: [1, 2, 3, 4].map(|at| value(at)?.parse().ok()),
        })
    });
    Ok(ex::first_number(&known.collect::<Vec<_>>(), list))
}

/// The number monster `row` of the open client's list `id` has in the database of connection `index`.
pub(crate) fn number_in(
    state: &AppState,
    id: u64,
    index: usize,
    row: usize,
) -> CommandResult<usize> {
    let list = list_of(state, id, row)?;
    let (client, _) = (list.client).ok_or_else(|| refuse("A file of the disk has no database"))?;
    Ok(row + first_in(state, client, index, &list)?)
}

fn database(
    state: &AppState,
    client: Option<u64>,
    connection: &setup::Connection,
    list: &List,
    row: usize,
    out: &mut FromServer,
) -> CommandResult<()> {
    let id = client.ok_or_else(|| refuse("A file of the disk has no database"))?;
    let view = setup::setup_of(state, id)?;
    let index = (view.connections.iter())
        .position(|c| &c.connection == connection)
        .ok_or_else(|| refuse("That connection is no longer kept"))?;
    out.mob = row + first_in(state, id, index, list)?;
    let m = edit::monster(state, id, index, out.mob as i64)?;
    for (column, value) in m.columns.iter().zip(m.values) {
        out.values.insert(column.name.to_ascii_lowercase(), value);
    }
    for d in m.drops {
        // A place without a row is empty.
        let or_none = |v: Option<String>| Some(v.unwrap_or_else(|| "0".to_owned()));
        out.values
            .insert(format!("grade{}", d.place), or_none(d.grade));
        out.values
            .insert(format!("rate{}", d.place), or_none(d.rate));
    }
    let there = out.values.get("mobname").cloned().flatten();
    compare(list, row, there.as_deref(), out);
    Ok(())
}

/// The values of monster `id` of `file`.
fn all_of(file: &Ep8Monsters, id: usize, out: &mut FromServer) -> CommandResult<()> {
    let values = (file.values(id as i64))
        .ok_or_else(|| refuse(format!("It has no monster {id}")))?
        .map(|(column, value)| (column.to_owned(), Some(value.to_string())));
    out.values = values.collect();
    out.others = file.others().map(str::to_owned).collect();
    Ok(())
}

/// The own file of a list open in a project's layout, which has no fields for it: its monsters are found by their id,
/// which is the number the row was saved with.
fn own_file(state: &AppState, list: &List, out: &mut FromServer) -> CommandResult<()> {
    let own = list
        .file
        .as_ref()
        .ok_or_else(|| refuse("No file holds these values"))?;
    out.ep8 = true;
    out.mob = list.saved.ok_or_else(|| {
        refuse("The file as it is now is not known to have this monster: save the list, or open it again, to see its values")
    })?;
    all_of(&Ep8Monsters::read(&own.bytes(state)?, None)?, out.mob, out)
}

/// `source` read as Episode 8's DBMonsterData.SData with the text file beside it in the list's language, else the one it
/// opens with; `None` for a file of another name.
fn episode_8(
    state: &AppState,
    client: Option<u64>,
    source: &Source,
    entry: Option<usize>,
    list: &List,
) -> CommandResult<Option<Ep8Monsters>> {
    let page = list.page;
    // An older list names no language; the Chinese client's files alone are in its code page.
    let language_here = (list.language.as_deref()).or((page.label() == "GBK").then_some("CHN"));
    let (data, texts) = match (source, client) {
        (Source::File { path }, _) if is_ep8(&path.to_string_lossy()) => {
            let first = table_files::ep8_files(path, page)?.and_then(|(_, _, texts)| texts);
            let texts = first.map(|first| {
                let same = language_here
                    .map(|l| {
                        studio_formats::disk::below(
                            first.parent().unwrap_or(Path::new("")),
                            format!("DBMonsterText_{l}.SData"),
                        )
                    })
                    .filter(|p| p.is_file());
                same.unwrap_or(first)
            });
            (read(path)?, texts.map(|p| read(&p)).transpose()?)
        }
        (Source::Client { name }, Some(id)) if is_ep8(name) => match entry {
            Some(entry) => {
                let pack = &state.archive(id)?.pack;
                let texts = route::pair_of(pack, entry, page)?.map_or(Vec::new(), |p| p.texts);
                let same = |at: &&usize| {
                    language_here.is_some()
                        && language(&pack.display_name(**at)).as_deref() == language_here
                };
                let text = texts.iter().find(same).or(texts.first()).copied();
                let text = text.map(|at| route::bytes_now(state, id, at)).transpose()?;
                (route::bytes_now(state, id, entry)?, text)
            }
            None => (added_bytes(state, id, name)?, None),
        },
        _ => return Ok(None),
    };
    Ok(Some(Ep8Monsters::read(&data, texts.as_deref())?))
}

fn is_ep8(path: &str) -> bool {
    Ep8Monsters::is_named(path.rsplit(['\\', '/']).next().unwrap_or(path))
}

/// The studio's copy of the file `name` the client's change list adds.
fn added_bytes(state: &AppState, id: u64, name: &str) -> CommandResult<Vec<u8>> {
    let files = added(state, id)?;
    let copy = files.iter().find(|(n, _)| n == name);
    let (_, copy) = copy.ok_or_else(|| refuse(format!("{name} is not in the client")))?;
    Ok(std::fs::read(copy)?)
}

/// Another DBMonsterData.SData than the list's own, matched as any server's monsters are.
fn other_file(
    file: &Ep8Monsters,
    list: &List,
    row: usize,
    out: &mut FromServer,
) -> CommandResult<()> {
    out.ep8 = true;
    let names = file.names(list.page);
    let first = ex::first_number(&file.known(&names), &list.rows);
    out.mob = row + first.ok_or_else(|| unmatched("this file"))?;
    all_of(file, out.mob, out)?;
    let there = names.get(&(out.mob as i64)).map(String::as_str);
    compare(list, row, there, out);
    Ok(())
}

fn file(
    state: &AppState,
    client: Option<u64>,
    source: &Source,
    list: &List,
    row: usize,
    out: &mut FromServer,
) -> CommandResult<()> {
    let entry = match (client, source) {
        (Some(id), Source::Client { name }) => {
            let archive = state.archive(id)?;
            archive.rows.iter().position(|r| &r.name == name)
        }
        _ => None,
    };
    if let Some(file) = episode_8(state, client, source, entry, list)? {
        return other_file(&file, list, row, out);
    }
    out.entry = entry;
    let path = match source {
        Source::File { path } => Some(std::fs::canonicalize(path).unwrap_or_else(|_| path.clone())),
        _ => None,
    };
    // The one open in the studio counts, with what is typed in it.
    let open = (state.tables().iter())
        .find(|(_, doc)| {
            doc.session.doc.schema_id == EX
                && match (&doc.file, &path) {
                    (Some(f), Some(path)) => &f.data.path == path,
                    (None, None) => Some(doc.archive_id) == client && Some(doc.entry) == entry,
                    _ => false,
                }
        })
        .map(|(id, _)| *id);
    let read = match (open, source, client) {
        (Some(open), ..) => file_of(state, open, None)?.0,
        (None, Source::File { path }, _) => MonsterExFile::parse(&read(path)?)?,
        (None, Source::Client { name }, Some(id)) => {
            let bytes = match entry {
                Some(entry) => route::bytes_now(state, id, entry)?,
                None => added_bytes(state, id, name)?,
            };
            MonsterExFile::parse(&bytes)?
        }
        _ => return Err(refuse("No file holds these values")),
    };
    let known: Vec<_> = read.monsters.iter().map(|m| m.known()).collect();
    let number =
        row + ex::first_number(&known, &list.rows).ok_or_else(|| unmatched("this file"))?;
    out.mob = number;
    let found = (read.monsters.iter()).position(|m| m.id as usize == number);
    let at = found.ok_or_else(|| refuse(format!("It has no monster {number}")))?;
    let m = &read.monsters[at];
    out.row = Some(at);
    out.values = ex::server_columns()
        .filter_map(|c| {
            let value = m.value(&c)?.to_string();
            Some((c, Some(value)))
        })
        .collect();
    let there = String::from_utf8_lossy(&m.name[..m.name.len().saturating_sub(1)]);
    compare(list, row, Some(&there), out);
    Ok(())
}

#[cfg(test)]
mod first_tests {
    use super::*;

    fn row(name: &str, level: i64, hp: Option<i64>) -> ex::ClientRow {
        ex::ClientRow {
            name: name.to_owned(),
            values: Vec::new(),
            told: [Some(level), hp, None, None],
        }
    }

    #[test]
    fn a_list_tells_its_first_number_only_when_it_begins_with_no_monster() {
        // The official files' monster 0, by any name, and an empty row.
        assert_eq!(
            first_by_itself(&[row("Error Monster", 0, Some(0))]),
            Some(0)
        );
        assert_eq!(
            first_by_itself(&[row("", 0, Some(0)), row("Wolf", 38, Some(4321))]),
            Some(0)
        );
        // A project's own layout has the level only.
        assert_eq!(first_by_itself(&[row("", 0, None)]), Some(0));
        // A list that begins with a monster may count from 1: nothing here proves which.
        assert_eq!(first_by_itself(&[row("Wolf", 38, Some(4321))]), None);
        assert_eq!(first_by_itself(&[row("Ghost", 0, Some(10))]), None);
        assert_eq!(first_by_itself(&[]), None);
    }
}

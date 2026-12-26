//! Tables as files on disk: an `.SData`, a `.MON`, `.ITM`, `.MLT` or `.ALT` or a server map opened in the grid and saved
//! over itself, and a copy of an open server map. An Episode 8 table is two files, its data and one language's texts. A
//! file never names rows in other tables.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use studio_formats::error::{self, FormatError};
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::file::SDataFormat;
use studio_formats::sdata::{self, Kind};
use studio_formats::tables::legacy_layout::LAYOUT;
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Issue, LayoutStore, Session, TableDocument};
use studio_formats::tables::{ep8_checks, raw_file};
use tauri::AppHandle;

use crate::commands::tables::{TableInfo, TableState, info, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::file_io::{name_of, read, shown, write_new};
use crate::legacy::route::file_pages;
use crate::legacy::route::page_of::{self, Told};
use crate::project::{Project, comparable, refuse_export_into, refuse_inside_client};
use crate::server_maps;
use crate::state::{AppState, TableDoc};

/// What an open table is saved as.
#[derive(Clone, Copy)]
pub enum FileFormat {
    SData(SDataFormat),
    Ep8(Ep8Format),
    /// An old client's character file ([`raw_file`]).
    Raw,
    /// An `.svmap` ([`crate::server_maps`]).
    ServerMap,
}

impl FileFormat {
    /// The code page its names are read and written in; a character file keeps them as stored.
    pub fn page(self) -> Option<CodePage> {
        match self {
            Self::Raw | Self::ServerMap => None,
            Self::SData(f) => Some(f.page),
            Self::Ep8(f) => Some(f.page),
        }
    }

    /// The same format with its names read and written in `page`; a character file has none.
    pub(crate) fn in_page(self, page: CodePage) -> Self {
        match self {
            Self::Raw | Self::ServerMap => self,
            Self::SData(f) => Self::SData(SDataFormat { page, ..f }),
            Self::Ep8(f) => Self::Ep8(Ep8Format { page, ..f }),
        }
    }

    /// The one `.SData` file the table stands for, when its table is made from more.
    pub fn kind(self) -> Option<Kind> {
        match self {
            Self::Raw | Self::ServerMap => None,
            Self::SData(f) => Some(f.kind),
            Self::Ep8(f) => f.half(),
        }
    }
}

/// A file an open table is saved over.
#[derive(Clone)]
pub struct DiskFile {
    pub path: PathBuf,
    /// Its bytes as opened: every save starts from them, so an undone removal brings back what the table does not hold.
    pub opened: Arc<[u8]>,
    /// Its bytes as opened or last saved: a save first checks that the disk still holds them.
    pub original: Arc<[u8]>,
    /// The copy made before the first save.
    pub backup: Option<PathBuf>,
}

impl DiskFile {
    fn open(path: PathBuf) -> CommandResult<Self> {
        let opened: Arc<[u8]> = read(&path)?.into();
        Ok(Self {
            original: opened.clone(),
            opened,
            path,
            backup: None,
        })
    }

    /// The path without Windows' `\\?\`.
    pub fn shown(&self) -> String {
        shown(&self.path)
    }
}

/// The files an open table is saved to.
#[derive(Clone)]
pub struct TableFile {
    pub data: DiskFile,
    /// The language file of an Episode 8 table.
    pub texts: Option<DiskFile>,
    pub format: FileFormat,
    /// The layouts it was opened with, and the project open then: closing that project changes neither how the file is
    /// saved nor the client folder it is kept out of.
    pub layouts: Arc<LayoutStore>,
    pub project: Option<Arc<Project>>,
    /// An old client's or a linked old server's map is named from that game's own tables,
    /// never the project's ([`crate::legacy::map_names`]); `None` for any other file.
    pub names: Option<Arc<crate::legacy::map_names::OwnNames>>,
}

impl TableFile {
    /// What a server map's save and view start from: the file as opened, with the walls painted since, which `session`
    /// keeps as the file its save starts from ([`Session::rebase`], [`crate::server_maps::walls`]) so that Undo, Redo
    /// and Revert take them. `data.opened` stays the file as it was opened, after a save too.
    pub(crate) fn map_base<'a>(&'a self, session: &'a Session) -> &'a [u8] {
        session.base().map_or(&self.data.opened, |b| &b.file)
    }

    /// The format the table's save writes, and the file it starts from: a change of format's
    /// ([`Session::base`]), else the file's own as it was opened.
    pub(crate) fn now(&self, session: &Session) -> (FileFormat, Arc<[u8]>) {
        match session.base() {
            Some(base) => (
                base.format.map_or(self.format, FileFormat::SData),
                base.file.clone(),
            ),
            None => (self.format, self.data.opened.clone()),
        }
    }

    pub(super) fn files(&self) -> impl Iterator<Item = &DiskFile> {
        std::iter::once(&self.data).chain(&self.texts)
    }

    fn uses(&self, path: &Path) -> bool {
        self.files().any(|f| f.path == path)
    }

    /// The file the table's texts are in: the text file an Episode 8 table opened with, else the table's own file. A
    /// page chosen for the table by hand is kept for that file ([`file_pages`]), whichever of the two the table was
    /// opened from.
    pub(crate) fn texts_file(&self) -> &DiskFile {
        self.texts.as_ref().unwrap_or(&self.data)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSaved {
    pub state: TableState,
    pub size: usize,
    pub warnings: Vec<Issue>,
    /// The warnings a server map had when it was opened; they are not in `warnings`.
    pub already: usize,
    /// The files as they were opened, kept before they were first saved over.
    pub backups: Vec<PathBuf>,
    /// A file in an old server's Data folder linked to a client, however it was opened.
    pub old_server: bool,
}

pub(super) fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// Opens a table file from disk. A file already open returns the same document.
#[tauri::command]
pub async fn table_open_file(app: AppHandle, path: PathBuf) -> CommandResult<TableInfo> {
    crate::state::on_state(&app, move |state| open_file(state, &path)).await
}

pub(crate) fn open_file(state: &AppState, path: &Path) -> CommandResult<TableInfo> {
    let path = full(path)?;
    let uses = |d: &TableDoc| d.file.as_ref().is_some_and(|f| f.uses(&path));
    if let Some((id, doc)) = state.tables().iter().find(|(_, d)| uses(d)) {
        return Ok(info(*id, doc));
    }
    // Read again when the project's code page, or the project, changed while it was read: it would keep the page of
    // before, which the change could not give a table that was not open yet.
    let (session, file, page_told) = loop {
        let generation = state.change_generation();
        let read = read_file_told(state, &path)?;
        if state.change_generation() == generation {
            break read;
        }
    };
    let mut tables = state.tables();
    if let Some((id, doc)) = tables.iter().find(|(_, d)| uses(d)) {
        return Ok(info(*id, doc));
    }
    for one in file.files() {
        refuse_taken(tables.values(), &one.path, &name_of(&path))?;
    }
    let id = state.next_id();
    let doc = TableDoc {
        older: None,
        session,
        // No archive has id 0; the entry tells files apart.
        archive_id: 0,
        entry: id as usize,
        title: name_of(&file.data.path),
        from_staged: false,
        on_disk: None,
        read_as: None,
        file: Some(file),
        database: Default::default(),
        page_told,
    };
    tracing::info!("table file opened: {}", doc.title);
    let out = info(id, &doc);
    crate::legacy::monster_ex::opened(state, &tables, id, &doc, None)?;
    tables.insert(id, doc);
    Ok(out)
}

/// The table file at `path`, of any kind that opens from disk.
pub(super) fn read_file(state: &AppState, path: &Path) -> CommandResult<(Session, TableFile)> {
    let (session, file, _) = read_file_told(state, path)?;
    Ok((session, file))
}

/// [`read_file`], and what the table says of the page it opened in.
fn read_file_told(state: &AppState, path: &Path) -> CommandResult<(Session, TableFile, Told)> {
    if server_maps::is_map(path) {
        let (session, file) = server_maps::read(state, DiskFile::open(path.to_owned())?)?;
        return Ok((session, file, Told::default()));
    }
    read_table_told(state, path)
}

/// The table in the file at `path`.
pub(crate) fn read_table(state: &AppState, path: &Path) -> CommandResult<(Session, TableFile)> {
    let (session, file, _) = read_table_told(state, path)?;
    Ok((session, file))
}

/// [`read_table`], and what the table says of the page it opened in. With no project's page, the file's own texts are
/// asked ([`page_of::of_texts`]): an `.SData`, whose names are decoded as it opens, is read in Windows-1252, which keeps
/// every byte, and read again in the page its texts settle; a character file keeps its texts as bytes and only shows
/// them in that page.
fn read_table_told(state: &AppState, path: &Path) -> CommandResult<(Session, TableFile, Told)> {
    // A cloak list is written back into its client only, never as a file of its own.
    let list = raw_file::schema_of_path(&path.to_string_lossy());
    if list.is_some_and(|id| studio_formats::tables::legacy_lists::rules_of(&id).is_some()) {
        let name = name_of(path);
        return Err(invalid(format!(
            "{name} is an old client's cloak list: open it from its client, or from a folder of its extracted files"
        )));
    }
    let (store, now) = crate::legacy::route::file(state, path)?;
    let name = name_of(path);
    let wrong =
        |e: studio_formats::FormatError| CommandError::new("invalid_data", format!("{name}: {e}"));
    let raw = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(raw_file::schema_of);
    type Read = (Session, DiskFile, Option<DiskFile>, FileFormat);
    let read_in = |page: CodePage| -> CommandResult<Read> {
        let (table, data, texts, format) = match raw {
            Some(schema_id) => {
                let data = DiskFile::open(path.to_owned())?;
                let table = raw_file::open(schema_id, &data.original, LAYOUT, &store);
                (table.map_err(wrong)?, data, None, FileFormat::Raw)
            }
            None => open_sdata(path, LAYOUT, &store, page)?,
        };
        let mut session = Session::open(&table, &store, page).map_err(wrong)?;
        checked(&mut session, format, path);
        Ok((session, data, texts, format))
    };
    let plain = CodePage::default();
    // A page chosen by hand comes first. It is kept for the file the table's texts are in
    // ([`TableFile::texts_file`]), for as long as that file has the bytes it had then: a file of that path with other
    // bytes is another file, and the choice is kept no more. Which file that is, is told before anything is read (an
    // Episode 8 table's text file, else the file asked for) and looked at again in what was read.
    let asked = file_pages::kept_as(path);
    let likely = match raw {
        Some(_) => None,
        None => match ep8_files(&asked, plain) {
            Ok(Some((_, data, texts))) => Some(file_pages::kept_as(&texts.unwrap_or(data))),
            _ => None,
        },
    };
    let own = (likely.as_ref() != Some(&asked)).then(|| asked.clone());
    // The kept choices do not read just now: this file may have a page chosen by hand that cannot be asked. It
    // opens in what else tells its page, said as one that may be shown wrong.
    let mut unread = false;
    for kept_as in likely.into_iter().chain(own) {
        let Some((page, stamps)) = file_pages::chosen(state, &kept_as) else {
            unread |= file_pages::may_be_chosen(state, &kept_as);
            continue;
        };
        let (session, data, texts, format) = read_in(page)?;
        let of_texts = texts.as_ref().unwrap_or(&data);
        // Read otherwise than was told (an old file under an Episode 8 name): the choice is another table's.
        if file_pages::kept_as(&of_texts.path) != kept_as {
            continue;
        }
        let stamp = file_pages::stamp(&of_texts.original);
        if stamps.contains(&stamp) {
            // A choice an earlier save could not keep on is kept on now. When it cannot be still, that save said so,
            // and the log has it again.
            if stamps.iter().any(|s| *s != stamp) {
                let _ = file_pages::saved(state, &kept_as, stamp);
            }
            let file = TableFile {
                data,
                texts,
                format,
                layouts: store,
                project: state.project().ok().map(Arc::new),
                names: None,
            };
            let told = Told {
                from: page_of::PageFrom::Table,
                unsure: false,
            };
            return Ok((session, file, told));
        }
        // Only as it was found: a studio that is saving the file just now keeps its choice.
        if let Err(e) = file_pages::outdated(state, &kept_as, &stamps) {
            tracing::warn!(
                "a kept code page of a file that changed was not taken away: {}",
                e.message
            );
        }
    }
    let ((session, data, texts, format), told) = if !now.from.told() {
        let told = Told {
            from: now.from,
            unsure: false,
        };
        (read_in(now.page)?, told)
    } else if raw.is_some() {
        let mut read = read_in(now.page)?;
        let (page, told) = page_of::of_texts(now, read.0.page_texts(None).as_ref());
        read.0.code_page = page;
        (read, told)
    } else {
        let read = read_in(plain)?;
        let (page, told) = page_of::of_texts(now, read.0.page_texts(Some(plain)).as_ref());
        match page == plain {
            true => (read, told),
            false => (read_in(page)?, told),
        }
    };
    let file = TableFile {
        data,
        texts,
        format,
        layouts: store,
        project: state.project().ok().map(Arc::new),
        names: None,
    };
    let told = Told {
        unsure: told.unsure || unread,
        ..told
    };
    Ok((session, file, told))
}

/// The checks a file's own form adds to its table ([`ep8_checks`]).
pub(crate) fn checked(session: &mut Session, format: FileFormat, path: &Path) {
    match format {
        FileFormat::SData(f) => {
            ep8_checks::of_file(session, Some(f), &path.to_string_lossy());
        }
        FileFormat::Ep8(_) => ep8_checks::of_file(session, None, ""),
        _ => {}
    }
}

fn full(path: &Path) -> CommandResult<PathBuf> {
    std::fs::canonicalize(path)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))
}

/// Refuses `path` while another open table is saved into it, so two tables never write one file.
fn refuse_taken<'a>(
    mut tables: impl Iterator<Item = &'a TableDoc>,
    path: &Path,
    wanted: &str,
) -> CommandResult<()> {
    let Some(file) = tables.find_map(|d| d.file.as_ref().filter(|f| f.uses(path))) else {
        return Ok(());
    };
    let names: Vec<String> = file.files().map(|f| name_of(&f.path)).collect();
    Err(invalid(format!(
        "{} open: close that table first, then open {wanted}",
        match &names[..] {
            [one] => format!("{one} is"),
            more => format!("{} are", more.join(" and ")),
        }
    )))
}

type Opened = (Vec<u8>, DiskFile, Option<DiskFile>, FileFormat);

/// A `.SData` file as a table, with the files it is saved to. `NpcQuest.SData` has one name in every episode: it is
/// read as Episode 8 when a `NpcQuestTrans` file lies beside it, and as the old file when that fails.
fn open_sdata(
    path: &Path,
    layout: u32,
    store: &LayoutStore,
    page: CodePage,
) -> CommandResult<Opened> {
    let name = name_of(path);
    let wrong = |e: String| CommandError::new("invalid_data", format!("{name}: {e}"));
    let mut newer = None;
    if let Some((format, data, texts)) = ep8_files(path, page)? {
        let quests = format.data == "NpcQuest";
        if !quests || texts.is_some() {
            let data = DiskFile::open(data)?;
            let texts = texts.map(DiskFile::open).transpose()?;
            let with = texts.as_ref().map(|t| &t.original[..]);
            match format.open(&data.original, with, layout, store) {
                Ok(table) => return Ok((table, data, texts, FileFormat::Ep8(format))),
                // ShStudio saves the old `Monster.SData` under this name too.
                Err(_)
                    if format.data == "DBMonsterData"
                        && data.path == path
                        && let Ok((table, format)) = sdata::file::open(
                            "Monster.SData",
                            &data.original,
                            layout,
                            store,
                            page,
                        ) =>
                {
                    return Ok((table, data, None, FileFormat::SData(format)));
                }
                Err(e) => {
                    let beside = texts.filter(|t| t.path != path);
                    let beside = beside.map(|t| format!(" (with {})", name_of(&t.path)));
                    let e = format!("{e}{}", beside.unwrap_or_default());
                    if !quests || data.path != path {
                        return Err(wrong(e));
                    }
                    newer = Some(e);
                }
            }
        }
    }
    let data = DiskFile::open(path.to_owned())?;
    // A file no table goes by, which names its own columns: Episode 8's form, by those.
    if let Some(format) = Ep8Format::of_bytes(&name, &data.original, page) {
        let table = format.open(&data.original, None, layout, store);
        let table = table.map_err(|e| wrong(e.to_string()))?;
        return Ok((table, data, None, FileFormat::Ep8(format)));
    }
    match sdata::file::open(&name, &data.original, layout, store, page) {
        Ok((table, format)) => Ok((table, data, None, FileFormat::SData(format))),
        Err(e) => Err(wrong(match newer {
            Some(newer) => format!("as an Episode 8 file: {newer}; as an older one: {e}"),
            None => e.to_string(),
        })),
    }
}

/// The Episode 8 files `path` opens: its table's data file and one text file, when there is one. A data file takes the
/// English texts, else the file without a language, else the first by name.
pub(crate) fn ep8_files(
    path: &Path,
    page: CodePage,
) -> CommandResult<Option<(Ep8Format, PathBuf, Option<PathBuf>)>> {
    let Some((format, is_text)) = Ep8Format::of_name(&name_of(path), page) else {
        return Ok(None);
    };
    let folder = path.parent().unwrap_or(path);
    let beside = |text: bool, first: &[String]| -> CommandResult<Option<PathBuf>> {
        let entries = std::fs::read_dir(folder)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", folder.display())))?;
        let found = entries.flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let stem = name.strip_suffix(".sdata")?.to_owned();
            let (of, is_text) = Ep8Format::of_name(&name, page)?;
            let rank = first.iter().position(|f| f.eq_ignore_ascii_case(&stem));
            let fits = of.data == format.data && is_text == text && e.path().is_file();
            fits.then(|| ((rank.unwrap_or(first.len()), stem), e.path()))
        });
        let best = found.min_by(|a, b| a.0.cmp(&b.0));
        best.map(|(_, path)| full(&path)).transpose()
    };
    if is_text {
        let data = beside(false, &[format.data.to_owned()])?.ok_or_else(|| {
            invalid(format!(
                "{} holds only texts: put it beside its {}.SData",
                name_of(path),
                format.data
            ))
        })?;
        return Ok(Some((format, data, Some(path.to_owned()))));
    }
    // A copy (`DBItemData (2).SData`) beside the real file does not write into the real one's texts.
    let exact = format!("{}.SData", format.data);
    let copy = !name_of(path).eq_ignore_ascii_case(&exact)
        && studio_formats::disk::below(folder, exact).is_file();
    let texts = match format.texts.filter(|_| !copy) {
        Some(texts) => beside(true, &[format!("{texts}_USA"), texts.to_owned()])?,
        None => None,
    };
    Ok(Some((format, path.to_owned(), texts)))
}

/// Saves a table opened from a file over that file, in the format it has.
#[tauri::command]
pub async fn table_save_file(app: AppHandle, table_id: u64) -> CommandResult<FileSaved> {
    crate::state::on_state(&app, move |state| save_file(state, table_id)).await
}

/// Refuses a tab that is not saved over its file: an old client's map.
pub(super) fn refuse_tab(state: &AppState, table_id: u64) -> CommandResult<()> {
    with_doc(state, table_id, |doc| {
        crate::legacy::client_map::refuse_file(doc)
    })
}

/// Refuses a file the studio keeps out of: a live game's, a client folder's. Whether it is an old server's.
pub(super) fn may_write(state: &AppState, file: &TableFile, path: &Path) -> CommandResult<bool> {
    refuse_export_into(state, path, "The table file")?;
    // A file in an old server's folder, however it was opened: refused on a live game's PC.
    let old_server = crate::legacy::server::may_save(state, path)?;
    if let Some(project) = &file.project {
        refuse_inside_client(path, &project.manifest.client_root, "The table file")?;
    }
    Ok(old_server)
}

pub(crate) fn save_file(state: &AppState, table_id: u64) -> CommandResult<FileSaved> {
    let _one = state
        .file_save
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    refuse_tab(state, table_id)?;
    let mut new_rows = Vec::new();
    let mut already = 0;
    let (mut file, table, mut warnings, revision, (format, opened)) =
        with_doc(state, table_id, |doc| {
            let file = doc
                .file
                .clone()
                .ok_or_else(|| invalid("this table was not opened from a file"))?;
            if let Some(why) = &doc.older {
                return Err(invalid(why.clone()));
            }
            if !doc.session.dirty() {
                return Err(invalid("this table has no edits to save"));
            }
            let table = match file.format {
                FileFormat::ServerMap => {
                    server_maps::bytes_of(&doc.session, file.map_base(&doc.session))?
                }
                _ => {
                    let table = doc.session.save_bytes(&file.layouts)?;
                    own_bytes(&doc.session, &file, table, &mut new_rows)?
                }
            };
            let mut warnings = doc.session.validate();
            warnings.retain(|i| i.severity != "error");
            let now = file.now(&doc.session);
            Ok((file, table, warnings, doc.session.revision(), now))
        })?;
    if let FileFormat::ServerMap = file.format {
        let (new, old) = server_maps::check::before_save(&file.data.opened, &table)?;
        warnings.extend(new);
        already = old;
    }
    let mut old_server = false;
    for one in file.files() {
        old_server |= may_write(state, &file, &one.path)?;
    }
    let decoded = || TableDocument::decode(&table, &file.layouts);
    let opened = &opened;
    let mut notes = Vec::new();
    let (data, texts) = match format {
        FileFormat::Raw | FileFormat::ServerMap => (table, None),
        FileFormat::SData(f) => {
            let data = f.write(&decoded()?, opened, &file.layouts, &mut notes)?;
            (data, None)
        }
        FileFormat::Ep8(f) => {
            let texts = file.texts.as_ref().map(|t| &t.opened[..]);
            f.write(&decoded()?, opened, texts, &file.layouts, &mut notes)?
        }
    };
    notes.retain(|n| sdata::file::on_save(n));
    let note = |message| Issue {
        severity: "warning",
        message,
        path: Vec::new(),
    };
    warnings.splice(0..0, new_rows.into_iter().chain(notes).map(note));
    let before: Vec<Arc<[u8]>> = file.files().map(|f| f.original.clone()).collect();
    // Not said for a save that is about to be refused: said, it would take the place of what another studio said
    // for the write that changed the file, and that studio's kept page would be taken for another file's.
    for each in file.files() {
        require_unchanged(each)?;
    }
    // Said before the write: another studio that opens the file the texts are in before this save gave the page
    // kept for it by hand its new stamp finds that page, and takes nothing away.
    match (&file.texts, &texts) {
        (Some(of_texts), Some(new)) => file_pages::writing(state, &of_texts.path, new),
        _ => file_pages::writing(state, &file.texts_file().path, &data),
    }
    let texts = file.texts.as_mut().zip(texts);
    let written = write_over(
        std::iter::once((&mut file.data, data))
            .chain(texts)
            .collect(),
        state,
    );
    let size = file.files().map(|f| f.original.len()).sum();
    let backups = file.files().filter_map(|f| f.backup.as_deref());
    let backups: Vec<PathBuf> = backups.map(|b| shown(b).into()).collect();
    let name = file.data.shown();
    // A page kept by hand for the file the texts are in stays its page: that file has other bytes now, written by the
    // studio itself.
    let kept_as = file_pages::kept_as(&file.texts_file().path);
    let stamp_now = (written.is_ok()).then(|| file_pages::stamp(&file.texts_file().original));
    let app = state;
    let state = with_doc(state, table_id, |doc| {
        // A file that holds the edits after a failed save: undoing them must leave something to save.
        let same = |(f, was): (&DiskFile, &Arc<[u8]>)| Arc::ptr_eq(&f.original, was);
        if written.is_err() && !file.files().zip(&before).all(same) {
            doc.session.mark_unsaved();
        }
        // Kept after a failed save too: it knows what each file holds now, and its backup.
        doc.file = Some(file);
        written?;
        // An edit that landed while the file was written stays unsaved.
        doc.session.mark_saved_at(revision);
        Ok(state_of(&doc.session))
    })?;
    // Said first: the window shows the first warning in full and counts the others.
    if let Some(message) = stamp_now.and_then(|stamp| file_pages::saved(app, &kept_as, stamp)) {
        warnings.insert(
            0,
            Issue {
                severity: "warning",
                message,
                path: Vec::new(),
            },
        );
    }
    tracing::info!("table file saved: {name}; as opened: {backups:?}");
    Ok(FileSaved {
        state,
        size,
        warnings,
        already,
        backups,
        old_server,
    })
}

/// `table`, the session's saved table, or for a client's character file that file with the session's values: only the open
/// document knows which rows are new.
fn own_bytes(
    session: &Session,
    file: &TableFile,
    table: Vec<u8>,
    notes: &mut Vec<String>,
) -> CommandResult<Vec<u8>> {
    Ok(match file.format {
        FileFormat::Raw => raw_file::write_as(&session.doc, &file.now(session).1, None, notes)?,
        _ => table,
    })
}

/// Refuses a file that no longer holds what was opened or last saved.
pub(super) fn require_unchanged(file: &DiskFile) -> CommandResult<()> {
    if read(&file.path)?[..] == file.original[..] {
        return Ok(());
    }
    Err(CommandError::new(
        "conflict",
        format!(
            "{} changed on disk since it was opened, so nothing was saved: use Save a copy, or close the table and open the file again",
            file.shown()
        ),
    ))
}

/// Keeps `bytes`, which `file` held, where its backups are ([`super::table_backups`] lists them), and reads them back.
pub(super) fn keep(state: &AppState, file: &DiskFile, bytes: &[u8]) -> CommandResult<PathBuf> {
    // An old server's file is kept in its client's place, not beside it.
    let backup = match crate::legacy::server::back_up(state, &file.path, bytes) {
        Some(kept) => kept?,
        None => back_up(&file.path, bytes)?,
    };
    if read(&backup)?[..] != *bytes {
        return Err(CommandError::new(
            "io",
            format!(
                "the backup {} does not hold what the file held, so nothing was saved",
                shown(&backup)
            ),
        ));
    }
    Ok(backup)
}

/// Writes each file's new bytes over it, after one backup of what it held when it was opened, made again if it is gone.
/// Refused when the disk no longer holds what was opened or last saved. When one cannot be written, those written before
/// it are put back.
fn write_over(files: Vec<(&mut DiskFile, Vec<u8>)>, state: &AppState) -> CommandResult<()> {
    for (file, _) in &files {
        require_unchanged(file)?;
    }
    let changed = files.into_iter().filter(|(f, b)| b[..] != f.original[..]);
    let mut changed: Vec<_> = changed.collect();
    for (file, _) in &mut changed {
        let kept = |b: &Path| std::fs::read(b).is_ok_and(|b| b[..] == file.opened[..]);
        if !file.backup.as_deref().is_some_and(kept) {
            file.backup = Some(keep(state, file, &file.opened)?);
        }
    }
    let mut done: Vec<(&mut DiskFile, Arc<[u8]>)> = Vec::new();
    for (file, bytes) in changed {
        if let Err(mut e) = replace(file, &bytes) {
            for (file, was) in done {
                match replace(file, &was) {
                    Ok(()) => file.original = was,
                    Err(again) => {
                        e.message += &format!(
                            "; {} already holds your changes and could not be put back ({}): save again",
                            file.shown(),
                            again.message
                        );
                    }
                }
            }
            return Err(e);
        }
        let was = std::mem::replace(&mut file.original, bytes.into());
        done.push((file, was));
    }
    Ok(())
}

/// Puts `bytes` in the file's place in one step while the disk still holds what the studio last read or wrote there,
/// and reads the file again: one that does not hold `bytes` then gives its place back to what was there just before
/// (`file.original`: for a write that takes an earlier one back, that is the earlier one's bytes).
pub(super) fn replace(file: &DiskFile, bytes: &[u8]) -> CommandResult<()> {
    if read(&file.path)?[..] != file.original[..] {
        return Err(CommandError::new(
            "conflict",
            format!(
                "{} changed on disk during the save, so it was not written over",
                file.shown()
            ),
        ));
    }
    studio_formats::archive::extract::write_atomically(&file.path, bytes)
        .map_err(|e| refused_rename(&file.path, e))?;
    // Read again from the disk: it holds what was saved, or what it held before is put back. A file that cannot be
    // read again is not known to hold it, so it is put back too: the save is all or nothing.
    let found = match read(&file.path) {
        Ok(back) if back[..] == bytes[..] => return Ok(()),
        Ok(_) => "did not hold what was saved when it was read again".to_owned(),
        Err(e) => format!("could not be read again after it was saved ({})", e.message),
    };
    let back = studio_formats::archive::extract::write_atomically(&file.path, &file.original);
    let then = match back {
        Ok(()) => "it was put back to what it held just before this write".to_owned(),
        Err(e) => format!(
            "and what it held just before this write could not be put back ({e}): close the file's tab without \
             saving and open it again"
        ),
    };
    Err(CommandError::new(
        "io",
        format!("{} {found}: {then}", file.shown()),
    ))
}

/// The step that puts a saved file in place, refused, in words that say what to do. Only an error on the file itself is
/// read here (the temporary file and its folder carry their own paths and keep the system's words). Windows' 32 and 33
/// mean another program holds it; 5 means it is read-only, or another program holds it, or this account may not
/// replace it, and is said that way unless the file is read-only. Codes: `in_use`, `read_only`, else `io`.
fn refused_rename(path: &Path, e: FormatError) -> CommandError {
    let FormatError::Io {
        path: failed,
        source,
    } = &e
    else {
        return e.into();
    };
    let held = error::in_use(source);
    if failed != path || !(held || error::denied(source)) {
        return e.into();
    }
    let read_only = std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly());
    let file = shown(path);
    let holders = error::HOLDERS;
    let (code, message) = match (held, read_only) {
        (true, _) => (
            crate::file_io::IN_USE,
            format!(
                "{file} is open in another program, such as {holders}, so nothing was saved: close it there, then save again"
            ),
        ),
        (false, true) => (
            "read_only",
            format!(
                "{file} is read-only, so nothing was saved: clear Read-only in its Properties, then save again"
            ),
        ),
        // Not known to be a hold: the code stays `io`, the words say what it may be.
        (false, false) => (
            "io",
            format!(
                "Windows refused to replace {file}, so nothing was saved: it may be open in another program, such as \
             {holders}, or this account may not change it. Close it there or check its rights, then save again"
            ),
        ),
    };
    CommandError::new(code, message)
}

/// Keeps `bytes` as `<file>.bak`, or `<file>.2.bak` and so on: a backup is never replaced, and one that holds the same
/// bytes is used again.
fn back_up(path: &Path, bytes: &[u8]) -> CommandResult<PathBuf> {
    let name = name_of(path);
    let mut number = 1;
    loop {
        let backup = path.with_file_name(match number {
            1 => format!("{name}.bak"),
            n => format!("{name}.{n}.bak"),
        });
        if std::fs::symlink_metadata(&backup).is_err() {
            write_new(&backup, bytes)?;
            return Ok(backup);
        }
        if std::fs::read(&backup).is_ok_and(|b| b == bytes) {
            return Ok(backup);
        }
        number += 1;
    }
}

/// Writes a copy of the open server map `table_id`, its unsaved edits included, into `out_dir` as a new file. Any other
/// table is saved only in its own form, into its client or its file.
#[tauri::command]
pub async fn table_save_copy(
    app: AppHandle,
    table_id: u64,
    out_dir: PathBuf,
) -> CommandResult<PathBuf> {
    crate::state::on_state(&app, move |state| save_copy(state, table_id, &out_dir)).await
}

pub(crate) fn save_copy(state: &AppState, table_id: u64, dir: &Path) -> CommandResult<PathBuf> {
    let (name, bytes) = with_doc(state, table_id, |doc| {
        let map = (doc.file.as_ref()).filter(|f| matches!(f.format, FileFormat::ServerMap));
        let Some(map) = map else {
            return Err(invalid(format!(
                "{}; nothing was written",
                crate::legacy::route::OWN_FORM
            )));
        };
        let bytes = server_maps::bytes_of(&doc.session, map.map_base(&doc.session))?;
        server_maps::check::before_save(&map.data.opened, &bytes)?;
        Ok((name_of(&map.data.path), bytes))
    })?;
    let path = dir.join(name);
    refuse_export_into(state, &path, "The copy")?;
    // Also with its file gone from the disk: opening the copy would bring up that table.
    let at = comparable(&path);
    let open = |d: &TableDoc| {
        let files = d.file.iter().flat_map(TableFile::files);
        files.map(|f| comparable(&f.path)).any(|p| p == at)
    };
    if state.tables().values().any(open) {
        return Err(invalid(format!(
            "{} belongs to an open table: choose another folder for the copy",
            path.display()
        )));
    }
    write_new(&path, &bytes)?;
    Ok(path)
}

#[cfg(test)]
mod ep8_alone_tests;
#[cfg(all(test, windows))]
mod held_tests;
#[cfg(test)]
mod old_forms_tests;
#[cfg(test)]
mod own_columns_tests;

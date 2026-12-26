//! An old client's `.svmap` in the Server maps editor. It opens from the client's archive
//! through the bytes the Client folder's other viewers read ([`route::bytes_now`]: the change list's replacement, else
//! the entry), named from the client's own tables only
//! ([`super::map_names`]). Its save is one Replace of its entry in the client's change list, with Undo
//! there; it is never saved as a file, and nothing is written into data.sah or data.saf here. [`world_file`] finds the
//! client's own ground for a map (a server's map is paired with it).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use studio_formats::archive::ClientArchive;
use studio_formats::crypto::sha256;
use studio_formats::tables::server_map;
use studio_formats::tables::{Issue, Session};

use super::changes;
use super::map_names::OwnNames;
use super::route;
use super::tables::{Part, stage_held};
use crate::commands::table_files::{DiskFile, FileFormat, TableFile};
use crate::commands::tables::{StageResult, TableInfo, info, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::server_maps::{self, check};
use crate::state::{AppState, TableDoc};

const NOT_A_FILE: &str = "this map is an entry of its client, not a file: Save stages it in the client's change list, \
                          and data.sah and data.saf get it when you save the list";

fn refuse(message: String) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// Whether `doc` is an old client's map: a server map of an archive (a map file of the disk is of none).
fn is_client_map(doc: &TableDoc) -> bool {
    let map = doc.file.as_ref().map(|f| f.format);
    doc.archive_id != 0 && matches!(map, Some(FileFormat::ServerMap))
}

/// Entry `entry` of the old client `archive_id` opened in the Server maps editor, when it is a `.svmap`; `None` for any
/// other entry or archive. One table a map: an open one is given again.
pub(crate) fn open(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Option<TableInfo>> {
    let title = {
        let archive = state.archive(archive_id)?;
        state.map_names.retry(archive_id);
        let title = archive.pack.display_name(entry);
        let map = entry < archive.pack.entries().len() && server_maps::is_map(Path::new(&title));
        if !map {
            return Ok(None);
        }
        title
    };
    let open_now = |tables: &HashMap<u64, TableDoc>| {
        (tables.iter())
            .find(|(_, d)| d.archive_id == archive_id && d.entry == entry)
            .map(|(id, doc)| info(*id, doc))
    };
    // Read when a view first asks for them.
    let names = Arc::new(OwnNames::client(archive_id));
    // The change list can move while the map is read: it is then read again from what is staged now.
    for _ in 0..3 {
        if let Some(open) = open_now(&state.tables()) {
            return Ok(Some(open));
        }
        let generation = state.change_generation();
        let from_staged = state.staged_replacement(archive_id, entry).is_some();
        let bytes = route::bytes_now(state, archive_id, entry)?;
        let map = server_map::open(&bytes)
            .map_err(|e| CommandError::new("invalid_data", format!("{title}: {e}")))?;
        let on_disk = Some(sha256(&bytes));
        let bytes: Arc<[u8]> = bytes.into();
        let file = TableFile {
            data: DiskFile {
                path: PathBuf::from(&title),
                opened: bytes.clone(),
                original: bytes,
                backup: None,
            },
            texts: None,
            format: FileFormat::ServerMap,
            layouts: Arc::default(),
            // Never saved as a file ([`refuse_file`]): no project's client folder to keep it out of.
            project: None,
            names: Some(names.clone()),
        };
        // Asked before the open tables are held: the first asking of a client reads its large tables.
        let page = route::page_of::of_client(state, archive_id);
        let mut tables = state.tables();
        // Another open of this map may have finished meanwhile: one document a map, so two never stage over each other.
        if let Some(open) = open_now(&tables) {
            return Ok(Some(open));
        }
        if state.change_generation() != generation {
            continue;
        }
        let id = state.next_id();
        tracing::info!("old client's server map opened: {title}");
        let doc = TableDoc {
            session: Session::of(map, page.page),
            archive_id,
            entry,
            title,
            from_staged,
            on_disk,
            read_as: None,
            older: None,
            file: Some(file),
            database: Default::default(),
            page_told: route::page_of::Told {
                from: page.from,
                unsure: false,
            },
        };
        let out = info(id, &doc);
        tables.insert(id, doc);
        return Ok(Some(out));
    }
    Err(CommandError::new(
        "busy",
        "the client's change list kept moving while the map opened; open it again",
    ))
}

/// Refuses to save an old client's map as a file ([`open`]): it is staged in its client's change list.
pub(crate) fn refuse_file(doc: &TableDoc) -> CommandResult<()> {
    match is_client_map(doc) {
        true => Err(refuse(NOT_A_FILE.to_owned())),
        false => Ok(()),
    }
}

/// Saves the map `table_id` into its old client's change list when it is a client's map ([`open`]); `None` for any
/// other table. One Replace of its entry, the list held meanwhile, so no other save or change of it runs; refused,
/// nothing is staged and the edits stay in the map.
pub(crate) fn stage(state: &AppState, table_id: u64) -> CommandResult<Option<StageResult>> {
    stage_made(state, table_id, &server_maps::written)
}

/// [`stage`], the file to save made by `make` and let through only when it is the map whole
/// ([`server_maps::candidate`]). The copy is read again from the disk before the list names it and once more through
/// the list, and must be that map both times ([`stage_held`]); when it is not, the list is as it was and no copy stays.
pub(super) fn stage_made(
    state: &AppState,
    table_id: u64,
    make: server_maps::Maker<'_>,
) -> CommandResult<Option<StageResult>> {
    let of = with_doc(state, table_id, |doc| {
        Ok(is_client_map(doc).then_some((doc.archive_id, doc.entry)))
    })?;
    let Some((id, entry)) = of else {
        return Ok(None);
    };
    let archive = state.archive(id)?;
    let work = changes::work_of(state, &archive)?;
    // The list first, then the map: the order the list's save and Undo take them in.
    let _held = changes::hold(&work)?;
    let list = changes::current(&archive, &work)?;
    let index = archive.pack.client().index();
    let path = (index.files().get(entry).map(|(path, _)| path.clone()))
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let shown = changes::shown(index, &path);
    let was = route::bytes_now(state, id, entry)?;
    with_doc(state, table_id, |doc| {
        if !doc.session.dirty() {
            return Err(refuse("this map has no edits to save".to_owned()));
        }
        if doc.on_disk != Some(sha256(&was)) {
            return Err(refuse(format!(
                "{shown} is not the file this map was opened from any more (the client's change list replaced it or \
                 took its replacement back). Nothing was staged, and your edits stay here: close the map, open it \
                 again and make them again."
            )));
        }
        let file = (doc.file.as_ref()).ok_or_else(|| refuse(NOT_A_FILE.to_owned()))?;
        let base = file.map_base(&doc.session);
        let bytes = server_maps::candidate(&doc.session, base, make)?;
        let (new, _) = check::before_save(&file.data.opened, &bytes)?;
        let mut warnings = doc.session.validate();
        warnings.retain(|i| i.severity != "error");
        warnings.extend(new);
        let note = |message| Issue {
            severity: "warning",
            message,
            path: Vec::new(),
        };
        if bytes == was {
            warnings.push(note(format!(
                "{shown} holds these values already: nothing was added to the change list."
            )));
        } else {
            let part = Part {
                entry,
                was: sha256(&was),
                bytes: bytes.clone(),
            };
            let reads = |_: usize, back: &[u8]| server_map::verify(&doc.session.doc, base, back);
            let parts = (vec![part], Vec::new());
            let view = stage_held(state, id, &archive, &work, list, parts, Some(&reads))?;
            warnings.extend(view.and_then(|v| v.note).map(note));
            doc.on_disk = Some(sha256(&bytes));
            doc.from_staged = true;
        }
        doc.session.mark_saved();
        tracing::info!(
            "server map staged in the old client's change list: {shown} ({} bytes)",
            bytes.len()
        );
        Ok(Some(StageResult {
            state: state_of(&doc.session),
            size: bytes.len(),
            warnings,
            files: Vec::new(),
            tables: Vec::new(),
        }))
    })
}

/// The entry of an old client's own ground for its map `number`: `world\<number>.wld`, the file the client reads for
/// that map (`WorldMapPath`), in any case and with Episode 8's leading `data\` or without,
/// and not an earlier copy the game does not read. `None` when the client has none.
pub(crate) fn world_file(pack: &ClientArchive, number: u32) -> Option<usize> {
    entry_named(pack, &format!(r"world\{number}.wld"))
}

/// The entry the client reads as `name`: in any case, with Episode 8's leading `data\` or without, and not an earlier
/// copy the game does not read ([`world_file`]).
pub(crate) fn entry_named(pack: &ClientArchive, name: &str) -> Option<usize> {
    let is = |path: String| {
        let data = path
            .get(..5)
            .is_some_and(|h| h.eq_ignore_ascii_case(r"data\"));
        path[if data { 5 } else { 0 }..].eq_ignore_ascii_case(name)
    };
    (0..pack.entries().len()).find(|&i| !pack.is_shadowed(i) && is(pack.display_name(i)))
}

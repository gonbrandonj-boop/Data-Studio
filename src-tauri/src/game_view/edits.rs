//! legacy-3d L3 (S-L3a): the game view draws the old-client page's edits as Save would stage them, without saving them.
//! The page's edit list applied over the file as the studio reads it now ([`edited`]: the change list's copy, else the
//! client's) goes to the view tool in a file of the user's temporary folder ([`TempWorld`]), which a K6 tool reads in
//! place of the client's `world\<n>.wld` (an `open`'s `world`); the file goes once the open is answered, refused or
//! ended. Nothing is written into the client or its change list. A start whose edits are refused still shows the map,
//! as saved, with the words why ([`start`], I3); later edits go only to the page's own start ([`reload`], I2).

use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use serde::Deserialize;
use studio_formats::file_name::plain_name;

use super::GameFile;
/// The game view's one sweep of folders left over a day ago, a pair's and an edits' alike.
pub(super) use super::data_root::sweep;
use super::protocol::{Answer, Hello, OpenArgs};
use super::service::{OLD_TOOL, Service};
use crate::error::{CommandError, CommandResult};
use crate::legacy::map_edit::{Op, edited_bytes, water};
use crate::state::AppState;

/// The page's edit list of a world file: the reading its edits began on (`base`, its SHA-256) and the edits, as the
/// tab keeps them for Save.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edits {
    pub base: Option<String>,
    pub ops: Vec<Op>,
}

/// Edits that do not say the reading they began on, which Save never stages (review I-2).
pub const NO_BASE: &str = "These edits do not say which reading of the file they began on: Save would refuse them, so \
                           the game does not draw them.";

/// The bytes the game draws for `file` with `edits`: those Save would stage ([`edited_bytes`]), refused in Save's words;
/// `None` when there are no edits and the change list holds no copy of the file, so the game draws the client's own.
/// Save checks the reading the edits began on (`base`) every time; an empty list began on none (M15).
pub fn edited(state: &AppState, file: GameFile, edits: &Edits) -> CommandResult<Option<Vec<u8>>> {
    let staged = state.staged_replacement(file.archive_id, file.entry);
    if edits.ops.is_empty() && staged.is_none() {
        return Ok(None);
    }
    let base = match (edits.ops.is_empty(), edits.base.as_deref()) {
        (true, _) => None,
        (false, None) => return Err(CommandError::new("refused", NO_BASE)),
        (false, base) => base,
    };
    edited_bytes(state, file.archive_id, file.entry, base, edits.ops.clone()).map(Some)
}

/// What the game is handed for a world file with the page's edits: the file's bytes ([`edited`]) and, to stand beside
/// it, the water layout that map names as Save would write it or the change list holds it
/// ([`crate::legacy::map_edit::water::handed`]), which the client itself may not hold so yet.
#[derive(Debug)]
pub struct Handed {
    world: Vec<u8>,
    layout: Option<(String, Vec<u8>)>,
}

/// [`Handed`] for `file` with `edits`; `None` when the game draws the client's own file. A layout Save would refuse
/// is refused here in Save's words, as the edits are.
pub fn handed(state: &AppState, file: GameFile, edits: &Edits) -> CommandResult<Option<Handed>> {
    let Some(world) = edited(state, file, edits)? else {
        return Ok(None);
    };
    let layout = water::handed(state, file.archive_id, file.entry, &world, &edits.ops)?;
    Ok(Some(Handed { world, layout }))
}

impl Handed {
    /// The files written under `root` for map `map`, which go when the answer is dropped.
    fn write(&self, root: &Path, map: u16) -> CommandResult<TempWorld> {
        let mut world = TempWorld::write(root, map, &self.world)?;
        if let Some((name, bytes)) = &self.layout {
            world.beside(name, bytes)?;
        }
        Ok(world)
    }
}

/// What a start with the page's edits answers.
#[derive(Debug)]
pub struct Started {
    pub hello: Hello,
    /// Why the game shows the map as saved, without the edits (I3).
    pub edits_refused: Option<String>,
}

/// A start of `args` by `go` ([`Service::start`]) with `edits` of their world file, written under `root`. Edits refused,
/// or a file that could not be written, start the map as the studio reads it (the change list's copy, else as saved)
/// with the words why (I3, review M-5), as does a tool that does not draw them ([`OLD_TOOL`]); a file the tool refuses
/// is not sent again: `go` opens the map once more without it, with the tool's words (review I-1). The start never
/// fails for the edits. The file goes once the start returns.
pub fn start(
    state: &AppState,
    edits: Option<(GameFile, &Edits)>,
    root: &Path,
    mut args: OpenArgs,
    mut go: impl FnMut(OpenArgs) -> CommandResult<Hello>,
) -> CommandResult<Started> {
    let map = args.map;
    let write = |file, edits: &Edits| {
        let files = handed(state, file, edits)?;
        files.map(|h| h.write(root, map)).transpose()
    };
    let (world, mut refused) = match edits {
        None => (None, None),
        Some((file, edits)) => match write(file, edits) {
            Ok(world) => (world, None),
            Err(e) => (
                write(file, &Edits::default()).ok().flatten(),
                Some(e.message),
            ),
        },
    };
    args.world = world.as_ref().map(|w| w.path().to_path_buf());
    let sent = world.is_some();
    let hello = match go(args.clone()) {
        // The tool's own checks of the file (K6: in the temporary folder, its size, its reading).
        Err(e) if sent && e.code == "refused" => {
            refused = refused.or(Some(e.message));
            go(OpenArgs {
                world: None,
                ..args
            })?
        }
        done => done?,
    };
    let undrawn = sent && !hello.world;
    drop(world);
    Ok(Started {
        edits_refused: refused.or_else(|| undrawn.then(|| OLD_TOOL.to_owned())),
        hello,
    })
}

/// `game_view_edits`: `args` opened again with `edits` of `file` in the tool of the page's start `start`
/// ([`Service::reload`], I2), the file written under `root` only once every check passed. Edits refused are refused in
/// Save's words, with nothing sent. The tool's answer.
pub fn reload(
    state: &AppState,
    service: &Service,
    start: u64,
    args: OpenArgs,
    file: GameFile,
    edits: &Edits,
    root: &Path,
) -> CommandResult<Answer> {
    let files = handed(state, file, edits)?;
    let map = args.map;
    let world = || files.map(|h| h.write(root, map)).transpose();
    service.reload(start, args, world)
}

/// The studio's folder for the game view's world files: `%TEMP%\<edition>\game-view`, beside `open` (outside.rs).
pub fn root() -> PathBuf {
    std::env::temp_dir()
        .join(crate::edition::NAME)
        .join("game-view")
}

/// The `<k>` of the last folder made.
pub(super) static LAST: AtomicU64 = AtomicU64::new(0);

/// A world file the view tool reads: `<root>\<studio pid>-<k>\<map>.wld`, in a folder made for it alone, with the
/// map's own water layout beside it when it has one ([`TempWorld::beside`]). Dropped, the files go, then their
/// folder; never through a link.
#[derive(Debug)]
pub struct TempWorld {
    folder: PathBuf,
    file: PathBuf,
    /// The files written beside it.
    more: Vec<PathBuf>,
}

fn io(path: &Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", path.display()))
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// `root` made folder by folder from the temporary folder down, each refused when it is a link, so nothing is made
/// through one (review M-4); a `root` outside the temporary folder is refused, as the tool refuses a world file there.
fn folders(root: &Path) -> CommandResult<()> {
    let refuse =
        |path: &Path, why: &str| CommandError::new("refused", format!("{} {why}", path.display()));
    let temp = std::env::temp_dir();
    let below = root.strip_prefix(&temp).map_err(|_| {
        refuse(
            root,
            "is not in the temporary folder: the game view writes no file there.",
        )
    })?;
    let mut at = temp;
    for part in below.components() {
        at.push(part);
        match std::fs::create_dir(&at) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(io(&at, e)),
            _ if is_link(&at) => {
                return Err(refuse(
                    &at,
                    "is a link: the game view writes no file through it.",
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

impl TempWorld {
    /// `bytes` as map `map`'s world file in a new folder under `root` (the next free `<k>`), made by [`folders`].
    /// Folders left there over a day ago go first ([`sweep`]).
    pub fn write(root: &Path, map: u16, bytes: &[u8]) -> CommandResult<Self> {
        folders(root)?;
        sweep(root, SystemTime::now());
        let folder = loop {
            let k = LAST.fetch_add(1, Ordering::Relaxed) + 1;
            let folder = root.join(format!("{}-{k}", std::process::id()));
            match std::fs::create_dir(&folder) {
                Ok(()) => break folder,
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(io(&folder, e)),
            }
        };
        let world = Self {
            file: folder.join(format!("{map}.wld")),
            folder,
            more: Vec::new(),
        };
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&world.file)
            .map_err(|e| io(&world.file, e))?;
        out.write_all(bytes).map_err(|e| io(&world.file, e))?;
        drop(out);
        Ok(world)
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    /// `bytes` written beside the world file as `name`, a plain file name no file there has: refused otherwise, with
    /// nothing written.
    pub fn beside(&mut self, name: &str, bytes: &[u8]) -> CommandResult<()> {
        if !plain_name(name.as_bytes()) {
            return Err(CommandError::new(
                "refused",
                format!("{name} is not a file's name: the game view writes no file by it."),
            ));
        }
        let path = self.folder.join(name);
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| io(&path, e))?;
        // Listed before it is filled, so a write that fails leaves no file behind once this is dropped.
        self.more.push(path.clone());
        out.write_all(bytes).map_err(|e| io(&path, e))
    }
}

impl AsRef<Path> for TempWorld {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl Drop for TempWorld {
    fn drop(&mut self) {
        if is_link(&self.folder) {
            let folder = self.folder.display();
            tracing::warn!(
                "the game view's folder {folder} is a link now: nothing in it was deleted"
            );
            return;
        }
        let gone = |path: &Path, done: std::io::Result<()>| match done {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                tracing::warn!("the game view's {} was not deleted: {e}", path.display());
            }
            _ => {}
        };
        gone(&self.file, std::fs::remove_file(&self.file));
        for path in &self.more {
            gone(path, std::fs::remove_file(path));
        }
        gone(&self.folder, std::fs::remove_dir(&self.folder));
    }
}

//! An old client whose names all start with `data\` (Episode 8's data.sah names its root folder `data`)
//! shown by the view tool as it is, with no change to the game or the tool. The tool names each entry under the root's
//! name and asks for `world\<n>.wld` and the models and textures without `data\`, so it
//! would find none of them. The studio hands it a stand-in pair instead ([`stand_in`]): in the user's temporary
//! folder, an index with the same folders, files, offsets and sizes under a root named "", in mode 0 with plain names
//! (which the tool's Episode 8 reading leaves as they are), beside a hard link to the client's own data.saf (never a
//! copy; the client's bytes are not changed). The pair goes once the tool lets go of it ([`StandIn`]'s drop).

use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use studio_formats::sah::{Folder, Sah, name_text};

use super::is_pair;
use super::protocol::OpenArgs;
use crate::error::{CommandError, CommandResult};

/// The folder under the root whose files every name of `index` lies in, when all of them do: the root itself when it is
/// named `data` (any case; Episode 8), or the root's only folder when it is named so and the root holds nothing else.
pub(super) fn data_folder(index: &Sah) -> Option<&Folder> {
    let is_data = |f: &Folder| name_text(&f.name).eq_ignore_ascii_case(b"data");
    let root = &index.root;
    let only = name_text(&root.name).is_empty() && root.files.is_empty() && root.folders.len() == 1;
    match &root.folders[..] {
        _ if is_data(root) => Some(root),
        [data] if only && is_data(data) => Some(data),
        _ => None,
    }
}

/// `index` as the view tool must read it: the `data` folder's tree as the root (name ""), mode 0, plain names, every
/// file record as it is (offset and size into the same data.saf), no tail (the tool reads none). `None` when not every
/// name starts with `data\`.
pub(super) fn without_data(index: &Sah) -> Option<Sah> {
    let data = data_folder(index)?;
    Some(Sah {
        version: 0,
        reserved: index.reserved,
        root: Folder {
            name: b"\0".to_vec(),
            ..data.clone()
        },
        tail: Vec::new(),
        keyed: None,
        protection: None,
    })
}

/// The studio's folder for the game view's files: `%TEMP%\<edition>\game-view`.
pub fn root() -> PathBuf {
    std::env::temp_dir()
        .join(crate::edition::NAME)
        .join("game-view")
}

/// `args` with a stand-in pair under `root` as the source when its source is a client's data.sah or data.saf whose names
/// all start with `data\`; else `args` as they are. An index the studio cannot read goes to the tool as it is, which
/// then says why. Refused in words when no link to data.saf can be made (another drive than `root`'s).
pub fn stand_in(args: OpenArgs, root: &Path) -> CommandResult<OpenArgs> {
    stand_in_with(args, root, |saf, link| std::fs::hard_link(saf, link))
}

pub(super) fn stand_in_with(
    mut args: OpenArgs,
    root: &Path,
    link: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> CommandResult<OpenArgs> {
    if !is_pair(&args.source) || args.source.is_dir() {
        return Ok(args);
    }
    let read = Sah::read(&studio_formats::disk::with_extension(&args.source, "sah"));
    let Some(index) = read.ok().as_ref().and_then(without_data) else {
        return Ok(args);
    };
    let pair = StandIn::make(root, &args.source, &index, link)?;
    args.source = pair.sah();
    args.stand_in = Some(Arc::new(pair));
    Ok(args)
}

/// How old a pair left by a studio that ended while its tool showed it is when a later one takes it away.
const LEFT: Duration = Duration::from_secs(24 * 60 * 60);

/// The `<k>` of the last folder made.
static LAST: AtomicU64 = AtomicU64::new(0);

/// A stand-in pair: `<root>\<studio pid>-<k>\data.sah` and `data.saf` (a hard link), in a folder made for it alone, for
/// the client whose data.sah is `client`. Dropped, both files go, then the folder; never through a link.
#[derive(Debug, PartialEq, Eq)]
pub struct StandIn {
    folder: PathBuf,
    client: PathBuf,
}

fn io(path: &Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", path.display()))
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

impl StandIn {
    fn make(
        root: &Path,
        client: &Path,
        index: &Sah,
        link: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    ) -> CommandResult<Self> {
        let bytes = index.to_bytes()?;
        std::fs::create_dir_all(root).map_err(|e| io(root, e))?;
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
        // From here on, its drop takes away what was made.
        let pair = Self {
            folder,
            client: client.to_path_buf(),
        };
        let sah = pair.sah();
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&sah)
            .map_err(|e| io(&sah, e))?;
        out.write_all(&bytes).map_err(|e| io(&sah, e))?;
        drop(out);
        let saf = studio_formats::disk::with_extension(client, "saf");
        link(&saf, &pair.saf()).map_err(|e| {
            CommandError::new(
                "unsupported",
                format!(
                    "The game view cannot show this client: its files are named under data\\, so the view tool reads \
                     it through a link to its data.saf in {}, and Windows made no link there ({e}). Such a link is \
                     made only on the client's own drive.",
                    root.display()
                ),
            )
        })?;
        Ok(pair)
    }

    /// The pair's data.sah, the source the tool is sent.
    pub fn sah(&self) -> PathBuf {
        self.folder.join("data.sah")
    }

    fn saf(&self) -> PathBuf {
        self.folder.join("data.saf")
    }

    /// The client's data.sah, which the tool holds through the pair.
    pub fn client(&self) -> &Path {
        &self.client
    }
}

impl Drop for StandIn {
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
        let (sah, saf) = (self.sah(), self.saf());
        gone(&sah, std::fs::remove_file(&sah));
        gone(&saf, std::fs::remove_file(&saf));
        gone(&self.folder, std::fs::remove_dir(&self.folder));
    }
}

/// The `<pid>-<k>` folders under `root` older than [`LEFT`] at `now`, left by a studio that ended while its tool held
/// them: the game view's own files in them (a pair's data.sah and data.saf, an edits' `<digits>.wld`,
/// [`super::edits::TempWorld`]), then themselves. One sweep for both. Never through a link: a folder that is one now is
/// left, an entry is unlinked, not followed, and nothing of another name goes (sl3a-r1 security review MEDIUM-1).
pub(super) fn sweep(root: &Path, now: SystemTime) {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let ours = |name: &str| {
        name.split_once('-')
            .is_some_and(|(p, k)| digits(p) && digits(k))
    };
    let own = |name: &str| {
        matches!(name, "data.sah" | "data.saf") || name.strip_suffix(".wld").is_some_and(digits)
    };
    let Ok(folders) = std::fs::read_dir(root) else {
        return;
    };
    for folder in folders.flatten() {
        let path = folder.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let age = (meta.modified().ok()).and_then(|t| now.duration_since(t).ok());
        let named = folder.file_name().to_str().is_some_and(ours);
        // Checked again just before it is listed, so a folder swapped for a link meanwhile is left.
        if !(named && meta.is_dir() && age.is_some_and(|a| a > LEFT)) || is_link(&path) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(&path) else {
            continue;
        };
        for file in files.flatten() {
            let mine = file.file_name().to_str().is_some_and(own);
            if mine && file.file_type().is_ok_and(|t| !t.is_dir()) {
                let _ = std::fs::remove_file(file.path());
            }
        }
        let _ = std::fs::remove_dir(&path);
    }
}

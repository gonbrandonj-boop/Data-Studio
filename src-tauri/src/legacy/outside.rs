//! A file of an old client's archive opened outside the studio, in Windows' own program for its
//! kind (documents only: text, pictures, sounds) or with Open with, through a copy in the studio's temporary folder
//! (`%TEMP%\Data Studio\open\<n>`), never the client's folder. The copy holds the bytes the editors show: the
//! change list's copy when there is one, else data.saf's ([`route::bytes_now`]). When the window has the focus again, a
//! copy whose bytes changed is offered back, once for those bytes; a yes keeps exactly those bytes, read once, as one
//! Replace in the change list ([`import::replace`]), which Undo takes back, and a Cancel changes nothing.
//!
//! Each copy has a note beside its folder (`open\<n>.json`: its client, its file, the bytes the studio wrote or put
//! back), held open while the studio runs. A changed copy is never removed by the studio: one kept at close, or left by a
//! studio that ended without closing, is taken up at the next start and offered again once its client is open. At
//! close only a copy's own file goes, while it holds what the studio wrote, or what it put back while that Replace is
//! still staged, then its folder when nothing else is in it; never through a link.

use std::fs::File;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::file_name::{basename, decode_ansi, fold, name_problem};

use self::keep::{NOT_READ, hold, read_copy};
use super::changes::{ClientChanges, client_seen, refuse, shown};
use super::rebase::staged_copy;
use super::{import, route};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

mod keep;
pub(crate) use keep::clear;

/// How a copy is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    /// Windows' own program for the file's kind, as a double click opens it (`explorer.exe <file>`): documents only.
    Own,
    /// Windows' Open with (`OpenWith.exe <file>`): the user picks the program.
    OpenWith,
}

/// A copy whose bytes changed, offered back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub n: u64,
    pub archive_id: u64,
    /// The file as the tree shows it (`Data\…`).
    pub name: String,
    pub file: PathBuf,
    pub size: u64,
    /// The SHA-256 of the bytes offered: only those are staged.
    pub sha256: String,
}

/// The changed copies: those offered now, and those waiting for their client to be open.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offers {
    pub offers: Vec<Offer>,
    pub waiting: Vec<Waiting>,
}

/// A changed copy whose client is not open now: offered once it is.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    /// The file as the tree showed it (`Data\…`).
    pub name: String,
    pub file: PathBuf,
    /// The client's folder.
    pub client: PathBuf,
}

/// Where a copy's offer stands: none open, asked about bytes of that SHA-256, or being staged.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Offered {
    No,
    Asked([u8; 32]),
    Taking([u8; 32]),
}

/// One copy: made by this studio, or taken up from its note.
struct Copy {
    n: u64,
    file: PathBuf,
    /// The note, held open while this studio runs.
    held: Option<File>,
    /// The client's data.sah: the copy goes back only into that client.
    pack: PathBuf,
    /// The id the client is open as, when it is.
    id: Option<u64>,
    /// The index the client had when `entry` was found (empty for a copy taken up from its note): `entry` numbers its
    /// file in it, else the file is found again by its name.
    seen: String,
    entry: usize,
    path: Vec<u8>,
    shown: String,
    /// The SHA-256 of the entry's bytes the copy was made from, or last staged from it: a Replace of other bytes would
    /// drop what the studio put there since, so it is refused.
    base: [u8; 32],
    /// The SHA-256 of the bytes the studio wrote into the copy, or put back from it: only a copy holding them goes at
    /// close, and only other bytes are offered.
    written: [u8; 32],
    /// The change list's copy (its file's name) the last put-back staged: the copy goes at close only while
    /// that Replace is still staged.
    put: Option<String>,
    /// The bytes the user cancelled: not asked about again until the page's next first look.
    quiet: Option<[u8; 32]>,
    asked: Offered,
}

#[derive(Default)]
struct Copies {
    last: u64,
    made: Vec<Copy>,
}

/// The copies this studio made or took up in its temporary folder (managed beside [`AppState`]).
pub(crate) struct Outside {
    root: PathBuf,
    copies: Mutex<Copies>,
}

/// The kinds Windows' own program opens as documents to read, the only ones the studio asks it for: every
/// other kind, and a name with no kind, opens only with Open with, where the user picks the program. Not `lua` or `fx`:
/// a program installed later can run them; not `xml`: a browser may own it, and runs an XHTML or SVG one's
/// script.
const DOCUMENTS: [&str; 16] = [
    "txt", "ini", "cfg", "log", "bmp", "dds", "gif", "jpg", "jpeg", "png", "tga", "tif", "tiff",
    "wav", "ogg", "mp3",
];

impl Outside {
    /// `open` in the process's temporary folder, under the studio's name.
    pub(crate) fn in_temp() -> Self {
        Self::at(std::env::temp_dir().join(crate::edition::NAME).join("open"))
    }

    pub(crate) fn at(root: PathBuf) -> Self {
        Self {
            root,
            copies: Mutex::new(Copies::default()),
        }
    }

    fn lock(&self) -> CommandResult<MutexGuard<'_, Copies>> {
        self.copies
            .lock()
            .map_err(|_| CommandError::new("internal", "outside copies lock poisoned"))
    }

    fn note_of(&self, n: u64) -> PathBuf {
        self.root.join(format!("{n}.json"))
    }

    /// A new `open\<n>` folder, made now, and its note, held: a number another studio made a folder or holds a note for
    /// is never taken.
    fn new_folder(&self) -> CommandResult<(u64, PathBuf, File)> {
        std::fs::create_dir_all(&self.root).map_err(|e| io(&self.root, e))?;
        let mut copies = self.lock()?;
        loop {
            copies.last += 1;
            let n = copies.last;
            let folder = self.root.join(n.to_string());
            match std::fs::create_dir(&folder) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(io(&folder, e)),
            }
            let note = self.note_of(n);
            match hold(&note, true) {
                Ok(held) => return Ok((n, folder, held)),
                Err(e) => {
                    let _ = std::fs::remove_dir(&folder);
                    // In use: another studio holds the note.
                    if !studio_formats::error::in_use(&e) {
                        return Err(io(&note, e));
                    }
                }
            }
        }
    }
}

fn io(path: &Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", path.display()))
}

/// The name the copy of `path` takes in its folder: its own, refused in words when it would reach outside that folder or
/// Windows does not keep it as one file there.
pub(super) fn disk_name(path: &[u8], shown: &str) -> CommandResult<String> {
    let raw = basename(path);
    let name = decode_ansi(raw);
    let why = if name == "." || name == ".." {
        Some("it names a folder above the copy's folder")
    } else if name.contains(':') {
        Some("it names a drive or a stream")
    } else if name.contains('/') {
        Some("it holds a slash, which makes it a path into other folders")
    } else if name_problem(raw).is_some() {
        // Every device name Windows keeps is in the formats crate's one list.
        Some(
            "Windows does not keep it as a file name (a character it refuses, a device name, or a dot or space at its end)",
        )
    } else {
        let mut parts = Path::new(&name).components();
        (!matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        ))
        .then_some("it is not one plain file name")
    };
    match why {
        Some(why) => Err(refuse(format!(
            "{shown} is not opened outside the studio: {why}. Nothing was opened."
        ))),
        None => Ok(name),
    }
}

/// Whether Windows' own program may open a file named `name`: a document's kind.
fn document(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| DOCUMENTS.iter().any(|d| e.eq_ignore_ascii_case(d)))
}

/// Refuses the temporary folder `root` in or under an open client's folder, or anywhere the studio never writes.
fn refuse_root(state: &AppState, root: &Path) -> CommandResult<()> {
    let clients = super::client_folders(state)?;
    if let Some(client) = clients
        .iter()
        .find(|c| crate::project::depth_below(root, c).is_some())
    {
        return Err(refuse(format!(
            "Windows' temporary folder {} is inside the old client's folder {}: the studio never writes there. Nothing \
             was opened.",
            root.display(),
            client.display()
        )));
    }
    crate::project::refuse_export_into(state, root, "Windows' temporary folder")
}

/// Opens entry `entry` of the old client `id` (its view showed the index `seen`) outside the studio: its bytes as the
/// editors show them are written into a new `open\<n>` folder of `outside`, under the entry's own name, with its note,
/// and `start` opens that copy `how` asked. The copy's path, or the refusal in words, before anything is made or started.
pub(crate) fn open(
    state: &AppState,
    outside: &Outside,
    id: u64,
    seen: &str,
    entry: usize,
    how: How,
    start: &dyn Fn(&Path, How) -> CommandResult<()>,
) -> CommandResult<PathBuf> {
    let archive = client_seen(state, id, seen)?;
    let index = archive.pack.client().index();
    let path = (index.files().get(entry).map(|(path, _)| path.clone()))
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let shown = shown(index, &path);
    let name = disk_name(&path, &shown)?;
    // The guard's one rule, by name alone; the words name no path.
    if crate::guard::key_material(&outside.root.join(&name)).is_some() {
        return Err(refuse(
            "This file is key material, by its name: key material is never copied out of a client. Nothing was opened.",
        ));
    }
    if how == How::Own && !document(&name) {
        return Err(refuse(format!(
            "{shown} is not text, a picture or a sound: the studio opens only those with Windows' own program, since \
             for another kind that program can run the file. Open with… lets you pick the program that reads it. \
             Nothing was opened."
        )));
    }
    refuse_root(state, &outside.root)?;
    let bytes = route::bytes_now(state, id, entry)?;
    let pack = archive.pack.path().to_path_buf();
    drop(archive);
    let (n, folder, held) = outside.new_folder()?;
    let file = folder.join(&name);
    let sha = sha256(&bytes);
    let mut copy = Copy {
        n,
        file: file.clone(),
        held: Some(held),
        pack,
        id: Some(id),
        seen: seen.to_owned(),
        entry,
        path,
        shown,
        base: sha,
        written: sha,
        put: None,
        quiet: None,
        asked: Offered::No,
    };
    let made = (std::fs::write(&file, &bytes).map_err(|e| io(&file, e)))
        .and_then(|()| copy.write_note())
        .and_then(|()| start(&file, how));
    if let Err(e) = made {
        // Made just now and opened by nothing: only what this call wrote goes.
        drop(copy.held.take());
        let _ = std::fs::remove_file(outside.note_of(n));
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&folder);
        return Err(e);
    }
    outside.lock()?.made.push(copy);
    tracing::info!("opened {} outside the studio", file.display());
    Ok(file)
}

/// The changed copies: their bytes differ from those the studio wrote or put back, and the user did not cancel them.
/// One whose client is open is offered once for its bytes (none again while that offer is open); the others wait for
/// their client. `fresh`, the page's first look (a start, a reload): the copies another run left are taken up, and an
/// offer the page lost or the user cancelled is asked about again. A copy that is gone, cannot be read now or is
/// refused as a link ([`read_copy`], S-1) is looked at again next time.
pub(crate) fn offers(state: &AppState, outside: &Outside, fresh: bool) -> CommandResult<Offers> {
    let mut copies = outside.lock()?;
    if fresh {
        outside.adopt(&mut copies);
        for copy in &mut copies.made {
            copy.quiet = None;
            if matches!(copy.asked, Offered::Asked(_)) {
                copy.asked = Offered::No;
            }
        }
    }
    let mut out = Offers::default();
    for copy in copies.made.iter_mut().filter(|c| c.asked == Offered::No) {
        // a copy swapped for a link is never read, so never offered; the log says so.
        let bytes = match read_copy(&outside.root, copy.n, &copy.file) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                tracing::warn!(
                    "the copy {} {NOT_READ}: it is not offered",
                    copy.file.display()
                );
                continue;
            }
            Err(_) => continue,
        };
        let sha = sha256(&bytes);
        if sha == copy.written || copy.quiet == Some(sha) {
            continue;
        }
        let Some(id) = bind(state, copy) else {
            out.waiting.push(Waiting {
                name: copy.shown.clone(),
                file: copy.file.clone(),
                client: copy.pack.parent().unwrap_or(&copy.pack).to_path_buf(),
            });
            continue;
        };
        copy.asked = Offered::Asked(sha);
        out.offers.push(Offer {
            n: copy.n,
            archive_id: id,
            name: copy.shown.clone(),
            file: copy.file.clone(),
            size: bytes.len() as u64,
            sha256: hex::encode(sha),
        });
    }
    Ok(out)
}

/// The id `copy`'s client is open as now: found again by its data.sah when it was closed and opened again, or the
/// studio started again (its file is then found by its name).
fn bind(state: &AppState, copy: &mut Copy) -> Option<u64> {
    if let Some(id) = copy.id
        && state.archive(id).is_ok()
    {
        return Some(id);
    }
    copy.seen.clear();
    let archives = state.archives.read().ok()?;
    copy.id = (archives.iter())
        .find(|(_, a)| crate::project::depth_below(a.pack.path(), &copy.pack) == Some(0))
        .map(|(id, _)| *id);
    copy.id
}

fn copy_mut(copies: &mut Copies, n: u64) -> CommandResult<&mut Copy> {
    (copies.made.iter_mut().find(|c| c.n == n))
        .ok_or_else(|| CommandError::not_found(format!("outside copy {n}")))
}

/// Yes to offer `n` of the bytes of SHA-256 `sha`: those bytes become one Replace of the copy's file in its client's
/// change list. Applied once: a second yes to the same offer is refused. Refused, nothing is staged and the copy is
/// offered again next time.
pub(crate) fn take(
    state: &AppState,
    outside: &Outside,
    n: u64,
    sha: &str,
) -> CommandResult<ClientChanges> {
    let (copy, offered) = {
        let mut copies = outside.lock()?;
        let copy = copy_mut(&mut copies, n)?;
        let (offered, taken) = match (copy.asked, Taken::of(copy)) {
            (Offered::Asked(s), Some(taken)) if hex::encode(s).eq_ignore_ascii_case(sha) => {
                (s, taken)
            }
            _ => {
                return Err(refuse(format!(
                    "This offer of {} was answered already: nothing was staged again.",
                    copy.shown
                )));
            }
        };
        copy.asked = Offered::Taking(offered);
        (taken, offered)
    };
    let staged = copy.stage(state, &outside.root, n, offered);
    let mut copies = outside.lock()?;
    let kept = copy_mut(&mut copies, n)?;
    kept.asked = Offered::No;
    if let Ok((_, base, put)) = &staged {
        (kept.written, kept.base, kept.put) = (offered, *base, Some(put.clone()));
        if let Err(e) = kept.write_note() {
            tracing::warn!("{}", e.message);
        }
    }
    staged.map(|(view, ..)| view)
}

/// What staging a copy needs, taken out of the lock.
struct Taken {
    file: PathBuf,
    id: u64,
    seen: String,
    entry: usize,
    path: Vec<u8>,
    shown: String,
    base: [u8; 32],
}

impl Taken {
    /// `None` when the copy's client is not known to be open.
    fn of(copy: &Copy) -> Option<Self> {
        Some(Self {
            file: copy.file.clone(),
            id: copy.id?,
            seen: copy.seen.clone(),
            entry: copy.entry,
            path: copy.path.clone(),
            shown: copy.shown.clone(),
            base: copy.base,
        })
    }

    fn kept(&self) -> String {
        format!(
            "The copy stays at {}: delete it there if you no longer want it.",
            self.file.display()
        )
    }

    /// Stages the copy's bytes of SHA-256 `offered`, read once, as one Replace of its file, found again by its name when
    /// the client was saved since; the change list, the SHA-256 of the bytes the editors show now, and the change list's
    /// copy of them (its file's name; empty if not found, so the copy never goes at close).
    fn stage(
        &self,
        state: &AppState,
        root: &Path,
        n: u64,
        offered: [u8; 32],
    ) -> CommandResult<(ClientChanges, [u8; 32], String)> {
        let Self {
            file, id, shown, ..
        } = self;
        let archive = state.archive(*id).map_err(|_| {
            refuse(format!(
                "The client {shown} came from is not open now: nothing was staged. {} Open that client again, then \
                 come back to the studio: the copy is offered then.",
                self.kept()
            ))
        })?;
        let now = hex::encode(archive.pack.client().index_sha256());
        let entry = match now.eq_ignore_ascii_case(&self.seen) {
            true => self.entry,
            false => self.find(state, &archive)?,
        };
        let Some(bytes) = read_copy(root, n, file).map_err(|e| io(file, e))? else {
            return Err(refuse(format!(
                "The copy of {shown} at {} {NOT_READ}: nothing was staged. Delete it there if you no longer want it.",
                file.display()
            )));
        };
        if sha256(&bytes) != offered {
            return Err(refuse(format!(
                "The copy of {shown} changed again since it was offered: nothing was staged. It is offered again when \
                 you come back to the studio."
            )));
        }
        if sha256(&route::bytes_now(state, *id, entry)?) != self.base {
            return Err(refuse(format!(
                "{shown} changed in the studio since this copy was made (a save, a Replace or an Undo): staging the \
                 copy would drop that, so nothing was staged. {} Open the file outside again for a copy of what the \
                 studio has now, or Cancel this offer.",
                self.kept()
            )));
        }
        refuse_edited_table(state, &archive, *id, entry, shown)?;
        drop(archive);
        let view = put(root, n, file, &bytes, |held| {
            import::replace(state, *id, &now, entry, held)
        })?;
        let put = match staged_copy(state, *id, entry) {
            Some(copy) => copy.file_name().map(|f| f.to_string_lossy().into_owned()),
            _ => None,
        };
        let now = sha256(&route::bytes_now(state, *id, entry)?);
        Ok((view, now, put.unwrap_or_default()))
    }

    /// The copy's file in the client's index now: among the files the game reads alike (whatever their case), the
    /// one spelled as it was that still holds the bytes the copy was made from, else another that does, the later first.
    fn find(&self, state: &AppState, archive: &OpenArchive) -> CommandResult<usize> {
        let folded = fold(&self.path);
        let alike: Vec<(usize, bool)> = (archive
            .pack
            .client()
            .index()
            .files()
            .iter()
            .enumerate()
            .rev())
        .filter(|(_, (p, _))| fold(p) == folded)
        .map(|(i, (p, _))| (i, *p == self.path))
        .collect();
        let holds =
            |i: usize| route::bytes_now(state, self.id, i).is_ok_and(|b| sha256(&b) == self.base);
        match alike.as_slice() {
            [] => Err(refuse(format!(
                "{} is not in the client any more: nothing was staged. {}",
                self.shown,
                self.kept()
            ))),
            [(one, _)] => Ok(*one),
            many => (many.iter().find(|(i, same)| *same && holds(*i)))
                .or_else(|| many.iter().find(|(i, _)| holds(*i)))
                .map(|(i, _)| *i)
                .ok_or_else(|| {
                    refuse(format!(
                        "{} shares its name with {} files of the client (whatever the case; the game reads the last), \
                         and none holds the bytes this copy was made from: nothing was staged. {} Use Replace… on the \
                         file meant.",
                        self.shown,
                        many.len(),
                        self.kept()
                    ))
                }),
        }
    }
}

/// `bytes`, read once from the copy at `file` and checked, written into a new folder of the studio's that no other
/// program knows (`open\<n>.put<k>`), under the copy's name, for `replace` to copy; that file and folder go afterwards.
fn put<T>(
    root: &Path,
    n: u64,
    file: &Path,
    bytes: &[u8],
    replace: impl FnOnce(&Path) -> CommandResult<T>,
) -> CommandResult<T> {
    let folder = new_dir(root, &format!("{n}.put")).map_err(|e| io(root, e))?;
    let held = folder.join(file.file_name().unwrap_or_default());
    let result =
        (std::fs::write(&held, bytes).map_err(|e| io(&held, e))).and_then(|()| replace(&held));
    if let Err(e) = std::fs::remove_file(&held).and_then(|()| std::fs::remove_dir(&folder))
        && e.kind() != ErrorKind::NotFound
    {
        tracing::warn!("{} was not cleared: {e}", folder.display());
    }
    result
}

/// A new folder of the studio's in `root`, `<stem>1`, `<stem>2`…, made now.
fn new_dir(root: &Path, stem: &str) -> std::io::Result<PathBuf> {
    let mut k = 0u32;
    loop {
        k += 1;
        let dir = root.join(format!("{stem}{k}"));
        match std::fs::create_dir(&dir) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            made => return made.map(|()| dir),
        }
    }
}

/// Refuses an offer over entry `entry` of the client `id` while a table open on it (or read with it, in a pair) has
/// edits not saved: the Replace would leave them with no file to be saved into. A pair that cannot be read refuses too.
fn refuse_edited_table(
    state: &AppState,
    archive: &OpenArchive,
    id: u64,
    entry: usize,
    shown: &str,
) -> CommandResult<()> {
    let tables = state
        .tables
        .lock()
        .map_err(|_| CommandError::new("internal", "table lock poisoned"))?;
    let edited = tables
        .values()
        .filter(|doc| doc.archive_id == id && doc.file.is_none() && doc.session.dirty());
    for doc in edited {
        let edits = |why: &str| {
            refuse(format!(
                "{shown} {why} ({}): nothing was staged, and the edits stay there. Save or close that table, then \
                 come back to the studio: the copy is offered again.",
                doc.title
            ))
        };
        let pair = route::pair_of(&archive.pack, doc.entry, doc.session.code_page).map_err(|e| {
            edits(&format!(
                "may be read with a table that has edits not saved, whose files could not be read ({})",
                e.message
            ))
        })?;
        if doc.entry == entry || pair.is_some_and(|p| p.entries().any(|e| e == entry)) {
            return Err(edits("is open as a table with edits not saved"));
        }
    }
    Ok(())
}

/// No to offer `n` of the bytes of SHA-256 `sha` (Cancel, Escape, the backdrop or ✕): nothing is staged, and nothing
/// changes for the copy. `again`: another question took its place, so it is asked at the next focus; else those bytes
/// are not asked about again until the page's next first look. An offer answered already is left as it is.
pub(crate) fn decline(outside: &Outside, n: u64, sha: &str, again: bool) -> CommandResult<()> {
    let mut copies = outside.lock()?;
    let copy = copy_mut(&mut copies, n)?;
    if let Offered::Asked(s) = copy.asked
        && hex::encode(s).eq_ignore_ascii_case(sha)
    {
        copy.asked = Offered::No;
        if !again {
            copy.quiet = Some(s);
        }
    }
    Ok(())
}

/// Starts Windows' program for `file`: its own for the file's kind (Explorer opens it as a double click does), or Open
/// with. Never in a test.
pub(crate) fn start(file: &Path, how: How) -> CommandResult<()> {
    if cfg!(test) {
        return Err(CommandError::new(
            "internal",
            "a test never starts a program",
        ));
    }
    let windows =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let program = match how {
        How::Own if !cfg!(windows) => PathBuf::from("xdg-open"),
        // xdg-open would start the kind's own program, unasked: only [`DOCUMENTS`] may be opened so.
        How::OpenWith if !cfg!(windows) => {
            return Err(CommandError::new(
                "unsupported",
                "choosing a program to open a file with needs Windows: export the file and open it from your file manager",
            ));
        }
        How::Own => windows.join("explorer.exe"),
        How::OpenWith => windows.join("System32").join("OpenWith.exe"),
    };
    let mut command = std::process::Command::new(&program);
    quoted(&mut command, file);
    command
        .spawn()
        .map(drop)
        .map_err(|e| CommandError::new("io", format!("{} did not start: {e}", program.display())))
}

/// `file` in quotes, as written, with Windows' backslashes (a TEMP spelled with `/`): Explorer splits a path
/// without quotes at a comma.
#[cfg(windows)]
fn quoted(command: &mut std::process::Command, file: &Path) {
    use std::os::windows::process::CommandExt as _;
    command.raw_arg(format!(
        "\"{}\"",
        file.display().to_string().replace('/', "\\")
    ));
}

#[cfg(not(windows))]
fn quoted(command: &mut std::process::Command, file: &Path) {
    command.arg(file);
}

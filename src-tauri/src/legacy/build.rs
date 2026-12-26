//! Rebuild, Build from a folder and New client, without a project:
//! each writes a new `data.sah` and `data.saf` ([`studio_formats::sah::build`]) into a folder the user picks. That
//! folder holds no pair and never lies in a client's folder or in the folder a build reads. A rebuild reads the open
//! client through the index its tab shows, and changes nothing of it. While a build writes it holds the folder's lock
//! and the token of its `.part` files is recorded in the local profile until it ends. The folders a
//! build checks are held from their checks to its end, and it reads and writes only in them as checked.

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use studio_formats::FormatError;
use studio_formats::archive::folder::list_folder_or_cancel;
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::file_name::{basename, decode_ansi};
use studio_formats::sah::build::{self, Step, Written};
use studio_formats::sah::{Sah, name_text};

pub(crate) use super::build_pin::Pinned;
use super::build_pin::{as_chosen, elsewhere, inside, pinned, read_inside};
use super::build_record::{clear_stopped, look_alikes};
pub(crate) use super::build_record::{note, record, records_of};
use super::hold::Running;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// What the refusals call the chosen folder.
const WHAT: &str = "The folder for the new client";
/// No Episode 4 or 5 game was seen reading a data.saf past 4 GiB.
const FOUR_GIB: u64 = 1 << 32;
/// What a build from a folder is called: by no path, so the log never names a folder that may hold keys.
pub(crate) const FOLDER_LABEL: &str = "Build a client from a folder";
/// How many names the end of a build shows of a kind.
const NAMES_SHOWN: usize = 5;
/// What the refusals call the folder a build reads.
const FROM: &str = "The folder built from";
/// Where the new pair's files come from.
pub(crate) enum Source {
    /// The open client's entries, in its index's order, and its claim: no save of it runs meanwhile.
    Client {
        opened: Arc<OpenArchive>,
        _running: Running,
    },
    /// The files of the folder `from`, in the new index's order, by their paths below it; none may be one of `keys`, the
    /// key material the studio knows.
    Folder { from: Pinned, files: Vec<PathBuf> },
    /// None: a new empty client.
    Empty,
}

/// A build ready to start.
pub(crate) struct Plan {
    /// The new `data.sah`, laid out.
    pub index: Sah,
    /// The folder the pair goes into.
    pub out: Pinned,
    pub source: Source,
    /// What the job is called.
    pub label: String,
    /// The first files of the folder the new client leaves out (a name the game cannot ask for, a link, a second
    /// name that differs only in letter case), and how many there are.
    pub left_out: Vec<String>,
    pub left_out_count: usize,
    /// Where builds record the token of their `.part` files ([`records_of`]).
    pub records: PathBuf,
}

/// What a build that ended did.
pub(crate) struct Ran {
    pub written: Written,
    /// Why other studios may not have seen the build's folder held, in words.
    pub unnoted: Option<String>,
    /// The names of the `.part` files of a stopped build of the studio's that were removed first.
    pub cleared: Vec<String>,
    /// The other files named like a build's `.part` files, left as they are.
    pub kept: Vec<String>,
}

pub(super) fn refuse(why: String) -> CommandError {
    CommandError::new("invalid_input", why)
}

/// Whether the client is built in EP8's layout, for the target `episode` (4, 5, 6 or 8; others are refused).
fn ep8_of(episode: u8) -> CommandResult<bool> {
    match episode {
        4..=6 => Ok(false),
        8 => Ok(true),
        _ => Err(refuse(format!(
            "Episode {episode} is not one the studio builds: choose EP4, EP5, EP6 or EP8"
        ))),
    }
}

/// The bytes the new `data.saf` of `index` holds.
fn saf_bytes(index: &Sah) -> u64 {
    index.files().iter().map(|(_, f)| u64::from(f.size)).sum()
}

/// `path` made absolute.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(super) fn io(path: &Path, source: std::io::Error) -> CommandError {
    CommandError::from(FormatError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Whether `path`, as chosen or as Windows finally opens it (through a junction, a subst drive or an 8.3
/// short name; a path not there yet, as its nearest folder that is), is or lies in key material
/// ([`crate::guard::key_material`]).
pub(crate) fn is_key_material(path: &Path) -> bool {
    key_material_resolved(path, |p| {
        p.ancestors().find_map(|a| std::fs::canonicalize(a).ok())
    })
}

/// [`is_key_material`] with `resolve` giving the path Windows finally opens. Every part of `path` is
/// checked by its name first, so a path that is key material by its name is never opened, not even to resolve it.
pub(super) fn key_material_resolved(
    path: &Path,
    resolve: impl Fn(&Path) -> Option<PathBuf>,
) -> bool {
    crate::guard::key_material(path).is_some()
        || resolve(path).is_some_and(|real| crate::guard::key_material(&real).is_some())
}

/// `out` as Windows finally opens it (through a junction, a subst drive, an 8.3 name, in any letter
/// case), as records name it; refused when Windows cannot give it.
pub(super) fn real_of(out: &Path) -> CommandResult<PathBuf> {
    std::fs::canonicalize(out).map_err(|e| io(out, e))
}

/// The file name of `path`.
pub(super) fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `out`'s lock, waited for as a save waits; refused, naming what holds the folder (or one
/// above or below it), while another job of this studio or of another one writes there.
fn locked(out: &Pinned) -> CommandResult<FolderLock> {
    FolderLock::take_waiting(&out.real, "a build")?.map_err(|by| {
        refuse(format!(
            "{WHAT} {} is being written by {by}: wait until that ends, or choose another folder. Nothing was written.",
            out.chosen.display()
        ))
    })
}

/// The words for a folder for the new client that is or lies in key material: they name no path.
fn into_key_material() -> CommandError {
    refuse(format!(
        "{WHAT} is, or lies in, a folder holding key material: the studio never writes there. Nothing was written."
    ))
}

/// The output folder `out`, made absolute and held ([`Pinned`]), refused when it is not a folder, when the studio never
/// writes there (an open client's folder, an install, a folder the whole client was extracted
/// into), when it holds a pair, or when it lies in another client's folder.
fn checked_out(state: &AppState, out: &Path) -> CommandResult<Pinned> {
    let out = absolute(out);
    if is_key_material(&out) {
        return Err(into_key_material());
    }
    if !out.is_dir() {
        return Err(refuse(format!("{WHAT} {} is not a folder", out.display())));
    }
    // A junction or a subst drive is read through: the folder as Windows finally opens it is checked too, and held;
    // the studio's own refusals run on that folder, once held.
    let pin = pinned(out, WHAT, into_key_material)?;
    crate::project::refuse_export_into(state, &pin.chosen, WHAT)?;
    pin.still(WHAT)?;
    let (out, real) = (&pin.chosen, &pin.real);
    build::refuse_pair_in(out)?;
    if let Some(client) = [out, real]
        .iter()
        .filter_map(|dir| dir.parent())
        .find_map(super::client_at_or_above)
    {
        return Err(refuse(format!(
            "{WHAT} {} is in the old client's folder {}: the studio never writes into a client. Choose a folder \
             outside it.",
            out.display(),
            client.display()
        )));
    }
    drop(locked(&pin)?);
    Ok(pin)
}

/// The open client `id` rebuilt into `out`: every entry of its index, the earlier copy of a path held twice
/// too, packed with no free space; the client is only read.
pub(crate) fn rebuild(state: &AppState, id: u64, out: &Path) -> CommandResult<Plan> {
    // Refused while the client is saved, before anything is read or written; never queued.
    let running = super::hold::running(state, id, super::hold::REBUILT).map_err(|other| {
        refuse(format!(
            "This client is being {other} right now. Nothing was written: rebuild it when that is done."
        ))
    })?;
    let opened = state.archive(id)?;
    let client = opened.pack.client();
    if client.is_folder() {
        return Err(refuse(
            "An extracted folder has no data.sah and data.saf to rebuild: a client is made from it with Build a \
             client from a folder…, which asks for its episode. Nothing was written."
                .to_owned(),
        ));
    }
    let index = build::rebuilt(client.index())?;
    let end = saf_bytes(&index);
    // A version-0 client goes past 4 GiB only as its own data.saf already does (EP6's).
    if index.version == 0 && end > FOUR_GIB && client.saf_len() <= FOUR_GIB {
        return Err(refuse(format!(
            "Rebuilt, this client's data.saf would be {end} bytes, past 4 GiB, while its own is not: its files share \
             bytes there. A version-0 client may be Episode 4's or 5's, whose game was never seen reading past 4 GiB. \
             Nothing was written."
        )));
    }
    // The client's own folder is an open client's, refused with the rest.
    let out = checked_out(state, out)?;
    Ok(Plan {
        index,
        out,
        label: format!("Rebuild {}", super::places::client_name(opened.pack.path())),
        source: Source::Client {
            opened,
            _running: running,
        },
        left_out: Vec::new(),
        left_out_count: 0,
        records: records_of(state)?,
    })
}

/// The checks of a build from `input` into `out` for `episode` that need no listing, made before its job starts: `input`
/// is no key material as chosen or as opened ([`is_key_material`]) and a folder, `out` is a folder outside it and
/// outside any client ([`checked_out`]). Both held ([`Pinned`]), and EP8's layout or not.
pub(crate) fn folder_checked(
    state: &AppState,
    input: &Path,
    episode: u8,
    out: &Path,
) -> CommandResult<(Pinned, Pinned, bool)> {
    let ep8 = ep8_of(episode)?;
    let input = absolute(input);
    if is_key_material(&input) {
        return Err(holds_key_material());
    }
    // Both folders are checked for key material before any words name either.
    if is_key_material(&absolute(out)) {
        return Err(into_key_material());
    }
    if !input.is_dir() {
        return Err(refuse(format!(
            "{} is not a folder: choose the extracted Data folder to build from",
            input.display()
        )));
    }
    let inside_input = |out: &Path, input: &Path| {
        crate::project::depth_below(out, input).map(|_| {
            refuse(format!(
                "{WHAT} {} is inside the folder it builds from, {}: a client is never built into its own files. \
                 Choose a folder outside it.",
                out.display(),
                input.display()
            ))
        })
    };
    if let Some(refused) = inside_input(&absolute(out), &input) {
        return Err(refused);
    }
    let from = pinned(input, FROM, holds_key_material)?;
    let out = checked_out(state, out)?;
    // X4 as Windows resolves both folders too.
    if crate::project::depth_below(&out.real, &from.real).is_some() {
        return Err(
            inside_input(&out.chosen, &from.chosen).unwrap_or_else(|| elsewhere(WHAT, &out.chosen))
        );
    }
    Ok((from, out, ep8))
}

/// The words for a folder that holds key material; they name no path, not even the folder chosen.
fn holds_key_material() -> CommandError {
    refuse(
        "The folder chosen is, holds, or lies in a folder holding key material (a key file): the studio never opens a key, so it builds nothing from it. Nothing was \
         read or written."
            .to_owned(),
    )
}

/// `name` with its first ASCII letter in the other case; `None` when it has none.
fn other_case(name: &OsString) -> Option<String> {
    let name = name.to_str()?;
    let at = name.find(|c: char| c.is_ascii_alphabetic())?;
    let flipped = name[at..=at].chars().map(|c| match c.is_ascii_lowercase() {
        true => c.to_ascii_uppercase(),
        false => c.to_ascii_lowercase(),
    });
    Some(format!(
        "{}{}{}",
        &name[..at],
        flipped.collect::<String>(),
        &name[at + 1..]
    ))
}

/// Whether `folder`, which holds `names`, tells apart names that differ only in letter case (Windows'
/// case-sensitive folder setting): two such names are there, or one is not found by its other spelling.
fn tells_case_apart(folder: &Path, names: &[OsString]) -> CommandResult<bool> {
    let mut folded = HashSet::new();
    if !names
        .iter()
        .all(|n| folded.insert(n.to_string_lossy().to_ascii_uppercase()))
    {
        return Ok(true);
    }
    // Windows' spelling drops a name's last dots and spaces, so such a name is not looked up.
    let Some(other) = names
        .iter()
        .filter(|n| !n.to_string_lossy().ends_with(['.', ' ']))
        .find_map(other_case)
    else {
        return Ok(false);
    };
    if !cfg!(windows) {
        // Every folder tells case apart here; the game reads its files by any case all the same.
        return Ok(false);
    }
    let path = folder.join(other);
    match path.symlink_metadata() {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        Err(e) => Err(io(&path, e)),
    }
}

/// Walks every folder below `input`, never through a link and never opening a file: refuses key material anywhere
/// ([`crate::guard::key_material`], by the name alone), a folder that tells letter case apart ([`tells_case_apart`])
/// and a file of 4 GiB or more (no old client holds one). The whole tree is walked for key material before
/// any other refusal, which names a path, is given. `false` when `cancel` stopped it.
fn screened(input: &Path, cancel: &AtomicBool) -> CommandResult<bool> {
    let mut folders = vec![input.to_path_buf()];
    let mut walked = Vec::new();
    // The first problem met that names a path, told only once no key material is found.
    let mut problem = None;
    while let Some(folder) = folders.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) => {
                problem.get_or_insert(io(&folder, e));
                continue;
            }
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    problem.get_or_insert(io(&folder, e));
                    continue;
                }
            };
            let path = entry.path();
            if crate::guard::key_material(&path).is_some() {
                return Err(holds_key_material());
            }
            names.push(entry.file_name());
            if let Err(e) = sized(&entry, &mut folders) {
                problem.get_or_insert(e);
            }
        }
        walked.push((folder, names));
    }
    if let Some(problem) = problem {
        return Err(problem);
    }
    for (folder, names) in &walked {
        if tells_case_apart(folder, names)? {
            if !cfg!(windows) {
                return Err(refuse(format!(
                    "{} holds names that differ only in letter case, and the game does not tell them apart: the studio \
                     cannot know which it would read, so it builds nothing from it. Keep one of each. Nothing was \
                     written.",
                    folder.display()
                )));
            }
            return Err(refuse(format!(
                "{} tells apart names that differ only in letter case (its case-sensitive setting is on), and the \
                 game does not: the studio cannot read it as the game would, so it builds nothing from it. Turn the \
                 setting off, or copy the files into an ordinary folder. Nothing was written.",
                folder.display()
            )));
        }
    }
    Ok(true)
}

/// [`screened`]'s step for `entry` of a folder, read from the folder's listing: a folder goes onto `folders`, a file
/// of 4 GiB or more is refused.
fn sized(entry: &std::fs::DirEntry, folders: &mut Vec<PathBuf>) -> CommandResult<()> {
    let path = entry.path();
    let kind = entry.file_type().map_err(|e| io(&path, e))?;
    if kind.is_dir() {
        folders.push(path);
    } else if kind.is_file() {
        let len = entry.metadata().map_err(|e| io(&path, e))?.len();
        if len > u64::from(u32::MAX) {
            return Err(refuse(format!(
                "{} is {len} bytes: an old client holds no file of 4 GiB or more, so no client is built from this \
                 folder. Nothing was written.",
                path.display()
            )));
        }
    }
    Ok(())
}

/// A new client of every file below the folder `input`, for the target `episode` (EP4 to EP6's layout, or EP8's),
/// into `out` ([`folder_checked`]). The folder is screened first ([`screened`]), then listed as an extracted folder is; a
/// folder holding a client's own `data.sah` or `data.saf` is not built from, nor an Episode 4 or 5 client past 4 GiB
/// nor twins the game would read as one file ([`build::of_files`]). `None` when `cancel` stopped it.
pub(crate) fn from_folder(
    state: &AppState,
    input: &Path,
    episode: u8,
    out: &Path,
    cancel: &AtomicBool,
) -> CommandResult<Option<Plan>> {
    let (from, out, ep8) = folder_checked(state, input, episode, out)?;
    if !screened(&from.real, cancel).map_err(|e| as_chosen(e, &from))? {
        return Ok(None);
    }
    // shortcut: a folder holding no file is not kept (it holds no data, and the game reads files); keep empty folders
    // if a client is ever shown to need one.
    let listing =
        list_folder_or_cancel(&from.real, cancel).map_err(|e| as_chosen(e.into(), &from))?;
    let Some(listing) = listing else {
        return Ok(None);
    };
    if let Some(pair) = listing.files.iter().find(|f| {
        matches!(
            basename(&f.name.to_ascii_lowercase()),
            b"data.sah" | b"data.saf"
        )
    }) {
        return Err(refuse(format!(
            "{} holds an old client's {}: a client is built from its extracted Data folder, and a client itself is \
             rebuilt with Rebuild…",
            from.chosen.display(),
            decode_ansi(&pair.name)
        )));
    }
    let files: Vec<(Vec<u8>, u64)> = listing
        .files
        .iter()
        .map(|f| (f.name.clone(), f.size))
        .collect();
    let index = build::of_files(&files, ep8)?;
    let end = saf_bytes(&index);
    if matches!(episode, 4 | 5) && end > FOUR_GIB {
        return Err(refuse(format!(
            "These files make a data.saf of {end} bytes, past 4 GiB: Episode {episode}'s game was never seen reading \
             past 4 GiB, so no client is built. Nothing was written."
        )));
    }
    // The index names EP8's files with its root first (`data\`): the folder holds them below it.
    let root = name_text(&index.root.name).len();
    let skip = if root == 0 { 0 } else { root + 1 };
    let files = index
        .files()
        .iter()
        .map(|(name, _)| {
            name[skip..]
                .split(|&b| b == b'\\')
                .fold(PathBuf::new(), |path, part| path.join(decode_ansi(part)))
        })
        .collect();
    Ok(Some(Plan {
        index,
        out,
        source: Source::Folder { from, files },
        label: FOLDER_LABEL.to_owned(),
        left_out: listing.left_out_names,
        left_out_count: listing.left_out,
        records: records_of(state)?,
    }))
}

/// A new empty client in `out`, for the target `episode`: EP4 to EP6's layout, or EP8's.
pub(crate) fn new_client(state: &AppState, episode: u8, out: &Path) -> CommandResult<Plan> {
    Ok(Plan {
        index: build::empty(ep8_of(episode)?),
        out: checked_out(state, out)?,
        source: Source::Empty,
        label: "New empty client".to_owned(),
        left_out: Vec::new(),
        left_out_count: 0,
        records: records_of(state)?,
    })
}

/// `e` with `words` after its own.
pub(super) fn told(e: CommandError, words: String) -> CommandError {
    CommandError {
        message: e.message + words.as_str(),
        ..e
    }
}

/// What a build removed and kept before it wrote, in words.
pub(super) fn cleared_words(cleared: &[String], kept: &[String]) -> String {
    let mut words = String::new();
    if !cleared.is_empty() {
        words += &format!(
            "; {} .part files a stopped build had left there were removed first: {}",
            cleared.len(),
            shown(cleared)
        );
    }
    if !kept.is_empty() {
        words += &format!(
            "; {} other files there named like a build's .part files were left as they are: {}",
            kept.len(),
            shown(kept)
        );
    }
    words
}

/// The first of `names`, with a mark when there are more.
fn shown(names: &[String]) -> String {
    let more = if names.len() > NAMES_SHOWN {
        " …"
    } else {
        ""
    };
    format!("{}{more}", names[..names.len().min(NAMES_SHOWN)].join(", "))
}

/// Writes `plan`'s pair and reads it back ([`build::write_pair`]), each file a piece at a time, holding the folder's
/// lock; first removes the `.part` files of a stopped build of the studio's there ([`clear_stopped`]). `cancel` stops
/// it between files, leaving the folder as it was. Refused first when a folder chosen leads elsewhere now than
/// when it was checked ([`Pinned::still`]); it reads and writes only through the folders held.
pub(crate) fn run(
    plan: &Plan,
    cancel: &AtomicBool,
    progress: impl FnMut(Step, usize, usize),
) -> CommandResult<Ran> {
    plan.out.still(WHAT)?;
    if let Source::Folder { from, .. } = &plan.source {
        from.still(FROM)?;
    }
    let out = plan.out.real.as_path();
    let lock = locked(&plan.out)?;
    let unnoted = lock.unnoted().map(str::to_owned);
    if let Some(why) = &unnoted {
        tracing::warn!("{}: {why}", plan.label);
    }
    // The words name the folder as it was chosen, never as Windows resolved it.
    let cleared = clear_stopped(&plan.records, out).map_err(|e| as_chosen(e, &plan.out))?;
    let kept = look_alikes(out);
    let tell = |e| {
        told(
            as_chosen(e, &plan.out),
            cleared_words(&cleared, &kept) + unnoted_words(unnoted.as_deref()).as_str(),
        )
    };
    let (token, record) = record(&plan.records, out).map_err(tell)?;
    let written = write(plan, &token, &record, cancel, progress);
    if let Err(e) = std::fs::remove_file(&record) {
        // Harmless: its `.part` files are gone, and the next build into the folder removes it.
        tracing::warn!("the record of build {token} was not removed: {e}");
    }
    let written = written.map_err(tell)?;
    Ok(Ran {
        written,
        unnoted,
        cleared,
        kept,
    })
}

/// The words for a hold other studios may not have seen.
fn unnoted_words(why: Option<&str>) -> String {
    why.map(|why| format!("; {why}")).unwrap_or_default()
}

/// [`build::write_pair_noting`] of `plan` with `token`, each file given a piece at a time, each `.part` file noted in
/// `record` as it is made ([`note`]).
fn write(
    plan: &Plan,
    token: &str,
    record: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(Step, usize, usize),
) -> CommandResult<Written> {
    let (index, out) = (&plan.index, plan.out.real.as_path());
    let made = |part: &Path, file: &std::fs::File| {
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |source| FormatError::Io { path, source }
        };
        // Never trusted to lie where the folder was checked; checked as made.
        if !inside(out, part, file).map_err(io(part))? {
            return Err(FormatError::Invalid(format!(
                "{} was not made in {} as it was checked, so nothing was kept",
                name_of(part),
                plan.out.chosen.display()
            )));
        }
        note(record, part, file).map_err(io(record))
    };
    let written = match &plan.source {
        // Through the handle the open client holds, never by its path again: a link pointed elsewhere since it
        // opened cannot give another client's bytes. Each file is read whole, as the client gives it, then written a
        // piece at a time.
        Source::Client { opened, .. } => build::write_pair_noting(
            index,
            out,
            token,
            |i, sink| {
                opened
                    .pack
                    .read_entry(i)?
                    .chunks(build::PIECE)
                    .try_for_each(sink)
            },
            made,
            cancel,
            progress,
        ),
        Source::Folder { from, files } => build::write_pair_noting(
            index,
            out,
            token,
            |i, sink| read_inside(from, &files[i], sink),
            made,
            cancel,
            progress,
        ),
        Source::Empty => build::write_pair_noting(
            index,
            out,
            token,
            |_, _| {
                Err(FormatError::Invalid(
                    "an empty client has no file".to_owned(),
                ))
            },
            made,
            cancel,
            progress,
        ),
    }?;
    Ok(written)
}

/// What a build that ended did, in words.
pub(crate) fn message(plan: &Plan, ran: &Ran) -> String {
    let (written, cleared) = (&ran.written, cleared_words(&ran.cleared, &ran.kept));
    let cleared = cleared + unnoted_words(ran.unnoted.as_deref()).as_str();
    if written.cancelled {
        return format!(
            "Cancelled: nothing was kept in {}{cleared}",
            plan.out.chosen.display()
        );
    }
    let left_out = match plan.left_out_count {
        0 => String::new(),
        n => format!(
            "; {n} left out (a name the game cannot read, a link, a name another file has in other letter case, or a \
             studio temporary file): {}{}",
            plan.left_out.join(", "),
            if n > plan.left_out.len() { " …" } else { "" }
        ),
    };
    let files = plan.index.files();
    let twins: Vec<String> = (plan.index.twins().into_iter())
        .map(|(lost, read)| super::changes::twin_words(&plan.index, &files[lost].0, &files[read].0))
        .collect();
    let twins = match twins.is_empty() {
        true => String::new(),
        false => format!(". Warning: {}", twins.join(". ")),
    };
    format!(
        "{} files ({:.1} MiB) written into {}, data.sah and data.saf, and read back whole{left_out}{cleared}{twins}",
        written.files,
        written.bytes as f64 / 1_048_576.0,
        plan.out.chosen.display()
    )
}

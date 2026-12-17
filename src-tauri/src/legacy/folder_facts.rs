//! What an extracted folder's place keeps that the folder's files do not show.
//!
//! The episode its files are of. The folder's index takes it as its version, so every reader, writer and Check goes by
//! it as by a data.sah's (1: Episode 8's form). It comes from the client the studio extracted the folder from; else from
//! the files, only where they prove it (one of Episode 8's own tables); else from the user, asked once. Never guessed.
//!
//! The listing Make patch counts the folder's saved changes from, as a client's patch counts from its index before its
//! saves: every file's path, size and SHA-256, taken as the studio extracted the folder, else when it first opened here.
//! It is kept as an index whose offsets stand for the files' bytes ([`prints`]), so a patch compares it as it compares
//! two indexes of a client.

use std::path::Path;

use serde::{Deserialize, Serialize};
use studio_formats::archive::ClientArchive;
use studio_formats::archive::extract::write_atomically;
use studio_formats::archive::folder::{FolderListing, list_folder};
use studio_formats::crypto::sha256;
use studio_formats::file_name::{basename, decode_ansi};
use studio_formats::sah::{Folder, Sah};
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::tables::text::CodePage;

use super::places;
use crate::commands::archive;
use crate::error::{CommandError, CommandResult};

/// The facts, in the place's work folder.
const FILE: &str = "folder.json";
/// The listing a patch counts from ([`prints`]).
const BASE: &str = "folder-base.sah";
/// Every stand-in offset is below this, as a folder's path offsets are, so adding a size never overflows.
const OFFSETS: u64 = 1 << 62;
/// The code of the refusal that asks the user for the episode.
pub(crate) const EPISODE_NEEDED: &str = "episode_needed";
/// The question, in plain words.
const ASK: &str = "These files do not show which episode's client they were extracted from, and Episode 8 keeps its \
                   files in another form than Episodes 4, 5 and 6. Choose the episode once: it is kept for this folder.";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Facts {
    /// Whether the files are Episode 8's; `None`: not known yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode8: Option<bool>,
    /// Where that comes from, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode_from: Option<String>,
    /// What the listing a patch counts from is, in words; `None`: none is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The SHA-256 of that listing's file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_sha256: Option<String>,
}

/// The facts kept in the place `work`; none when it keeps none or they do not read.
pub(crate) fn read(work: &Path) -> Facts {
    let Ok(bytes) = std::fs::read(work.join(FILE)) else {
        return Facts::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        tracing::warn!("an extracted folder's facts do not read ({e}): they are taken again");
        Facts::default()
    })
}

/// Keeps `facts` in the place `work`, whole or not at all.
pub(crate) fn write(work: &Path, facts: &Facts) -> CommandResult<()> {
    let json = serde_json::to_vec_pretty(facts)
        .map_err(|e| CommandError::new("internal", format!("the folder's facts: {e}")))?;
    std::fs::create_dir_all(work).map_err(|e| CommandError::new("io", e.to_string()))?;
    write_atomically(&work.join(FILE), &json)?;
    Ok(())
}

/// The first of `names` (relative to the client's data folder) that proves the files Episode 8's: one of its own tables
/// where the client reads it, `BinarySData\DBItemData.SData`, …,
/// which no client of Episodes 4 to 6 has. A copy in any other folder proves nothing.
pub(crate) fn episode8_table<'a>(names: impl IntoIterator<Item = &'a [u8]>) -> Option<String> {
    names
        .into_iter()
        .find(|name| {
            name.len() > BINARY_SDATA.len()
                && name[..BINARY_SDATA.len()].eq_ignore_ascii_case(BINARY_SDATA)
                && !name[BINARY_SDATA.len()..].contains(&b'\\')
                && Ep8Format::of_name(&decode_ansi(basename(name)), CodePage::default())
                    .is_some_and(|(table, _)| table.data.starts_with("DB"))
        })
        .map(decode_ansi)
}

/// The folder the client reads its tables from, in its data folder.
const BINARY_SDATA: &[u8] = b"BinarySData\\";

/// Whether the folder listed as `listing`, whose place keeps `facts`, is Episode 8's: as kept, as its files prove, or
/// as the user's `answer` says, which `facts` then keeps. Refused with the question when none tells.
pub(crate) fn episode(
    facts: &mut Facts,
    listing: &FolderListing,
    answer: Option<bool>,
) -> CommandResult<bool> {
    if let Some(known) = facts.episode8 {
        return Ok(known);
    }
    let names = listing.files.iter().map(|f| f.name.as_slice());
    let (episode8, from) = match (episode8_table(names), answer) {
        (Some(table), _) => (
            true,
            format!("its files: {table} is one of Episode 8's own tables"),
        ),
        (None, Some(answer)) => (answer, "your answer when it first opened".to_owned()),
        (None, None) => return Err(CommandError::new(EPISODE_NEEDED, ASK)),
    };
    facts.episode8 = Some(episode8);
    facts.episode_from = Some(from);
    Ok(episode8)
}

/// The offset that stands for a file whose SHA-256 is `digest`.
fn print_of(digest: &[u8; 32]) -> u64 {
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(first) & (OFFSETS - 1)
}

/// Puts `prints` as the offsets of `folder`'s files, in the order [`Sah::files`] lists them.
fn put(folder: &mut Folder, prints: &mut impl Iterator<Item = u64>) {
    for file in &mut folder.files {
        file.offset = prints.next().unwrap_or_default();
    }
    for inner in &mut folder.folders {
        put(inner, prints);
    }
}

/// The index of the extracted folder `pack` with each file's offset standing for its bytes (the first bytes of its
/// SHA-256), each file read on a few threads: two such indexes differ where a file's bytes or size do. Refused when a
/// file does not read as listed.
pub(crate) fn prints(pack: &ClientArchive) -> CommandResult<Sah> {
    let client = pack.client();
    let mut index = client.index().clone();
    let entries: Vec<usize> = (0..index.files().len()).collect();
    let read = crate::file_io::in_parallel(&entries, |&i| {
        Some((pack.read_entry(i).map(|bytes| sha256(&bytes))).map_err(|e| e.to_string()))
    });
    let mut prints = Vec::with_capacity(read.len());
    for digest in read {
        let digest = digest.ok_or_else(|| CommandError::new("io", "a file was not read"))?;
        prints.push(print_of(&digest.map_err(|e| CommandError::new("io", e))?));
    }
    put(&mut index.root, &mut prints.into_iter());
    index.version = 0;
    index.keyed = None;
    index.protection = None;
    Ok(index)
}

/// Takes the listing of the folder `pack` that a patch counts from into the place `work`, `what` in words; `facts` name
/// it once its file is written (they are written by the caller).
pub(crate) fn take_base(
    work: &Path,
    facts: &mut Facts,
    pack: &ClientArchive,
    what: String,
) -> CommandResult<()> {
    let bytes = prints(pack)?.to_bytes()?;
    std::fs::create_dir_all(work).map_err(|e| CommandError::new("io", e.to_string()))?;
    write_atomically(&work.join(BASE), &bytes)?;
    facts.base = Some(what);
    facts.base_sha256 = Some(hex::encode(sha256(&bytes)));
    Ok(())
}

/// The listing kept in the place `work` that a patch counts from, with its words; `None` when none is kept, or the file
/// is not the one the facts name.
pub(crate) fn base(work: &Path) -> Option<(Sah, String)> {
    let facts = read(work);
    let (what, sha) = (facts.base?, facts.base_sha256?);
    let bytes = std::fs::read(work.join(BASE)).ok()?;
    if hex::encode(sha256(&bytes)) != sha {
        tracing::warn!("an extracted folder's listing for patches is not the one its facts name");
        return None;
    }
    Some((Sah::parse(&bytes).ok()?, what))
}

/// What an extraction into the new folder `data` keeps in that folder's place in `profile`: the episode of the
/// client it was extracted from, `client` (`episode8`), and the files as written, which a patch counts from. Words for
/// the extraction's message when they were not kept.
pub(crate) fn extracted_into(
    profile: Option<&Path>,
    data: &Path,
    episode8: bool,
    client: &str,
    at: &str,
) -> String {
    let keep = || -> CommandResult<()> {
        let profile = places::profile_of(profile)?;
        let work = places::folder(profile, &places::id_of(&archive::canonical(data)));
        let mut facts = Facts {
            episode8: Some(episode8),
            episode_from: Some(format!("the client it was extracted from, {client}")),
            ..Facts::default()
        };
        let listing = list_folder(data)?;
        let pack = ClientArchive::from_extracted(data, &listing, u32::from(episode8))?;
        let what = format!("the files as the studio extracted them, {at}");
        take_base(&work, &mut facts, &pack, what)?;
        write(&work, &facts)
    };
    match keep() {
        Ok(()) => String::new(),
        Err(e) => {
            tracing::warn!(
                "an extraction's episode and files were not kept: {}",
                e.message
            );
            format!(
                "; the client's episode and the files as extracted were not kept for the folder ({}): it asks for its \
                 episode when it opens, and Make patch counts its changes from then",
                e.message
            )
        }
    }
}

//! The SData tool: one `.SData` file encrypted or decrypted into a new file beside
//! it, `<name>.encrypted.SData` or `<name>.decrypted.SData`. The file itself is never changed, no file is written over,
//! nothing is written into an old client's folder, and a file already in the state asked for is refused. Both
//! envelopes: the legacy one and Episode 8's for its four `DB*` tables, chosen by the file's name
//! (`sdata::file::own_envelope`).

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::sdata::envelope::{self, HEADER};
use studio_formats::sdata::file;

use crate::error::{CommandError, CommandResult};
use crate::legacy::build_record::file_id;
use crate::state::AppState;

/// The most the tool reads. The studio's own limit, not a client's: the tool holds the file, its other form and, to
/// say what would not come back, that form sealed again, all in memory at once. The game's legacy reader takes 16 MiB
/// (`envelope::MAX_FILE`), which the legacy envelope itself refuses past in both directions; Episode 8's reader of
/// its own tables has no bound, so one of those is limited by this alone.
const MOST_HELD: u64 = 256 * 1024 * 1024;
/// What the refusals call the file the tool would write.
const WHAT: &str = "The new file";
const NOTHING: &str = "Nothing was written.";

/// What the tool does to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Way {
    Encrypt,
    Decrypt,
}

/// The new file, and what encrypting it again would not give back of the file it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    pub path: PathBuf,
    pub note: Option<String>,
}

/// Encrypts or decrypts the `.SData` file `input` into a new file beside it. Refused before it is read: a file that is no
/// `.SData`, a new file the studio never writes (an open client's folder, a key folder: `refuse_export_into`) or one in
/// any old client's folder, a file there already. Refused after: a file over [`MOST_HELD`], one already in that state,
/// one that does not decrypt or encrypt. A refusal writes nothing.
pub(crate) fn run(state: &AppState, input: &Path, way: Way) -> CommandResult<Written> {
    let input = std::path::absolute(input).unwrap_or_else(|_| input.to_path_buf());
    // key material, as chosen or as Windows resolves it, is refused by its name before anything opens it.
    if super::build::is_key_material(&input) {
        return Err(key_material());
    }
    let shown = input.display();
    let (Some(name), Some(folder)) = (input.file_name().and_then(|n| n.to_str()), input.parent())
    else {
        return Err(refuse(format!("{shown} is not a file's path. {NOTHING}")));
    };
    // `keep.bin:Item.SData` is a stream of keep.bin, and the new file would be another one on it.
    if name.contains(':') {
        return Err(refuse(format!(
            "{shown} holds a ':' in its name, which Windows reads as a stream of another file: the new file would be \
             written onto that file. Choose a file whose name has none. {NOTHING}"
        )));
    }
    let new = output_name(name, way).ok_or_else(|| {
        refuse(format!(
            "Only .SData files are encrypted or decrypted here: {shown} is not one. {NOTHING}"
        ))
    })?;
    // the tool's own result given again would be its own new file.
    if new.eq_ignore_ascii_case(name) {
        let end = match way {
            Way::Encrypt => ".encrypted.SData",
            Way::Decrypt => ".decrypted.SData",
        };
        return Err(refuse(format!(
            "{shown} is this tool's own result: its name ends in {end}, so the new file would have the same name. \
             Rename it first, then try again. {NOTHING}"
        )));
    }
    let target = folder.join(new);
    crate::project::refuse_export_into(state, &target, WHAT)?;
    if let Some(client) = super::client_at_or_above(folder) {
        return Err(refuse(format!(
            "{WHAT} {} would go into the old client's folder {}: the studio never writes into a client. Copy {name} \
             out of it first. {NOTHING}",
            target.display(),
            client.display()
        )));
    }
    if target.symlink_metadata().is_ok() {
        return Err(refuse(format!(
            "{} is there already: the tool never writes over a file. Move or rename it, then try again. {NOTHING}",
            target.display()
        )));
    }
    let unread = |e: std::io::Error| {
        CommandError::new("io", format!("{shown} cannot be read: {e}. {NOTHING}"))
    };
    // A file with another name on disk may be a key's; the file opened is the one checked, with no other name.
    let file = crate::hard_links::open_own(&input)
        .map_err(unread)?
        .ok_or_else(|| {
            refuse(format!(
                "{shown}: {}. {NOTHING}",
                crate::hard_links::OTHER_NAMES
            ))
        })?;
    let real = std::fs::canonicalize(&input).map_err(unread)?;
    let same =
        || Ok::<_, std::io::Error>(crate::hard_links::id_of(&real)? == file_id(file.try_clone()?)?);
    if crate::guard::key_material(&real).is_some() || !same().map_err(unread)? {
        return Err(key_material());
    }
    let too_large = || {
        refuse(format!(
            "{shown} is larger than 256 MiB, the most this tool holds in memory at once. That is the studio's limit, \
             not the game's. {NOTHING}"
        ))
    };
    // Refused by its size before a byte is read; the bound on the read is for a file that grows meanwhile.
    let size = file.metadata().map_err(unread)?.len();
    if size > MOST_HELD {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    let room = usize::try_from(size).ok();
    if room.is_none_or(|n| bytes.try_reserve_exact(n).is_err()) {
        return Err(refuse(format!(
            "{shown} is {size} bytes, and this PC has not that much memory free. {NOTHING}"
        )));
    }
    file.take(MOST_HELD + 1)
        .read_to_end(&mut bytes)
        .map_err(unread)?;
    if bytes.len() as u64 > MOST_HELD {
        return Err(too_large());
    }
    let sealed = envelope::is_enveloped(&bytes);
    let (out, note) = match way {
        Way::Decrypt if !sealed => {
            return Err(refuse(format!(
                "{shown} is not encrypted: it has no SData envelope. {NOTHING}"
            )));
        }
        Way::Encrypt if sealed => {
            return Err(refuse(format!("{shown} is encrypted already. {NOTHING}")));
        }
        Way::Decrypt => decrypted(name, &bytes)?,
        Way::Encrypt => (encrypted(name, &bytes)?, raw_note(name)),
    };
    // Row 94: written under a temporary name and renamed in, never over a file (the rename refuses one).
    let there = || {
        refuse(format!(
            "{} is there already: the tool never writes over a file. Move or rename it, then try again. {NOTHING}",
            target.display()
        ))
    };
    match studio_formats::archive::extract::write_new(&target, &out) {
        Ok(true) => {}
        Ok(false) => return Err(there()),
        Err(e) => return Err(CommandError::new("io", format!("{e}. {NOTHING}"))),
    }
    tracing::info!("SData tool: {way:?} {shown} into {}", target.display());
    Ok(Written { path: target, note })
}

/// The plain body of the enveloped `bytes` of a file named `name` (its CRC32 checked), and what encrypting it again
/// would not give back of the file ([`not_given_back`]), when anything.
pub(crate) fn decrypted(name: &str, bytes: &[u8]) -> CommandResult<(Vec<u8>, Option<String>)> {
    let own = file::own_envelope(name);
    let opened = match own {
        true => envelope::open_db(bytes),
        false => envelope::open(bytes),
    };
    let (plain, other) = match opened {
        Ok(plain) => (plain, false),
        Err(_) => (
            file::unsealed_as(name, bytes)
                .map_err(|e| refuse(format!("{name} does not decrypt: {e}. {NOTHING}")))?,
            true,
        ),
    };
    // In the other envelope than its name takes (a renamed table), that is what differs, not bytes.
    let envelopes = ["the legacy envelope", "Episode 8's own envelope"];
    let (its, named) = (envelopes[usize::from(!own)], envelopes[usize::from(own)]);
    if other {
        return Ok((
            plain,
            Some(format!(
                "{name} is in {its}, not {named}, which its name takes: encrypted again under this name, it would be \
                 in {named}; renamed to its table's name first, its encrypted copy is in {its} again."
            )),
        ));
    }
    let note = match file::sealed_as(name, &plain) {
        Ok(again) => not_given_back(bytes, &again),
        Err(e) => Some(format!("Encrypted again, it would not be this file: {e}.")),
    };
    Ok((plain, note))
}

/// The words for an encrypted copy of a file the game reads with no envelope, which no reader opens.
fn raw_note(name: &str) -> Option<String> {
    super::import::read_raw(name).then(|| {
        format!(
            "The game reads {name} with no envelope (GuildHouse, NpcQuestTrans, and Episode 8's DB tables but its own four): no \
             reader opens this encrypted copy, so it is for your own use."
        )
    })
}

/// The plain `bytes` of a file named `name` in the envelope its client reads, refused unless it decrypts to them again.
pub(crate) fn encrypted(name: &str, bytes: &[u8]) -> CommandResult<Vec<u8>> {
    let sealed = file::sealed_as(name, bytes)
        .map_err(|e| refuse(format!("{name} does not encrypt: {e}. {NOTHING}")))?;
    if file::unsealed_as(name, &sealed).ok().as_deref() != Some(bytes) {
        return Err(CommandError::new(
            "internal",
            format!("{name}: the encrypted file does not decrypt to the same bytes. {NOTHING}"),
        ));
    }
    Ok(sealed)
}

/// `<name>.decrypted.SData` or `<name>.encrypted.SData` for the file name `file`, which ends in `.SData` (in any letter
/// case): `<name>` is the rest, without a `.decrypted` or `.encrypted` the tool gave it. `None` for any other file.
fn output_name(file: &str, way: Way) -> Option<String> {
    let cut = |s: &str, end: &str| {
        let at = s.len().checked_sub(end.len())?;
        (s.is_char_boundary(at) && s[at..].eq_ignore_ascii_case(end)).then(|| s[..at].to_owned())
    };
    let stem = cut(file, ".sdata")?;
    let stem = cut(&stem, ".decrypted")
        .or_else(|| cut(&stem, ".encrypted"))
        .unwrap_or(stem);
    let way = match way {
        Way::Encrypt => "encrypted",
        Way::Decrypt => "decrypted",
    };
    Some(format!("{stem}.{way}.SData"))
}

/// What `again` (the body encrypted again) does not give back of `file`, in words; `None` when it is `file` byte for
/// byte. The header bytes that differ are listed with both values: of an envelope its name says, only the bytes no
/// reader reads can differ.
fn not_given_back(file: &[u8], again: &[u8]) -> Option<String> {
    if file == again {
        return None;
    }
    let head = file.len().min(again.len()).min(HEADER);
    let bytes: Vec<String> = (0..head)
        .filter(|&i| file[i] != again[i])
        .map(|i| format!("{i} ({:02x} here, {:02x} again)", file[i], again[i]))
        .collect();
    let mut what = Vec::new();
    if !bytes.is_empty() {
        what.push(format!("header bytes {}", bytes.join(", ")));
    }
    let (rest, rest_again) = (
        file.get(HEADER..).unwrap_or_default(),
        again.get(HEADER..).unwrap_or_default(),
    );
    if rest.len() != rest_again.len() {
        what.push(format!(
            "the bytes after the header ({} here, {} again)",
            rest.len(),
            rest_again.len()
        ));
    } else if rest != rest_again {
        what.push("the encrypted body".to_owned());
    }
    Some(format!(
        "Encrypted again, the result would not be this file byte for byte: it differs in {}. This file is kept as it is.",
        what.join("; ")
    ))
}

/// The refusal of a chosen file that is key material; it names no path.
fn key_material() -> CommandError {
    refuse(format!(
        "A file holding key material was chosen: the studio never reads a key. {NOTHING}"
    ))
}

fn refuse(why: String) -> CommandError {
    CommandError::new("invalid_input", why)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::path::{Path, PathBuf};

    use studio_formats::file_name::decode_ansi;
    use studio_formats::sah::{Saf, Sah};
    use studio_formats::sdata::envelope;

    use super::super::real_tests::{listing as clients, samples};
    use super::super::tests::{client, listing, refusal, state};
    use super::{Way, decrypted, encrypted, run};
    use crate::state::AppState;

    /// A body of `len` bytes that is no table, in no envelope.
    fn body(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 13 + 7) as u8).collect()
    }

    /// `plain` as Episode 8 keeps its `DB*` tables: the signature, 0, the body's CRC32 and padded
    /// length, then the body zero-padded and encrypted, built here from the legacy envelope's blocks.
    fn db_file(plain: &[u8]) -> Vec<u8> {
        let mut padded = plain.to_vec();
        padded.resize(plain.len().next_multiple_of(16), 0);
        // The legacy envelope of a padded body holds that body encrypted block by block, as Episode 8's does.
        let sealed = envelope::seal(&padded).unwrap();
        let legacy_crc = |b: &[u8]| envelope::seal(b).unwrap()[40..44].to_vec();
        let mut header = envelope::SIGNATURE.to_vec();
        header.resize(64, 0);
        header[44..48].copy_from_slice(&legacy_crc(plain));
        header[48..52].copy_from_slice(&(padded.len() as u32).to_le_bytes());
        [header.as_slice(), &sealed[64..]].concat()
    }

    /// Writes `bytes` as `name` in `dir`.
    fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn free(dir: &Path) -> AppState {
        state(&dir.join("profile"))
    }

    /// The files below `dir`, with sizes and times; folders' times are left out (NTFS updates them lazily).
    fn files(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
        listing(dir)
            .into_iter()
            .filter(|(p, ..)| p.is_file())
            .collect()
    }

    /// Decrypt, then encrypt what came out, gives the file back, in both envelopes and for any
    /// SData name (Episode 6's Skill4 and Skill5 among them); and the other way round for a plain file.
    #[test]
    fn decrypt_then_encrypt_gives_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        for (name, file) in [
            ("Item.SData", envelope::seal(&body(1000)).unwrap()),
            ("Skill4.SData", envelope::seal(&body(16)).unwrap()),
            ("Skill5.SData", envelope::seal(&body(1)).unwrap()),
            ("DBItemData.SData", db_file(&body(333))),
            ("DBMonsterData_.SData", db_file(&body(32))),
        ] {
            let stem = name.strip_suffix(".SData").unwrap();
            let input = put(dir.path(), name, &file);
            let plain = run(&state, &input, Way::Decrypt).unwrap();
            assert_eq!(
                plain,
                super::Written {
                    path: dir.path().join(format!("{stem}.decrypted.SData")),
                    note: None
                },
                "{name}"
            );
            assert!(!envelope::is_enveloped(
                &std::fs::read(&plain.path).unwrap()
            ));
            let again = run(&state, &plain.path, Way::Encrypt).unwrap();
            assert_eq!(
                again.path,
                dir.path().join(format!("{stem}.encrypted.SData"))
            );
            assert_eq!(std::fs::read(&again.path).unwrap(), file, "{name}");
            assert_eq!(
                std::fs::read(&input).unwrap(),
                file,
                "{name} is never changed"
            );
        }
        let talk = body(77);
        let input = put(dir.path(), "Unknown.SData", &talk);
        let sealed = run(&state, &input, Way::Encrypt).unwrap().path;
        let opened = run(&state, &sealed, Way::Decrypt).unwrap().path;
        assert_eq!(opened, dir.path().join("Unknown.decrypted.SData"));
        assert_eq!(std::fs::read(opened).unwrap(), talk);
        assert_eq!(std::fs::read(input).unwrap(), talk);
    }

    /// The four tables Episode 8 reads through its own envelope are sealed in it, every other name in the legacy one.
    #[test]
    fn each_name_gets_the_envelope_its_client_reads() {
        let plain = body(40);
        for name in [
            "DBItemData.SData",
            "dbskilldata.decrypted.SData",
            "DBNpcSkillData.SData",
        ] {
            let sealed = encrypted(name, &plain).unwrap();
            assert_eq!(sealed, db_file(&plain), "{name}");
            assert_eq!(decrypted(name, &sealed).unwrap(), (plain.clone(), None));
        }
        for name in [
            "Item.SData",
            "DBItemText_GER.SData",
            "NpcQuest.SData",
            "Unknown.SData",
        ] {
            let sealed = encrypted(name, &plain).unwrap();
            assert_eq!(sealed, envelope::seal(&plain).unwrap(), "{name}");
            assert_eq!(decrypted(name, &sealed).unwrap(), (plain.clone(), None));
        }
    }

    /// A file already in the state asked for, a file that is no SData, a damaged envelope, a file over the tool's own
    /// limit: refused in words, nothing written.
    #[test]
    fn what_cannot_be_done_is_refused_and_nothing_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let sealed = put(
            dir.path(),
            "Item.SData",
            &envelope::seal(&body(50)).unwrap(),
        );
        let plain = put(dir.path(), "Monster.SData", &body(50));
        let mut damaged = envelope::seal(&body(50)).unwrap();
        damaged[70] ^= 1;
        let damaged = put(dir.path(), "Cash.SData", &damaged);
        let key = put(dir.path(), "archive.key", &body(16));
        let text = put(dir.path(), "notes.txt", &body(16));
        let big = dir.path().join("Skill.SData");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(super::MOST_HELD + 1)
            .unwrap();
        let before = files(dir.path());
        let cases = [
            (&sealed, Way::Encrypt, "encrypted already"),
            (&plain, Way::Decrypt, "is not encrypted"),
            (&damaged, Way::Decrypt, "CRC32"),
            (&key, Way::Encrypt, "A file holding key material was chosen"),
            (&text, Way::Encrypt, "Only .SData files"),
            (&big, Way::Encrypt, "larger than 256 MiB"),
        ];
        for (input, way, words) in cases {
            let why = refusal(run(&state, input, way));
            assert!(why.contains(words), "{why}");
            assert!(why.contains("Nothing was written"), "{why}");
        }
        assert_eq!(files(dir.path()), before);
    }

    /// The game's 16 MiB is the legacy envelope's, kept at its boundary in both directions: the longest body it takes
    /// is encrypted and comes back, one byte more is refused as the game's limit, and so is a sealed file one byte
    /// over 16 MiB. Nothing is written by a refusal.
    #[test]
    fn the_legacy_envelopes_16_mib_is_the_games_and_is_kept_at_its_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let fits = put(dir.path(), "Item.SData", &body(envelope::MAX_BODY));
        let written = run(&state, &fits, Way::Encrypt).unwrap();
        let sealed = std::fs::read(&written.path).unwrap();
        assert!(sealed.len() <= envelope::MAX_FILE);
        assert!(envelope::open(&sealed).unwrap() == body(envelope::MAX_BODY));

        let over = put(dir.path(), "Monster.SData", &body(envelope::MAX_BODY + 1));
        let mut grown = envelope::seal(&body(64)).unwrap();
        grown.resize(envelope::MAX_FILE + 1, 0);
        let grown = put(dir.path(), "Cash.SData", &grown);
        let before = files(dir.path());
        for (input, way) in [(&over, Way::Encrypt), (&grown, Way::Decrypt)] {
            let why = refusal(run(&state, input, way));
            assert!(
                why.contains("16 MiB") && why.contains("game's legacy reader"),
                "{why}"
            );
            assert!(why.contains("Nothing was written"), "{why}");
        }
        assert_eq!(files(dir.path()), before);
    }

    /// An Episode 8 table in its own envelope has no 16 MiB and no 32 MiB: one of 33 MiB is encrypted and decrypted
    /// back to its bytes. The tool's own limit is said to be the studio's: a file of exactly that size is read (and
    /// refused for what it is), one byte more is refused for its size before it is read.
    #[test]
    fn an_episode_8_table_is_limited_by_the_studios_memory_limit_alone() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let plain = body(33 * 1024 * 1024 + 3);
        let input = put(dir.path(), "DBItemData.SData", &plain);
        let sealed = run(&state, &input, Way::Encrypt).unwrap().path;
        assert!(std::fs::metadata(&sealed).unwrap().len() > 33 * 1024 * 1024);
        std::fs::remove_file(&input).unwrap();
        let back = run(&state, &sealed, Way::Decrypt).unwrap();
        assert_eq!(back.note, None);
        assert!(std::fs::read(&back.path).unwrap() == plain);

        let sized = |name: &str, len: u64| {
            let path = dir.path().join(name);
            std::fs::File::create(&path).unwrap().set_len(len).unwrap();
            path
        };
        let at = sized("DBSkillData.SData", super::MOST_HELD);
        let why = refusal(run(&state, &at, Way::Decrypt));
        assert!(why.contains("is not encrypted"), "{why}");
        let over = sized("DBMonsterData.SData", super::MOST_HELD + 1);
        let why = refusal(run(&state, &over, Way::Decrypt));
        assert!(
            why.contains("larger than 256 MiB") && why.contains("studio's limit"),
            "{why}"
        );
    }

    /// The new file never takes the place of one: one there already is refused and kept as it was.
    #[test]
    fn never_over_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let input = put(
            dir.path(),
            "Item.SData",
            &envelope::seal(&body(20)).unwrap(),
        );
        let there = put(dir.path(), "Item.decrypted.SData", b"the user's own");
        let why = refusal(run(&state, &input, Way::Decrypt));
        assert!(why.contains("is there already"), "{why}");
        assert_eq!(std::fs::read(there).unwrap(), b"the user's own");
    }

    /// A file in an old client's folder, or below it, is refused before it is read: the new file would go into the
    /// client (open or not).
    #[test]
    fn never_into_a_client() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let sah = client(&dir.path().join("EP5"), false);
        let folder = sah.parent().unwrap().join("Data").join("Item");
        std::fs::create_dir_all(&folder).unwrap();
        let inside = put(&folder, "Item.SData", &envelope::seal(&body(20)).unwrap());
        let beside = put(sah.parent().unwrap(), "Cash.SData", &body(20));
        let before = files(sah.parent().unwrap());
        for (input, way) in [(&inside, Way::Decrypt), (&beside, Way::Encrypt)] {
            let why = refusal(run(&state, input, way));
            assert!(why.contains("old client's folder"), "{why}");
        }
        assert_eq!(files(sah.parent().unwrap()), before);
    }

    /// A file reached through a junction that leads into a client's folder is refused as the client's own is.
    #[test]
    fn never_into_a_client_through_a_junction() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let sah = client(&dir.path().join("EP5"), false);
        let folder = sah.parent().unwrap().join("Data").join("Item");
        std::fs::create_dir_all(&folder).unwrap();
        put(&folder, "Item.SData", &envelope::seal(&body(20)).unwrap());
        let link = dir.path().join("J");
        crate::legacy::build_guard_tests::junction(&link, &folder);
        let before = files(sah.parent().unwrap());
        let why = refusal(run(&state, &link.join("Item.SData"), Way::Decrypt));
        assert!(why.contains("old client's folder"), "{why}");
        assert_eq!(files(sah.parent().unwrap()), before);
        crate::legacy::build_guard_tests::remove_junction(&link);
    }

    /// A name holding a ':' (`keep.bin:Item.SData`, a stream of `keep.bin`) is refused before it is read:
    /// the new file would be another stream written onto `keep.bin`. Nothing is written.
    #[test]
    fn a_name_holding_a_colon_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        put(dir.path(), "keep.bin", b"KEEP");
        let sealed = dir.path().join("keep.bin:Item.SData");
        std::fs::write(&sealed, envelope::seal(&body(20)).unwrap()).unwrap();
        let plain = dir.path().join("keep.bin:Monster.SData");
        std::fs::write(&plain, body(20)).unwrap();
        let before = files(dir.path());
        for (input, way) in [(&sealed, Way::Decrypt), (&plain, Way::Encrypt)] {
            let why = refusal(run(&state, input, way));
            assert!(
                why.contains("':'") && why.contains("Nothing was written"),
                "{why}"
            );
        }
        for stream in [
            "keep.bin:Item.decrypted.SData",
            "keep.bin:Monster.encrypted.SData",
        ] {
            assert!(
                std::fs::metadata(dir.path().join(stream)).is_err(),
                "{stream}"
            );
        }
        assert_eq!(files(dir.path()), before);
    }

    /// An encrypted copy of a file the game reads with no envelope (GuildHouse, Episode 8's DB
    /// text tables) says that no reader opens it; one the game reads encrypted says nothing.
    #[test]
    fn an_encrypted_copy_no_reader_opens_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        for name in [
            "GuildHouse.SData",
            "DBItemText_USA.SData",
            "NpcQuestTrans_USA.SData",
        ] {
            let input = put(dir.path(), name, &body(40));
            let note = run(&state, &input, Way::Encrypt).unwrap().note;
            let note = note.unwrap_or_default();
            assert!(
                note.contains("with no envelope") && note.contains("for your own use"),
                "{name}: {note}"
            );
        }
        let input = put(dir.path(), "Item.SData", &body(40));
        assert_eq!(run(&state, &input, Way::Encrypt).unwrap().note, None);
    }

    /// The tool's own result given again is named as such, not as a file "there already".
    #[test]
    fn the_tools_own_result_given_again_is_named_as_such() {
        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let plain = put(dir.path(), "Item.decrypted.SData", &body(20));
        let sealed = put(
            dir.path(),
            "item.ENCRYPTED.sdata",
            &envelope::seal(&body(20)).unwrap(),
        );
        let before = files(dir.path());
        for (input, way, end) in [
            (&plain, Way::Decrypt, ".decrypted.SData"),
            (&sealed, Way::Encrypt, ".encrypted.SData"),
        ] {
            let why = refusal(run(&state, input, way));
            assert!(why.contains(&format!("its name ends in {end}")), "{why}");
            assert!(!why.contains("there already"), "{why}");
            assert!(why.contains("Nothing was written"), "{why}");
        }
        assert_eq!(files(dir.path()), before);
    }

    /// A file in the other envelope than its name takes (a renamed DB table) is told which one
    /// it is in, and that renamed to its table's name it keeps it, not a list of header bytes.
    #[test]
    fn a_file_in_the_other_envelope_is_told_which() {
        let plain = body(48);
        let (opened, note) = decrypted("Copy.SData", &db_file(&plain)).unwrap();
        assert_eq!(opened, plain);
        let note = note.unwrap();
        assert!(note.contains("Episode 8's own envelope"), "{note}");
        assert!(note.contains("renamed"), "{note}");
        assert!(!note.contains("header bytes"), "{note}");
        let (opened, note) =
            decrypted("DBItemData.SData", &envelope::seal(&plain).unwrap()).unwrap();
        assert_eq!(opened, plain);
        let note = note.unwrap();
        assert!(note.contains("the legacy envelope"), "{note}");
        assert!(note.contains("renamed"), "{note}");
    }

    /// Header bytes no reader reads, when not 0, are named: encrypted again they come back as 0.
    #[test]
    fn unread_header_bytes_are_named() {
        let plain = body(48);
        let mut sealed = envelope::seal(&plain).unwrap();
        sealed[50] = 0x7f;
        sealed[63] = 0x01;
        let (opened, note) = decrypted("Item.SData", &sealed).unwrap();
        assert_eq!(opened, plain);
        let note = note.unwrap();
        assert!(
            note.contains("header bytes 50 (7f here, 00 again), 63 (01 here, 00 again)."),
            "{note}"
        );
        // Encrypted again, they are 0: the rest is the file.
        let again = encrypted("Item.decrypted.SData", &opened).unwrap();
        assert_eq!(again, envelope::seal(&plain).unwrap());
        assert_eq!(again[64..], sealed[64..]);
    }

    /// The enveloped `.SData` files of the sample client `dir`'s archive, read only from its data.saf, by path: each
    /// decrypted, and the note of what encrypting it again would not give back (`None`: it gives the file byte for byte,
    /// encrypted as the tool encrypts).
    type Found = Vec<(String, Vec<u8>, Option<String>)>;
    fn enveloped_tables(dir: &Path) -> Found {
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        let mut out = Vec::new();
        for (path, entry) in index.files() {
            let path = decode_ansi(&path);
            let file = path.rsplit('\\').next().unwrap();
            if !file.to_ascii_lowercase().ends_with(".sdata") {
                continue;
            }
            let bytes = saf.read(entry.offset, entry.size).unwrap();
            if envelope::is_enveloped(&bytes) {
                let (_, note) = decrypted(file, &bytes).unwrap();
                out.push((path, bytes, note));
            }
        }
        out
    }

    /// Real (`STUDIO_LEGACY_SAMPLES`): every enveloped `.SData` of the four samples' archives, read only from
    /// data.saf, decrypted and encrypted again in memory, is its file byte for byte; header bytes no reader reads that
    /// are not 0 are listed (none). EP5's `Item.SData` goes through the tool on a copy in a temporary folder. The sample
    /// folders list the same before and after.
    #[test]
    #[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
    fn every_enveloped_sample_sdata_round_trips() {
        let Some(samples) = samples() else { return };
        let before = clients(&samples);
        let names = ["EP4", "EP5", "EP6", "EP8"];
        // Each client on its own thread: SEED runs unoptimized in a test build.
        let found: Vec<Found> = std::thread::scope(|s| {
            let runs: Vec<_> = names
                .map(|name| samples.join(name))
                .into_iter()
                .map(|dir| s.spawn(move || enveloped_tables(&dir)))
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        let counts: Vec<(&str, usize)> = names
            .iter()
            .zip(&found)
            .map(|(n, f)| (*n, f.len()))
            .collect();
        let unread: Vec<String> = names
            .iter()
            .zip(&found)
            .flat_map(|(n, f)| {
                f.iter()
                    .filter_map(move |(p, _, note)| Some(format!("{n} {p}: {}", note.as_ref()?)))
            })
            .collect();
        println!("enveloped SData per client: {counts:?}");
        println!(
            "not given back byte for byte (header bytes no reader reads that are not 0): {unread:#?}"
        );
        assert_eq!(counts, [("EP4", 0), ("EP5", 6), ("EP6", 10), ("EP8", 14)]);
        assert!(unread.is_empty());

        let dir = tempfile::tempdir().unwrap();
        let state = free(dir.path());
        let item = found[1]
            .iter()
            .find(|(path, ..)| path.ends_with("\\Item.SData"))
            .map(|(_, bytes, _)| bytes.clone())
            .unwrap();
        let input = put(dir.path(), "Item.SData", &item);
        let plain = run(&state, &input, Way::Decrypt).unwrap().path;
        let again = run(&state, &plain, Way::Encrypt).unwrap().path;
        assert!(std::fs::read(again).unwrap() == item);
        assert_eq!(
            clients(&samples),
            before,
            "nothing is written beside a client"
        );
    }
}

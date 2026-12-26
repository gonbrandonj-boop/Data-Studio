//! Which folder an Episode 8 client takes a character's clips from. Its game reads `ANIMATIONS` of `[ADVANCED]` in the
//! CONFIG.INI beside it (ps0032 0x50910f, none is 0): at 1 the clips of an `.ALT` are those of `<race>\ANI6`, else those
//! of `<race>\ANI` (0x40891d). A clip that is not in that folder is not looked for in the other (0x4090a0): the motion is
//! not played. A `.MON`'s clips are always in `ANI`. Episodes 4 to 6 have neither. The studio never writes CONFIG.INI.

use std::path::Path;

use studio_formats::config::{TextEncoding, decode_text};
use studio_formats::ini;
use studio_formats::legacy::looks::in_client;
use studio_formats::legacy::uses::{in_ani6, other_ani};

use super::row_files::entry_now;
use crate::state::{AppState, OpenArchive};

const CONFIG: &str = "CONFIG.INI";
/// A CONFIG.INI larger than this is none.
const LARGEST: u64 = 1 << 20;

/// Whether the client is an Episode 8 one, by its index.
pub(crate) fn episode8(archive: &OpenArchive) -> bool {
    archive.pack.client().index().version == 1
}

/// `[ADVANCED] ANIMATIONS` of `file` as `GetPrivateProfileString` and `atoi` read it: the first section and key of these
/// names, in any case.
fn animations(file: &[u8]) -> i64 {
    // A file saved as Unicode (UTF-16 with its mark), which Windows reads too.
    let decoded = decode_text(file);
    let file = match decoded.encoding {
        TextEncoding::Utf16Le => decoded.text.trim_start_matches('\u{feff}').as_bytes(),
        _ => file,
    };
    let is = |at: &[u8], name: &str| at.eq_ignore_ascii_case(name.as_bytes());
    let value = ini::lines(file)
        .skip_while(|l| !ini::header(file, *l).is_some_and(|h| is(h, "ADVANCED")))
        .skip(1)
        .take_while(|l| ini::header(file, *l).is_none())
        .filter_map(|l| ini::pair(file, l))
        .find(|(key, _)| is(&file[key.clone()], "ANIMATIONS"))
        .map(|(_, value)| String::from_utf8_lossy(&file[value]).into_owned());
    let value = value.unwrap_or_default();
    let value = value.trim_start_matches(['"', '\'']).trim_start();
    let digits = value.strip_prefix('+').unwrap_or(value);
    let end = (digits.find(|c: char| !c.is_ascii_digit())).unwrap_or(digits.len());
    digits[..end].parse().unwrap_or(0)
}

/// `ANIMATIONS` of the client's own CONFIG.INI: beside data.sah, or beside an extracted `data` folder (as the
/// game reads the one beside its exe), else in the extracted folder; `None` when there is none to read.
fn setting(archive: &OpenArchive) -> Option<i64> {
    let at = archive.pack.path();
    let beside = at.parent();
    let dirs: [Option<&Path>; 2] = match archive.pack.client().is_folder() {
        true => {
            let data = at.file_name()?.eq_ignore_ascii_case("data");
            [beside.filter(|_| data), Some(at)]
        }
        false => [beside, None],
    };
    dirs.into_iter().flatten().find_map(|dir| {
        let path = dir.join(CONFIG);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > LARGEST {
            return None;
        }
        std::fs::read(&path).ok().map(|file| animations(&file))
    })
}

/// Whether the client's game plays its characters' clips from `ANI6`.
pub(crate) fn plays_ani6(archive: &OpenArchive) -> bool {
    episode8(archive) && setting(archive) == Some(1)
}

/// The clip at `path`, named by an `.ALT`, where the client's game takes it.
pub(crate) fn played(ani6: bool, path: String) -> String {
    match ani6 && !in_ani6(&path) {
        true => other_ani(&path).unwrap_or(path),
        false => path,
    }
}

/// Which folder the game plays a character's clip at `path` from, and whether it is this one; `None` when there is no
/// choice: another episode, a clip of no player body, or no `ANI6` beside it.
pub(crate) fn words(state: &AppState, archive: &OpenArchive, path: &str) -> Option<String> {
    let path = in_client(path);
    if !episode8(archive) {
        return None;
    }
    let other = other_ani(path)?;
    let setting = setting(archive);
    // An extracted folder has no client beside it, so no CONFIG.INI of its own: nothing to say of one. Its clips are
    // drawn from `ANI`, as a client without the setting plays them.
    if setting.is_none() && archive.pack.client().is_folder() {
        return None;
    }
    let there = entry_now(state, archive, &other).is_some();
    let (ani6, here6) = (setting == Some(1), in_ani6(path));
    if !ani6 && !here6 && !there {
        return None;
    }
    let why = match setting {
        None => "No CONFIG.INI was found beside this client. Without ANIMATIONS=1 in it",
        Some(1) => "The client's CONFIG.INI has ANIMATIONS=1:",
        Some(_) => "The client's CONFIG.INI does not have ANIMATIONS=1:",
    };
    let folder = |path: &str| {
        path.rsplit_once('\\')
            .map_or(String::new(), |(f, _)| f.to_owned())
    };
    let (from, not) = match ani6 == here6 {
        true => (
            folder(path),
            there.then(|| format!(" The copy in {} is not played.", folder(&other))),
        ),
        false if there => (folder(&other), Some(" This file is not played.".to_owned())),
        false => (
            folder(&other),
            Some(format!(
                " This file is not played, and {other} is not in this client: the game plays nothing for it."
            )),
        ),
    };
    let not = not.unwrap_or_default();
    Some(format!(
        "{why} the game plays the clips of a character from {from}.{not}"
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{animations, plays_ani6, words};
    use crate::legacy::extract::open_folder;
    use crate::legacy::route::tests::state;

    #[test]
    fn the_setting_is_read_as_the_game_reads_it() {
        for (file, value) in [
            ("[ADVANCED]\r\nANIMATIONS=1\r\n", 1),
            ("[advanced]\nX=2\nAnimations = \"1\"\n", 1),
            ("[ADVANCED]\nANIMATIONS=1 ; new ones\n", 1),
            ("[ADVANCED]\nANIMATIONS=10\n", 10),
            ("[ADVANCED]\nANIMATIONS=0\nANIMATIONS=1\n", 0),
            ("[ADVANCED]\n;ANIMATIONS=1\n", 0),
            (
                "[VIDEO]\nANIMATIONS=1\n[ADVANCED]\nX=1\n[SOUND]\nANIMATIONS=1\n",
                0,
            ),
            ("[ADVANCED]\nANIMATIONS=TRUE\n", 0),
            ("", 0),
        ] {
            assert_eq!(animations(file.as_bytes()), value, "{file:?}");
            // Saved as Unicode (UTF-16 with its mark), which Windows reads too.
            let wide = "\u{feff}".encode_utf16().chain(file.encode_utf16());
            let wide: Vec<u8> = wide.flat_map(u16::to_le_bytes).collect();
            assert_eq!(animations(&wide), value, "{file:?} in UTF-16");
        }
    }

    /// An extracted folder's CONFIG.INI is in it, or beside its `data`.
    #[test]
    fn an_extracted_folder_is_asked_as_a_client_is() {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let plays = |root: &str, config: &str, episode8| {
            let data = studio_formats::disk::below(dir.path(), root);
            std::fs::create_dir_all(data.join("Character")).unwrap();
            std::fs::write(data.join("Character").join("a.alt"), b"AL3").unwrap();
            let config = studio_formats::disk::below(dir.path(), config);
            std::fs::write(&config, "[ADVANCED]\r\nANIMATIONS=1\r\n").unwrap();
            let id = open_folder(&state, &data, Some(episode8)).unwrap().id;
            let plays = plays_ani6(&state.archive(id).unwrap());
            std::fs::remove_file(config).unwrap();
            plays
        };
        assert!(plays(r"a\data", r"a\CONFIG.INI", true));
        assert!(plays(r"b\data", r"b\data\CONFIG.INI", true));
        assert!(!plays(r"c\files", r"c\CONFIG.INI", true));
        assert!(!plays(r"d\data", r"d\CONFIG.INI", false));
        // Both there: the game reads the one beside its exe, which is beside `data`.
        std::fs::create_dir_all(dir.path().join("e").join("data")).unwrap();
        std::fs::write(
            dir.path().join("e").join("data").join("CONFIG.INI"),
            "[ADVANCED]\nANIMATIONS=0",
        )
        .unwrap();
        assert!(plays(r"e\data", r"e\CONFIG.INI", true));
    }

    /// An extracted folder has no client beside it: with no CONFIG.INI, no words of one; with one, its setting's.
    #[test]
    fn an_extracted_folder_without_config_says_nothing_of_one() {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let data = dir.path().join("out").join("data");
        for folder in ["ANI", "ANI6"] {
            let at = data.join("Character").join("Elf").join(folder);
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join("elmr_run.ANI"), b"clip").unwrap();
        }
        let id = open_folder(&state, &data, Some(true)).unwrap().id;
        let clip = r"Character\Elf\ANI\elmr_run.ANI";
        let said = || words(&state, &state.archive(id).unwrap(), clip);
        assert_eq!(said(), None);
        std::fs::write(
            dir.path().join("out").join("CONFIG.INI"),
            "[ADVANCED]\nANIMATIONS=0",
        )
        .unwrap();
        assert!(said().unwrap().contains("does not have ANIMATIONS=1"));
    }
}

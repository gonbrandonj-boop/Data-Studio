//! The old server's `Data` folder under a client's Server root: the folders refused,
//! nothing above `Data` listed or opened, every kind of file opened, a save that keeps the old file in the client's place
//! and says when the server reads it, and refused on a PC that runs the live game.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::places;
use super::server::{self, Opens};
use super::setup::{choose_server, drop_server, setup_of};
use super::tests::{client, listing, refusal, state};
use super::text::{self, Shown, TextAt, TextFile};
use crate::commands::legacy_open::open;
use crate::commands::table_files::{open_file, save_file};
use crate::server_maps::tests::{COUNT, map};
use crate::state::AppState;
use crate::test_support::steps;

/// Writes `bytes` at `path` (`/` between folders) under `dir`.
pub(super) fn put(dir: &Path, path: &str, bytes: &[u8]) {
    let at = path.split('/').fold(dir.to_path_buf(), |a, p| a.join(p));
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

/// KillStatus with one record of country 0: a count, then 25 bytes.
fn kill_status() -> Vec<u8> {
    let mut bytes = 1u32.to_le_bytes().to_vec();
    bytes.extend([0u8; 25]);
    bytes
}

/// shStudio's monsterEx.SData with one monster: a count, then a number, a name and 168 bytes.
fn monster_ex() -> Vec<u8> {
    use studio_formats::sdata::monster_ex::{ExRecord, MonsterExFile};
    let file = MonsterExFile {
        monsters: vec![ExRecord::new(1, b"Wolf")],
        colours: None,
    };
    file.write()
}

/// An old server as a real copy has it, in small: its `Data` and, beside it, what is never listed (a `Config` with
/// a key, `Backups`). In it, key folders that are never listed either: a `Keys` folder, and one holding a key.
/// Gives `Data`.
pub(super) fn old_server(dir: &Path) -> PathBuf {
    put(dir, "Config/server.key", b"KEY");
    put(dir, "Backups/Map.ini", b"[old]\r\n");
    // A Korean comment in CP949, as the real Map.ini has.
    put(dir, "Data/Map.ini", b"MapCount = 2 // \xb8\xca\r\n");
    put(dir, "Data/Map/0.svmap", &map(8));
    put(dir, "Data/AI/Wolf.ai", b"BehaviorName : Wolf\r\n");
    put(dir, "Data/AI/vssver.scc", &[0x34, 0x12, 0, 0]);
    put(dir, "Data/Lua/111.lua", b"-- a quest\n");
    put(dir, "Data/cn_string.DB", b"1\r\nhello\r\n");
    put(dir, "Data/KillStatus-Original.SData", &kill_status());
    put(dir, "Data/monsterEx.SData", &monster_ex());
    put(dir, "Data/Keys/secret.bin", b"KEY");
    put(dir, "Data/AI/Old/x.key", b"KEY");
    put(dir, "Data/AI/Old/notes.txt", b"old");
    dir.join("Data")
}

/// A client with the old server's `Data` linked to it; `live`: this PC's setting as written, `None` for no
/// preferences file (it starts on).
pub(super) struct Linked {
    pub(super) state: AppState,
    pub(super) id: u64,
    sah: PathBuf,
    pub(super) data: PathBuf,
    profile: PathBuf,
    pub(super) _dir: tempfile::TempDir,
}

pub(super) fn linked(live: Option<bool>) -> Linked {
    let dir = tempfile::tempdir().unwrap();
    let sah = client(&dir.path().join("EP8"), true);
    let data = old_server(&dir.path().join("Server"));
    let (profile, settings) = (dir.path().join("profile"), dir.path().join("settings"));
    let mut state = state(&profile);
    state.settings = Some(settings.clone());
    if let Some(on) = live {
        crate::prefs::update(&settings, |p| p.live_game_pc = on).unwrap();
    }
    let id = open(&state, &sah).unwrap().id;
    choose_server(&state, id, &data).unwrap();
    Linked {
        state,
        id,
        sah,
        data,
        profile,
        _dir: dir,
    }
}

impl Linked {
    /// The full path of `path` in the server's folder, as the list gives it.
    pub(super) fn at(&self, path: &str) -> String {
        let listed = server::files(&self.state, self.id).unwrap();
        format!("{}\\{path}", listed.folder)
    }

    /// The client's place: where the old files are kept.
    pub(super) fn place(&self) -> PathBuf {
        let canonical = crate::commands::archive::canonical(&self.sah);
        places::folder(&self.profile, &places::id_of(&canonical))
    }

    fn text(&self, path: &str) -> TextFile {
        text::open(&self.state, self.id, &TextAt::Server(self.at(path))).unwrap()
    }

    fn save_text(&self, path: &str, typed: &str) -> crate::error::CommandResult<text::TextSaved> {
        let file = self.text(path);
        let shown = Shown {
            seen: file.seen,
            sha256: file.sha256,
            encoding: file.encoding,
            page: file.page,
        };
        let at = TextAt::Server(self.at(path));
        text::save(
            &self.state,
            self.id,
            &at,
            &shown,
            typed,
            "2026-12-12 10.00.00",
        )
    }

    /// The server's map 0, opened as the Server maps editor opens it, its monster count set to `count`.
    fn edited_map(&self, count: &str) -> u64 {
        let file = server::table(&self.state, self.id, &self.at("Map\\0.svmap")).unwrap();
        let id = open_file(&self.state, Path::new(&file)).unwrap().table_id;
        let mut tables = self.state.tables();
        tables
            .get_mut(&id)
            .unwrap()
            .session
            .set(&steps(&COUNT), count)
            .unwrap();
        id
    }
}

/// Every file in `dir`, all the way down, with its bytes.
pub(super) fn contents(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    // Review m10: a key file is never read, also in the real folder.
    let mut out: Vec<_> = listing(dir)
        .into_iter()
        .filter(|(p, ..)| p.is_file() && !crate::commands::legacy_open::is_key_file(p))
        .map(|(p, ..)| (p.clone(), std::fs::read(p).unwrap()))
        .collect();
    out.sort();
    out
}

/// Each refused folder: a folder with none of `Map.ini`, `NpcQuest.SData` or `Map\*.svmap`, and an empty `Map` folder
/// are refused by Choose and by a drop, in words, and nothing is linked. Each mark alone is enough.
#[test]
fn each_refused_folder_is_refused_and_nothing_is_linked() {
    let dir = tempfile::tempdir().unwrap();
    let sah = client(&dir.path().join("EP8"), true);
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    put(dir.path(), "None/Data/SetItem.ini", b"x");
    put(dir.path(), "None/Data/Map/readme.txt", b"x");
    std::fs::create_dir_all(dir.path().join("Empty").join("Data").join("Map")).unwrap();
    let refused = [
        (
            dir.path().join("None").join("Data"),
            "holds none of the old server's",
        ),
        (
            dir.path().join("Empty").join("Data"),
            "holds none of the old server's",
        ),
    ];
    for (folder, words) in &refused {
        for why in [
            refusal(choose_server(&state, id, folder)),
            refusal(drop_server(&state, id, folder)),
        ] {
            assert!(
                why.contains(words) && why.ends_with("Nothing was linked."),
                "{why}"
            );
        }
    }
    assert_eq!(setup_of(&state, id).unwrap().server, None, "nothing linked");
    for mark in ["Map.ini", "NpcQuest.SData", "Map/7.svmap"] {
        let folder = dir
            .path()
            .join(format!("Mark {}", mark.replace('/', " ")))
            .join("Data");
        put(&folder, mark, b"x");
        assert_eq!(server::refused_folder(&state, &folder), None, "{mark}");
        choose_server(&state, id, &folder).unwrap();
    }
}

/// A folder linked before that is refused now (it lost the old server's marks) lists nothing, and opens nothing.
#[test]
fn a_linked_folder_refused_now_lists_nothing() {
    let l = linked(Some(false));
    let gone = l._dir.path().join("gone").join("Data");
    put(&gone, "SetItem.ini", b"x");
    let setup = l.place().join("setup.json");
    let kept = serde_json::json!({ "server": gone, "connections": [] });
    std::fs::write(&setup, kept.to_string()).unwrap();
    let why = refusal(server::files(&l.state, l.id));
    assert!(
        why.contains("holds none of the old server's") && why.contains("are not listed"),
        "{why}"
    );
    let file = format!("{}\\SetItem.ini", gone.display());
    assert!(text::open(&l.state, l.id, &TextAt::Server(file)).is_err());
}

/// Every kind opens: the texts in the text editor (the CP949 comment read), the rest in hex, the map in the Server maps
/// editor and the table through the built-in layout, editable. A table or map is not a text, and a text not a table.
#[test]
fn every_kind_of_server_file_opens() {
    let l = linked(Some(false));
    for path in ["Map.ini", "AI\\Wolf.ai", "Lua\\111.lua", "cn_string.DB"] {
        let file = l.text(path);
        assert_eq!((file.name.as_str(), file.read_only), (path, None));
    }
    assert!(
        l.text("Map.ini").text.contains('\u{b9f5}'),
        "맵, read in CP949"
    );
    for path in ["AI\\vssver.scc", "Map\\0.svmap"] {
        let page = text::hex_page(&l.state, l.id, &TextAt::Server(l.at(path)), 0).unwrap();
        assert_eq!(
            page.size,
            std::fs::metadata(studio_formats::disk::below(&l.data, path))
                .unwrap()
                .len()
        );
        assert!(
            text::open(&l.state, l.id, &TextAt::Server(l.at(path))).is_err(),
            "{path} is no text"
        );
    }
    let layout = format!("{:08X}", studio_formats::tables::legacy_layout::LAYOUT);
    for path in [
        "Map\\0.svmap",
        "KillStatus-Original.SData",
        "monsterEx.SData",
    ] {
        let file = server::table(&l.state, l.id, &l.at(path)).unwrap();
        let info = open_file(&l.state, Path::new(&file)).unwrap();
        assert!(info.editable, "{path}: {info:?}");
        if path.ends_with("SData") {
            assert_eq!(info.layout, layout, "through the built-in layout");
        }
    }
    for path in ["Map.ini", "AI\\vssver.scc"] {
        assert!(
            server::table(&l.state, l.id, &l.at(path)).is_err(),
            "{path}"
        );
    }
}

/// The old file kept. A text and a map saved from the server's folder are written in place; the file as it
/// was is kept in the client's place (`kept\…\server\`), never beside it; the words say the server reads these at its
/// start. Nothing else in the server's folder changes, and no temporary file is left.
#[test]
fn a_saved_server_file_keeps_the_old_one_in_the_place() {
    let l = linked(Some(false));
    let before = contents(&l.data);
    let saved = l
        .save_text("AI\\Wolf.ai", "BehaviorName : Wolves\r\n")
        .unwrap();
    assert!(
        saved.message.contains(server::AT_START),
        "{}",
        saved.message
    );
    assert_eq!(
        std::fs::read(l.data.join("AI").join("Wolf.ai")).unwrap(),
        b"BehaviorName : Wolves\r\n"
    );
    let kept = l
        .place()
        .join("kept")
        .join("2026-12-12 10.00.00")
        .join("server")
        .join("AI")
        .join("Wolf.ai");
    assert_eq!(std::fs::read(&kept).unwrap(), b"BehaviorName : Wolf\r\n");
    assert!(
        saved.message.contains(&kept.display().to_string()),
        "{}",
        saved.message
    );

    let id = l.edited_map("5");
    let saved = save_file(&l.state, id).unwrap();
    let [backup] = &saved.backups[..] else {
        panic!("{:?}", saved.backups)
    };
    assert!(
        backup.starts_with(l.place().join("kept")),
        "{}",
        backup.display()
    );
    assert_eq!(std::fs::read(backup).unwrap(), map(8));
    let listed = crate::commands::table_backups::backups(&l.state, id).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!((&listed[0].path, listed[0].same), (backup, false));
    assert_ne!(
        std::fs::read(l.data.join("Map").join("0.svmap")).unwrap(),
        map(8)
    );

    let after = contents(&l.data);
    let changed: Vec<_> = (after.iter().filter(|f| !before.contains(f)))
        .map(|(p, _)| p.strip_prefix(&l.data).unwrap().to_owned())
        .collect();
    assert_eq!(
        changed,
        [
            Path::new("AI").join("Wolf.ai"),
            Path::new("Map").join("0.svmap")
        ]
    );
    assert_eq!(after.len(), before.len(), "no file added beside them");
}

/// On a PC that runs the live game (its preferences say so, or there are none: the setting starts on) every
/// save into the server's folder is refused in words before anything is written; nothing is kept, the table keeps its
/// edit. Switched off, the same saves go.
#[test]
fn a_live_game_pc_refuses_every_server_save_and_changes_nothing() {
    for live in [None, Some(true)] {
        let l = linked(live);
        let before = contents(&l.data);
        let why = refusal(l.save_text("Map.ini", "MapCount = 3\r\n"));
        assert!(
            why.contains("This PC runs the live game") && why.contains("Nothing was saved"),
            "{why}"
        );
        let id = l.edited_map("5");
        let why = refusal(save_file(&l.state, id));
        assert!(why.contains("This PC runs the live game"), "{why}");
        assert!(
            l.state.tables()[&id].session.dirty(),
            "the edit is still there"
        );
        assert_eq!(contents(&l.data), before);
        assert!(!l.place().join("kept").exists(), "nothing kept");

        crate::prefs::update(l.state.settings.as_deref().unwrap(), |p| {
            p.live_game_pc = false
        })
        .unwrap();
        l.save_text("Map.ini", "MapCount = 3\r\n").unwrap();
        save_file(&l.state, id).unwrap();
        assert_ne!(contents(&l.data), before);
    }
}

/// A real copy of the old server's `Data` (`STUDIO_LEGACY_SERVER`), copied first: every file opens as its kind;
/// all 138 maps and every table save back unchanged byte for byte, and every text that opens editable too; the copy of
/// `Data` and the real one are as they were. Skips unless set.
#[test]
fn every_file_of_the_old_servers_data_opens_and_saves_unchanged() {
    let Some(real) = std::env::var_os("STUDIO_LEGACY_SERVER").map(PathBuf::from) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Server").join("Data");
    let real_before = contents(&real);
    for (path, bytes) in &real_before {
        let at = data.join(path.strip_prefix(&real).unwrap());
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let sah = client(&dir.path().join("EP8"), true);
    let mut state = state(&dir.path().join("profile"));
    state.settings = Some(dir.path().join("settings"));
    crate::prefs::update(&dir.path().join("settings"), |p| p.live_game_pc = false).unwrap();
    let id = open(&state, &sah).unwrap().id;
    choose_server(&state, id, &data).unwrap();
    let before = contents(&data);
    let listed = server::files(&state, id).unwrap();
    let at = |path: &str| format!("{}\\{path}", listed.folder);
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    let mut read_only = Vec::new();
    for file in &listed.files {
        let kind = match file.opens {
            Opens::Map | Opens::Table => {
                let path = server::table(&state, id, &at(&file.path)).unwrap();
                let info = open_file(&state, Path::new(&path))
                    .unwrap_or_else(|e| panic!("{}: {e:?}", file.path));
                state
                    .tables()
                    .get_mut(&info.table_id)
                    .unwrap()
                    .session
                    .mark_unsaved();
                let saved = save_file(&state, info.table_id)
                    .unwrap_or_else(|e| panic!("{}: {e:?}", file.path));
                assert!(
                    saved.backups.is_empty(),
                    "{}: nothing changed, nothing kept",
                    file.path
                );
                if file.opens == Opens::Map {
                    "map"
                } else {
                    "table"
                }
            }
            Opens::Text => {
                let at = TextAt::Server(at(&file.path));
                let shown =
                    text::open(&state, id, &at).unwrap_or_else(|e| panic!("{}: {e:?}", file.path));
                if shown.read_only.is_some() {
                    read_only.push(file.path.clone());
                } else {
                    let seen = Shown {
                        seen: shown.seen,
                        sha256: shown.sha256,
                        encoding: shown.encoding,
                        page: shown.page,
                    };
                    let saved =
                        text::save(&state, id, &at, &seen, &shown.text, "2026-12-12 10.00.00")
                            .unwrap();
                    assert!(
                        saved.message.contains("as it was"),
                        "{}: {}",
                        file.path,
                        saved.message
                    );
                }
                "text"
            }
            Opens::Hex => {
                text::hex_page(&state, id, &TextAt::Server(at(&file.path)), 0).unwrap();
                "hex"
            }
        };
        *counts.entry(kind).or_default() += 1;
    }
    println!("server files by kind: {counts:?}; texts read only: {read_only:?}");
    assert_eq!(counts.get("map"), Some(&138));
    assert!(counts.get("table").is_some_and(|&n| n >= 2), "{counts:?}");
    assert_eq!(
        contents(&data),
        before,
        "every file saved back byte for byte"
    );
    assert_eq!(contents(&real), real_before, "the real folder is as it was");
}

//! The old-client page's monsters and NPCs come from the linked old server's saved `Map\<n>.svmap` (either
//! edition), else the client's own `world\<n>.svmap`, labelled; nothing is written, and what cannot be
//! read is refused in words. Made-up clients and made-up server folders only, in temporary folders.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use studio_formats::sdata::envelope;
use studio_formats::sdata::monster::{MonsterFile, MonsterRecord, TAIL};
use studio_formats::world::svmap::{self, Npc};

use super::GameFile;
use super::actor_source::{
    CLIENT_COPY, CLIENT_WORDS, NOT_MAP_INI, OPEN, SAVED, actor_source, actor_walls,
};
use crate::commands::legacy_open::open;
use crate::commands::table_files::open_file;
use crate::commands::tables::close_table;
use crate::legacy::route::tests::client_of;
use crate::legacy::setup::choose_server;
use crate::server_maps::hidden_tests::table;
use crate::server_maps::tests::map;
use crate::state::AppState;
use crate::test_support::steps;

/// Made-up map 3 (size 8, one area of monsters 1 x3 and 2 x1) with one NPC of type `kind`, id 2, at (`x`, 0, 3),
/// heading 1.5 rad.
fn npc_map(kind: u32, x: f32) -> Vec<u8> {
    let mut given = svmap::read(&map(8)).unwrap();
    given.npcs = vec![Npc {
        kind,
        id: 2,
        points: vec![[x, 0.0, 3.0, 1.5], [9.0, 9.0, 9.0, 9.0]],
    }];
    svmap::write(&given)
}

/// A folder's files: their names and bytes.
type Files<'a> = Vec<(&'a str, Vec<u8>)>;

/// A studio with a made-up old client open, holding `world\3.wld` and the files `world` (its own `3.svmap` and so on).
struct Client {
    state: AppState,
    id: u64,
    dir: tempfile::TempDir,
}

impl Client {
    fn new(world: Vec<(&str, Vec<u8>)>) -> Self {
        Self::with(world, vec![])
    }

    /// The same, with the client's other folders `more`.
    fn with(world: Files<'_>, more: Vec<(&str, Files<'_>)>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(dir.path().join("profile"));
        state.settings = Some(dir.path().join("settings"));
        let mut files = vec![("3.wld", b"WLD".to_vec())];
        files.extend(world);
        let mut folders = vec![("world", files)];
        folders.extend(more);
        let sah = client_of(&dir.path().join("EP6"), &folders);
        let id = open(&state, &sah).unwrap().id;
        Self { state, id, dir }
    }

    /// The open client's entry `name`.
    fn entry(&self, name: &str) -> GameFile {
        let archive = self.state.archive(self.id).unwrap();
        let pack = &archive.pack;
        let entry = (0..pack.entries().len())
            .find(|&i| pack.display_name(i).eq_ignore_ascii_case(name))
            .unwrap();
        GameFile {
            archive_id: self.id,
            entry,
        }
    }

    fn three(&self) -> GameFile {
        self.entry(r"world\3.wld")
    }

    /// Links a made-up old server's `Data` folder (its `Map.ini`, and `Map\3.svmap` holding `svmap` when given).
    fn link(&self, svmap: Option<&[u8]>) -> PathBuf {
        let data = self.dir.path().join("Server").join("Data");
        std::fs::create_dir_all(data.join("Map")).unwrap();
        std::fs::write(data.join("Map.ini"), b"MapCount = 4\r\n").unwrap();
        if let Some(bytes) = svmap {
            std::fs::write(data.join("Map").join("3.svmap"), bytes).unwrap();
        }
        choose_server(&self.state, self.id, &data).unwrap();
        data
    }

    fn source(&self) -> Value {
        serde_json::to_value(actor_source(&self.state, self.three()).unwrap()).unwrap()
    }

    fn refusal(&self, file: GameFile) -> String {
        actor_source(&self.state, file).unwrap_err().message
    }
}

/// Every file below `dir`, with its bytes and its time.
fn everything(dir: &Path) -> Vec<(PathBuf, Vec<u8>, Option<std::time::SystemTime>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(everything(&path));
        } else {
            let time = path.metadata().unwrap().modified().ok();
            let bytes = std::fs::read(&path).unwrap();
            out.push((path, bytes, time));
        }
    }
    out.sort();
    out
}

/// The NPC and the area as the page gets them.
fn assert_npc(source: &Value, kind: u32, x: f32) {
    assert_eq!(
        source["npcs"],
        json!([{"x": x, "y": 0.0, "z": 3.0, "angle": 1.5, "kind": kind, "id": 2}]),
        "the first point only, the type and id as stored"
    );
    assert_eq!(source["size"], 8);
    assert!(
        source.get("walls").is_none(),
        "the walls go once, in binary (s3-review M1)"
    );
    assert_eq!(
        source["areas"],
        json!([{"box": {"x0": 1.0, "z0": 1.0, "x1": 5.5, "z1": 4.0, "y0": 0.0, "y1": 0.0},
                "monsters": [[null, 3, 1], [null, 1, 2]]}]),
        "as the Server maps page's view gives an old game's areas: no look"
    );
}

/// A linked old server's saved `Map\3.svmap` is read, never the client's copy; it says which file it reads and that
/// Map.ini's name is not read yet (BE); nothing anywhere is written.
#[test]
fn a_linked_servers_saved_map_is_read_and_nothing_is_written() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    c.link(Some(&npc_map(4, 2.0)));
    let before = everything(c.dir.path());
    let source = c.source();
    assert_eq!(source["from"], SAVED);
    assert_npc(&source, 4, 2.0);
    let note = source["note"].as_str().unwrap();
    assert!(note.contains(r"Map\3.svmap"), "{note}");
    assert!(note.contains(NOT_MAP_INI), "{note}");
    assert_eq!(everything(c.dir.path()), before, "read only");
}

/// With no server linked, the client's own `world\3.svmap`, labelled.
#[test]
fn without_a_linked_server_the_clients_copy_is_read_labelled() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    let before = everything(c.dir.path());
    let source = c.source();
    assert_eq!(source["from"], CLIENT_COPY);
    assert_npc(&source, 1, 7.0);
    let note = source["note"].as_str().unwrap();
    assert!(note.contains(CLIENT_WORDS), "{note}");
    // Only here, with no server linked, are the NPCs a server hides shown, and it says so.
    let words = source["hiddenShown"].as_str().unwrap();
    assert!(words.contains("no server is linked"), "{words}");
    assert_eq!(everything(c.dir.path()), before, "read only");
}

/// What cannot be read is refused in words, and a linked server's missing or broken map never falls back to the
/// client's copy.
#[test]
fn what_cannot_be_read_is_refused_in_words() {
    // A linked server whose Map\3.svmap is not a server map.
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    c.link(Some(b"not a map"));
    let words = c.refusal(c.three());
    assert!(
        words.contains(r"Map\3.svmap") && words.contains("cannot be read"),
        "{words}"
    );

    // A linked server with no Map\3.svmap: said, with Map.ini's words; the client's copy is not shown instead.
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    c.link(None);
    let words = c.refusal(c.three());
    assert!(
        words.contains(r"Map\3.svmap") && words.contains(NOT_MAP_INI),
        "{words}"
    );

    // No server linked and no client copy.
    let c = Client::new(Vec::new());
    let words = c.refusal(c.three());
    assert!(words.contains(r"world\3.svmap"), "{words}");

    // No server linked and a client copy that is not a server map.
    let c = Client::new(vec![("3.svmap", b"not a map".to_vec())]);
    let words = c.refusal(c.three());
    assert!(
        words.contains(r"world\3.svmap") && words.contains("cannot be read"),
        "{words}"
    );

    // Not a world file: the game view's own words.
    let words = c.refusal(c.entry(r"world\3.svmap"));
    assert!(words.contains(r"world\<number>.wld"), "{words}");
}

/// The linked server's map open in the Server maps editor gives its unsaved edits, labelled; open without an
/// edit, and once closed, the saved file. The file on the disk is never written.
#[test]
fn an_open_linked_map_gives_its_unsaved_edits_and_a_closed_one_its_saved_values() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    let data = c.link(Some(&npc_map(4, 2.0)));
    let file = data.join("Map").join("3.svmap");
    let table = open_file(&c.state, &file).unwrap().table_id;
    let source = c.source();
    assert_eq!(source["from"], SAVED, "open, nothing edited");
    assert_npc(&source, 4, 2.0);

    let x = steps(&["npcs", "0", "points", "0", "x"]);
    let edit = |text: &str| {
        let mut tables = c.state.tables();
        tables
            .get_mut(&table)
            .unwrap()
            .session
            .set(&x, text)
            .unwrap();
    };
    edit("5.5");
    let source = c.source();
    assert_eq!(source["from"], OPEN);
    assert_npc(&source, 4, 5.5);
    let note = source["note"].as_str().unwrap();
    assert!(
        note.contains("unsaved edits") && note.contains(r"Map\3.svmap"),
        "{note}"
    );
    assert_eq!(
        std::fs::read(&file).unwrap(),
        npc_map(4, 2.0),
        "nothing saved"
    );

    close_table(&c.state, table, false).unwrap();
    let source = c.source();
    assert_eq!(source["from"], SAVED, "closed");
    assert_npc(&source, 4, 2.0);
}

/// Made-up map 3 with an NPC of each `(type, id)`, each at (2, 0, 3).
fn npcs_map(rows: &[(u32, u32)]) -> Vec<u8> {
    let mut given = svmap::read(&map(8)).unwrap();
    let npc = |&(kind, id)| Npc {
        kind,
        id,
        points: vec![[2.0, 0.0, 3.0, 1.5]],
    };
    given.npcs = rows.iter().map(npc).collect();
    svmap::write(&given)
}

/// A linked old server's `NpcQuest.SData` gives each NPC row what the hide rule reads, in the game view's
/// source and in the Server maps page's view of the same file; without it every NPC is shown, in words.
#[test]
fn a_linked_servers_npc_table_gives_each_row_its_record() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    let data = c.link(Some(&npcs_map(&[(1, 1), (3, 1), (3, 3), (5, 1)])));
    let without = c.source();
    let words = without["hiddenShown"].as_str().unwrap();
    assert!(words.contains("NpcQuest.SData"), "{words}");
    assert!((0..4).all(|i| without["npcs"][i].get("record").is_none()));

    let sealed = studio_formats::sdata::envelope::seal(&table().write()).unwrap();
    std::fs::write(data.join("NpcQuest.SData"), sealed).unwrap();
    let records = |page: &Value| -> Vec<Option<Value>> {
        (0..4)
            .map(|i| page["npcs"][i].get("record").cloned())
            .collect()
    };
    let want = [
        Some(json!([1, 7, null])),
        Some(json!([1, null, 7])),
        Some(json!([1, null, null])),
        None,
    ];
    let with = c.source();
    assert_eq!(with.get("hiddenShown"), None);
    assert_eq!(records(&with), want);

    let table_id = open_file(&c.state, &data.join("Map").join("3.svmap"))
        .unwrap()
        .table_id;
    let view = crate::server_maps::view::view(&c.state, table_id).unwrap();
    let view = serde_json::to_value(view).unwrap();
    assert_eq!(view.get("hiddenShown"), None);
    assert_eq!(
        records(&view),
        want,
        "the Server maps page's view of the linked file"
    );
}

/// The client's copy is read from the change list when it holds one.
#[test]
fn the_clients_copy_is_read_from_the_change_list() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    let entry = c.entry(r"world\3.svmap").entry;
    let part = crate::legacy::tables::Part {
        entry,
        was: studio_formats::crypto::sha256(&npc_map(1, 7.0)),
        bytes: npc_map(6, 4.0),
    };
    crate::legacy::tables::stage_files(&c.state, c.id, vec![part]).unwrap();
    let source = c.source();
    assert_eq!(source["from"], CLIENT_COPY);
    assert_npc(&source, 6, 4.0);
}

/// An NPC row with no point gives no place (nulls), never a made-up one.
#[test]
fn an_npc_with_no_point_has_no_place() {
    let mut given = svmap::read(&map(8)).unwrap();
    given.npcs = vec![Npc {
        kind: 1,
        id: 2,
        points: Vec::new(),
    }];
    let c = Client::new(vec![("3.svmap", svmap::write(&given))]);
    let npc = &c.source()["npcs"][0];
    let place: Vec<_> = ["x", "y", "z", "angle"].iter().map(|k| &npc[*k]).collect();
    assert!(place.iter().all(|v| v.is_null()), "{npc}");
}

/// An open document that no longer reads as a map is refused in words.
#[test]
fn an_open_document_that_does_not_read_is_refused_in_words() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    let data = c.link(Some(&npc_map(4, 2.0)));
    let table = open_file(&c.state, &data.join("Map").join("3.svmap"))
        .unwrap()
        .table_id;
    {
        let mut tables = c.state.tables();
        let doc = tables.get_mut(&table).unwrap();
        let x = steps(&["npcs", "0", "points", "0", "x"]);
        doc.session.set(&x, "5.5").unwrap();
        doc.file.as_mut().unwrap().data.opened = std::sync::Arc::from(b"junk".as_slice());
    }
    let words = c.refusal(c.three());
    assert!(
        words.contains("unsaved edits") && words.contains("cannot be read"),
        "{words}"
    );
}

/// A `Map` folder that is a junction to a folder outside the Data folder is refused by the path
/// guard, in its words, before anything there is looked at; a missing file still says it is missing.
#[test]
fn a_map_folder_leading_out_of_the_data_folder_is_refused() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    let data = c.link(None);
    std::fs::remove_dir(data.join("Map")).unwrap();
    let outside = c.dir.path().join("Outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("3.svmap"), npc_map(5, 1.0)).unwrap();
    super::file_more_tests::junction(&data.join("Map"), &outside);
    let words = c.refusal(c.three());
    assert!(
        words.contains("is not a file of the server's Data folder"),
        "{words}"
    );
    assert!(!words.contains(NOT_MAP_INI), "not called missing: {words}");
}

/// The walls go to the page once per map and source, in binary, a bit for each cell; the same with a
/// linked server's map as with the client's copy.
#[test]
fn the_walls_go_on_their_own_in_binary() {
    let c = Client::new(vec![("3.svmap", npc_map(1, 7.0))]);
    assert_eq!(actor_walls(&c.state, c.three()).unwrap(), vec![0u8; 8]);
    c.link(Some(&npc_map(4, 2.0)));
    assert_eq!(actor_walls(&c.state, c.three()).unwrap(), vec![0u8; 8]);
}

/// (plan review): the old client's monster names by mob id, from the studio's own reader of its monster table, for
/// the page to compare with the templates the view tool drew; a mob id the table does not name has none.
#[test]
fn the_clients_monster_names_go_with_its_map() {
    let monsters = client_monsters();
    let c = Client::with(
        vec![("3.svmap", npc_map(1, 7.0))],
        vec![("Monster", vec![("Monster.SData", monsters)])],
    );
    assert_eq!(c.source()["names"], json!({"1": "Client Wolf"}));
}

/// `Monster\Monster.SData`: monster 0 "Wolf", monster 1 "Client Wolf".
fn client_monsters() -> Vec<u8> {
    let monster = |name: &str| MonsterRecord {
        name: name.as_bytes().to_vec(),
        tail: [0u8; TAIL],
    };
    let file = MonsterFile {
        monsters: vec![monster("Wolf"), monster("Client Wolf")],
        colours: Vec::new(),
    };
    envelope::seal(&file.write()).unwrap()
}

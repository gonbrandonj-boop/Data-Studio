use std::fs;
use std::path::PathBuf;

use studio_formats::world::svmap::{self, MonsterArea, Portal, ServerMap};

use super::*;
use crate::commands::table_files::{FileSaved, open_file, save_file};
use crate::commands::tables::{TableInfo, validate};
use crate::error::CommandResult;
use crate::test_support::steps;

pub(crate) const COUNT: [&str; 5] = ["monster_areas", "0", "monsters", "0", "count"];

/// A map of 8 x 8 cells: one area with monsters 1 and 2, one portal. `size` tells maps apart.
pub(crate) fn map(size: u32) -> Vec<u8> {
    svmap::write(&ServerMap {
        size,
        walls: vec![0; (size * size / 8) as usize],
        objects: Vec::new(),
        ladders: vec![[f32::from_bits(0x7fc0_1234), -0.0, 1.0]],
        areas: vec![MonsterArea {
            corners: [1.0, 0.0, 1.0, 5.5, 0.0, 4.0],
            monsters: vec![(1, 3), (2, 1)],
        }],
        npcs: Vec::new(),
        portals: vec![Portal {
            at: [2.0, 0.0, 2.0],
            faction: 0,
            min_level: 1,
            max_level: 60,
            map: 1,
            to: [1.0, 0.0, 1.0],
        }],
        respawns: Vec::new(),
        named: Vec::new(),
    })
}

/// Server maps in a folder of their own, and a studio without a project whose settings folder is beside them.
pub(crate) struct Game {
    // Dropped first: a hub or a world it holds lets the folder go before the folder is removed.
    pub(crate) state: AppState,
    dir: tempfile::TempDir,
}

impl Game {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.settings = Some(dir.path().join("settings"));
        let game = Self { dir, state };
        game.add("maps");
        game
    }

    pub(crate) fn at(&self, path: &str) -> PathBuf {
        path.split('/')
            .fold(self.dir.path().to_owned(), |at, part| at.join(part))
    }

    /// A folder with maps 1, 2 and 80.
    pub(crate) fn add(&self, name: &str) {
        let root = self.at(name);
        fs::create_dir_all(&root).unwrap();
        for number in [1, 2, 80] {
            fs::write(root.join(format!("{number}.svmap")), map(8)).unwrap();
        }
    }

    pub(crate) fn open(&self, path: &str) -> TableInfo {
        open_file(&self.state, &self.at(path)).unwrap()
    }

    pub(crate) fn edit(&self, id: u64, path: &[&str], text: &str) -> studio_formats::Result<()> {
        let mut tables = self.state.tables();
        tables.get_mut(&id).unwrap().session.set(&steps(path), text)
    }

    pub(crate) fn dirty(&self, id: u64) -> bool {
        self.state.tables()[&id].session.dirty()
    }

    pub(crate) fn save(&self, id: u64) -> CommandResult<FileSaved> {
        save_file(&self.state, id)
    }
}

pub(crate) const MAP_2: &str = "maps/2.svmap";

#[test]
fn a_backups_folder_is_named_by_the_time() {
    let second = std::time::Duration::from_secs(1_796_762_375);
    let time = time_text(SystemTime::UNIX_EPOCH + second);
    assert_eq!(time, "2026-12-08 20-39-35 UTC");
}

#[test]
fn a_map_elsewhere_keeps_a_bak_beside_it() {
    let g = Game::new();
    let path = g.at("copies/2.svmap");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, map(8)).unwrap();
    let info = g.open("copies/2.svmap");
    assert_eq!(
        (info.title.as_str(), info.schema_id.as_str()),
        ("2.svmap", "vMAP")
    );
    g.edit(info.table_id, &["portals", "0", "map"], "4")
        .unwrap();
    let saved = g.save(info.table_id).unwrap();
    assert!(!saved.backups[0].to_string_lossy().contains('?'));
    assert!(fs::read(&saved.backups[0]).unwrap() == map(8));
    assert!(fs::read(g.at("copies/2.svmap.bak")).unwrap() == map(8));
    assert_eq!(
        svmap::read(&fs::read(&path).unwrap()).unwrap().portals[0].map,
        4
    );
}

#[test]
fn the_page_shows_an_edit_and_who_an_area_is_for() {
    let g = Game::new();
    let id = g.open(MAP_2).table_id;
    g.edit(id, &COUNT, "7").unwrap();
    g.edit(id, &["portals", "0", "min_level"], "0").unwrap();
    g.edit(id, &["portals", "0", "max_level"], "0").unwrap();
    {
        let mut tables = g.state.tables();
        let s = &mut tables.get_mut(&id).unwrap().session;
        for _ in 0..4 {
            s.insert_row(&steps(&["respawn_areas"]), None, None)
                .unwrap();
        }
    }
    for (row, faction) in [("1", "1"), ("2", "2"), ("3", "9")] {
        g.edit(id, &["respawn_areas", row, "faction"], faction)
            .unwrap();
    }
    let page = view::view(&g.state, id).unwrap();
    assert_eq!(page.areas[0].count, 8);
    assert_eq!(page.portals[0].text, "to map 1, any level");
    let who: Vec<_> = page.respawns.iter().map(|r| &*r.text).collect();
    assert_eq!(
        who,
        ["for Light and Fury", "for Light", "for Fury", "for nobody"]
    );
    assert_eq!(page.issues.len(), validate(&g.state, id).unwrap().len());
}

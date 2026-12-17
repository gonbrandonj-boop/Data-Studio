//! The server's checks on open maps: Check, Save and Save a copy.

use std::fs;

use studio_formats::tables::Issue;
use studio_formats::world::svmap::{self, RespawnArea};

use super::tests::{COUNT, Game, MAP_2, map};
use crate::commands::tables::validate;

impl Game {
    fn check(&self, id: u64) -> Vec<Issue> {
        validate(&self.state, id).unwrap()
    }

    fn errors(&self, id: u64) -> Vec<String> {
        let found = self.check(id).into_iter();
        let errors = found.filter(|i| i.severity == "error");
        errors.map(|i| i.message).collect()
    }

    fn says(&self, id: u64, what: &str) -> usize {
        let found = self.check(id);
        found.iter().filter(|i| i.message.contains(what)).count()
    }

    /// Map 2 with a respawn area.
    fn with_respawn(&self) {
        let mut with = svmap::read(&map(8)).unwrap();
        with.respawns.push(RespawnArea {
            faction: 0,
            unread: 0,
            boxes: vec![[1.0, 0.0, 1.0, 4.0, 0.0, 4.0]],
        });
        fs::write(self.at(MAP_2), svmap::write(&with)).unwrap();
    }
}

#[test]
fn a_typed_nan_or_inf_or_too_many_monsters_is_not_saved_and_its_row_is_named() {
    let g = Game::new();
    g.with_respawn();
    let before = fs::read(g.at(MAP_2)).unwrap();
    let id = g.open(MAP_2).table_id;
    let area = "Monster areas row 0: x1 ";
    let boxed = "Respawn areas row 0, Boxes row 0: x1 ";
    let x1 = ["monster_areas", "0", "x1"];
    let box_x1 = ["respawn_areas", "0", "boxes", "0", "x1"];
    for (at, text, row) in [
        (&x1[..], "nan", area),
        (&x1, "inf", area),
        (&x1, "-inf", area),
        (&box_x1, "nan", boxed),
        (
            &COUNT,
            "4000000000",
            "Monster areas row 0, Monsters row 0: ",
        ),
    ] {
        g.edit(id, at, text).unwrap();
        let refused = g.save(id).unwrap_err().message;
        assert!(refused.contains(row), "{text}: {refused}");
        assert!(g.errors(id)[0].starts_with(row), "{text}");
        assert!(g.dirty(id), "the edit stays");
        assert!(fs::read(g.at(MAP_2)).unwrap() == before);
        assert!(!g.at("settings").exists(), "nothing was written");
        let mut tables = g.state.tables();
        tables.get_mut(&id).unwrap().session.undo().unwrap();
    }
    g.edit(id, &COUNT, "4").unwrap();
    g.save(id).unwrap();
}

#[test]
fn an_old_error_is_shown_and_does_not_block_another_change() {
    let g = Game::new();
    // The map's ladder is at x NaN: an error it was opened with.
    let id = g.open(MAP_2).table_id;
    assert_eq!(g.errors(id), [""; 0]);
    assert_eq!(g.says(id, "Ladders row"), 1);
    g.edit(id, &COUNT, "4").unwrap();
    // The save's message counts what is new.
    let saved = g.save(id).unwrap();
    assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
    assert_eq!(saved.already, 1);
    g.edit(id, &["monster_areas", "0", "x1"], "nan").unwrap();
    let refused = g.save(id).unwrap_err().message;
    assert!(refused.contains("Monster areas row 0"), "{refused}");
}

use std::fs;

use studio_formats::world::svmap;

use super::*;
use crate::server_maps::tests::{Game, MAP_2, map};

fn walls_on_disk(g: &Game) -> Vec<u8> {
    svmap::read(&fs::read(g.at(MAP_2)).unwrap()).unwrap().walls
}

#[test]
fn a_stroke_is_kept_unsaved_and_the_save_writes_it_with_the_rows() {
    let g = Game::new();
    let id = g.open(MAP_2).table_id;
    let state = paint(&g.state, id, &[0, 9], &[]).unwrap();
    assert!(state.dirty, "a painted map has something to save");
    assert_eq!(walls_now(&g.state, id).unwrap().1[..2], [1, 2]);
    assert_eq!(
        walls_on_disk(&g),
        vec![0; 8],
        "nothing is written before Save"
    );
    // A row edited after the stroke goes with it.
    g.edit(id, &["portals", "0", "map"], "4").unwrap();
    let saved = g.save(id).unwrap();
    assert_eq!(walls_on_disk(&g)[..2], [1, 2]);
    assert_eq!(
        svmap::read(&fs::read(g.at(MAP_2)).unwrap())
            .unwrap()
            .portals[0]
            .map,
        4
    );
    // The backup is the file as it was opened.
    assert!(fs::read(&saved.backups[0]).unwrap() == map(8));
    assert!(!g.dirty(id));
    // Undone by the inverse stroke, and saved again: the file is back as it was but for the portal.
    paint(&g.state, id, &[], &[0, 9]).unwrap();
    g.edit(id, &["portals", "0", "map"], "1").unwrap();
    g.save(id).unwrap();
    assert!(fs::read(g.at(MAP_2)).unwrap() == map(8));
}

#[test]
fn a_stroke_off_the_map_changes_nothing() {
    let g = Game::new();
    let id = g.open(MAP_2).table_id;
    assert!(paint(&g.state, id, &[3], &[64]).is_err());
    assert_eq!(walls_now(&g.state, id).unwrap().1, vec![0; 8]);
    assert!(!g.dirty(id));
    // A stroke that changes nothing leaves the map as saved.
    paint(&g.state, id, &[], &[3]).unwrap();
    assert!(!g.dirty(id));
}

#[test]
fn reach_and_pockets_read_the_painted_walls() {
    let g = Game::new();
    let id = g.open(MAP_2).table_id;
    // A wall across x = 3 of the 8 x 8 map.
    let fence: Vec<u32> = (0..8).map(|z| 3 + z * 8).collect();
    paint(&g.state, id, &fence, &[]).unwrap();
    let r = reach(&g.state, id, (1, 1), (6, 1)).unwrap();
    assert!(!r.sees && !r.chases && r.path.is_none());
    assert_eq!(r.last, (2, 1));
    let p = pockets(&g.state, id).unwrap();
    assert_eq!((p.pieces, p.main, p.pockets.len()), (2, 32, 1));
    assert_eq!(p.pockets[0].cells, 24);
}

#[test]
fn players_walls_come_from_the_linked_servers_folder_only() {
    let g = Game::new();
    let id = g.open(MAP_2).table_id;
    // No linked server: none, and no error.
    assert_eq!(player_walls(&g.state, id).unwrap(), None);
}

#[test]
fn a_stroke_is_one_undo_step_of_the_table_and_undone_it_leaves_the_map_clean() {
    let g = Game::new();
    let id = g.open(MAP_2).table_id;
    let step = |redo: bool| {
        let mut tables = g.state.tables();
        let s = &mut tables.get_mut(&id).unwrap().session;
        if redo { s.redo() } else { s.undo() }.unwrap()
    };
    paint(&g.state, id, &[0, 9], &[]).unwrap();
    g.edit(id, &["portals", "0", "map"], "4").unwrap();
    assert!(step(false), "the row's edit");
    assert!(step(false), "the stroke");
    assert_eq!(walls_now(&g.state, id).unwrap().1, vec![0; 8]);
    assert!(!g.dirty(id), "every edit undone: nothing to save");
    assert!(step(true));
    assert_eq!(walls_now(&g.state, id).unwrap().1[..2], [1, 2]);
    assert!(g.dirty(id));
    // Revert takes the stroke back as well.
    let seen = g.state.tables()[&id].session.revision();
    g.state
        .tables()
        .get_mut(&id)
        .unwrap()
        .session
        .revert_all(seen)
        .unwrap();
    assert_eq!(walls_now(&g.state, id).unwrap().1, vec![0; 8]);
    assert!(!g.dirty(id));
}

#[test]
fn an_edit_made_on_a_view_read_before_the_tables_last_change_is_refused() {
    let g = Game::new();
    let id = g.open(MAP_2).table_id;
    let seen = g.state.tables()[&id].session.revision();
    let shown = |seen| {
        crate::commands::tables::with_doc(&g.state, id, |doc| {
            crate::commands::tables::shown_at(doc, seen)
        })
    };
    assert!(shown(Some(seen)).is_ok());
    g.edit(id, &["portals", "0", "map"], "4").unwrap();
    assert_eq!(shown(Some(seen)).unwrap_err().code, "conflict");
    assert!(shown(None).is_ok());
}

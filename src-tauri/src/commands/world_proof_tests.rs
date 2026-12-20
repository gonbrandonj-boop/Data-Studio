#![allow(clippy::unwrap_used)]

use studio_world::How;

use super::*;
use crate::commands::world_store::record;
use crate::server_maps::tests::{Game, MAP_2};

/// A map of a server folder with no client, its history kept in the profile.
fn opened() -> (Game, MapRef) {
    let mut g = Game::new();
    g.state.profile = Some(g.at("profile"));
    let table_id = g.open(MAP_2).table_id;
    let map = serde_json::from_value(serde_json::json!({ "tableId": table_id })).unwrap();
    (g, map)
}

#[test]
fn a_saved_portal_edit_marks_the_map_red_and_shows_in_the_diff_until_walked() {
    let (g, m) = opened();
    let first = record(&g.state, m).unwrap().entry.unwrap();
    let walked = Walked::new(folder(&g.state, m).unwrap());
    assert!(!walked.mark().unwrap().red(), "the first look is no edit");
    assert!(
        diff(&g.state, m, first.id, None).unwrap()[0]
            .items
            .is_empty()
    );

    g.edit(m.table_id, &["portals", "0", "map"], "4").unwrap();
    // The map now, with its edit not saved, is compared already.
    let now = diff(&g.state, m, first.id, None).unwrap();
    assert_eq!(now.len(), 1, "a server folder's map has no client half");
    let item = &now[0].items[0];
    assert_eq!(
        (item.list.as_str(), item.row, item.how),
        ("portals", Some(0), How::Changed)
    );
    assert!(item.to.is_some() && item.from == item.to);

    g.save(m.table_id).unwrap();
    let saved = record(&g.state, m).unwrap().entry.unwrap();
    let mark = walked.mark().unwrap();
    assert!(mark.red());
    assert_eq!(mark.what, ["portals"]);
    assert_eq!(
        diff(&g.state, m, first.id, Some(saved.id)).unwrap()[0]
            .items
            .len(),
        1
    );
    assert!(!walked.walked(now_ms()).unwrap().red());
}

#[test]
fn spots_are_kept_in_the_maps_folder() {
    let (g, m) = opened();
    let spots = spots_of(&g.state, m).unwrap();
    spots
        .add("Gate", [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0])
        .unwrap();
    assert_eq!(spots_of(&g.state, m).unwrap().list().unwrap().len(), 1);
    assert!(folder(&g.state, m).unwrap().join("spots.json").exists());
}

#[test]
fn a_spoiled_walked_mark_is_written_anew_red_and_the_user_told() {
    let (g, m) = opened();
    record(&g.state, m).unwrap();
    let dir = folder(&g.state, m).unwrap();
    std::fs::write(dir.join("walked.json"), b"not a mark").unwrap();
    g.edit(m.table_id, &["portals", "0", "map"], "4").unwrap();
    g.save(m.table_id).unwrap();
    let r = record(&g.state, m).unwrap();
    assert!(r.entry.is_some(), "the save is in the history");
    assert!(r.note.unwrap().contains("written anew"));
    let mark = Walked::new(dir).mark().unwrap();
    assert!(mark.red());
    assert_eq!(mark.what, ["portals"]);
}

#[test]
fn two_world_files_are_compared_by_the_files_their_rows_name_and_what_went_away_is_given_as_it_stood()
 {
    use crate::legacy::map_edit_tests::field_with;
    // The same two buildings, their names stored the other way round: nothing is different.
    let before = field_with(false, &[b"house.smod", b"inn.smod"], &[(0, 1.0), (1, 2.0)]);
    let swapped = field_with(false, &[b"inn.smod", b"House.SMOD"], &[(1, 1.0), (0, 2.0)]);
    let same = compared(Half::Client, &before, &swapped);
    assert_eq!((same.items.len(), same.problem), (0, None));

    // The inn is gone and a tower stands elsewhere.
    let after = field_with(
        false,
        &[b"house.smod", b"tower.smod"],
        &[(0, 1.0), (1, 1.5)],
    );
    let d = compared(Half::Client, &before, &after);
    let hows: Vec<_> = d.items.iter().map(|m| (m.how, m.row)).collect();
    assert_eq!(hows, [(How::Appeared, Some(1)), (How::Gone, Some(1))]);
    let files: Vec<_> = d.ghosts.iter().map(|g| (g.item, g.file.as_str())).collect();
    assert_eq!(
        files,
        [
            (0, r"Entity\Building\tower.smod"),
            (1, r"Entity\Building\inn.smod")
        ]
    );
    // The tower as it stands now, the inn as it stood.
    assert_eq!(d.ghosts[0].placement[0], 1.5);
    assert_eq!(
        d.ghosts[1].placement,
        [2.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]
    );

    // A file that is no world file is said, and nothing is made up.
    let bad = compared(Half::Client, b"not a world", &after);
    assert!(bad.problem.unwrap().contains("cannot be compared"));
    assert!(bad.items.is_empty() && bad.ghosts.is_empty());
}

#[test]
fn a_world_file_on_disk_is_compared_with_the_map_only_when_it_is_one() {
    let (g, m) = opened();
    let missing = Other::File {
        path: g.at("none.wld").to_string_lossy().into_owned(),
    };
    let e = diff_with(&g.state, m, &missing, None).unwrap_err();
    assert!(e.message.contains("cannot be read"), "{}", e.message);
    let dir = Other::File {
        path: g.at("profile").to_string_lossy().into_owned(),
    };
    std::fs::create_dir_all(g.at("profile")).unwrap();
    let e = diff_with(&g.state, m, &dir, None).unwrap_err();
    assert!(e.message.contains("is not a file"), "{}", e.message);
    // This map is a server folder's: it has no client's map to compare a world file with.
    let path = g.at("other.wld");
    std::fs::write(&path, crate::legacy::map_edit_tests::field(false)).unwrap();
    let file = Other::File {
        path: path.to_string_lossy().into_owned(),
    };
    let e = diff_with(&g.state, m, &file, None).unwrap_err();
    assert!(e.message.contains("no client's map"), "{}", e.message);
}

//! The references a map holds ([`super`]), on maps made here.

use super::*;

/// A made-up set of references: two world files and one server map.
fn made() -> MapRefs {
    let file = |title: &str, kind, entry| MapFile {
        title: title.to_owned(),
        kind,
        archive_id: Some(1),
        entry: Some(entry),
        format_id: None,
    };
    let npc = |kind: u64, id: u64| (Target::Npc, kind << 16 | id);
    let mut out = MapRefs {
        disk: Vec::new(),
        folders: Vec::new(),
        files: vec![
            file(r"world\1.wld", MapKind::World, 10),
            file(r"world\2.wld", MapKind::World, 11),
            file("1.svmap", MapKind::Server, 12),
        ],
        refs: vec![
            (0, npc(1, 5), "NPC place 0".into()),
            (0, npc(1, 5), "NPC place 3".into()),
            (0, npc(2, 5), "NPC place 1".into()),
            (1, npc(1, 5), "NPC place 0".into()),
            (2, (Target::Monster, 7), "areas 0 monsters 0 mob_id".into()),
            (2, npc(1, 5), "npcs 0".into()),
        ],
        by_node: HashMap::new(),
        by_file: HashMap::new(),
        unread: Vec::new(),
        server: ServerSide::default(),
        worlds: 2,
    };
    for (i, (file, node, _)) in out.refs.iter().enumerate() {
        out.by_node.entry(*node).or_default().push(i as u32);
        out.by_file.entry(*file).or_default().push(i as u32);
    }
    out
}

/// A record is named by the maps that place it, each once with how often; a record of the same number and
/// another type is another record, and one no map places is named by none.
#[test]
fn a_record_is_named_by_the_maps_that_place_it_and_by_no_other() {
    let maps = made();
    let of = |node| {
        let found = maps.of(node);
        let line = |l: &MapLine| (found.maps[l.map].title.clone(), l.times);
        (
            found.lines.iter().map(line).collect::<Vec<_>>(),
            found.found,
        )
    };
    let title = |t: &str| t.to_owned();
    assert_eq!(
        of((Target::Npc, 1 << 16 | 5)),
        (
            vec![
                (title(r"world\1.wld"), 2),
                (title(r"world\2.wld"), 1),
                (title("1.svmap"), 1)
            ],
            3
        )
    );
    assert_eq!(
        of((Target::Npc, 2 << 16 | 5)),
        (vec![(title(r"world\1.wld"), 1)], 1)
    );
    assert_eq!(of((Target::Monster, 7)), (vec![(title("1.svmap"), 1)], 1));
    // The same number as a monster's, of another kind; and an NPC nothing places.
    assert_eq!(of((Target::Npc, 7)), (Vec::new(), 0));
    assert_eq!(of((Target::Npc, 1 << 16 | 6)), (Vec::new(), 0));
    let first = maps.of((Target::Npc, 1 << 16 | 5));
    assert_eq!(first.lines[0].places, ["NPC place 0", "NPC place 3"]);
    assert_eq!((first.worlds, first.server.linked), (2, false));
}

/// A server's map names its monsters and the maps its portals lead to, by the rules of the server map: what the
/// map made for the server-map tests holds (monsters 1 and 2 in one area, one portal to map 1, no NPC) is what is
/// read from its bytes, no more.
#[test]
fn a_server_maps_bytes_name_what_its_rules_say() {
    let bytes = crate::server_maps::tests::map(8);
    let found = server_refs(&bytes).unwrap();
    let nodes: Vec<Node> = found.iter().map(|f| f.0).collect();
    let expected = [(Target::Monster, 1), (Target::Monster, 2), (Target::Map, 1)];
    assert_eq!(nodes.len(), expected.len());
    assert!(expected.iter().all(|e| nodes.contains(e)), "{nodes:?}");
    // Bytes that are no map are refused, and name nothing.
    assert!(server_refs(b"not a map").is_err());
    assert!(world_refs(b"not a world", Some(false)).is_err());
}

/// A map the change list adds was read from no file yet, and one it deletes is still read from the client's: both
/// are named as not read, so the answer is not called whole. Files that are no maps, and maps the list leaves
/// alone, are not named.
#[test]
fn the_maps_a_change_list_adds_or_deletes_are_named_as_not_read() {
    let own = [(10, r"world\1.wld"), (11, r"world\2.wld"), (12, "1.svmap")];
    let added = [r"World\9.WLD", r"Item\sword.3DO", "9.SvMap"].map(str::to_owned);
    let named = listed_maps(&own, added.into_iter(), &|entry| entry == 11);
    let titles: Vec<&str> = named.iter().map(|u| u.title.as_str()).collect();
    assert_eq!(titles, [r"World\9.WLD", "9.SvMap", r"world\2.wld"]);
    assert!(named[0].why.contains("adds this map"));
    assert!(named[2].why.contains("deletes this map"));
    assert!(listed_maps(&own, std::iter::empty(), &|_| false).is_empty());
}

/// A folder of the linked server's data that could not be read is named with why, as what was not looked at.
#[test]
fn a_server_folder_that_could_not_be_read_is_named() {
    let said = folder_unread(r"Map\Old (Access is denied.)".to_owned());
    assert_eq!(said.title, r"Map\Old (Access is denied.)");
    assert!(said.why.contains("were not looked at"));
    // A folder that reads again is a change, also where it holds no map: what was read is then read anew.
    let was = [said.title];
    assert!(same_folders(&was, &was));
    assert!(!same_folders(&was, &[]));
    assert!(!same_folders(&[], &was));
}

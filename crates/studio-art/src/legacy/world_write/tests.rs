//! Synthetic `.wld` and `.zon` edits: each edit changes only its own bytes, the client still reads
//! the file, and what the client would refuse is refused in its words with nothing changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::legacy::world::read_wld;
use crate::legacy::zone;

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend(b);
        self
    }
    fn u(&mut self, v: u32) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    fn i(&mut self, v: i32) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    fn f(&mut self, v: &[f32]) -> &mut Self {
        v.iter().for_each(|x| {
            self.0.extend(x.to_le_bytes());
        });
        self
    }
    fn name(&mut self, t: &[u8]) -> &mut Self {
        let mut field = [0u8; 256];
        field[..t.len()].copy_from_slice(t);
        self.raw(&field)
    }
    fn names(&mut self, list: &[&[u8]]) -> &mut Self {
        self.u(list.len() as u32);
        list.iter().for_each(|n| {
            self.name(n);
        });
        self
    }
    fn zeros(&mut self, n: usize) -> &mut Self {
        self.raw(&vec![0; n])
    }
}

/// A placement at `(p, 0, p)`, facing +z, up +y.
fn place(p: f32) -> [f32; 9] {
    [p, 0.0, p, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]
}

/// A field of extent 4 (3 samples a side): two buildings placed three times, a tree, a MANI row on building 0, an
/// effect, an object, music and sound zones, a portal, `spawns` after it, a named area and an NPC with two patrol
/// points. `episode8`: Episode 8's lists between the effects and the objects.
pub(super) fn field(episode8: bool) -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"FLD\0").u(4);
    for h in 0..9u32 {
        w.raw(&((h * 100) as u16).to_le_bytes());
    }
    w.zeros(9)
        .u(1)
        .name(b"grass.tga")
        .f(&[8.0])
        .name(b"")
        .name(b"lake");
    w.names(&[b"house.smod", b"tower.smod"])
        .u(3)
        .u(0)
        .f(&place(1.0))
        .u(1)
        .f(&place(2.0))
        .u(0)
        .f(&place(3.0));
    w.names(&[]).u(0);
    w.names(&[b"oak.smod"]).u(1).u(0).f(&place(4.0));
    for _ in 3..7 {
        w.u(0).u(0);
    }
    w.names(&[b"door.mani"]).u(1).i(0).i(0).f(&place(5.0));
    w.name(b"map.eft").u(1).f(&place(6.0)).i(3);
    match episode8 {
        true => w.names(&[b"crate.smod"]).u(1).zeros(76).u(0),
        false => w.zeros(12),
    };
    w.names(&[b"ladder.smod"]).u(1).i(0).f(&place(7.0));
    w.names(&[b"field.wav"])
        .u(1)
        .f(&[0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 0.5])
        .u(0)
        .i(7);
    w.names(&[b"bird.wav"]).u(1).f(&[0.0; 6]).u(2).i(0).i(-1);
    w.u(1).u(0).f(&[6.0, 0.0, 6.0, 3.0]);
    w.u(1).zeros(28);
    w.u(1)
        .f(&[0.0, 0.0, 0.0, 4.0, 4.0, 4.0, 1.5])
        .zeros(512)
        .raw(&[7, 2, 0, 0])
        .f(&[100.0, 0.0, 200.0]);
    w.u(3).u(0).u(2).zeros(72).u(1).zeros(36);
    w.u(1)
        .f(&[0.0, 0.0, 0.0, 8.0, 8.0, 8.0, 0.25])
        .name(b"Town")
        .zeros(256)
        .u(0)
        .zeros(4);
    w.u(3).u(1).u(5).f(&[9.0, 0.0, 9.0]).zeros(4).u(2).zeros(24);
    w.name(b"sky1").name(b"cloud").name(b"");
    w.f(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9])
        .f(&[10.0, 200.0]);
    w.0
}

const FIELD: Form = Form::World { episode8: false };

/// The offsets where `a` and `b` differ (same length).
fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

fn n(text: &str) -> Value<'_> {
    Value::Number(text)
}

#[test]
fn a_moved_place_changes_only_its_bytes() {
    let before = field(false);
    let mut bytes = before.clone();
    assert!(set(FIELD, &mut bytes, "place0", 1, "x", n("7.5")).unwrap());
    let at = map(FIELD, &before).unwrap().list("place0").unwrap().rows[1] + 4;
    let changed = diff(&before, &bytes);
    assert!(
        !changed.is_empty() && changed.iter().all(|i| (at..at + 4).contains(i)),
        "{changed:?}"
    );
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(w.placements[0].rows[1].placement.position.x, 7.5);
    // The value it holds already changes nothing.
    assert!(!set(FIELD, &mut bytes, "place0", 1, "x", n("7.5")).unwrap());
}

#[test]
fn every_value_set_to_itself_changes_no_byte_by_either_rule() {
    for episode8 in [false, true] {
        let form = Form::World { episode8 };
        let before = field(episode8);
        let mut bytes = before.clone();
        let m = map(form, &before).unwrap();
        let counts: Vec<(&str, usize)> = m.lists.iter().map(|l| (l.key, l.rows.len())).collect();
        assert_eq!(
            counts,
            [
                ("place0", 3),
                ("place1", 0),
                ("place2", 1),
                ("place3", 0),
                ("place4", 0),
                ("place5", 0),
                ("place6", 0),
                ("mani", 1),
                ("effects", 1),
                ("objects", 1),
                ("music", 1),
                ("soundZones", 1),
                ("sounds", 1),
                ("portals", 1),
                ("spawns", 3),
                ("areas", 1),
                ("npcs", 1),
                ("fogColour", 1),
                ("fog", 1),
            ]
        );
        for l in &m.lists {
            for (r, &at) in l.rows.iter().enumerate() {
                for c in l.columns {
                    let value = match cell(&before, at, c) {
                        Cell::Number(t) => set(form, &mut bytes, l.key, r, c.key, n(&t)),
                        Cell::Text(t) => set(form, &mut bytes, l.key, r, c.key, Value::Text(&t)),
                    };
                    assert!(!value.unwrap(), "{} {r} {}", l.key, c.key);
                }
            }
        }
        assert_eq!(bytes, before);
    }
}

#[test]
fn portals_areas_npcs_and_spawns_change_in_place() {
    let before = field(false);
    let mut bytes = before.clone();
    // The made-up row's map is 519: all four bytes are the map, in every episode.
    let shown = map(FIELD, &before).unwrap();
    let portals = shown.list("portals").unwrap();
    let to = portals.columns.iter().find(|c| c.key == "map").unwrap();
    assert_eq!(
        cell(&before, portals.rows[0], to),
        Cell::Number("519".into())
    );
    set(FIELD, &mut bytes, "portals", 0, "map", n("12")).unwrap();
    set(FIELD, &mut bytes, "portals", 0, "toX", n("-5")).unwrap();
    set(
        FIELD,
        &mut bytes,
        "areas",
        0,
        "name",
        Value::Text(b"Harbour"),
    )
    .unwrap();
    set(FIELD, &mut bytes, "npcs", 0, "id", n("42")).unwrap();
    set(FIELD, &mut bytes, "spawns", 1, "w3", n("1065353217")).unwrap();
    assert_eq!(bytes.len(), before.len());
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(
        (
            w.portals.len(),
            w.portals[0].destination_map,
            w.portals[0].destination.x
        ),
        (1, 12, -5.0)
    );
    assert_eq!(
        (w.named_boxes.len(), w.named_boxes[0].name.as_slice()),
        (1, &b"Harbour"[..])
    );
    assert_eq!(w.npcs[0].id, 42);
    // Only those values' bytes: 4 + 4 + the name's slot + 4 + 4.
    assert!(diff(&before, &bytes).len() <= 4 + 4 + 256 + 4 + 4);
}

/// A1: a spawn record is its 36 bytes; the count of its group is no column, so no edit can make the groups not fit, and
/// a map whose groups do not fit is not written.
#[test]
fn the_count_of_a_spawn_group_is_not_a_value_and_groups_that_do_not_fit_are_refused() {
    for episode8 in [false, true] {
        let form = Form::World { episode8 };
        let bytes = field(episode8);
        let m = map(form, &bytes).unwrap();
        let spawns = m.list("spawns").unwrap();
        let first = spawns.count_at + 4 + 4 + 4;
        assert_eq!(spawns.rows, [first, first + 36, first + 72 + 4]);
        assert_eq!(spawns.columns.len() * 4, 36);
        let mut broken = bytes.clone();
        broken[first - 4..first].copy_from_slice(&999u32.to_le_bytes());
        assert!(map(form, &broken).is_err());
        let kept = broken.clone();
        assert!(set(form, &mut broken, "npcs", 0, "id", n("42")).is_err());
        assert_eq!(broken, kept);
    }
}

/// A2: the game gives up a map when one of its models does not open, and an empty name opens none.
#[test]
fn a_model_gets_no_empty_name_and_a_map_that_has_one_is_still_edited() {
    for episode8 in [false, true] {
        let mut bytes = field(episode8);
        for names in ["place0", "mani", "objects"] {
            let before = bytes.clone();
            let words = rename(episode8, &mut bytes, names, 0, b"")
                .unwrap_err()
                .to_string();
            assert!(words.contains("needs a file name"), "{names}: {words}");
            assert_eq!(bytes, before);
        }
        let place = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
        assert!(add_place(episode8, &mut bytes, "place0", b"", place).is_err());
        // A file that holds one already: everything else is edited.
        let slot = map(Form::World { episode8 }, &bytes)
            .unwrap()
            .name_list("place0")
            .unwrap()
            .slots[0];
        bytes[slot..slot + 256].fill(0);
        assert!(rename(episode8, &mut bytes, "place0", 1, b"b.smod").unwrap());
        assert!(!rename(episode8, &mut bytes, "place0", 0, b"").unwrap());
    }
}

/// A2: every model file the game opens with the map, in the folder it opens it from.
#[test]
fn the_model_files_of_a_map_are_those_the_game_opens() {
    let files = |episode8| -> Vec<String> {
        (model_files(&field(episode8), episode8).unwrap().iter())
            .map(|(folder, name)| format!("{folder}\\{}", String::from_utf8_lossy(name)))
            .collect()
    };
    let four = [
        r"Entity\Building\house.smod",
        r"Entity\Building\tower.smod",
        r"Entity\Tree\oak.smod",
        r"Entity\MAni\door.mani",
        r"Entity\Object\ladder.smod",
    ];
    assert_eq!(files(false), four);
    assert_eq!(
        files(true),
        [&four[..], &[r"Entity\Object\crate.smod"]].concat()
    );
}

#[test]
fn what_the_client_would_refuse_is_refused_in_its_words_and_changes_nothing() {
    let before = field(false);
    let mut bytes = before.clone();
    let words = |r: Result<bool>| r.unwrap_err().to_string();
    assert!(
        words(set(FIELD, &mut bytes, "place0", 0, "x", n("2000000")))
            .contains("Invalid asset scalar")
    );
    assert!(
        words(set(FIELD, &mut bytes, "place0", 0, "file", n("2")))
            .contains("Login object reference outside name array")
    );
    // Up nearly along forward: the basis passes the first test and its normalising throws.
    let mut tilted = before.clone();
    set(FIELD, &mut tilted, "place0", 0, "upX", n("0.0000005")).unwrap();
    set(FIELD, &mut tilted, "place0", 0, "forwardZ", n("1000")).unwrap();
    let kept = tilted.clone();
    assert_eq!(
        words(set(FIELD, &mut tilted, "place0", 0, "upY", n("0"))),
        "The map would not load after this edit: Degenerate login object placement"
    );
    assert_eq!(tilted, kept);
    assert!(
        words(set(FIELD, &mut bytes, "sounds", 0, "file", n("1")))
            .contains("ambient sound reference")
    );
    assert!(
        words(set(FIELD, &mut bytes, "portals", 0, "maxLevel", n("65536")))
            .contains("a whole number from 0 to 65535")
    );
    assert!(words(set(FIELD, &mut bytes, "place0", 0, "x", n("east"))).contains("not a number"));
    assert!(words(set(FIELD, &mut bytes, "place0", 9, "x", n("1"))).contains("no row 10"));
    assert_eq!(bytes, before);
}

#[test]
fn a_place_moved_and_turned_in_one_edit_changes_only_those_cells_all_or_none() {
    // A move in 3D sets x and z, a turn forward and up, each as one edit of one row.
    let before = field(false);
    let mut bytes = before.clone();
    let cells = [
        ("x", n("1.5")),
        ("z", n("-2.25")),
        ("forwardX", n("1")),
        ("forwardZ", n("0")),
    ];
    assert!(set_cells(FIELD, &mut bytes, "place0", 2, &cells).unwrap());
    let at = map(FIELD, &before).unwrap().list("place0").unwrap().rows[2];
    // x, z, forward x and forward z of row 2 (the file index is at 0).
    let own = [4..8, 12..16, 16..20, 24..28];
    let changed = diff(&before, &bytes);
    assert!(
        !changed.is_empty()
            && changed
                .iter()
                .all(|&i| own.iter().any(|c| c.contains(&(i - at)))),
        "{changed:?}"
    );
    let p = read_wld(&bytes, false).unwrap().placements[0].rows[2].placement;
    assert_eq!(
        (p.position.x, p.position.y, p.position.z),
        (1.5, 0.0, -2.25)
    );
    assert_eq!((p.forward.x, p.forward.y, p.forward.z), (1.0, 0.0, 0.0));
    // The same cells again change nothing.
    assert!(!set_cells(FIELD, &mut bytes, "place0", 2, &cells).unwrap());
    // One cell the client would refuse: none of them is set.
    let kept = bytes.clone();
    let words = set_cells(
        FIELD,
        &mut bytes,
        "place0",
        2,
        &[("x", n("3")), ("z", n("2000000"))],
    )
    .unwrap_err()
    .to_string();
    assert!(words.contains("Invalid asset scalar"), "{words}");
    assert_eq!(bytes, kept);
    // A cell named twice is refused, nothing changed.
    assert!(
        set_cells(
            FIELD,
            &mut bytes,
            "npcs",
            0,
            &[("x", n("3")), ("x", n("4"))]
        )
        .unwrap_err()
        .to_string()
        .contains("twice")
    );
    assert_eq!(bytes, kept);
    // An NPC's position, an ambient sound's centre, an effect's and a moving building's place.
    set_cells(
        FIELD,
        &mut bytes,
        "npcs",
        0,
        &[("x", n("19")), ("z", n("29"))],
    )
    .unwrap();
    set_cells(FIELD, &mut bytes, "sounds", 0, &[("y", n("4"))]).unwrap();
    set_cells(
        FIELD,
        &mut bytes,
        "effects",
        0,
        &[("upX", n("1")), ("upY", n("0"))],
    )
    .unwrap();
    set_cells(FIELD, &mut bytes, "mani", 0, &[("z", n("-5"))]).unwrap();
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!((w.npcs[0].position.x, w.npcs[0].position.z), (19.0, 29.0));
    assert_eq!(w.sounds[0].center.y, 4.0);
    assert_eq!((w.effects[0].up.x, w.effects[0].up.y), (1.0, 0.0));
    assert_eq!(w.mani_rows[0].placement.position.z, -5.0);
    assert_eq!(bytes.len(), before.len());
}

#[test]
fn a_name_changes_in_its_slot_and_a_name_the_client_refuses_is_refused() {
    let before = field(false);
    let mut bytes = before.clone();
    assert!(rename(false, &mut bytes, "place0", 1, b"castle.smod").unwrap());
    let slot = map(FIELD, &before)
        .unwrap()
        .name_list("place0")
        .unwrap()
        .slots[1];
    assert!(
        diff(&before, &bytes)
            .iter()
            .all(|&i| (slot..slot + 256).contains(&i))
    );
    assert_eq!(
        read_wld(&bytes, false).unwrap().placements[0].names[1],
        b"castle.smod"
    );
    for bad in [&b"..\\x.smod"[..], b"a\x01b", b"c:x.smod", &[b'a'; 256]] {
        assert!(rename(false, &mut bytes, "place0", 1, bad).is_err());
    }
    // m-5: a music or sound name the client checks only as a reference, not
    // as a file's path: no control character, at most 255 bytes.
    assert!(rename(false, &mut bytes, "music", 0, b"c:x.wav").unwrap());
    assert!(rename(false, &mut bytes, "sounds", 0, b"..\\bird.wav").unwrap());
    assert!(rename(false, &mut bytes, "music", 0, b"a\x01b").is_err());
}

#[test]
fn a_new_file_goes_after_the_last_name_with_one_place_and_moves_no_index() {
    let before = field(false);
    let mut bytes = before.clone();
    assert_eq!(
        add_place(false, &mut bytes, "place2", b"pine.smod", place(8.0)).unwrap(),
        (1, true)
    );
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(
        w.placements[2].names,
        [b"oak.smod".to_vec(), b"pine.smod".to_vec()]
    );
    let rows: Vec<u32> = w.placements[2].rows.iter().map(|r| r.index).collect();
    assert_eq!(rows, [0, 1]);
    assert_eq!(w.placements[2].rows[1].placement.position.x, 8.0);
    assert_eq!(bytes.len(), before.len() + 256 + 40);
    // A file the list holds gets a place, and no name.
    assert_eq!(
        add_place(false, &mut bytes, "place2", b"OAK.smod", place(9.0)).unwrap(),
        (0, false)
    );
    assert_eq!(read_wld(&bytes, false).unwrap().placements[2].rows.len(), 3);
    // Everything before the trees' names, and everything after their rows, is as it was.
    let m = map(FIELD, &before).unwrap();
    let start = m.name_list("place2").unwrap().count_at;
    assert_eq!(bytes[..start], before[..start]);
    let end = *m.list("place2").unwrap().rows.last().unwrap() + 40;
    assert_eq!(bytes[bytes.len() - (before.len() - end)..], before[end..]);
    assert!(add_place(false, &mut bytes, "portals", b"x.smod", place(1.0)).is_err());
}

#[test]
fn a_deleted_file_takes_its_places_and_its_name_only_when_last() {
    let before = field(false);
    let mut bytes = before.clone();
    // Building 0 is not the last: its two places and its moving building go; its name stays.
    let words = delete_file(false, &mut bytes, "place0", 0).unwrap();
    assert!(
        words.contains("2 places")
            && words.contains("1 moving building")
            && words.contains("stays"),
        "{words}"
    );
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(w.placements[0].names.len(), 2);
    assert_eq!(
        w.placements[0]
            .rows
            .iter()
            .map(|r| r.index)
            .collect::<Vec<_>>(),
        [1]
    );
    assert!(w.mani_rows.is_empty());
    assert_eq!(bytes.len(), before.len() - 80 - 44);
    // The last name goes with its place.
    let words = delete_file(false, &mut bytes, "place0", 1).unwrap();
    assert!(words.contains("and its name"), "{words}");
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(
        (w.placements[0].names.len(), w.placements[0].rows.len()),
        (1, 0)
    );
    assert_eq!(w.objects.len(), 1);
}

#[test]
fn heights_go_out_and_come_back_in_as_raw_and_bmp_unchanged() {
    let before = field(false);
    let (side, h) = heights(false, &before).unwrap();
    assert_eq!((side, h.len(), h[8]), (3, 9, 800));
    let raw = raw_of(&h);
    assert_eq!(raw.len(), 18);
    let mut bytes = before.clone();
    assert!(!set_heights(false, &mut bytes, &from_raw(side, &raw).unwrap()).unwrap());
    let bmp = bmp_of(side, &h).unwrap();
    assert_eq!(from_bmp(side, &h, &bmp).unwrap(), h);
    // One pixel painted white: that height becomes the highest; nothing else moves.
    let mut picture = image::load_from_memory(&bmp).unwrap().to_luma8();
    picture.put_pixel(0, 0, image::Luma([255]));
    let mut painted = Vec::new();
    picture
        .write_to(
            &mut std::io::Cursor::new(&mut painted),
            image::ImageFormat::Bmp,
        )
        .unwrap();
    let back = from_bmp(side, &h, &painted).unwrap();
    assert_eq!((back[0], &back[1..]), (800, &h[1..]));
    assert!(set_heights(false, &mut bytes, &back).unwrap());
    assert_eq!(diff(&before, &bytes).len(), 2);
    assert!(from_raw(side, &raw[2..]).is_err());
    assert!(set_heights(false, &mut bytes, &h[1..]).is_err());
}

/// Two zones of version 5 (the second's tail empty) and one of version 2.
fn zones(version: u32) -> Vec<u8> {
    let mut w = W::default();
    w.u(version).i(2);
    if version > 2 {
        w.raw(&[1, 1, 0])
            .f(&[1.0; 12])
            .f(&[1.0, 2.0])
            .raw(&3u16.to_le_bytes())
            .u(3)
            .raw(b"ab\0");
        w.raw(&[2, 0, 0])
            .f(&[0.0; 12])
            .f(&[50.0, 10.0])
            .raw(&4u16.to_le_bytes())
            .u(0);
    } else {
        w.raw(&[1, 1]).f(&[1.0; 6]).raw(&3u16.to_le_bytes()).u(0);
        w.raw(&[2, 0])
            .f(&[0.0; 6])
            .raw(&4u16.to_le_bytes())
            .u(1)
            .raw(b"x");
    }
    w.0
}

#[test]
fn a_zone_changes_its_map_corners_and_text_and_keeps_its_count_and_order() {
    for version in [5, 2] {
        let before = zones(version);
        let mut bytes = before.clone();
        set(Form::Zones, &mut bytes, "zones", 1, "map", n("70")).unwrap();
        set(Form::Zones, &mut bytes, "zones", 0, "x2", n("-3.25")).unwrap();
        let m = map(Form::Zones, &before).unwrap();
        let (rows, columns) = (m.lists[0].rows.clone(), m.lists[0].columns);
        let at =
            |row: usize, key: &str| rows[row] + columns.iter().find(|c| c.key == key).unwrap().at;
        let (map_at, x2_at) = (at(1, "map"), at(0, "x2"));
        let changed = diff(&before, &bytes);
        assert!(
            !changed.is_empty()
                && changed
                    .iter()
                    .all(|&i| (map_at..map_at + 2).contains(&i) || (x2_at..x2_at + 4).contains(&i)),
            "version {version}: {changed:?}"
        );
        set(
            Form::Zones,
            &mut bytes,
            "zones",
            0,
            "text",
            Value::Text(b"North gate\0"),
        )
        .unwrap();
        let (read, v) = zone::read(&bytes).unwrap();
        assert_eq!((v, read.zones.len()), (version, 2));
        assert_eq!((read.zones[1].map, read.zones[0].corners[1].x), (70, -3.25));
        let m = map(Form::Zones, &bytes).unwrap();
        assert_eq!(
            cell(
                &bytes,
                m.lists[0].rows[0],
                m.lists[0].columns.last().unwrap()
            ),
            Cell::Text(b"North gate\0".to_vec())
        );
        assert_eq!(rows[0], m.lists[0].rows[0]);
        // Every value set to itself changes nothing.
        let copy = bytes.clone();
        for (r, &at) in m.lists[0].rows.iter().enumerate() {
            for c in m.lists[0].columns {
                let changed = match cell(&copy, at, c) {
                    Cell::Number(t) => set(Form::Zones, &mut bytes, "zones", r, c.key, n(&t)),
                    Cell::Text(t) => {
                        set(Form::Zones, &mut bytes, "zones", r, c.key, Value::Text(&t))
                    }
                };
                assert!(!changed.unwrap(), "{r} {}", c.key);
            }
        }
        assert_eq!(bytes, copy);
    }
}

#[test]
fn portals_show_the_faction_levels_and_map_the_games_loader_reads() {
    for episode8 in [false, true] {
        portal_columns(episode8);
    }
}

fn portal_columns(episode8: bool) {
    let form = Form::World { episode8 };
    let before = field(episode8);
    let mut bytes = before.clone();
    let row = map(form, &before).unwrap().list("portals").unwrap().rows[0];
    set(form, &mut bytes, "portals", 0, "faction", n("-1")).unwrap();
    set(form, &mut bytes, "portals", 0, "maxLevel", n("60")).unwrap();
    set(form, &mut bytes, "portals", 0, "map", n("300")).unwrap();
    let changed = diff(&before, &bytes);
    assert!(
        changed.iter().all(|&i| (row + 532..row + 536).contains(&i)
            || (row + 538..row + 540).contains(&i)
            || (row + 540..row + 544).contains(&i)),
        "{changed:?}"
    );
    assert_eq!(bytes[row + 532..row + 536], (-1i32).to_le_bytes());
    assert_eq!(bytes[row + 540..row + 544], 300i32.to_le_bytes());
    // The destination's Z is a column too, its own 4 bytes.
    let columns = map(form, &before).unwrap().list("portals").unwrap().columns;
    assert_eq!(columns.last().map(|c| (c.key, c.at)), Some(("toZ", 552)));
    let mut z = before.clone();
    set(form, &mut z, "portals", 0, "toZ", n("-7.5")).unwrap();
    assert_eq!(z[row + 552..row + 556], (-7.5f32).to_le_bytes());
    assert!(
        diff(&before, &z)
            .iter()
            .all(|&i| (row + 552..row + 556).contains(&i))
    );
    // What the map's page shows of it.
    let (own, to) = portals_own(&bytes, episode8).unwrap()[0];
    assert_eq!(
        (own.faction, own.min_level, own.max_level, to),
        (-1, 0, 60, 300)
    );
}

/// A map that reads by both rules, with another portal in each: the portals shown are those of the rule asked for.
#[test]
fn a_map_that_reads_by_both_rules_shows_the_portals_of_the_rule_it_is_read_by() {
    let mut w = W::default();
    w.raw(b"DUN\0").name(b"dungeon.dg").zeros(7 * 8 + 8);
    w.name(b"0.eft").u(0);
    // Here the rules part: 12 bytes passed over, or no names, no records and one 152-byte pair. What follows is zeros
    // (empty lists, names and free bytes) but for the counts and map numbers each rule finds at its own places.
    w.u(0).u(0).u(1);
    let after = w.0.len();
    let mut bytes = w.0;
    bytes.resize(after + 152 + 752, 0);
    for (at, value) in [
        // Episodes 4 to 6: an object name, whose slot runs into the other rule's lists, and a portal to map 1.
        (0, 1),
        (152 + 136, 1),
        (152 + 140 + 540, 1),
        // Episode 8: a portal to map 2, a group of two spawns and an NPC, so that both end at the same byte.
        (152 + 32, 1),
        (152 + 36 + 540, 2),
        (152 + 592, 2),
        (152 + 596, 2),
        (152 + 676, 1),
    ] {
        bytes[after + at] = value;
    }
    for (episode8, to) in [(false, 1), (true, 2)] {
        read_wld(&bytes, episode8).unwrap();
        let own = portals_own(&bytes, episode8).unwrap();
        assert_eq!(own.iter().map(|p| p.1).collect::<Vec<_>>(), [to]);
    }
}

#[test]
fn a_world_file_is_edited_only_by_its_clients_rule_r523() {
    let eight = field(true);
    assert!(read_wld(&eight, true).is_ok() && read_wld(&eight, false).is_err());
    assert!(rule_for(&eight, Some(true)).unwrap());
    let words = rule_for(&eight, Some(false)).unwrap_err().to_string();
    assert!(
        words.contains("by Episodes 4 to 6's rule, which refuses it"),
        "{words}"
    );
    // Not known: the one rule that reads it.
    assert!(rule_for(&eight, None).unwrap());
    // An empty dungeon reads by both rules: with the episode not known, it is refused.
    let both = {
        let mut w = W::default();
        w.raw(b"DUN\0").name(b"dungeon.dg");
        for _ in 0..7 {
            w.u(0).u(0);
        }
        w.zeros(8).name(b"0.eft").zeros(4 + 12 + 12 * 4 + 11 * 4); // ... the NPCs, colours, fog
        w.0
    };
    assert!(read_wld(&both, false).is_ok() && read_wld(&both, true).is_ok());
    let words = rule_for(&both, None).unwrap_err().to_string();
    assert!(words.contains("does not pick one"), "{words}");
    assert!(rule_for(&both, Some(true)).unwrap());
    assert!(!rule_for(&both, Some(false)).unwrap());
}

/// A3: the game reads a zone's text into 256 bytes and never checks the length.
#[test]
fn a_zones_text_is_at_most_the_games_256_bytes_but_a_longer_one_may_stay() {
    let text = |bytes: &mut Vec<u8>, n: usize| {
        let t = vec![b'x'; n];
        set(Form::Zones, bytes, "zones", 0, "text", Value::Text(&t))
    };
    let mut bytes = zones(5);
    assert!(text(&mut bytes, 256).unwrap());
    let kept = bytes.clone();
    let words = text(&mut bytes, 257).unwrap_err().to_string();
    assert!(words.contains("at most 256 bytes"), "{words}");
    assert_eq!(bytes, kept);
    // A file that holds 300 already: it stays, every other value is edited, and the text may get shorter, not longer.
    let at = map(Form::Zones, &bytes)
        .unwrap()
        .list("zones")
        .unwrap()
        .rows[0];
    let size = (at..bytes.len())
        .find(|&i| bytes[i..i + 4] == 256u32.to_le_bytes())
        .unwrap();
    bytes[size..size + 4].copy_from_slice(&300u32.to_le_bytes());
    bytes.splice(size + 4..size + 4, [b'x'; 44]);
    set(Form::Zones, &mut bytes, "zones", 1, "map", n("70")).unwrap();
    assert!(!text(&mut bytes, 300).unwrap());
    assert!(text(&mut bytes, 301).is_err());
    assert!(text(&mut bytes, 290).unwrap());
}

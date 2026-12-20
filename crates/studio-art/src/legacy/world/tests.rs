//! Synthetic world files: each field where the client reads it, both environment rules of a `.wld`,
//! and each refusal in the client's words.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{BROKEN_SPAWNS, kind_of, read, read_only, read_wld, trailing};
use crate::world::codec::{Object, Vec3};
use crate::world::scene::{World, WorldKind, WorldModel};

#[derive(Default, Clone)]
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
    fn h(&mut self, v: u16) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    fn f(&mut self, v: &[f32]) -> &mut Self {
        for x in v {
            self.raw(&x.to_le_bytes());
        }
        self
    }
    /// A 256-byte name field.
    fn name(&mut self, t: &[u8]) -> &mut Self {
        let mut field = [0u8; 256];
        field[..t.len()].copy_from_slice(t);
        self.raw(&field)
    }
    /// A count, then that many 256-byte names.
    fn names(&mut self, list: &[&[u8]]) -> &mut Self {
        self.u(list.len() as u32);
        for n in list {
            self.name(n);
        }
        self
    }
    fn zeros(&mut self, n: usize) -> &mut Self {
        self.raw(&vec![0; n])
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

/// A placement whose position is `(p, 0, p)`, facing +z, up +y.
const PLACE: fn(f32) -> [f32; 9] = |p| [p, 0.0, p, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];

fn object(p: f32) -> Object {
    Object {
        position: v(p, 0.0, p),
        forward: v(0.0, 0.0, 1.0),
        up: v(0.0, 1.0, 0.0),
    }
}

/// What lies between the effect rows and the object names: Episodes 4 to 6 skip 12 bytes, Episode 8 reads three lists.
#[derive(Clone, Copy, PartialEq)]
enum Middle {
    /// Three zero counts: both rules read them alike.
    Empty,
    /// Episode 8's lists: one model name, one 76-byte record, no pairs.
    Episode8,
    /// Episodes 4 to 6: 12 bytes Episode 8 cannot read as its lists.
    Episodes4To6,
}

/// The records after the portals: a total of 36-byte records in groups, in every episode.
#[derive(Clone, Copy, PartialEq)]
enum Spawns {
    Empty,
    /// A total of 3, then groups of 0 (none), 2 and 1.
    Groups,
    /// A total of 2 whose first group claims more than the file holds: what an older studio's "Word 1" could write.
    Broken,
}

/// The environment of a map (`DecodeWorldEnvironment`), from the MANI names to the fog.
fn environment(w: &mut W, field: bool, middle: Middle, spawns: Spawns, dungeon_sky: bool) {
    w.names(&[b"door.mani"]).u(1).i(0).i(0).f(&PLACE(1.0));
    w.name(b"map.eft").u(1).f(&PLACE(2.0)).i(3);
    match middle {
        Middle::Empty => w.zeros(12),
        Middle::Episode8 => w.names(&[b"crate.smod"]).u(1).zeros(76).u(0),
        Middle::Episodes4To6 => w.u(u32::MAX).zeros(8),
    };
    // Two object rows: the second names no model and is passed over.
    w.names(&[b"ladder.smod"])
        .u(2)
        .i(0)
        .f(&PLACE(3.0))
        .i(5)
        .f(&PLACE(4.0));
    w.names(&[b"field.wav"]).u(2);
    w.f(&[0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 0.5]).u(0).i(7);
    w.f(&[1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 0.0])
        .u(0xFFFF_FFFF)
        .i(-1);
    w.names(&[b"bird.wav"])
        .u(1)
        .f(&[0.0, 0.0, 0.0, 5.0, 5.0, 5.0])
        .u(2)
        .i(0)
        .i(-1);
    w.u(1).u(0).f(&[6.0, 0.0, 6.0, 3.0]);
    w.u(1).zeros(28);
    w.u(1)
        .f(&[0.0, 0.0, 0.0, 4.0, 4.0, 4.0, 1.5])
        .zeros(512)
        .raw(&[7])
        .h(2)
        .zeros(1)
        .f(&[100.0, 0.0, 200.0]);
    match spawns {
        Spawns::Empty => w.u(0),
        Spawns::Groups => w.u(3).u(0).u(2).zeros(72).u(1).zeros(36),
        Spawns::Broken => w.u(2).f(&[1.0; 20]),
    };
    w.u(1)
        .f(&[0.0, 0.0, 0.0, 8.0, 8.0, 8.0, 0.25])
        .name(b"Town")
        .zeros(256)
        .u(0)
        .zeros(4);
    // One NPC and its two patrol points: the header counts all three.
    w.u(3).u(1).u(5).f(&[9.0, 0.0, 9.0]).zeros(4).u(2).zeros(24);
    if field {
        w.name(b"sky1").name(b"cloud").name(b"");
    }
    w.f(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9])
        .f(&[10.0, 200.0]);
    if dungeon_sky {
        w.name(b"night").name(b"").name(b"stars");
    }
}

/// The seven placement lists: the first names a house and places it once, the others are empty.
fn placements(w: &mut W) {
    w.names(&[b"house.smod"]).u(1).u(0).f(&PLACE(5.0));
    for _ in 1..7 {
        w.u(0).u(0);
    }
}

/// A field of extent 4 (3 samples a side), two material slots (the second empty with a stale tile size), water `lake`.
fn field(middle: Middle, spawns: Spawns) -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"FLD\0").u(4);
    for h in 0..9u16 {
        w.h(h * 100);
    }
    w.raw(&[0, 1, 0, 1, 0, 1, 0, 1, 0]);
    w.u(2)
        .name(b"grass.tga")
        .f(&[8.0])
        .name(b"step.wav")
        .name(b"")
        .f(&[-1.0])
        .name(b"");
    w.name(b"lake");
    placements(&mut w);
    environment(&mut w, true, middle, spawns, false);
    w.0
}

fn dungeon(sky: bool) -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"DUN\0").name(b"cave01.dg");
    placements(&mut w);
    environment(&mut w, false, Middle::Empty, Spawns::Empty, sky);
    w.0
}

fn world(r: crate::error::Result<super::Opened>) -> (World, String, Vec<String>) {
    let opened = r.unwrap();
    match opened.value {
        WorldModel::World(w) => (w, opened.layout, opened.notes),
        other => panic!("not a world: {other:?}"),
    }
}

fn words<T: std::fmt::Debug>(r: crate::error::Result<T>) -> String {
    r.unwrap_err().to_string()
}

fn names(list: &[&[u8]]) -> Vec<Vec<u8>> {
    list.iter().map(|n| n.to_vec()).collect()
}

#[test]
fn a_field_reads_its_terrain_placements_and_environment_by_either_rule() {
    let bytes = field(Middle::Empty, Spawns::Empty);
    for episode8 in [false, true] {
        let (w, layout, notes) = world(read(r"world\0.wld", &bytes, episode8));
        assert!(notes.is_empty(), "{notes:?}");
        assert!(layout.starts_with("FLD field, extent 4"), "{layout}");
        assert!(w.field);
        assert_eq!(w.extent, 4);
        assert_eq!(w.heights, (0..9).map(|h| h * 100).collect::<Vec<u16>>());
        assert_eq!(w.materials, [0, 1, 0, 1, 0, 1, 0, 1, 0]);
        assert_eq!(w.layers.len(), 2);
        assert_eq!(w.layers[0].texture, b"grass.tga");
        assert_eq!(w.layers[0].tile_size, 8.0);
        assert_eq!(w.layers[0].associated_reference, b"step.wav");
        assert_eq!(
            (w.layers[1].texture.len(), w.layers[1].tile_size),
            (0, -1.0)
        );
        assert_eq!(w.water, b"lake");
        assert!(w.layout.is_empty());
        assert_eq!(w.placements.len(), 7);
        assert_eq!(w.placements[0].names, names(&[b"house.smod"]));
        assert_eq!(w.placements[0].rows.len(), 1);
        assert_eq!(w.placements[0].rows[0].placement, object(5.0));
        assert!(
            w.placements[1..]
                .iter()
                .all(|l| l.names.is_empty() && l.rows.is_empty())
        );
        assert_eq!(w.mani_assets, names(&[b"door.mani"]));
        assert_eq!((w.mani_rows[0].building, w.mani_rows[0].animation), (0, 0));
        assert_eq!(w.mani_rows[0].placement, object(1.0));
        assert_eq!(w.effect_file, b"map.eft");
        assert_eq!(
            (w.effects[0].position, w.effects[0].sequence),
            (v(2.0, 0.0, 2.0), 3)
        );
        // The row whose model index is outside the list is passed over (00568F43).
        assert_eq!(w.objects.len(), 1);
        assert_eq!(w.skipped_objects, [1]);
        assert_eq!(
            (w.objects[0].model.as_slice(), w.objects[0].placement),
            (&b"ladder.smod"[..], object(3.0))
        );
        assert_eq!(w.music_assets, names(&[b"field.wav"]));
        assert_eq!(w.music_zones.len(), 2);
        assert_eq!(
            (w.music_zones[0].angle, w.music_zones[0].original_value),
            (0.5, 7)
        );
        assert_eq!(w.music_zones[1].asset, 0xFFFF_FFFF);
        assert_eq!(w.sound_assets, names(&[b"bird.wav"]));
        assert_eq!(w.sound_zones[0].sounds, [0, -1]);
        assert_eq!(
            (w.sounds[0].center, w.sounds[0].radius),
            (v(6.0, 0.0, 6.0), 3.0)
        );
        let p = &w.portals[0];
        assert_eq!(
            (p.radius, p.destination_map, p.faction, p.destination),
            (1.5, 7, 2, v(100.0, 0.0, 200.0))
        );
        let b = &w.named_boxes[0];
        assert_eq!(
            (b.name.as_slice(), b.angle, b.kind, b.maximum),
            (&b"Town"[..], 0.25, 0, v(8.0, 8.0, 8.0))
        );
        assert_eq!(w.npcs.len(), 1);
        assert_eq!(
            (w.npcs[0].kind, w.npcs[0].id, w.npcs[0].position),
            (1, 5, v(9.0, 0.0, 9.0))
        );
        assert_eq!(
            (w.npcs[0].angle, w.npcs[0].patrol.as_slice()),
            (0.0, &[v(0.0, 0.0, 0.0); 2][..])
        );
        assert_eq!(w.sky_clouds, names(&[b"sky1", b"cloud", b""]));
        assert_eq!(
            w.colors,
            [v(0.1, 0.2, 0.3), v(0.4, 0.5, 0.6), v(0.7, 0.8, 0.9)]
        );
        assert_eq!((w.fog_start, w.fog_end), (10.0, 200.0));
    }
}

#[test]
fn a_dungeon_reads_its_layout_and_its_sky_names_only_when_they_follow_the_fog() {
    let (w, layout, _) = world(read(r"world\40.wld", &dungeon(false), false));
    assert!(!w.field);
    assert!(layout.starts_with("DUN dungeon"), "{layout}");
    assert_eq!((w.layout.as_slice(), w.extent), (&b"cave01.dg"[..], 0));
    assert!(
        w.heights.is_empty() && w.materials.is_empty() && w.layers.is_empty() && w.water.is_empty()
    );
    assert_eq!(w.sky_clouds, names(&[b"", b"", b""]));
    assert_eq!(w.npcs.len(), 1);
    let (w, _, _) = world(read(r"world\40.wld", &dungeon(true), true));
    assert_eq!(w.sky_clouds, names(&[b"night", b"", b"stars"]));
    assert_eq!((w.fog_start, w.fog_end), (10.0, 200.0));
}

/// `Login2.wld` as the clients hold it: a dungeon with no placement at all, 688 bytes, naming `DUN_LOGIN_N.dg`.
fn login2() -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"DUN\0").name(b"DUN_LOGIN_N.dg");
    // Seven placement lists, each with no name and no row; then the MANI names and rows.
    w.zeros(7 * 8 + 8);
    // The effect file's name and no row; the 12 bytes after them; then every later list empty, the colours, the fog.
    w.name(b"").zeros(4 + 12 + 12 * 4 + 11 * 4);
    w.0
}

#[test]
fn login2_a_688_byte_dungeon_with_no_placement_reads_by_its_signature_under_any_name() {
    let bytes = login2();
    assert_eq!(bytes.len(), 688);
    assert_eq!(super::signature(&bytes), Some(false));
    for episode8 in [false, true] {
        let w = read_wld(&bytes, episode8).unwrap();
        assert!(!w.field);
        assert_eq!(w.layout, b"DUN_LOGIN_N.dg");
        assert!(w.placements.iter().all(|l| l.rows.is_empty()) && w.npcs.is_empty());
    }
    // The signature is read before the name: the same bytes are a map whatever the file is called, and a name that
    // would send them to another reader does not.
    for name in [
        r"world\Login2.wld",
        "Login2.wld.bak",
        "Login2",
        r"world\Login2.zon",
    ] {
        let (w, layout, _) = world(read(name, &bytes, false));
        assert!(layout.starts_with("DUN dungeon"), "{name}: {layout}");
        assert_eq!(w.layout, b"DUN_LOGIN_N.dg", "{name}");
        assert_eq!(
            super::kind_by(name, &bytes),
            Some(WorldKind::World),
            "{name}"
        );
    }
    // Without a map's signature the name decides, and a `.wld` that is no map is refused in the reader's words.
    assert_eq!(super::kind_by("notes.txt", b"hello"), None);
    assert_eq!(super::signature(b"FLD"), None);
    let mut broken = bytes.clone();
    broken[..4].copy_from_slice(b"DUM\0");
    assert!(words(read("Login2.wld", &broken, false)).contains("original DUN or FLD world"));
    assert!(words(read("Login2.bak", &broken, false)).contains("reads only"));
    // One byte short and it is refused: nothing is read past the file. One more, and the game's own reading
    // refuses it; the studio shows it, read only, with the byte left unread said.
    assert!(read("Login2.wld", &bytes[..687], false).is_err());
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(read_wld(&longer, false).is_err() && read_wld(&longer, true).is_err());
    let shown = read("Login2.wld", &longer, false).unwrap();
    assert_eq!(shown.read_only, Some(trailing(1)));
}

#[test]
fn each_environment_rule_reads_its_own_lists_and_the_other_is_tried_after_it() {
    let ep8 = field(Middle::Episode8, Spawns::Groups);
    let w = read_wld(&ep8, true).unwrap();
    assert_eq!(w.objects.len(), 1);
    assert_eq!(w.named_boxes[0].name, b"Town");
    assert!(read_wld(&ep8, false).is_err());
    let (_, layout, notes) = world(read("x.wld", &ep8, true));
    assert!(layout.contains("as Episode 8 reads it"), "{layout}");
    assert!(notes.is_empty(), "{notes:?}");
    let (shown, layout, notes) = world(read("x.wld", &ep8, false));
    assert_eq!(shown, w);
    assert!(layout.contains("as Episode 8 reads it"), "{layout}");
    assert!(
        notes[0].starts_with("Episodes 4 to 6 refuse this file ("),
        "{notes:?}"
    );
    assert!(
        notes[0].ends_with("); Episode 8 reads it, as shown"),
        "{notes:?}"
    );

    let old = field(Middle::Episodes4To6, Spawns::Groups);
    assert_eq!(
        read_wld(&old, false).unwrap().named_boxes[0].name,
        b"Town",
        "the groups lead to the named areas in Episodes 4 to 6 too"
    );
    assert!(read_wld(&old, true).is_err());
    let (_, layout, notes) = world(read("x.wld", &old, true));
    assert!(layout.contains("as Episodes 4 to 6 read it"), "{layout}");
    assert!(
        notes[0].starts_with("Episode 8 refuses this file (Episode 8 world data: "),
        "{notes:?}"
    );
}

/// A1: spawn groups that do not fit are read by no episode's rule; the map still opens to look at, and says why.
#[test]
fn a_map_whose_spawn_groups_do_not_fit_opens_with_a_note_and_by_no_rule() {
    let broken = field(Middle::Empty, Spawns::Broken);
    let at = spawn_at(&broken);
    assert_eq!(
        words(read_wld(&broken, false)),
        format!("World data: invalid spawn group at {at}")
    );
    assert_eq!(
        words(read_wld(&broken, true)),
        format!("Episode 8 world data: invalid spawn group at {at}")
    );
    for episode8 in [false, true] {
        let (w, _, notes) = world(read("x.wld", &broken, episode8));
        assert_eq!(w.named_boxes[0].name, b"Town");
        assert_eq!(notes, [BROKEN_SPAWNS]);
        assert_eq!(read_only(&broken, episode8).as_deref(), Some(BROKEN_SPAWNS));
    }
}

/// A map with bytes after its last list: the game's own reading as the studio has it refuses it, and what the game
/// does with them is not known. It is shown as far as it reads, with the reason, and never edited.
#[test]
fn a_map_with_bytes_after_its_last_list_opens_read_only_with_the_reason() {
    let whole = [
        field(Middle::Empty, Spawns::Empty),
        dungeon(true),
        dungeon(false),
    ];
    for (k, map) in whole.iter().enumerate() {
        for episode8 in [false, true] {
            assert_eq!(read_only(map, episode8), None, "{k}");
            let (as_it_is, _, _) = world(read("x.wld", map, episode8));
            for tail in [&[0u8][..], &[7u8; 5], &[1u8; 1000], &[0u8; 800]] {
                let longer = [map.as_slice(), tail].concat();
                // A dungeon without sky names takes 768 bytes after its fog as its three sky names where they read
                // as names (zeros do; bytes of 1 are control characters, which no name holds).
                let names = k == 2 && tail.len() >= 768 && tail[0] == 0;
                let left = tail.len() - if names { 768 } else { 0 };
                let opened = read("x.wld", &longer, episode8).unwrap();
                let why = trailing(left);
                assert!(why.contains(&format!("holds {left} byte")), "{why}");
                assert!(
                    why.contains("is not edited here") && why.contains("The file is as it was.")
                );
                assert_eq!(opened.read_only.as_deref(), Some(why.as_str()), "{k}");
                assert_eq!(opened.notes, std::slice::from_ref(&why));
                assert_eq!(read_only(&longer, episode8), Some(why));
                // Everything before the tail reads as it does without it.
                let WorldModel::World(mut read_longer) = opened.value else {
                    panic!()
                };
                if names {
                    assert_eq!(read_longer.sky_clouds, [b"", b"", b""]);
                    read_longer.sky_clouds = as_it_is.sky_clouds.clone();
                }
                assert_eq!(read_longer, as_it_is, "{k}");
            }
        }
    }
    assert_eq!(trailing(1), trailing(1).replace("bytes", "byte"));
    assert!(trailing(2).contains("holds 2 bytes after"));
}

/// Where the first group's count of [`Spawns::Broken`] lies.
fn spawn_at(bytes: &[u8]) -> usize {
    let one = [1.0f32.to_le_bytes(); 20].concat();
    bytes
        .windows(80)
        .rposition(|w| w == one.as_slice())
        .unwrap()
}

#[test]
fn a_map_the_client_refuses_is_refused_in_its_words() {
    let fld = field(Middle::Empty, Spawns::Empty);
    let mut bad = fld.clone();
    bad[..4].copy_from_slice(b"XYZ\0");
    assert_eq!(
        words(read("x.wld", &bad, false)),
        "Scene requires an original DUN or FLD world"
    );
    let mut odd = fld.clone();
    odd[4] = 3;
    assert_eq!(
        words(read("x.wld", &odd, false)),
        "Unsupported field terrain extent (even, 2..2048 required)"
    );
    // The game's own reading of a map with a byte after its last list; the studio's own shows it, read only
    // (`a_map_with_bytes_after_its_last_list_opens_read_only_with_the_reason`).
    let mut trailing = fld.clone();
    trailing.push(0);
    assert_eq!(
        words(read_wld(&trailing, true)),
        "Unsupported trailing world environment data"
    );
    assert_eq!(
        words(read("x.wld", &fld[..fld.len() - 2], false)),
        format!("Truncated login asset at {}", fld.len() - 4)
    );
    // The NPC header counts one NPC, which then claims a patrol point.
    let npc = fld
        .windows(4)
        .rposition(|w| w == 3u32.to_le_bytes())
        .unwrap();
    let mut patrol = fld.clone();
    patrol[npc..npc + 4].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(
        words(read_wld(&patrol, false)),
        "World NPC patrol count exceeds its aggregate header"
    );
    let mut music = fld.clone();
    let zone = fld
        .windows(4)
        .position(|w| w == 7i32.to_le_bytes())
        .unwrap()
        - 4;
    music[zone..zone + 4].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(
        words(read_wld(&music, false)),
        "World music reference is outside its asset list"
    );
    let mut layer = fld.clone();
    layer[35..39].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        words(read_wld(&layer, false)),
        "Selection terrain has no material layers"
    );
}

#[test]
fn a_foreign_map_or_a_keyed_episode_8_field_is_not_read_as_an_old_one() {
    let mut foreign = b"XMAP\x01\x00\x01\x00XXXX\x00\x00\x00\x00".to_vec();
    foreign.extend([0; 16]);
    assert!(read("x.wld", &foreign, false).is_err());
    let mut keyed = field(Middle::Empty, Spawns::Empty);
    keyed[..4].copy_from_slice(b"FL2\0");
    assert_eq!(
        words(read("x.wld", &keyed, false)),
        "Scene requires an original DUN or FLD world"
    );
    assert!(words(read("x.wld", &keyed, true)).starts_with("The studio does not read FL2"));
}

/// Two zones of version 5: type 0 takes the default heights; the other's heights are put in order; tails are skipped.
fn zones5() -> Vec<u8> {
    let mut w = W::default();
    w.u(5).i(2);
    w.raw(&[0, 1, 1])
        .f(&[1.0, 0.0, 1.0, 2.0, 0.0, 1.0, 2.0, 0.0, 2.0, 1.0, 0.0, 2.0])
        .f(&[1.0, 2.0])
        .h(3)
        .u(2)
        .raw(b"ab");
    w.raw(&[2, 0, 0]).f(&[0.0; 12]).f(&[50.0, 10.0]).h(4).u(0);
    w.0
}

#[test]
fn a_version_5_zone_file_reads_four_corners_a_flag_and_heights() {
    let opened = read(r"world\TacticsZone.zon", &zones5(), false).unwrap();
    assert!(opened.layout.starts_with("version 5"), "{}", opened.layout);
    let WorldModel::TacticsZones(t) = opened.value else {
        panic!("not zones")
    };
    assert_eq!(t.zones.len(), 2);
    let a = &t.zones[0];
    assert_eq!((a.kind, a.restricted, a.flag, a.map), (0, 1, 1, 3));
    assert_eq!(
        a.corners,
        [
            v(1.0, 0.0, 1.0),
            v(2.0, 0.0, 1.0),
            v(2.0, 0.0, 2.0),
            v(1.0, 0.0, 2.0)
        ]
    );
    assert_eq!((a.low, a.high), (-100.0, 500.0));
    let b = &t.zones[1];
    assert_eq!(
        (b.kind, b.restricted, b.flag, b.map, b.low, b.high),
        (2, 0, 0, 4, 10.0, 50.0)
    );
}

#[test]
fn a_version_2_zone_file_reads_two_corners_and_no_heights() {
    let mut w = W::default();
    w.u(2)
        .i(1)
        .raw(&[1, 0])
        .f(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
        .h(9)
        .u(0);
    let WorldModel::TacticsZones(t) = read("x.zon", &w.0, false).unwrap().value else {
        panic!("not zones")
    };
    let z = &t.zones[0];
    assert_eq!(
        (z.kind, z.restricted, z.flag, z.map, z.low, z.high),
        (1, 0, 0, 9, 0.0, 0.0)
    );
    assert_eq!(
        z.corners,
        [
            v(1.0, 2.0, 3.0),
            v(4.0, 5.0, 6.0),
            v(0.0, 0.0, 0.0),
            v(0.0, 0.0, 0.0)
        ]
    );
    let z5 = zones5();
    assert_eq!(
        words(read("x.zon", &z5[..z5.len() - 1], false)),
        "Truncated TacticsZone.zon"
    );
    let mut none = W::default();
    none.u(5).i(-3);
    let WorldModel::TacticsZones(t) = read("x.zon", &none.0, false).unwrap().value else {
        panic!("not zones")
    };
    assert!(t.zones.is_empty());
}

fn water() -> Vec<u8> {
    let mut w = W::default();
    w.f(&[256.0])
        .u(0x50FF_FFFF)
        .i(100)
        .i(3)
        .name(b"water01.tga")
        .name(b"")
        .name(b"ab");
    w.0
}

#[test]
fn a_water_file_reads_its_header_and_frames_with_dds_names() {
    let opened = read(r"Entity\Water\lake.wtr", &water(), false).unwrap();
    let WorldModel::WaterLayout(l) = opened.value else {
        panic!("not water")
    };
    assert_eq!((l.tile, l.color, l.interval), (256.0, 0x50FF_FFFF, 100));
    assert_eq!(l.textures, names(&[b"water01.dds", b"", b"ab"]));
    let mut zero = water();
    zero[..4].copy_from_slice(&0f32.to_le_bytes());
    assert_eq!(
        words(read("x.wtr", &zero, false)),
        "Original water file has an invalid header"
    );
    let w = water();
    assert_eq!(
        words(read("x.wtr", &w[..w.len() - 1], false)),
        "Original water file is truncated"
    );
}

fn motion() -> Vec<u8> {
    let mut w = W::default();
    w.i(50)
        .i(1)
        .f(&[0.0, 1.0, 0.0, 30.0, 0.5, 9.0])
        .i(200)
        .i(1)
        .f(&[0.0, 0.0, 1.0, 0.25, 4.0])
        .i(0)
        .f(&[1.0, 0.0, 0.0, 2.0]);
    w.h(1).h(300).f(&[0.0, 1.0, 0.0, 0.5, 0.1, 20.0]);
    w.0
}

#[test]
fn a_mani_file_reads_its_108_byte_record_field_by_field() {
    assert_eq!(motion().len(), 108);
    let WorldModel::ManiMotion(m) = read(r"Entity\MAni\door.mani", &motion(), false)
        .unwrap()
        .value
    else {
        panic!("not a motion")
    };
    assert_eq!(
        (
            m.interval,
            m.swing,
            m.swing_axis,
            m.swing_limit,
            m.swing_step
        ),
        (50, 1, v(0.0, 1.0, 0.0), 30.0, 0.5)
    );
    assert_eq!(
        (m.unused_11c, m.swing_pause, m.orbit, m.orbit_axis),
        (9.0, 200, 1, v(0.0, 0.0, 1.0))
    );
    assert_eq!(
        (
            m.orbit_step,
            m.orbit_radius,
            m.spin,
            m.spin_axis,
            m.spin_step
        ),
        (0.25, 4.0, 0, v(1.0, 0.0, 0.0), 2.0)
    );
    assert_eq!(
        (m.move_enabled, m.move_pause, m.move_direction),
        (1, 300, v(0.0, 1.0, 0.0))
    );
    assert_eq!(
        (m.move_speed, m.move_acceleration, m.move_distance),
        (0.5, 0.1, 20.0)
    );
    assert_eq!(
        words(read("x.mani", &motion()[..107], false)),
        "Truncated animated model at 104"
    );
}

fn timeline() -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"V2").u(1).i(600).i(1830);
    for c in [255, 200, 100, 10, 20, 30, 0, 0, 0] {
        w.i(c);
    }
    for name in [&b"sky_day"[..], b"", b"cloud", b"star3.tga"] {
        w.u(name.len() as u32).raw(name);
    }
    w.f(&[1.0, 2.0, 3.0, 4.0, 5.0, 100.0]).raw(&[1]).i(2000);
    w.0
}

#[test]
fn an_env_file_reads_its_v2_records_and_refuses_in_the_clients_words() {
    let WorldModel::EnvironmentPhases(t) =
        read(r"world\env\1.env", &timeline(), false).unwrap().value
    else {
        panic!("not a timeline")
    };
    let r = &t.records[0];
    assert_eq!(
        (
            r.start_minute,
            r.end_minute,
            r.weather,
            r.transition_milliseconds
        ),
        (360, 1110, true, 2000)
    );
    assert_eq!(r.colors, [255, 200, 100, 10, 20, 30, 0, 0, 0]);
    assert_eq!(
        r.sky_names,
        names(&[b"sky_day", b"", b"cloud", b"star3.tga"])
    );
    assert_eq!(r.lighting, [1.0, 2.0, 3.0, 4.0, 5.0, 100.0]);
    let mut late = timeline();
    late[6..10].copy_from_slice(&2460i32.to_le_bytes());
    assert_eq!(
        words(read("x.env", &late, false)),
        "Environment timeline has an invalid time 2460"
    );
    let mut trailing = timeline();
    trailing.push(0);
    assert_eq!(
        words(read("x.env", &trailing, false)),
        "Environment timeline has 1 trailing bytes"
    );
    assert_eq!(
        words(read("x.env", b"V1\x01\x00\x00\x00", false)),
        "Environment timeline lacks the V2 header"
    );
    assert_eq!(
        words(read("x.env", b"V2\x41\x00\x00\x00", false)),
        "Environment timeline has an invalid record count 65"
    );
}

#[test]
fn a_file_goes_to_its_reader_by_its_extension() {
    assert_eq!(kind_of(r"data\world\0.WLD"), Some(WorldKind::World));
    assert_eq!(
        kind_of(r"world\TacticsZone.zon"),
        Some(WorldKind::TacticsZones)
    );
    assert_eq!(kind_of(r"Entity\Water\a.Wtr"), Some(WorldKind::WaterLayout));
    assert_eq!(kind_of(r"Entity\MAni\a.MANI"), Some(WorldKind::ManiMotion));
    assert_eq!(
        kind_of(r"world\env\1.env"),
        Some(WorldKind::EnvironmentPhases)
    );
    assert_eq!(kind_of(r"world\1.dat"), None);
    assert_eq!(kind_of("wld"), None);
    assert!(read("readme.txt", b"hello", false).is_err());
    let mut foreign = b"XZON\x01\x00\x01\x00XXXX\x00\x00\x00\x00".to_vec();
    foreign.extend([0; 8]);
    assert!(read("x.zon", &foreign, false).is_err());
}

/// A small xorshift, so the crafted files are the same on every run.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn crafted_files_are_read_or_refused_without_a_panic() {
    // Each seed with its own reader's path.
    let seeds = [
        ("x.wld", field(Middle::Empty, Spawns::Empty)),
        ("x.wld", field(Middle::Episode8, Spawns::Groups)),
        ("x.wld", field(Middle::Episodes4To6, Spawns::Groups)),
        ("x.wld", dungeon(true)),
        ("x.zon", zones5()),
        ("x.wtr", water()),
        ("x.mani", motion()),
        ("x.env", timeline()),
    ];
    // Read and refused, of each reader's own kind of file; a `.wld` by each environment rule alone.
    let readers = [
        ".wld, Episodes 4 to 6",
        ".wld, Episode 8",
        ".zon",
        ".wtr",
        ".mani",
        ".env",
    ];
    let mut tally = [[0usize; 2]; 6];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for round in 0..16_000 {
        let (own, seed) = &seeds[round % seeds.len()];
        let mut bytes = seed.clone();
        for _ in 0..1 + next(&mut state) % 4 {
            let at = (next(&mut state) as usize) % bytes.len();
            match next(&mut state) % 4 {
                0 => bytes[at] ^= next(&mut state) as u8,
                1 => bytes.truncate(at),
                2 if at + 4 <= bytes.len() => {
                    let word = [0x7FFF_FFFFu32, 0xFFFF_FFFF, 0x8000_0000, 151, 10_000, 3]
                        [(next(&mut state) % 6) as usize];
                    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
                }
                _ => bytes.insert(at, next(&mut state) as u8),
            }
            if bytes.is_empty() {
                break;
            }
        }
        // Every reader and both rules take every file without a panic.
        for path in ["x.wld", "x.zon", "x.wtr", "x.mani", "x.env"] {
            for episode8 in [false, true] {
                let _ = read(path, &bytes, episode8);
            }
        }
        let own_reads: Vec<(usize, bool)> = if *own == "x.wld" {
            vec![
                (0, read_wld(&bytes, false).is_ok()),
                (1, read_wld(&bytes, true).is_ok()),
            ]
        } else {
            let at = ["x.zon", "x.wtr", "x.mani", "x.env"]
                .iter()
                .position(|p| p == own)
                .unwrap();
            // The other four have one rule; the episode does not change them.
            vec![(2 + at, read(own, &bytes, false).is_ok())]
        };
        for (at, ok) in own_reads {
            tally[at][usize::from(!ok)] += 1;
        }
    }
    for (name, [read_ok, refused]) in readers.iter().zip(tally) {
        eprintln!("{name}: {read_ok} read, {refused} refused");
        // Each reader still reads some of its own crafted files and refuses others.
        assert!(
            read_ok > 0 && refused > 0,
            "{name}: {read_ok} read, {refused} refused"
        );
    }
}

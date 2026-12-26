//! A scene linked to a row of a client made up for the tests: looked at first with nothing changed, made as one change
//! that one Undo takes back, refused in words where the studio finds no list record, and never half made, whatever
//! stops in the middle.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::scene::ops::SceneOp;
use studio_formats::scene::prim::Prim;
use studio_formats::texture::codec::decode_level;
use studio_formats::texture::import::{Image, Stored};
use studio_formats::texture::legacy_write::write_new;
use tauri::async_runtime::block_on;

use super::super::changes::undo;
use super::super::changes_tests::{copies, kept, seen};
use super::super::clone_skin::Skin;
use super::super::convert::tests::client as client_of;
use super::super::hold::part_of;
use super::super::route::tests::{entry, state};
use super::super::tests::refusal;
use super::*;
use crate::commands::clone::{Copy, clone};
use crate::commands::legacy_open::open;
use crate::commands::legacy_stage::tests::{
    Opened, character, character_of, clip, item_mesh, items, itm, list, mon, monsters,
};
use crate::commands::tables::{open_table, seen_of};

const ITEMS: &str = r"Item\Item.SData";
const LIST: &str = r"Item\01.ITM";
const SWORD: &str = r"Item\3DO\sword.3DO";
const SWORD_PICTURE: &str = r"Item\DDS\sword.dds";
const MONSTERS: &str = r"Monster\Monster.SData";
const MODELS: &str = r"Monster\Monster.MON";
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// An 8x8 DDS of one colour.
fn dds(colour: [u8; 4]) -> Vec<u8> {
    let image = Image {
        width: 8,
        height: 8,
        stored: Stored::Rgba(vec![colour.repeat(64)]),
        kind: String::new(),
    };
    write_new(Own::Dds, &image).unwrap().bytes
}

/// A scene of one box, exported as an item mesh.
fn a_blade(state: &AppState, size: [f32; 3]) -> u64 {
    let id = scene_doc::new(state).unwrap().doc_id;
    let blade = SceneOp::AddPrimitive {
        prim: Prim::Box { size },
        name: Some("Blade".to_owned()),
        parent: None,
    };
    scene_doc::step(state, id, blade, None).unwrap();
    id
}

/// The scene's first object drawn with the picture file `file`.
fn pictured(state: &AppState, id: u64, file: &Path) {
    scene_doc::ref_add(state, id, file, None).unwrap();
    let picture = SceneOp::Picture {
        objects: vec![0],
        picture: Some(0),
    };
    scene_doc::step(state, id, picture, None).unwrap();
}

fn to(table_id: u64, name: &str, row: usize) -> LinkTo {
    LinkTo {
        table_id,
        list: list(name),
        row,
        part: None,
        picture: false,
    }
}

/// A client with a list of swords and a list of monsters, each file a real one of its kind, and no item table.
struct Lists {
    dir: tempfile::TempDir,
    state: AppState,
    id: u64,
}

/// The files of [`Lists`]: every one a real file of its kind, made up for the tests.
fn list_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (LIST, itm()),
        (SWORD, item_mesh()),
        (SWORD_PICTURE, dds(RED)),
        (MODELS, mon()),
        (r"Monster\3DC\body.3DC", character()),
        (r"Monster\3DC\head.3DC", character()),
        (r"Monster\3DC\big.3DC", character_of(2)),
        (r"Monster\DDS\mob.dds", dds(RED)),
        (r"Monster\ANI\w.ANI", clip(0.0)),
        (r"Monster\ANI\r.ANI", clip(0.0)),
        (r"Monster\ANI\i.ANI", clip(5.0)),
    ]
}

impl Lists {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        client_of(&dir.path().join("EP4"), &list_files());
        Self::again(dir)
    }

    /// The next studio on the same folders: nothing of the last one is kept in memory.
    fn again(dir: tempfile::TempDir) -> Self {
        let state = state(&dir.path().join("profile"));
        let sah = dir.path().join("EP4").join("data.sah");
        let id = open(&state, &sah).unwrap().id;
        Self { dir, state, id }
    }

    fn table(&self, path: &str) -> u64 {
        let at = entry(&self.state, self.id, path);
        block_on(open_table(&self.state, self.id, at))
            .unwrap()
            .table_id
    }

    fn now(&self, path: &str) -> Vec<u8> {
        now(&self.state, self.id, path)
    }

    fn look(&self, scene: u64, to: &LinkTo) -> SceneLinked {
        link(&self.state, scene, to, &seen(&self.state, self.id), None).unwrap()
    }

    fn make(&self, scene: u64, to: &LinkTo, base: &str) -> CommandResult<SceneLinked> {
        let seen = seen(&self.state, self.id);
        link(&self.state, scene, to, &seen, Some(base))
    }

    fn untouched(&self) -> bool {
        kept(&self.state, self.id).changes.is_empty() && copies(&self.state, self.id).is_empty()
    }
}

/// The client's file at `path` as its change list has it.
fn now(state: &AppState, id: u64, path: &str) -> Vec<u8> {
    let archive = state.archive(id).unwrap();
    let target = Target {
        id,
        archive,
        list: String::new(),
        record: 0,
        drawn: Drawn::default(),
    };
    old(state, &target, path).unwrap().unwrap().1
}

fn first_pixel(dds: &[u8]) -> [u8; 4] {
    let image = read_image(dds, "dds").unwrap();
    let colours = match &image.stored {
        Stored::Rgba(levels) => levels[0].clone(),
        Stored::Blocks { format, levels } => {
            decode_level(*format, image.width, image.height, &levels[0]).unwrap()
        }
    };
    [colours[0], colours[1], colours[2], colours[3]]
}

#[test]
fn an_items_row_is_linked_through_its_record_of_the_list_file_as_one_change_that_one_undo_takes_back()
 {
    let o = Opened::new();
    let items = o.table(ITEMS);
    let scene = a_blade(&o.state, [0.1, 1.0, 0.02]);
    let (_, exported, _) = scene_doc::exported(&o.state, scene).unwrap();
    let seen = seen(&o.state, o.id);
    let sword = to(items, "items", 0);
    let before = [SWORD, LIST, ITEMS, r"Monster\3DC\body.3DC"].map(|p| now(&o.state, o.id, p));

    // Looked at: the client, the list file and the record, the file and what stays; nothing changes.
    let look = link(&o.state, scene, &sword, &seen, None).unwrap();
    assert!(look.client.ends_with("EP4"), "{}", look.client);
    assert_eq!((look.list.as_str(), look.record), (LIST, 1));
    assert_eq!((look.parts.len(), look.part), (1, Some(0)));
    assert!(look.parts[0].held && look.parts[0].fits);
    assert_eq!(look.parts[0].texture.as_deref(), Some(SWORD_PICTURE));
    assert_eq!(look.files.len(), 1);
    let file = &look.files[0];
    assert_eq!(
        (file.path.as_str(), file.what, file.added),
        (SWORD, "mesh", false)
    );
    assert_eq!(file.size, exported.len() as u64);
    assert!(look.stops.is_empty() && look.changes.is_none());
    assert!(
        (look.notes.iter()).any(|n| n.contains(SWORD_PICTURE) && n.contains("stays as it is")),
        "{:?}",
        look.notes
    );
    assert!(kept(&o.state, o.id).changes.is_empty() && copies(&o.state, o.id).is_empty());
    assert_eq!(now(&o.state, o.id, SWORD), item_mesh());

    // Made: the row's mesh is the scene's file, read back by the reader the game's file is read with.
    let made = link(&o.state, scene, &sword, &seen, Some(&look.base)).unwrap();
    let rows = made.changes.unwrap().rows;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let staged = now(&o.state, o.id, SWORD);
    assert_eq!(staged, *exported);
    let read = counts(Kind::Item, &staged).unwrap();
    assert_eq!((read.triangles, read.bones), (12, 0));
    // Nothing else is another: not the list file, not the item table, not a file of another row.
    for (path, was) in [LIST, ITEMS, r"Monster\3DC\body.3DC"]
        .iter()
        .zip(&before[1..])
    {
        assert_eq!(now(&o.state, o.id, path), *was, "{path}");
    }

    // The same link again has nothing to change, and says so before and after.
    let again = link(&o.state, scene, &sword, &seen, None).unwrap();
    assert!(again.files.is_empty());
    assert!(again.notes.iter().any(|n| n.contains("does not change")));
    let nothing = refusal(link(&o.state, scene, &sword, &seen, Some(&again.base)));
    assert!(nothing.contains("nothing to change"), "{nothing}");

    // One Undo of the change list takes it back.
    undo(&o.state, o.id, rows[0].id).unwrap();
    assert!(kept(&o.state, o.id).changes.is_empty() && copies(&o.state, o.id).is_empty());
    assert_eq!(now(&o.state, o.id, SWORD), before[0]);

    // The small client's picture is four bytes no reader takes: with the picture asked for, that stops the link.
    let file = tempfile::tempdir().unwrap();
    let blue = file.path().join("blade.dds");
    std::fs::write(&blue, dds(BLUE)).unwrap();
    pictured(&o.state, scene, &blue);
    let with_picture = LinkTo {
        picture: true,
        ..sword
    };
    let stopped = link(&o.state, scene, &with_picture, &seen, None).unwrap();
    assert!(stopped.files.is_empty());
    assert!(
        (stopped.stops.iter())
            .any(|s| s.contains("was not written as") && s.contains(SWORD_PICTURE)),
        "{:?}",
        stopped.stops
    );
    let why = refusal(link(
        &o.state,
        scene,
        &with_picture,
        &seen,
        Some(&stopped.base),
    ));
    assert!(why.contains("The scene is not linked") && why.contains("Nothing was changed"));
    assert!(kept(&o.state, o.id).changes.is_empty() && copies(&o.state, o.id).is_empty());
}

#[test]
fn a_mesh_and_its_picture_go_in_as_one_change_and_a_file_the_record_names_but_the_client_lacks_is_added()
 {
    let c = Lists::new();
    let swords = c.table(LIST);
    let scene = a_blade(&c.state, [0.1, 1.0, 0.02]);
    let blue = c.dir.path().join("blade.dds");
    std::fs::write(&blue, dds(BLUE)).unwrap();
    pictured(&c.state, scene, &blue);
    let (_, exported, _) = scene_doc::exported(&c.state, scene).unwrap();

    // A row of the client's own list is its own record.
    let sword = LinkTo {
        picture: true,
        ..to(swords, "entries", 1)
    };
    let look = c.look(scene, &sword);
    assert_eq!((look.list.as_str(), look.record), (LIST, 1));
    let files: Vec<_> = (look.files.iter())
        .map(|f| (f.path.as_str(), f.what, f.added))
        .collect();
    assert_eq!(
        files,
        [(SWORD, "mesh", false), (SWORD_PICTURE, "picture", false)]
    );
    assert!(c.untouched());
    let made = c.make(scene, &sword, &look.base).unwrap();
    let list = kept(&c.state, c.id).changes;
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|s| s.with == Some(list[0].id)), "{list:?}");
    assert_eq!(c.now(SWORD), *exported);
    let pixel = first_pixel(&c.now(SWORD_PICTURE));
    assert!(pixel[2] > 200 && pixel[0] < 50, "{pixel:?}");
    // One Undo takes both.
    undo(&c.state, c.id, made.changes.unwrap().rows[0].id).unwrap();
    assert!(c.untouched());
    assert!(first_pixel(&c.now(SWORD_PICTURE))[0] > 200);

    // Record 0 names a mesh the client lacks, and no picture.
    let other = to(swords, "entries", 0);
    let look = c.look(scene, &other);
    assert!(!look.parts[0].held && look.parts[0].texture.is_none());
    let file = &look.files[0];
    assert_eq!(
        (file.path.as_str(), file.added),
        (r"Item\3DO\other.3DO", true)
    );
    assert!(
        look.notes.iter().any(|n| n.contains("names no picture")),
        "{:?}",
        look.notes
    );
    let no_place = c.look(
        scene,
        &LinkTo {
            picture: true,
            ..other.clone()
        },
    );
    assert!(no_place.files.is_empty());
    assert!(
        (no_place.stops.iter()).any(|s| s.contains("names no picture") && s.contains(LIST)),
        "{:?}",
        no_place.stops
    );
    c.make(scene, &other, &look.base).unwrap();
    assert_eq!(c.now(r"Item\3DO\other.3DO"), *exported);
    assert_eq!(c.now(SWORD), item_mesh());
}

#[test]
fn a_picture_that_is_another_file_since_the_scene_named_it_is_said_in_the_look_and_is_never_linked()
{
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    let c = Lists::new();
    let swords = c.table(LIST);
    let scene = a_blade(&c.state, [0.1, 1.0, 0.02]);
    let file = c.dir.path().join("blade.dds");
    std::fs::write(&file, dds(BLUE)).unwrap();
    pictured(&c.state, scene, &file);
    let sword = LinkTo {
        picture: true,
        ..to(swords, "entries", 1)
    };
    let before = c.look(scene, &sword);
    assert!(before.stops.is_empty(), "{:?}", before.stops);

    // Another picture is put where the scene's was, outside the studio: the scene still names the blue one.
    std::fs::write(&file, dds(GREEN)).unwrap();
    let look = c.look(scene, &sword);
    assert!(
        (look.stops.iter()).any(
            |s| s.contains("is not the picture the scene named any more")
                && s.contains("Name the picture again under Pictures")
        ),
        "{:?}",
        look.stops
    );
    assert!(
        !look.files.iter().any(|f| f.what == "picture"),
        "{:?}",
        look.files
    );
    let why = refusal(c.make(scene, &sword, &look.base));
    assert!(
        why.contains("The scene is not linked") && why.contains("Name the picture again"),
        "{why}"
    );
    // The look from before the file was swapped links nothing either.
    assert!(c.make(scene, &sword, &before.base).is_err());
    assert!(c.untouched());
    assert!(first_pixel(&c.now(SWORD_PICTURE))[0] > 200, "red as it was");

    // Named again, the file as it is now is the scene's picture, and goes in.
    scene_doc::ref_add(&c.state, scene, &file, Some(0)).unwrap();
    let look = c.look(scene, &sword);
    assert!(look.stops.is_empty(), "{:?}", look.stops);
    c.make(scene, &sword, &look.base).unwrap();
    let pixel = first_pixel(&c.now(SWORD_PICTURE));
    assert!(pixel[1] > 200 && pixel[0] < 50, "{pixel:?}");
}

#[test]
fn a_scene_a_row_or_a_file_that_is_another_since_the_look_refuses_the_link_and_changes_nothing() {
    let c = Lists::new();
    let swords = c.table(LIST);
    let sword = to(swords, "entries", 1);
    let scene = a_blade(&c.state, [0.1, 1.0, 0.02]);
    let look = c.look(scene, &sword);

    // The scene got another step.
    let wider = SceneOp::AddPrimitive {
        prim: Prim::Box {
            size: [0.4, 0.05, 0.05],
        },
        name: Some("Guard".to_owned()),
        parent: None,
    };
    scene_doc::step(&c.state, scene, wider, None).unwrap();
    let why = refusal(c.make(scene, &sword, &look.base));
    assert!(
        why.contains("changed since the link was looked at"),
        "{why}"
    );
    assert!(c.untouched());
    assert_eq!(c.now(SWORD), item_mesh());

    // Another row, another part or the picture asked for is another link than the one looked at.
    let look = c.look(scene, &sword);
    for other in [
        to(swords, "entries", 0),
        LinkTo {
            picture: true,
            ..sword.clone()
        },
        LinkTo {
            part: Some(0),
            ..sword.clone()
        },
    ] {
        let made = c.make(scene, &other, &look.base);
        assert!(refusal(made).contains("changed since"), "{other:?}");
    }
    assert!(c.untouched());

    // The client's file became another one: a second scene was linked there in between.
    let second = a_blade(&c.state, [0.2, 0.5, 0.02]);
    let its = c.look(second, &sword);
    c.make(second, &sword, &its.base).unwrap();
    let staged = c.now(SWORD);
    let why = refusal(c.make(scene, &sword, &look.base));
    assert!(why.contains("changed since"), "{why}");
    assert_eq!(c.now(SWORD), staged);
    assert_eq!(kept(&c.state, c.id).changes.len(), 1);
    // Looked at again, it says what the list holds already, and takes its place.
    let again = c.look(scene, &sword);
    assert!(
        (again.notes.iter()).any(|n| n.contains("is in the change list already")),
        "{:?}",
        again.notes
    );
    c.make(scene, &sword, &again.base).unwrap();
    assert_ne!(c.now(SWORD), staged);
}

/// The one-bone character mesh of the tests with one corner moved: another file than the client's.
fn taller() -> Vec<u8> {
    // The signature, the bone count, one bone's matrix and the vertex count, then 40 bytes a vertex: the third's Y.
    const THIRD_Y: usize = 4 + 4 + 64 + 4 + 2 * 40 + 4;
    let mut bytes = character();
    assert_eq!(bytes[THIRD_Y..THIRD_Y + 4], 2.0f32.to_le_bytes());
    bytes[THIRD_Y..THIRD_Y + 4].copy_from_slice(&3.0f32.to_le_bytes());
    bytes
}

fn a_body(state: &AppState, bytes: Vec<u8>) -> u64 {
    let id = scene_doc::new(state).unwrap().doc_id;
    scene_doc::add_bytes(state, id, Kind::Character, bytes, "Body", "body.3DC").unwrap();
    id
}

#[test]
fn a_monster_is_linked_by_the_mesh_that_is_chosen_and_never_with_more_bones_than_its_clips_move() {
    let o = Opened::new();
    let monsters = o.table(MONSTERS);
    let seen = seen(&o.state, o.id);
    let scene = a_body(&o.state, taller());
    let monster = to(monsters, "monsters", 0);

    // Its record draws two meshes: none is taken for the user.
    let look = link(&o.state, scene, &monster, &seen, None).unwrap();
    assert_eq!((look.list.as_str(), look.record), (MODELS, 0));
    assert_eq!((look.parts.len(), look.part), (2, None));
    assert!(look.files.is_empty());
    assert!(look.stops[0].contains("draws 2 meshes"), "{:?}", look.stops);
    let why = refusal(link(&o.state, scene, &monster, &seen, Some(&look.base)));
    assert!(why.contains("choose the one"), "{why}");

    // The body is drawn by other records too, which is said before it changes.
    let body = LinkTo {
        part: Some(0),
        ..monster.clone()
    };
    let look = link(&o.state, scene, &body, &seen, None).unwrap();
    assert_eq!(look.files[0].path, r"Monster\3DC\body.3DC");
    assert!(
        (look.notes.iter()).any(|n| n.contains("changes for all that name it")),
        "{:?}",
        look.notes
    );

    // The head is this record's alone.
    let head = LinkTo {
        part: Some(1),
        ..monster.clone()
    };
    let look = link(&o.state, scene, &head, &seen, None).unwrap();
    assert_eq!(look.files.len(), 1);
    link(&o.state, scene, &head, &seen, Some(&look.base)).unwrap();
    let staged = now(&o.state, o.id, r"Monster\3DC\head.3DC");
    assert_eq!(staged, taller());
    assert_eq!(counts(Kind::Character, &staged).unwrap().bones, 1);
    assert_eq!(now(&o.state, o.id, r"Monster\3DC\body.3DC"), character());

    // A mesh of two bones where the record's clips move one: the game would draw nothing.
    let two = a_body(&o.state, character_of(2));
    let look = link(&o.state, two, &head, &seen, None).unwrap();
    assert!(look.files.is_empty());
    assert!(
        look.stops[0].contains("moves 1 bones") && look.stops[0].contains("follows 2"),
        "{:?}",
        look.stops
    );

    // An item mesh does not take the place of a character mesh.
    let blade = a_blade(&o.state, [0.1, 1.0, 0.02]);
    let look = link(&o.state, blade, &head, &seen, None).unwrap();
    assert!(!look.parts[1].fits && look.files.is_empty());
    assert!(
        look.stops[0].contains("a character mesh (.3DC)")
            && look.stops[0].contains("an item mesh (.3DO)"),
        "{:?}",
        look.stops
    );
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
}

#[test]
fn a_row_the_studio_finds_no_list_record_for_is_refused_in_words() {
    let o = Opened::new();
    let seen = seen(&o.state, o.id);
    let scene = a_blade(&o.state, [0.1, 1.0, 0.02]);
    // A body part's list, a body's actions, and an item that is no weapon: none is guessed.
    let upper = o.table(r"Character\Human\humf_upper.MLT");
    let actions = o.table(r"Character\Human\humf_action.alt");
    let items = o.table(ITEMS);
    for (row, name) in [
        (to(upper, "entries", 0), "a body part"),
        (to(actions, "actions", 1), "an action"),
        (to(items, "items", 2), "armour"),
    ] {
        let why = refusal(link(&o.state, scene, &row, &seen, None));
        assert!(
            why.contains("A scene is linked to a weapon or a shield")
                || why.contains("has no model"),
            "{name}: {why}"
        );
        assert!(why.contains("Nothing was changed"), "{name}: {why}");
    }
    // A row that is not there.
    link(&o.state, scene, &to(items, "items", 99), &seen, None).unwrap_err();
    // A scene with nothing in it has no file to give.
    let empty = scene_doc::new(&o.state).unwrap().doc_id;
    let why = refusal(link(&o.state, empty, &to(items, "items", 0), &seen, None));
    assert!(why.contains("not exported"), "{why}");
    // A client the page shows as it was before it changed.
    link(&o.state, scene, &to(items, "items", 0), "0000", None).unwrap_err();
    assert!(kept(&o.state, o.id).changes.is_empty() && copies(&o.state, o.id).is_empty());
}

#[test]
fn a_failure_after_the_first_file_is_staged_leaves_the_list_and_every_file_as_it_was() {
    let c = Lists::new();
    let swords = c.table(LIST);
    let scene = a_blade(&c.state, [0.1, 1.0, 0.02]);
    let blue = c.dir.path().join("blade.dds");
    std::fs::write(&blue, dds(BLUE)).unwrap();
    pictured(&c.state, scene, &blue);
    let sword = LinkTo {
        picture: true,
        ..to(swords, "entries", 1)
    };
    let look = c.look(scene, &sword);
    assert_eq!(look.files.len(), 2);

    // The second file's copy cannot be written: a folder lies where it goes.
    let archive = c.state.archive(c.id).unwrap();
    let work = changes::work_of(&c.state, &archive).unwrap();
    let first = changes::reserve(&mut changes::current(&archive, &work).unwrap());
    let blocked = part_of(&work, first + 1);
    std::fs::create_dir_all(&blocked).unwrap();
    c.make(scene, &sword, &look.base).unwrap_err();
    assert!(kept(&c.state, c.id).changes.is_empty());
    assert_eq!(copies(&c.state, c.id), std::slice::from_ref(&blocked));
    assert_eq!(c.now(SWORD), item_mesh());
    assert!(first_pixel(&c.now(SWORD_PICTURE))[0] > 200);

    // What stood in the way gone, the same look still stands and is made whole.
    std::fs::remove_dir(&blocked).unwrap();
    c.make(scene, &sword, &look.base).unwrap();
    assert_eq!(kept(&c.state, c.id).changes.len(), 2);
    assert!(first_pixel(&c.now(SWORD_PICTURE))[2] > 200);
}

#[test]
fn a_studio_that_stops_while_the_copies_are_written_leaves_no_half_link_for_the_next_one() {
    let c = Lists::new();
    let swords = c.table(LIST);
    let scene = a_blade(&c.state, [0.1, 1.0, 0.02]);
    let (_, exported, _) = scene_doc::exported(&c.state, scene).unwrap();
    let sword = to(swords, "entries", 1);
    c.look(scene, &sword);
    // What a studio leaves that stops after it wrote a copy and before the list named it: the copy's unfinished file.
    let archive = c.state.archive(c.id).unwrap();
    let work = changes::work_of(&c.state, &archive).unwrap();
    let first = changes::reserve(&mut changes::current(&archive, &work).unwrap());
    std::fs::create_dir_all(part_of(&work, first).parent().unwrap()).unwrap();
    std::fs::write(part_of(&work, first), &exported[..exported.len() / 2]).unwrap();
    drop(archive);
    let Lists { dir, state, .. } = c;
    drop(state);

    // The next studio: the list names nothing, and the row draws what it drew.
    let next = Lists::again(dir);
    assert!(kept(&next.state, next.id).changes.is_empty());
    assert_eq!(next.now(SWORD), item_mesh());
    let swords = next.table(LIST);
    let sword = to(swords, "entries", 1);
    // The same steps give the same file, byte for byte, in another studio.
    let scene = a_blade(&next.state, [0.1, 1.0, 0.02]);
    let (_, again, _) = scene_doc::exported(&next.state, scene).unwrap();
    assert_eq!(*again, *exported);
    // The link is made whole over what was left.
    let look = next.look(scene, &sword);
    next.make(scene, &sword, &look.base).unwrap();
    assert_eq!(next.now(SWORD), *exported);
    assert_eq!(kept(&next.state, next.id).changes.len(), 1);

    // Stopped again, with the link in the list: the studio after it finds the whole link, not a part of it.
    let Lists { dir, state, .. } = next;
    drop(state);
    let last = Lists::again(dir);
    assert_eq!(kept(&last.state, last.id).changes.len(), 1);
    assert_eq!(last.now(SWORD), *exported);
}

#[test]
fn a_copy_with_its_own_look_is_linked_without_touching_the_row_it_was_copied_from() {
    let o = Opened::new();
    let (items, swords) = (o.table(ITEMS), o.table(LIST));
    // The copy gets a record of its own in the list, and files of its own in the change list.
    let skin = Skin {
        tables: vec![swords],
        seen: seen(&o.state, o.id),
        texture: None,
        mesh: Some("blue.3do".to_owned()),
        expect: None,
    };
    let list_of_items = list("items");
    let of = Copy {
        table_id: items,
        list: &list_of_items,
        like: Some(1 << 8),
        key: None,
        copy: 0,
        name: "Blue Sword",
        edits: &[],
        over: None,
    };
    let table_seen = with_doc(&o.state, items, |doc| Ok(seen_of(doc, None))).unwrap();
    clone(&o.state, &of, &table_seen, &[], Some(&skin)).unwrap();
    let after_copy = kept(&o.state, o.id).changes.len();
    assert_eq!(now(&o.state, o.id, r"Item\3DO\blue.3do"), item_mesh());

    // The copy is row 2, drawn by record 2: its mesh is the new file, which the list adds.
    let scene = a_blade(&o.state, [0.1, 1.0, 0.02]);
    let (_, exported, _) = scene_doc::exported(&o.state, scene).unwrap();
    let seen = seen(&o.state, o.id);
    let copy = to(items, "items", 2);
    let look = link(&o.state, scene, &copy, &seen, None).unwrap();
    assert_eq!((look.list.as_str(), look.record), (LIST, 2));
    assert_eq!(look.files[0].path, r"Item\3DO\blue.3do");
    assert!(
        (look.notes.iter()).any(|n| n.contains("is in the change list already")),
        "{:?}",
        look.notes
    );
    link(&o.state, scene, &copy, &seen, Some(&look.base)).unwrap();
    assert_eq!(now(&o.state, o.id, r"Item\3DO\blue.3do"), *exported);
    // The sword it was copied from is as it was.
    assert_eq!(now(&o.state, o.id, SWORD), item_mesh());
    assert!(kept(&o.state, o.id).changes.len() >= after_copy);
}

#[test]
fn a_file_of_the_same_name_in_two_open_clients_changes_only_in_the_client_of_the_row() {
    let c = Lists::new();
    // A second client with the same paths, open in the same studio.
    let files = vec![
        (LIST, itm()),
        (SWORD, item_mesh()),
        (SWORD_PICTURE, dds(RED)),
    ];
    let other_sah = client_of(&c.dir.path().join("EP5"), &files);
    let other = open(&c.state, &other_sah).unwrap().id;
    assert_ne!(other, c.id);
    let table_in = |client: u64| {
        let at = entry(&c.state, client, LIST);
        block_on(open_table(&c.state, client, at)).unwrap().table_id
    };
    let (first, second) = (table_in(c.id), table_in(other));
    let scene = a_blade(&c.state, [0.1, 1.0, 0.02]);
    let (_, exported, _) = scene_doc::exported(&c.state, scene).unwrap();

    // The row says which client: the look names its folder, and the other client's index is not taken for it.
    let row = to(second, "entries", 1);
    let its_seen = seen(&c.state, other);
    let look = link(&c.state, scene, &row, &its_seen, None).unwrap();
    assert!(look.client.ends_with("EP5"), "{}", look.client);
    link(&c.state, scene, &row, &seen(&c.state, c.id), None).unwrap_err();
    link(&c.state, scene, &row, &its_seen, Some(&look.base)).unwrap();
    assert_eq!(now(&c.state, other, SWORD), *exported);
    // The first client has the same path, and is as it was: its file, its list and its copies.
    assert_eq!(c.now(SWORD), item_mesh());
    assert!(c.untouched());
    assert_eq!(kept(&c.state, other).changes.len(), 1);
    // A look made for one client does not make the link in the other.
    let first_row = to(first, "entries", 1);
    let made = link(
        &c.state,
        scene,
        &first_row,
        &seen(&c.state, c.id),
        Some(&look.base),
    );
    assert!(refusal(made).contains("changed since"));
    assert!(c.untouched());
}

/// Writes a made-up client into the folder `STUDIO_SCENE_LINK_OUT` names, for a run of the link in the real window:
/// the lists and files of [`Lists`] with an item table and a monster table whose rows draw them. Nothing of a real
/// client is in it.
#[test]
#[ignore = "writes a made-up client for a window run: needs STUDIO_SCENE_LINK_OUT"]
fn the_made_up_client_is_written_for_a_window_run() {
    let Ok(dir) = std::env::var("STUDIO_SCENE_LINK_OUT") else {
        return;
    };
    // The weapons' icon sheet as the item rows name it: 4 icons across, 16 down, each 32 pixels, a ramp of colours.
    let (w, h) = (128u32, 512u32);
    let rgba = (0..w * h)
        .flat_map(|i| [(i % w) as u8, (i / w / 2) as u8, 64, 255])
        .collect();
    let sheet = Image {
        width: w,
        height: h,
        stored: Stored::Rgba(vec![rgba]),
        kind: "PNG".into(),
    };
    let mut files = list_files();
    files.push((ITEMS, items(None)));
    files.push((MONSTERS, monsters()));
    files.push((
        r"interface\icon\01.dds",
        write_new(Own::Dds, &sheet).unwrap().bytes,
    ));
    let sah = client_of(Path::new(&dir), &files);
    assert!(sah.is_file());
}

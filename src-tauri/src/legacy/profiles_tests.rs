//! The profile registry in the app ([`super`]): files in the local folder, imports that show first and refuse whole,
//! and a client's tables against the profile it was given.

use std::path::Path;

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};

use super::*;
use crate::commands::legacy_open::open;
use crate::legacy::route::tests::{client_of, state};

const MINE: &str = r#"{ "registry": 1, "id": "my-server", "name": "My server", "inherits": "ep5",
  "tables": { "Item.SData": "ep6" }, "notes": "Episode 5 with Episode 6's items" }"#;

fn put(dir: &Path, name: &str, text: &str) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// An `Item.SData` of one item in records of `record` bytes, in the envelope.
fn items(record: usize) -> Vec<u8> {
    let mut fixed = vec![0u8; record];
    (fixed[0], fixed[1], fixed[4]) = (1, 1, 5);
    let file = ItemFile {
        record,
        groups: vec![vec![ItemRecord {
            texts: [b"Sword\0".to_vec(), Vec::new()],
            fixed,
        }]],
    };
    envelope::seal(&file.write()).unwrap()
}

fn custom_ids(registry: &Registry) -> Vec<&str> {
    let custom = registry.profiles.iter().filter(|p| !p.builtin);
    custom.map(|p| p.id.as_str()).collect()
}

#[test]
fn the_registry_is_the_built_in_profiles_until_a_file_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let registry = registry(&state).unwrap();
    let ids: Vec<&str> = registry.profiles.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6", "ep8"]);
    assert!(registry.diagnostics.is_empty());
    assert_eq!(registry.version, 1);
    assert!(Path::new(&registry.folder).ends_with(Path::new("Data Studio").join("profiles")));
    assert!(
        !Path::new(&registry.folder).exists(),
        "asking makes no folder"
    );
}

#[test]
fn an_import_shows_first_writes_one_file_an_id_and_says_what_a_second_one_changes() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let picked = put(&dir.path().join("downloads"), "mine.json", MINE);

    let dry = import(&state, &picked, true).unwrap();
    assert!(!dry.written && dry.replaces.is_none());
    assert_eq!(
        dry.changes,
        [
            "New profile \"My server\" on Episode 5",
            "Item.SData: Episode 6 (Item.SData, 134 bytes a record)"
        ]
    );
    assert!(
        custom_ids(&registry(&state).unwrap()).is_empty(),
        "a dry run writes nothing"
    );

    let done = import(&state, &picked, false).unwrap();
    assert!(done.written);
    let registry_now = registry(&state).unwrap();
    assert_eq!(custom_ids(&registry_now), ["my-server"]);
    let folder = Path::new(&registry_now.folder);
    assert!(folder.join("my-server.json").is_file());

    // The same profile again as TOML, with another form: what differs is said, and one file is left.
    let toml = "registry = 1\nid = \"my-server\"\nname = \"My server\"\ninherits = \"ep5\"\n\n[tables]\n\"Item.SData\" = \"ep6-132\"\n";
    let again = put(&dir.path().join("downloads"), "mine.toml", toml);
    let second = import(&state, &again, true).unwrap();
    assert_eq!(
        second.replaces.as_ref().map(|p| p.id.as_str()),
        Some("my-server")
    );
    assert_eq!(
        second.changes,
        [
            "Item.SData: Episode 6 (Item.SData, 134 bytes a record) becomes Episode 6 (Item.SData, 132 bytes a record)",
            "Notes: changed"
        ]
    );
    import(&state, &again, false).unwrap();
    let files: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, ["my-server.json"]);
    let same = import(&state, &again, true).unwrap();
    assert_eq!(
        same.changes,
        ["Nothing differs from the profile that is there"]
    );
}

#[test]
fn an_import_that_does_not_read_or_resolve_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let downloads = dir.path().join("downloads");
    let refused = |name: &str, text: &str| {
        let picked = put(&downloads, name, text);
        import(&state, &picked, false).unwrap_err().message
    };
    let keyed = MINE.replacen("\"registry\": 1", "\"registry\": 1, \"key\": \"00ff\"", 1);
    assert!(refused("keyed.json", &keyed).contains("unknown field `key`"));
    let orphan = MINE.replace("\"ep5\"", "\"nobody\"");
    assert!(refused("orphan.json", &orphan).contains("which is no profile here"));
    let form = MINE.replace("\"ep6\"", "\"ep9\"");
    assert!(refused("form.json", &form).contains("Item.SData has no form \"ep9\""));
    assert!(refused("empty.json", "").contains("empty.json"));
    assert!(refused("big.json", &" ".repeat(70_000)).contains("at most 65536"));
    assert!(refused("bad.toml", "registry = ").contains("bad.toml"));
    assert!(custom_ids(&registry(&state).unwrap()).is_empty());
    assert!(!Path::new(&registry(&state).unwrap().folder).exists());
}

#[test]
fn a_profile_another_stands_on_is_not_changed_under_it_or_taken_out() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let downloads = dir.path().join("downloads");
    import(&state, &put(&downloads, "a.json", MINE), false).unwrap();
    let child = r#"{ "registry": 1, "id": "child", "name": "Child", "inherits": "my-server" }"#;
    import(&state, &put(&downloads, "b.json", child), false).unwrap();
    // The parent made to stand on its own child: refused, both stay as they are.
    let looped = MINE.replace("\"ep5\"", "\"child\"");
    let why = import(&state, &put(&downloads, "c.json", &looped), false)
        .unwrap_err()
        .message;
    assert!(why.contains("stands on itself"), "{why}");
    assert_eq!(
        custom_ids(&registry(&state).unwrap()),
        ["child", "my-server"]
    );

    let why = remove(&state, "my-server").unwrap_err().message;
    assert!(why.contains("\"child\" stands on it"), "{why}");
    assert!(
        remove(&state, "ep6")
            .unwrap_err()
            .message
            .contains("no custom profile")
    );
    remove(&state, "child").unwrap();
    remove(&state, "my-server").unwrap();
    assert!(custom_ids(&registry(&state).unwrap()).is_empty());
}

#[test]
fn key_material_is_neither_read_as_a_profile_nor_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let downloads = dir.path().join("downloads");
    import(&state, &put(&downloads, "a.json", MINE), false).unwrap();
    // A file whose name says key material, holding text that is no profile: nothing of it comes back in the words.
    for name in ["signing.p8", "store.dpapi"] {
        let held = put(&downloads, name, "not-a-profile-but-private");
        for dry in [true, false] {
            let e = import(&state, &held, dry).unwrap_err();
            assert!(e.message.contains("key material"), "{}", e.message);
            assert!(!e.message.contains("private"), "{}", e.message);
            assert!(!e.message.contains(name), "{}", e.message);
        }
        let e = export(&state, "my-server", &held).unwrap_err();
        assert!(e.message.contains("key material"), "{}", e.message);
        assert_eq!(
            std::fs::read_to_string(&held).unwrap(),
            "not-a-profile-but-private"
        );
    }
}

#[test]
fn a_profile_is_not_exported_into_an_open_clients_folder() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    import(
        &state,
        &put(&dir.path().join("downloads"), "a.json", MINE),
        false,
    )
    .unwrap();
    let folders = [("Item", vec![("Item.SData", items(EP64_RECORD))])];
    let client = dir.path().join("EP6");
    open(&state, &client_of(&client, &folders)).unwrap();
    let out = client.join("my-server.json");
    assert!(export(&state, "my-server", &out).is_err());
    assert!(!out.exists());
}

#[test]
fn an_exported_profile_comes_back_the_same_as_json_and_as_toml() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let downloads = dir.path().join("downloads");
    import(&state, &put(&downloads, "a.json", MINE), false).unwrap();
    for name in ["out.json", "out.toml"] {
        let out = downloads.join(name);
        export(&state, "my-server", &out).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(
            text.contains("my-server") && text.contains("Item.SData"),
            "{text}"
        );
        let back = import(&state, &out, true).unwrap();
        assert_eq!(
            back.changes,
            ["Nothing differs from the profile that is there"],
            "{name}"
        );
    }
    assert!(export(&state, "ep6", &downloads.join("no.json")).is_err());
    assert!(!downloads.join("no.json").exists());
}

#[test]
fn a_file_that_does_not_read_is_said_and_the_others_are_still_there() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let folder = dir
        .path()
        .join("local")
        .join("Data Studio")
        .join("profiles");
    put(&folder, "broken.json", "{ not json");
    put(&folder, "my-server.json", MINE);
    put(&folder, "readme.txt", "not a profile");
    let registry = registry(&state).unwrap();
    assert_eq!(custom_ids(&registry), ["my-server"]);
    let said: Vec<&str> = registry
        .diagnostics
        .iter()
        .map(|d| d.profile.as_str())
        .collect();
    assert_eq!(said, ["broken.json"]);
    assert!(registry.diagnostics[0].text.starts_with("not read: "));
}

#[test]
fn a_profile_in_a_file_named_by_hand_is_found_by_its_id_and_an_id_is_never_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let folder = dir
        .path()
        .join("local")
        .join("Data Studio")
        .join("profiles");
    put(&folder, "anything.json", MINE);
    // A file outside the folder whose own id is the path to it: asked for by that id, it is not found or touched.
    let outside = MINE.replace("my-server", "..\\\\outside");
    let lure = put(
        &dir.path().join("local").join("Data Studio"),
        "outside.json",
        &outside,
    );
    assert!(remove(&state, "..\\outside").is_err());
    assert!(export(&state, "..\\outside", &dir.path().join("out.json")).is_err());
    assert!(lure.is_file() && !dir.path().join("out.json").exists());

    export(&state, "my-server", &dir.path().join("out.json")).unwrap();
    // Taken in again, the file named by hand gives way to `<id>.json`: one file an id.
    import(&state, &dir.path().join("out.json"), false).unwrap();
    let names: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["my-server.json"]);
    remove(&state, "my-server").unwrap();
    assert!(custom_ids(&registry(&state).unwrap()).is_empty());
}

#[test]
fn a_clients_tables_are_checked_against_the_profile_it_was_given() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let folders = [("Item", vec![("Item.SData", items(EP64_RECORD))])];
    let sah = client_of(&dir.path().join("EP6"), &folders);
    let before = std::fs::read(&sah).unwrap();
    let id = open(&state, &sah).unwrap().id;

    let none = client_profile(&state, id).unwrap();
    assert!(none.chosen.is_none() && none.profile.is_none() && none.checked == 0);

    let ep6 = set_client_profile(&state, id, Some("ep6".to_owned())).unwrap();
    assert_eq!(
        (ep6.checked, ep6.other.len()),
        (1, 0),
        "134 bytes a record is Episode 6's"
    );

    let ep5 = set_client_profile(&state, id, Some("ep5".to_owned())).unwrap();
    assert_eq!(ep5.other.len(), 1);
    let other = &ep5.other[0];
    assert!(
        other.path.ends_with("Item.SData") && other.form.contains("134 bytes"),
        "{other:?}"
    );
    assert!(other.expected[0].contains("81 bytes") && !other.pinned);

    // A custom profile on Episode 5 that names Episode 6's items: the same table is as expected.
    import(
        &state,
        &put(&dir.path().join("downloads"), "a.json", MINE),
        false,
    )
    .unwrap();
    let mine = set_client_profile(&state, id, Some("my-server".to_owned())).unwrap();
    assert_eq!((mine.checked, mine.other.len()), (1, 0));
    assert_eq!(mine.profile.as_ref().map(|p| p.base), Some("ep5"));
    // It is kept with the client's work, and asked again it is the same.
    assert_eq!(
        client_profile(&state, id).unwrap().chosen.as_deref(),
        Some("my-server")
    );

    let why = set_client_profile(&state, id, Some("nobody".to_owned()))
        .unwrap_err()
        .message;
    assert!(why.contains("no profile in the registry"), "{why}");
    assert_eq!(
        client_profile(&state, id).unwrap().chosen.as_deref(),
        Some("my-server")
    );

    // The profile taken out of the registry: the client still says which it was given, and why it is not there.
    remove(&state, "my-server").unwrap();
    let gone = client_profile(&state, id).unwrap();
    assert_eq!(gone.chosen.as_deref(), Some("my-server"));
    assert!(gone.profile.is_none() && gone.missing.is_some_and(|m| m.contains("my-server")));

    let cleared = set_client_profile(&state, id, None).unwrap();
    assert!(cleared.chosen.is_none() && cleared.missing.is_none());
    // The client's own folder holds what it held: nothing of this is written there.
    assert_eq!(std::fs::read(&sah).unwrap(), before);
    let names: Vec<String> = std::fs::read_dir(sah.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["data.saf", "data.sah"]);
}

#[test]
fn a_project_whose_episode_was_set_reads_as_that_profile_until_one_is_chosen_here() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let folders = [("Item", vec![("Item.SData", items(EP64_RECORD))])];
    let id = open(&state, &client_of(&dir.path().join("EP6"), &folders))
        .unwrap()
        .id;
    // The record of the client's work, as a project with Episode 5 set has it.
    let work = work(&state, id).unwrap();
    let record = places::record_of(&work).unwrap();
    let with_episode = places::Record {
        episode: Some(5),
        ..record
    };
    places::write_record(&work, &with_episode).unwrap();
    let before = std::fs::read(work.join("place.json")).unwrap();

    let read = client_profile(&state, id).unwrap();
    assert!(read.from_project);
    assert_eq!(read.chosen.as_deref(), Some("ep5"));
    assert_eq!(
        read.other.len(),
        1,
        "checked as Episode 5's: its 134-byte items are another form"
    );
    // A choice made here stands over it, also the choice of none, and the record is not rewritten by either.
    let chosen = set_client_profile(&state, id, Some("ep6".to_owned())).unwrap();
    assert!(!chosen.from_project && chosen.other.is_empty());
    let none = set_client_profile(&state, id, None).unwrap();
    assert!(none.chosen.is_none() && !none.from_project);
    assert_eq!(std::fs::read(work.join("place.json")).unwrap(), before);
    // The choice file taken away: the project's episode shows again.
    std::fs::remove_file(work.join(CHOICE)).unwrap();
    assert_eq!(
        client_profile(&state, id).unwrap().chosen.as_deref(),
        Some("ep5")
    );
    // A choice file that does not read is said, never read as "none".
    std::fs::write(work.join(CHOICE), b"{ not json").unwrap();
    let broken = client_profile(&state, id).unwrap();
    assert!(broken.chosen.is_none() && broken.missing.is_some_and(|m| m.contains("does not read")));
}

#[test]
fn an_81_byte_item_table_is_another_form_than_episode_6_expects() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("local"));
    let folders = [("Item", vec![("Item.SData", items(EP54_RECORD))])];
    let id = open(&state, &client_of(&dir.path().join("EP5"), &folders))
        .unwrap()
        .id;
    let ep5 = set_client_profile(&state, id, Some("ep5".to_owned())).unwrap();
    assert_eq!((ep5.checked, ep5.other.len()), (1, 0));
    let ep6 = set_client_profile(&state, id, Some("ep6".to_owned())).unwrap();
    assert_eq!(ep6.other.len(), 1);
    assert!(ep6.other[0].form.contains("81 bytes"));
    assert_eq!(
        ep6.other[0].expected.len(),
        2,
        "both of Episode 6's item forms"
    );
}

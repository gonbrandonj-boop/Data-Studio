//! A client's setup: its server folder and database connections, kept in its place's work folder,
//! read again after the state is dropped; a gone folder named; never written into the client or the server's folder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::places;
use super::setup::{
    Connection, ConnectionState, ConnectionView, Engine, ServerFolder, Setup, choose_server,
    drop_server, setup_of, unlink_server,
};
use super::tests::{client, listing, refusal, state};
use crate::commands::legacy_open::open;

/// A client in `dir`/EP5, the old server's `Data` beside it with one file, and the profile: the three folders.
fn three(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let sah = client(&dir.join("EP5"), false);
    let server = dir.join("Server").join("Data");
    std::fs::create_dir_all(&server).unwrap();
    std::fs::write(server.join("Map.ini"), b"[Map]\r\n").unwrap();
    (sah, server, dir.join("profile"))
}

/// The `setup.json` of the client `sah`'s place in `profile`.
fn setup_file(profile: &Path, sah: &Path) -> PathBuf {
    let place = places::id_of(&crate::commands::archive::canonical(sah));
    places::folder(profile, &place).join("setup.json")
}

fn folder(path: &Path, gone: Option<String>) -> Option<ServerFolder> {
    Some(ServerFolder {
        path: path.to_path_buf(),
        name: "Data".into(),
        gone,
    })
}

/// The server folder linked to a client is read again after the state is dropped, when the client opens again (from
/// Recent too: the same place); it is kept in the place's work folder, and nothing is written into the client's folder
/// or the server's.
#[test]
fn the_setup_is_read_again_after_the_state_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, server, profile) = three(dir.path());
    let before = (listing(sah.parent().unwrap()), listing(&server));
    {
        let state = state(&profile);
        let id = open(&state, &sah).unwrap().id;
        let empty = setup_of(&state, id).unwrap();
        assert_eq!(
            (empty.server, empty.connections.len()),
            (None, 0),
            "a client's setup starts empty"
        );
        assert_eq!(
            choose_server(&state, id, &server).unwrap().server,
            folder(&server, None)
        );
    }
    assert!(setup_file(&profile, &sah).is_file());

    let state = state(&profile);
    let recent = places::recent(&profile);
    assert_eq!(recent.len(), 1, "Recent lists the client");
    let id = open(&state, &recent[0].place.path).unwrap().id;
    assert_eq!(setup_of(&state, id).unwrap().server, folder(&server, None));
    assert_eq!(
        before,
        (listing(sah.parent().unwrap()), listing(&server)),
        "nothing is written into the client's folder or the server's"
    );
}

/// A server folder that is not there any more is named, after the state is dropped too; Unlink takes it away, and the
/// setup says so after the next start.
#[test]
fn a_gone_server_folder_is_named_and_unlinked() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, server, profile) = three(dir.path());
    let gone = Some(format!("{} is not there any more", server.display()));
    {
        let state = state(&profile);
        let id = open(&state, &sah).unwrap().id;
        choose_server(&state, id, &server).unwrap();
        std::fs::remove_dir_all(server.parent().unwrap()).unwrap();
        assert_eq!(
            setup_of(&state, id).unwrap().server,
            folder(&server, gone.clone())
        );
    }
    {
        let state = state(&profile);
        let id = open(&state, &sah).unwrap().id;
        assert_eq!(setup_of(&state, id).unwrap().server, folder(&server, gone));
        assert_eq!(unlink_server(&state, id).unwrap().server, None);
    }
    let state = state(&profile);
    let id = open(&state, &sah).unwrap().id;
    assert_eq!(setup_of(&state, id).unwrap().server, None);
}

/// A folder dropped on the client's view fills its Server root only when it is empty: a linked folder is kept, the drop
/// refused in words, also when its folder cannot be seen now (gone, a drive unplugged); only Choose replaces it.
#[test]
fn a_drop_fills_only_an_empty_server_root_and_choose_replaces() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, server, profile) = three(dir.path());
    let copy = dir.path().join("Copy").join("Data");
    let moved = dir.path().join("Moved").join("Data");
    for folder in [&copy, &moved] {
        std::fs::create_dir_all(folder).unwrap();
        // An old server's Data folder has one of its marks.
        std::fs::write(folder.join("Map.ini"), b"[Map]\r\n").unwrap();
    }
    let state = state(&profile);
    let id = open(&state, &sah).unwrap().id;

    assert_eq!(
        drop_server(&state, id, &server).unwrap().server,
        folder(&server, None),
        "an empty root is filled"
    );
    let already = |linked: &Path| {
        format!(
            "This client's server folder is {} already: a drop fills only an empty Server root. Unlink it from the \
             Server menu first, or replace it with Choose there.",
            linked.display()
        )
    };
    assert_eq!(refusal(drop_server(&state, id, &copy)), already(&server));
    assert_eq!(setup_of(&state, id).unwrap().server, folder(&server, None));
    assert_eq!(
        drop_server(&state, id, &server).unwrap().server,
        folder(&server, None),
        "the same folder again changes nothing"
    );
    let upper = match cfg!(windows) {
        true => PathBuf::from(server.to_string_lossy().to_uppercase()),
        false => server.clone(),
    };
    assert_eq!(
        drop_server(&state, id, &upper).unwrap().server,
        folder(&server, None),
        "the same folder in other letters is no other folder (Windows reads paths so): kept as it was linked"
    );
    std::fs::remove_dir_all(server.parent().unwrap()).unwrap();
    assert_eq!(
        refusal(drop_server(&state, id, &copy)),
        already(&server),
        "a folder that cannot be seen now is kept"
    );
    let gone = format!("{} is not there any more", server.display());
    assert_eq!(
        setup_of(&state, id).unwrap().server,
        folder(&server, Some(gone))
    );
    assert_eq!(
        choose_server(&state, id, &moved).unwrap().server,
        folder(&moved, None),
        "Choose replaces"
    );
}

/// A client's folder is not the server's Data: Choose and a drop refuse it in words and keep nothing. It is one that
/// holds data.sah or data.saf at its top (one with only DATA.SAF too), or the open client's own folder, whatever its
/// index is named.
#[test]
fn a_folder_holding_a_client_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (_sah, _server, profile) = three(dir.path());
    let saf_only = dir.path().join("Half");
    std::fs::create_dir_all(&saf_only).unwrap();
    std::fs::write(saf_only.join("DATA.SAF"), b"").unwrap();
    let renamed = client(&dir.path().join("Game"), false);
    let sah = renamed.with_file_name("game.sah");
    std::fs::rename(&renamed, &sah).unwrap();
    std::fs::rename(renamed.with_extension("saf"), sah.with_extension("saf")).unwrap();
    let state = state(&profile);
    let id = open(&state, &sah).unwrap().id;
    let others = dir.path().join("EP5");
    for folder in [sah.parent().unwrap(), others.as_path(), saf_only.as_path()] {
        let words = format!(
            "{} is an old client's folder, not the old server's Data folder. Nothing was linked.",
            folder.display()
        );
        assert_eq!(refusal(choose_server(&state, id, folder)), words);
        assert_eq!(refusal(drop_server(&state, id, folder)), words);
    }
    assert!(!setup_file(&profile, &sah).exists(), "nothing kept");
}

/// The connections a setup holds are shown Offline, and Choose and Unlink keep every one of them.
#[test]
fn choose_and_unlink_keep_the_connections_and_each_reads_offline() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, server, profile) = three(dir.path());
    let state = state(&profile);
    let id = open(&state, &sah).unwrap().id;
    let connection = Connection {
        engine: Engine::SqlServer,
        host: "127.0.0.1".into(),
        port: 1433,
        database: "PS_GameDefs".into(),
        user: "shaiya".into(),
    };
    let kept = Setup {
        server: None,
        connections: vec![connection.clone()],
        monster_source: None,
        code_page: None,
        table_pages: Default::default(),
    };
    std::fs::write(
        setup_file(&profile, &sah),
        serde_json::to_string(&kept).unwrap(),
    )
    .unwrap();
    let shown = vec![ConnectionView {
        connection,
        state: ConnectionState::Offline,
    }];

    assert_eq!(setup_of(&state, id).unwrap().connections, shown);
    assert_eq!(
        choose_server(&state, id, &server).unwrap().connections,
        shown
    );
    assert_eq!(unlink_server(&state, id).unwrap().connections, shown);
    let file: Setup =
        serde_json::from_str(&std::fs::read_to_string(setup_file(&profile, &sah)).unwrap())
            .unwrap();
    assert_eq!(file, kept);
}

/// A setup file that cannot be read is named and left as it is: Choose and Unlink change nothing.
#[test]
fn a_setup_that_cannot_be_read_is_left_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, server, profile) = three(dir.path());
    let state = state(&profile);
    let id = open(&state, &sah).unwrap().id;
    let file = setup_file(&profile, &sah);
    std::fs::write(&file, b"{ \"server\": ").unwrap();

    for why in [
        refusal(setup_of(&state, id)),
        refusal(choose_server(&state, id, &server)),
        refusal(unlink_server(&state, id)),
    ] {
        assert!(
            why.contains(&format!("{} cannot be read", file.display()))
                && why.contains("it is left as it is"),
            "{why}"
        );
    }
    assert_eq!(std::fs::read(&file).unwrap(), b"{ \"server\": ");
}

/// Choose takes a folder: a file or a path that is not there is refused in words, and nothing is kept.
#[test]
fn choose_refuses_what_is_not_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, server, profile) = three(dir.path());
    let state = state(&profile);
    let id = open(&state, &sah).unwrap().id;
    for path in [server.join("Map.ini"), server.join("Missing")] {
        assert_eq!(
            refusal(choose_server(&state, id, &path)),
            format!(
                "{} is not a folder: choose the old server's Data folder",
                path.display()
            )
        );
    }
    assert!(!setup_file(&profile, &sah).exists());
    assert!(refusal(setup_of(&state, 99)).contains("is not open"));
}

/// A real EP5 client and the copy of the old server's `Data` in one setup, read again after the state is dropped;
/// neither folder changes. Skips unless `STUDIO_LEGACY_SAMPLES` and `STUDIO_LEGACY_SERVER` (that `Data`) are set.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_ep5_client_and_the_old_servers_data_in_one_setup() {
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    let Some(server) = std::env::var_os("STUDIO_LEGACY_SERVER").map(PathBuf::from) else {
        return;
    };
    let server = std::path::absolute(server).unwrap();
    // The server folder's own top level only: nothing above or below it is listed.
    let top = |dir: &Path| {
        let mut out: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let meta = e.as_ref().unwrap().metadata().unwrap();
                (e.unwrap().file_name(), meta.len(), meta.modified().ok())
            })
            .collect();
        out.sort();
        out
    };
    let before = (super::real_tests::listing(&samples), top(&server));
    let profile = tempfile::tempdir().unwrap();
    let sah = samples.join("EP5").join("data.sah");
    {
        let state = state(profile.path());
        let id = open(&state, &sah).unwrap().id;
        choose_server(&state, id, &server).unwrap();
    }
    let state = state(profile.path());
    let id = open(&state, &sah.with_extension("saf")).unwrap().id;
    let setup = setup_of(&state, id).unwrap();
    assert_eq!(setup.server, folder(&server, None));
    assert!(setup.connections.is_empty());
    assert_eq!(before, (super::real_tests::listing(&samples), top(&server)));
}

/// "Reveal in File Explorer" shows an open client's own folder, the one its `data.sah` is in, and nothing else: an id
/// no client is open as names no folder.
#[test]
fn the_folder_shown_for_a_client_is_its_own_and_only_while_it_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, _, profile) = three(dir.path());
    let state = state(&profile);
    let id = open(&state, &sah).unwrap().id;
    let folder = super::client_folder(&state, id).unwrap();
    assert_eq!(
        crate::commands::archive::canonical(&folder),
        crate::commands::archive::canonical(sah.parent().unwrap())
    );
    let none = super::client_folder(&state, id + 1).unwrap_err();
    assert_eq!(none.code, "not_found", "{}", none.message);
}

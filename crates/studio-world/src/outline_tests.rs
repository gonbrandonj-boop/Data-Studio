#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::*;

fn folder(id: u64, name: &str) -> Folder {
    Folder {
        id,
        name: name.to_owned(),
        ..Folder::default()
    }
}

#[test]
fn a_folder_is_kept_hidden_or_locked_and_one_written_before_layers_reads_as_neither() {
    let dir = tempfile::tempdir().unwrap();
    let outlines = Outlines::new(dir.path().to_path_buf());
    std::fs::write(
        dir.path().join(FILE),
        br#"{"folders":[{"id":1,"name":"Camp"}],"things":[],"group":"","closed":[]}"#,
    )
    .unwrap();
    let mut was = outlines.list().unwrap();
    assert!(!was.folders[0].hidden && !was.folders[0].locked);
    was.folders[0].hidden = true;
    was.folders.push(Folder {
        locked: true,
        ..folder(2, "Walls")
    });
    outlines.set(was).unwrap();
    let now = outlines.list().unwrap();
    let flags: Vec<_> = now.folders.iter().map(|f| (f.hidden, f.locked)).collect();
    assert_eq!(flags, [(true, false), (false, true)]);
}

fn thing(list: &str, row: u32, folder: Option<u64>, label: &str) -> Thing {
    Thing {
        list: list.to_owned(),
        row,
        name: format!("model-{row}"),
        at: Some([1.5, -2.25, 3.0]),
        folder,
        label: label.to_owned(),
        of: 12,
        gone: false,
    }
}

/// An outline every rule allows.
fn good() -> Outline {
    Outline {
        folders: vec![folder(1, "Camp"), folder(7, "Walls")],
        things: vec![
            thing("client:pl:0", 3, Some(1), ""),
            thing("client:pl:0", 4, None, "The gate"),
            thing("server:npcs", 3, Some(7), "Guard"),
        ],
        group: "kind".to_owned(),
        closed: vec!["client:pl:0".to_owned(), "folder:7".to_owned()],
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join("outline.json")
}

#[test]
fn a_map_with_no_outline_has_an_empty_one() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    assert_eq!(outline.list().unwrap(), Outline::default());
    assert!(!file(dir.path()).exists(), "reading it makes no file");
}

#[test]
fn an_outline_set_is_the_one_listed() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    assert_eq!(outline.set(good()).unwrap(), good());
    assert_eq!(outline.list().unwrap(), good());

    let text = std::fs::read_to_string(file(dir.path())).unwrap();
    assert!(!text.contains('\n'), "compact: {text}");
    assert!(
        text.starts_with(r#"{"folders":[{"id":1,"name":"Camp"},"#),
        "{text}"
    );

    let fewer = Outline {
        things: Vec::new(),
        ..good()
    };
    assert_eq!(outline.set(fewer.clone()).unwrap(), fewer);
    assert_eq!(outline.list().unwrap(), fewer, "the one before is gone");
}

#[test]
fn an_outline_is_kept_where_its_folder_is_not_made_yet() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().join("world").join("map-2"));
    outline.set(good()).unwrap();
    assert_eq!(outline.list().unwrap(), good());
}

/// Each outline a rule refuses, with a word its message must hold.
fn refused() -> Vec<(&'static str, Outline, &'static str)> {
    let with = |change: &dyn Fn(&mut Outline)| {
        let mut outline = good();
        change(&mut outline);
        outline
    };
    vec![
        (
            "too many folders",
            with(&|o| o.folders = (0..2_001).map(|k| folder(k, &format!("f{k}"))).collect()),
            "2000 folders",
        ),
        (
            "a folder with no name",
            with(&|o| o.folders[0].name = "   ".to_owned()),
            "name",
        ),
        (
            "a folder's name too long",
            with(&|o| o.folders[0].name = "n".repeat(81)),
            "80 characters",
        ),
        (
            "two folders with one id",
            with(&|o| o.folders[1].id = 1),
            "id 1",
        ),
        (
            "two folders with one name",
            with(&|o| o.folders[1].name = " cAMP ".to_owned()),
            "cAMP",
        ),
        (
            "too many things",
            with(&|o| {
                o.things = (0..200_001)
                    .map(|k| thing("client:pl:0", k, Some(1), ""))
                    .collect();
            }),
            "200000 rows",
        ),
        (
            "a thing of no list",
            with(&|o| o.things[0].list = String::new()),
            "list",
        ),
        (
            "a thing's list too long",
            with(&|o| o.things[0].list = "l".repeat(65)),
            "64 characters",
        ),
        (
            "a thing's name too long",
            with(&|o| o.things[0].name = "n".repeat(261)),
            "260 characters",
        ),
        (
            "a thing's label too long",
            with(&|o| o.things[1].label = "l".repeat(121)),
            "120 characters",
        ),
        (
            "a place that is not a number",
            with(&|o| o.things[0].at = Some([0.0, f32::NAN, 0.0])),
            "place",
        ),
        (
            "a place past every number",
            with(&|o| o.things[2].at = Some([0.0, 0.0, f32::INFINITY])),
            "place",
        ),
        (
            "a folder that is not there",
            with(&|o| o.things[0].folder = Some(2)),
            "folder",
        ),
        ("a row kept twice", with(&|o| o.things[1].row = 3), "twice"),
        (
            "the grouping too long",
            with(&|o| o.group = "g".repeat(33)),
            "32 characters",
        ),
        (
            "too many closed groups",
            with(&|o| o.closed = (0..4_097).map(|k| format!("k{k}")).collect()),
            "4096",
        ),
        (
            "a closed group's key too long",
            with(&|o| o.closed[1] = "k".repeat(97)),
            "96 characters",
        ),
    ]
}

#[test]
fn a_refused_outline_changes_nothing_of_the_one_kept() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    outline.set(good()).unwrap();
    let before = std::fs::read(file(dir.path())).unwrap();
    for (what, bad, word) in refused() {
        let said = outline.set(bad).expect_err(what);
        assert!(said.contains(word), "{what}: {said}");
        assert_eq!(std::fs::read(file(dir.path())).unwrap(), before, "{what}");
    }
    assert_eq!(outline.list().unwrap(), good());
}

#[test]
fn a_refused_outline_makes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    for (what, bad, _) in refused() {
        assert!(outline.set(bad).is_err(), "{what}");
        assert!(!file(dir.path()).exists(), "{what}");
    }
}

#[test]
fn a_thing_that_holds_nothing_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    let mut given = good();
    given.things.insert(1, thing("client:pl:0", 9, None, ""));
    given.things.push(thing("server:npcs", 9, None, "  \t "));
    assert_eq!(outline.set(given).unwrap(), good());
    assert_eq!(outline.list().unwrap(), good());
}

#[test]
fn names_and_labels_are_trimmed() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    let mut given = good();
    given.folders[0].name = "  Camp\t".to_owned();
    given.things[1].label = "\n The gate  ".to_owned();
    // What the row held is the row's, not the user's: it is kept as it is.
    given.things[1].name = " a model ".to_owned();
    let mut kept = good();
    kept.things[1].name = " a model ".to_owned();
    assert_eq!(outline.set(given).unwrap(), kept);
    assert_eq!(outline.list().unwrap(), kept);
}

#[test]
fn lengths_are_counted_in_characters_and_the_longest_are_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    // Each of these characters is three bytes.
    let longest = Outline {
        folders: vec![folder(0, &"名".repeat(80)), folder(u64::MAX, "b")],
        things: vec![Thing {
            list: "名".repeat(64),
            row: u32::MAX,
            name: "名".repeat(260),
            at: None,
            folder: Some(u64::MAX),
            label: format!(" {} ", "名".repeat(120)),
            of: u32::MAX,
            gone: true,
        }],
        group: "名".repeat(32),
        closed: vec!["名".repeat(96); 4_096],
    };
    let kept = outline.set(longest.clone()).unwrap();
    assert_eq!(kept.things[0].label, "名".repeat(120));
    assert_eq!(kept.folders, longest.folders);
    assert_eq!(outline.list().unwrap(), kept);
}

#[test]
fn the_most_folders_and_rows_are_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    let most = Outline {
        folders: (0..2_000).map(|k| folder(k, &format!("f{k}"))).collect(),
        things: (0..200_000)
            .map(|k| thing("client:pl:0", k, Some(u64::from(k % 2_000)), ""))
            .collect(),
        ..Outline::default()
    };
    assert_eq!(outline.set(most.clone()).unwrap(), most);
    assert_eq!(outline.list().unwrap(), most);
}

#[test]
fn a_file_that_cannot_be_read_is_not_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    let path = file(dir.path());
    let named = path.display().to_string();

    for damaged in [&b"{\"folders\":[{\"id\":1,"[..], b"{\"folders\":7}", b""] {
        std::fs::write(&path, damaged).unwrap();
        let said = outline.list().unwrap_err();
        assert!(said.contains(&named), "{said}");
        let said = outline.set(good()).unwrap_err();
        assert!(said.contains(&named), "{said}");
        assert!(said.contains("nothing was written"), "{said}");
        assert_eq!(std::fs::read(&path).unwrap(), damaged);
    }

    // One byte past the most that is read; the file is not filled, only that long.
    let long = (64 << 20) + 1;
    std::fs::File::create(&path).unwrap().set_len(long).unwrap();
    let said = outline.list().unwrap_err();
    assert!(said.contains(&named) && said.contains("larger"), "{said}");
    let said = outline.set(good()).unwrap_err();
    assert!(said.contains(&named), "{said}");
    assert!(said.contains("nothing was written"), "{said}");
    assert_eq!(std::fs::metadata(&path).unwrap().len(), long);
}

#[test]
fn a_row_gone_from_the_map_may_say_the_number_another_row_has_now() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    // The gate was row 3 and is on the map no more; the wall is row 3 now. Both labels are the user's.
    let both = Outline {
        things: vec![
            thing("client:pl:0", 3, None, "The wall"),
            Thing {
                gone: true,
                ..thing("client:pl:0", 3, None, "The gate")
            },
            Thing {
                gone: true,
                ..thing("client:pl:0", 3, Some(1), "")
            },
        ],
        ..good()
    };
    assert_eq!(outline.set(both.clone()).unwrap(), both);
    assert_eq!(outline.list().unwrap(), both);
    // Two rows that are on the map are never one row.
    let mut twice = both;
    twice.things[1].gone = false;
    assert!(outline.set(twice).unwrap_err().contains("twice"));
}

#[test]
fn something_that_is_there_and_is_no_file_is_not_taken_for_no_outline() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path());
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("kept.txt"), b"the user's").unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    assert!(outline.list().is_err());
    let said = outline.set(good()).unwrap_err();
    assert!(said.contains("nothing was written"), "{said}");
    assert_eq!(std::fs::read(path.join("kept.txt")).unwrap(), b"the user's");
}

#[test]
fn an_outline_that_could_not_be_read_again_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());
    outline.set(good()).unwrap();
    let before = std::fs::read(file(dir.path())).unwrap();
    // A control character is six bytes in the file, so these rows pass every rule and are past 64 MiB together.
    let name = "\u{1}".repeat(260);
    let large = Outline {
        things: (0..44_000)
            .map(|row| Thing {
                name: name.clone(),
                ..thing("client:pl:0", row, None, "x")
            })
            .collect(),
        ..good()
    };
    let said = outline.set(large).unwrap_err();
    assert!(said.contains("larger"), "{said}");
    assert_eq!(std::fs::read(file(dir.path())).unwrap(), before);
}

#[test]
fn an_older_file_with_fields_missing_reads() {
    let dir = tempfile::tempdir().unwrap();
    let outline = Outlines::new(dir.path().to_path_buf());

    std::fs::write(file(dir.path()), "{}").unwrap();
    assert_eq!(outline.list().unwrap(), Outline::default());

    std::fs::write(
        file(dir.path()),
        r#"{"folders":[{"id":4},{"name":"Camp"}],"things":[{"list":"client:pl:0","row":2},{"folder":4}]}"#,
    )
    .unwrap();
    assert_eq!(
        outline.list().unwrap(),
        Outline {
            folders: vec![folder(4, ""), folder(0, "Camp")],
            things: vec![
                Thing {
                    list: "client:pl:0".to_owned(),
                    row: 2,
                    ..Thing::default()
                },
                Thing {
                    folder: Some(4),
                    ..Thing::default()
                },
            ],
            ..Outline::default()
        }
    );
}

#[test]
fn the_windows_own_shape_reads() {
    let from_window: Outline = serde_json::from_str(
        r#"{"folders":[{"id":1,"name":"Camp"}],
            "things":[{"list":"client:pl:0","row":3,"name":"gate.smod","at":null,"folder":null,"label":"The gate","of":27,"gone":true},
                      {"list":"client:pl:0","row":4,"name":"wall.smod","at":[1,2.5,-3],"folder":1,"label":""}],
            "group":"kind","closed":["folder:1"]}"#,
    )
    .unwrap();
    assert_eq!(from_window.things[0].at, None);
    assert_eq!(from_window.things[0].folder, None);
    assert_eq!(
        (from_window.things[0].of, from_window.things[0].gone),
        (27, true)
    );
    assert_eq!(
        (from_window.things[1].of, from_window.things[1].gone),
        (0, false)
    );
    assert_eq!(from_window.things[1].at, Some([1.0, 2.5, -3.0]));
    assert_eq!(from_window.things[1].folder, Some(1));
    assert_eq!(from_window.closed, ["folder:1"]);
}

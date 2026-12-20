//! The kept copy: written whole and read back the same, by another reader of the same folder (the studio started
//! again); what is not rows, or is too much, is refused and the copy before it stays.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;

use crate::clip::Clips;

fn rows() -> serde_json::Value {
    json!({
        "server": [{ "list": "npcs", "fields": { "x": "1", "z": "-2" }, "nested": null, "group": "npcs:0" }],
        "client": [{ "layer": "place", "list": 2, "name": "Tree\\oak.smod", "values": { "x": "1.5" }, "group": "client:pl:2:7" }],
    })
}

#[test]
fn a_copy_is_read_back_the_same_after_the_studio_starts_again() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(Clips::new(dir.path().to_owned()).get().unwrap(), None);
    let long = "x".repeat(500);
    let wrote = Clips::new(dir.path().to_owned())
        .set(
            &format!("  map 18  {long}"),
            rows(),
            vec![long.clone(), "a row".into()],
            42,
        )
        .unwrap();
    assert_eq!(wrote.at, 42);
    assert_eq!(wrote.from.chars().count(), 120);
    assert!(wrote.from.starts_with("map 18"));
    assert_eq!(wrote.left[0].chars().count(), 300);
    assert_eq!(wrote.rows, rows());
    // Another reader of the same folder: the names and the places are as they were copied.
    let read = Clips::new(dir.path().to_owned()).get().unwrap().unwrap();
    assert_eq!(read, wrote);
    assert_eq!(read.rows["client"][0]["name"], "Tree\\oak.smod");
}

#[test]
fn what_is_not_rows_or_is_too_much_is_refused_and_the_copy_before_it_stays() {
    let dir = tempfile::tempdir().unwrap();
    let clips = Clips::new(dir.path().to_owned());
    let first = clips.set("map 1", rows(), Vec::new(), 1).unwrap();
    for bad in [
        json!(null),
        json!([]),
        json!({ "server": [] }),
        json!({ "server": {}, "client": [] }),
    ] {
        assert!(clips.set("map 2", bad, Vec::new(), 2).is_err());
    }
    let big = json!({ "server": [], "client": ["x".repeat(17 << 20)] });
    assert!(clips.set("map 2", big, Vec::new(), 2).is_err());
    assert_eq!(clips.get().unwrap().unwrap(), first);
    // A file that holds something else is no copy, and the next copy writes over it.
    std::fs::write(
        dir.path().join("clip.json"),
        b"{\"at\":1,\"from\":\"x\",\"rows\":7}",
    )
    .unwrap();
    assert_eq!(clips.get().unwrap(), None);
    std::fs::write(dir.path().join("clip.json"), b"not json").unwrap();
    assert!(clips.get().is_err());
    assert!(clips.set("map 3", rows(), Vec::new(), 3).is_ok());
    assert_eq!(clips.get().unwrap().unwrap().from, "map 3");
}

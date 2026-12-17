//! The user's own type names and categories ([`super`]).

use std::fs;

use serde_json::json;

use super::transfer::{chosen, export, import};
use super::*;

fn put(dir: &Path, change: Value) -> CommandResult<()> {
    let change = serde_json::from_value(change).unwrap();
    update(dir, |file| apply(file, change))
}

fn of(dir: &Path) -> OwnNames {
    names(Ok(dir.into()))
}

fn order(dir: &Path) -> Vec<String> {
    of(dir).categories.into_iter().map(|c| c.id).collect()
}

fn add(dir: &Path, id: &str, types: &[u64], items: &[u64]) {
    let name = id.to_uppercase();
    let change = json!({"act": "add", "id": id, "name": name, "types": types, "items": items});
    put(dir, change).unwrap();
}

#[test]
fn a_type_is_named_and_gets_its_built_in_name_back() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let named = json!({"act": "type", "of": 1, "name": " Katana ", "note": "Light only"});
    put(dir, named).unwrap();
    put(dir, json!({"act": "type", "of": 1, "name": "Blade"})).unwrap();
    let kept = &of(dir).types[&1];
    assert_eq!((&*kept.name, &*kept.note), ("Blade", "Light only"));
    let back = json!({"act": "type", "of": 1, "name": "", "note": ""});
    put(dir, back).unwrap();
    assert!(of(dir).types.is_empty());
    for bad in [0, 256] {
        assert!(put(dir, json!({"act": "type", "of": bad, "name": "x"})).is_err());
    }
    for bad in ["two\nlines", &"x".repeat(MAX_NAME + 1)] {
        assert!(put(dir, json!({"act": "type", "of": 1, "name": bad})).is_err());
    }
}

#[test]
fn categories_hold_types_and_items_in_the_users_order() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    add(dir, "a", &[1, 2], &[257]);
    add(dir, "b", &[], &[257, 300]);
    add(dir, "c", &[], &[]);
    for (id, before, now) in [
        ("c", Some("a"), ["c", "a", "b"]),
        ("c", Some("b"), ["a", "c", "b"]),
        ("a", None, ["c", "b", "a"]),
        ("b", Some("b"), ["c", "b", "a"]),
    ] {
        put(dir, json!({"act": "move", "id": id, "before": before})).unwrap();
        assert_eq!(order(dir), now);
    }

    let icon = json!({"file": "icon_1.dds", "fallback": null, "columns": 8, "rows": 8, "column": 7, "row": 0});
    let look = json!({"act": "category", "id": "a", "color": "#FFaa00", "icon": [icon]});
    put(dir, look).unwrap();
    let inside = json!({"act": "members", "id": "a", "addTypes": [3], "removeTypes": [1], "removeItems": [257]});
    put(dir, inside).unwrap();
    let a = of(dir).categories[2].clone();
    assert_eq!((&*a.name, &*a.color), ("A", "#ffaa00"));
    assert_eq!(a.icon, Some(icon));
    assert_eq!(
        (a.types, a.items),
        (BTreeSet::from([2, 3]), BTreeSet::new())
    );
    put(dir, json!({"act": "category", "id": "a", "icon": [null]})).unwrap();
    assert_eq!(of(dir).categories[2].icon, None);
    put(dir, json!({"act": "remove", "id": "b"})).unwrap();
    assert_eq!(order(dir), ["c", "a"]);
}

#[test]
fn what_is_no_category_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    add(dir, "a", &[], &[]);
    add(dir, "c", &[], &[]);
    let path = json!({"file": "..\\x.dds", "fallback": null, "columns": 1, "rows": 1, "column": 0, "row": 0});
    let many: Vec<_> = (256..=256 + MAX_ITEMS).collect();
    for bad in [
        json!({"act": "category", "id": "a", "name": "c"}),
        json!({"act": "category", "id": "a", "name": " "}),
        json!({"act": "category", "id": "a", "color": "red"}),
        json!({"act": "category", "id": "a", "icon": [path]}),
        json!({"act": "category", "id": "b", "name": "Gone"}),
        json!({"act": "members", "id": "a", "addTypes": [256]}),
        json!({"act": "members", "id": "a", "addItems": [255]}),
        json!({"act": "members", "id": "a", "addItems": many}),
        json!({"act": "add", "id": "a", "name": "Again"}),
        json!({"act": "add", "id": "../x", "name": "Again"}),
    ] {
        let was = fs::read(dir.join(FILE)).unwrap();
        assert!(put(dir, bad.clone()).is_err(), "{bad}");
        assert_eq!(fs::read(dir.join(FILE)).unwrap(), was);
    }
}

#[test]
fn a_damaged_or_newer_file_stays_and_is_told() {
    for (text, shown) in [
        ("{ damaged", 0),
        (r#"{"version":9,"types":{"1":{"name":"New"}}}"#, 1),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        fs::write(&file, text).unwrap();
        assert!(put(dir.path(), json!({"act": "type", "of": 1, "name": "x"})).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        assert_eq!(of(dir.path()).types.len(), shown);
        assert!(of(dir.path()).read_only.is_some());
    }
}

#[test]
fn what_no_window_can_show_is_left_out_and_stays_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let text = json!({
        "version": 1,
        "later": 1,
        "types": {"1": {"name": "a\nb", "sound": "x"}, "900": {"name": "Past"}},
        "categories": [
            {"id": "a", "name": "", "color": "url(x)", "icon": {"svg": 1}, "types": [1, 900], "items": [3, 257]},
            {"id": "a"},
            {"name": "No id"},
        ],
    });
    fs::write(&file, text.to_string()).unwrap();
    let seen = of(dir.path());
    assert_eq!(seen.types.keys().collect::<Vec<_>>(), [&1]);
    assert_eq!(seen.types[&1].name, "ab");
    assert_eq!(seen.categories.len(), 1);
    let a = &seen.categories[0];
    assert_eq!((&*a.name, &*a.color, &a.icon), (NO_NAME, "", &None));
    let (types, items) = (BTreeSet::from([1]), BTreeSet::from([257]));
    assert_eq!((&a.types, &a.items), (&types, &items));
    put(dir.path(), json!({"act": "type", "of": 1, "name": "c"})).unwrap();
    let kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(kept["later"], 1);
    assert_eq!(kept["types"]["1"]["sound"], "x");
    assert_eq!(kept["types"]["900"]["name"], "Past");
    assert_eq!(kept["categories"].as_array().unwrap().len(), 3);
    assert_eq!(kept["categories"][0]["icon"]["svg"], 1);
}

#[test]
fn an_export_goes_into_another_project_after_it_is_shown() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (from, to) = (from.path(), to.path());
    let file = from.join("names.json");
    assert!(export(from, &file).is_err(), "nothing to export");
    put(from, json!({"act": "type", "of": 1, "name": "Katana"})).unwrap();
    let event = json!({"act": "add", "id": "x1", "name": "Event", "types": [1, 2], "items": [257]});
    put(from, event).unwrap();
    add(from, "new", &[5], &[]);
    export(from, &file).unwrap();

    put(to, json!({"act": "type", "of": 1, "name": "Blade"})).unwrap();
    put(to, json!({"act": "type", "of": 2, "name": "Mine"})).unwrap();
    // The same by its name, whatever its id.
    let event = json!({"act": "add", "id": "y1", "name": "event", "types": [1], "items": [300]});
    put(to, event).unwrap();
    let was = fs::read(to.join(FILE)).unwrap();
    let (seen, stamp) = import(to, &file, None).unwrap();
    assert_eq!(fs::read(to.join(FILE)).unwrap(), was, "only looked at");
    let said = seen.iter().map(|c| format!("{}: {}", c.what, c.how));
    assert_eq!(
        said.collect::<Vec<_>>(),
        [
            "Type 1: \"Katana\" instead of \"Blade\"",
            "Category event: named \"Event\", 1 type in, 1 item in, 1 item out",
            "Category NEW: new: 1 type, 0 items",
        ]
    );
    put(to, json!({"act": "type", "of": 1, "name": "Saber"})).unwrap();
    let stale = import(to, &file, Some(&stamp)).unwrap_err();
    assert_eq!(stale.code, "changed");
    assert_eq!(of(to).types[&1].name, "Saber");
    // Another file that says the same in the list ("1 item in") is another one all the same.
    let (seen, stamp) = import(to, &file, None).unwrap();
    let shown = fs::read_to_string(&file).unwrap();
    fs::write(&file, shown.replace("257", "258")).unwrap();
    let (same, other) = import(to, &file, None).unwrap();
    assert_eq!(same, seen);
    assert_ne!(other, stamp);
    assert_eq!(import(to, &file, Some(&stamp)).unwrap_err().code, "changed");
    assert_eq!(of(to).types[&1].name, "Saber");
    fs::write(&file, shown).unwrap();
    import(to, &file, Some(&stamp)).unwrap();
    let now = of(to);
    let name = |t: u64| now.types[&t].name.as_str();
    assert_eq!((name(1), name(2)), ("Katana", "Mine"));
    assert_eq!(order(to), ["y1", "new"]);
    assert_eq!(now.categories[0].items, BTreeSet::from([257]));
    assert!(
        import(to, &file, None).unwrap().0.is_empty(),
        "the same now"
    );
}

#[test]
fn a_file_with_no_names_or_of_a_newer_studio_is_not_taken_in() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("x.json");
    assert!(import(dir.path(), &file, None).is_err(), "not there");
    for text in [
        "{",
        r#"{"version":1,"grades":{}}"#,
        r#"{"version":2,"types":{"1":{"name":"x"}}}"#,
    ] {
        fs::write(&file, text).unwrap();
        assert!(import(dir.path(), &file, None).is_err(), "{text}");
        assert!(!dir.path().join(FILE).exists());
    }
    assert!(chosen(&file).is_ok());
    assert!(chosen(&dir.path().join("item.xyz")).is_err());
    assert!(chosen(&dir.path().join("archive.key")).is_err());
}

#[test]
fn an_icon_is_a_file_name_and_never_a_path() {
    let icon = |file: &str, fallback: Option<&str>| Icon {
        file: file.into(),
        fallback: fallback.map(Into::into),
        columns: 8,
        rows: 8,
        column: 0,
        row: 0,
    };
    assert!(is_icon(&icon("01.dds", Some("icon 1.tga"))));
    for path in ["..", ".", "", r"..\x.dds", "a/b.dds", r"a\b.dds", "c:x.dds"] {
        assert!(!is_icon(&icon(path, None)), "{path}");
        assert!(!is_icon(&icon("01.dds", Some(path))), "{path}");
    }
}

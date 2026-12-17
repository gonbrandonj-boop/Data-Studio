//! The names the user gives grades ([`super`]).

use std::fs;

use super::*;

fn named(name: &str) -> Changed {
    Changed {
        name: Some(name.into()),
        ..Changed::default()
    }
}

/// Every field emptied.
fn nothing() -> Changed {
    let empty = || Some(String::new());
    Changed {
        name: empty(),
        color: empty(),
        note: empty(),
        tier: empty(),
    }
}

#[test]
fn a_name_is_kept_with_what_another_studio_wrote_and_goes_when_it_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    fs::write(
        &file,
        r#"{"version":1,"later":[1],"grades":{"7":{"name":"Old","icon":"x"},"8":{"name":"Other"}}}"#,
    )
    .unwrap();
    let full = Changed {
        name: Some(" Boss ".into()),
        color: Some("#FFaa00".into()),
        note: Some("two\nlines".into()),
        tier: Some("S".into()),
    };
    put(dir.path(), 7, full).unwrap();
    let kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(kept["later"][0], 1);
    let of = |at: &str| kept["grades"]["7"][at].as_str().unwrap().to_owned();
    assert_eq!(
        ["name", "color", "note", "tier", "icon"].map(of),
        ["Boss", "#ffaa00", "two\nlines", "S", "x"]
    );
    put(dir.path(), 8, nothing()).unwrap();
    // 7 keeps what this studio does not know.
    put(dir.path(), 7, nothing()).unwrap();
    let left = names(Ok(dir.path().into()));
    assert_eq!(left.grades.keys().collect::<Vec<_>>(), [&7]);
    assert!(left.read_only.is_none());
}

#[test]
fn a_file_that_does_not_read_or_is_newer_stays_as_it_is() {
    for (text, shown) in [
        ("{ damaged", 0),
        (r#"{"version":9,"grades":{"7":{"name":"New"}}}"#, 1),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        fs::write(&file, text).unwrap();
        assert!(put(dir.path(), 7, named("Boss")).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        let names = names(Ok(dir.path().into()));
        assert_eq!(names.grades.len(), shown);
        assert!(names.read_only.is_some());
    }
}

#[test]
fn what_is_no_name_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let red = Changed {
        color: Some("red".into()),
        ..Changed::default()
    };
    assert!(put(dir.path(), 7, red).is_err());
    assert!(put(dir.path(), 7, named(&"x".repeat(MAX_NAME + 1))).is_err());
    assert!(put(dir.path(), 7, named("two\nlines")).is_err());
    assert!(put(dir.path(), 0, named("None")).is_err());
    assert!(put(dir.path(), 65536, named("Past")).is_err());
    assert!(!dir.path().join(FILE).exists());
}

#[test]
fn what_another_window_wrote_meanwhile_stays() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), 7, named("Boss")).unwrap();
    let note = Changed {
        note: Some("Last room".into()),
        ..Changed::default()
    };
    put(dir.path(), 7, note).unwrap();
    put(dir.path(), 7, named("Last boss")).unwrap();
    let kept = &names(Ok(dir.path().into())).grades[&7];
    assert_eq!((&*kept.name, &*kept.note), ("Last boss", "Last room"));
}

#[test]
fn a_value_no_window_can_show_is_left_out_and_stays_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let long = "x".repeat(MAX_NAME + 5);
    let text = format!(
        r#"{{"version":1,"grades":{{"7":{{"name":"a\nb{long}","color":"url(x)","note":"n\u0000"}}}}}}"#
    );
    fs::write(&file, text).unwrap();
    let seen = &names(Ok(dir.path().into())).grades[&7];
    assert_eq!(seen.name, format!("ab{}", "x".repeat(MAX_NAME - 2)));
    assert_eq!((&*seen.color, &*seen.note), ("", "n"));
    let tier = Changed {
        tier: Some("S".into()),
        ..Changed::default()
    };
    put(dir.path(), 7, tier).unwrap();
    assert!(fs::read_to_string(&file).unwrap().contains("url(x)"));
}

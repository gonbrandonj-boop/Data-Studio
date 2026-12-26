//! The values typed for a server's database, kept on the disk ([`super::typed_kept`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::fake_db::{fixture, one};
use super::typed_kept::{found, keep};

const WOLF: &str = r#"{"7":{"mob":7,"name":"Wolf","typed":{"Exp":"150"},"drops":{}}}"#;

/// What is kept comes back as it was given, also to a studio started again; the newest takes the place of the one
/// before; none waiting removes the file.
#[test]
fn what_is_kept_comes_back_as_it_was_given_and_goes_when_none_waits() {
    let _one = one();
    let f = fixture();
    assert_eq!(found(&f.state, f.id).unwrap(), None);
    keep(&f.state, f.id, Some(r#"{"1":{"mob":1}}"#)).unwrap();
    keep(&f.state, f.id, Some(WOLF)).unwrap();
    let back = found(&f.state, f.id).unwrap().unwrap();
    let (back, given): (serde_json::Value, serde_json::Value) = (
        serde_json::from_str(&back).unwrap(),
        serde_json::from_str(WOLF).unwrap(),
    );
    assert_eq!(back, given);
    // It is a file in the client's own place, beside its change list, and nowhere else.
    let file = f.work().join("server-typed.json");
    assert!(file.is_file());
    keep(&f.state, f.id, None).unwrap();
    assert!(!file.exists());
    assert_eq!(found(&f.state, f.id).unwrap(), None);
    // None waiting, twice: nothing to remove is no error.
    keep(&f.state, f.id, None).unwrap();
}

/// What is no list of values by monster is refused and what was kept before stays; more than the studio keeps is
/// refused in words, and what was kept before stays.
#[test]
fn what_is_no_list_or_too_much_is_refused_and_what_was_kept_stays() {
    let _one = one();
    let f = fixture();
    keep(&f.state, f.id, Some(WOLF)).unwrap();
    for not in ["", "[1,2]", "7", "\"x\"", "{\"a\":"] {
        let why = keep(&f.state, f.id, Some(not)).unwrap_err();
        assert!(
            why.message.contains("not a list of values"),
            "{not}: {}",
            why.message
        );
    }
    let much = format!(r#"{{"7":"{}"}}"#, "x".repeat(4 << 20));
    let why = keep(&f.state, f.id, Some(&much)).unwrap_err();
    assert!(why.message.contains("more than 4 MiB"), "{}", why.message);
    assert!(found(&f.state, f.id).unwrap().unwrap().contains("Wolf"));
}

/// A file that is not one of the studio's (other bytes, another form, far too large) is not read: it is set aside
/// under another name with its bytes as they were, said, and the next value kept writes over nothing.
#[test]
fn a_file_that_is_not_one_of_the_studios_is_set_aside_unread_and_never_written_over() {
    let _one = one();
    let f = fixture();
    let file = f.work().join("server-typed.json");
    std::fs::create_dir_all(f.work()).unwrap();
    let cases: [(&[u8], &str); 3] = [
        (b"not json at all", "does not read"),
        (
            br#"{"version":9,"at_ms":1,"drafts":{}}"#,
            "another form (version 9)",
        ),
        (
            br#"{"version":1,"at_ms":1,"drafts":[1]}"#,
            "another form (version 1)",
        ),
    ];
    for (bytes, said) in cases {
        std::fs::write(&file, bytes).unwrap();
        let why = found(&f.state, f.id).unwrap_err();
        assert!(why.message.contains(said), "{}", why.message);
        assert!(why.message.contains("kept, unread, as"), "{}", why.message);
        assert!(!file.exists(), "set aside");
        let aside: Vec<_> = std::fs::read_dir(f.work())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("server-typed.unread-")
            })
            .collect();
        assert!(
            aside
                .iter()
                .any(|e| std::fs::read(e.path()).unwrap() == bytes),
            "its bytes as they were"
        );
        // The next value typed is kept in a file of its own.
        keep(&f.state, f.id, Some(WOLF)).unwrap();
        assert!(found(&f.state, f.id).unwrap().unwrap().contains("Wolf"));
        // Two set aside in one millisecond would share a name.
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
}

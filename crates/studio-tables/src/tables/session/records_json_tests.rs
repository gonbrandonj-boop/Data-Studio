//! Records as JSON clipboard text: what is written, and what a paste reads back or refuses.
#![allow(clippy::unwrap_used)]

use super::CellKind;
use super::records_json::{format_json, is_json, json_lines};

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| (*c).to_owned()).collect()
}

fn refusal(text: &str) -> String {
    json_lines(text).unwrap_err().to_string()
}

#[test]
fn records_are_a_list_of_objects_named_in_schema_order() {
    let keys = row(&["id", "name", "open", "jobs", "rate"]);
    let kinds = [
        CellKind::Integer,
        CellKind::CodePage,
        CellKind::Bool,
        CellKind::Numbers,
        CellKind::Float,
    ];
    let records = [
        row(&["7", "Say \"hi\"\tthere", "true", "1 0 1", "0.5"]),
        row(&["-3", "", "false", "", "1"]),
    ];
    let text = format_json(&keys, &kinds, &records);
    assert_eq!(
        text,
        "[\r\n  {\"id\": 7, \"name\": \"Say \\\"hi\\\"\\tthere\", \"open\": true, \"jobs\": \"1 0 1\", \"rate\": \"0.5\"},\r\n  \
         {\"id\": -3, \"name\": \"\", \"open\": false, \"jobs\": \"\", \"rate\": \"1\"}\r\n]"
    );
    // Any JSON reader takes it, and a paste reads back the lines that were copied.
    assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
    let mut lines = vec![keys];
    lines.extend(records);
    assert_eq!(json_lines(&text).unwrap(), lines);
}

#[test]
fn a_number_is_written_as_one_only_when_it_reads_back_as_the_same_text() {
    let keys = row(&["n"]);
    let written = |text: &str| format_json(&keys, &[CellKind::Integer], &[row(&[text])]);
    let value = |text: &str| {
        let all = written(text);
        all["[\r\n  {\"n\": ".len()..all.len() - "}\r\n]".len()].to_owned()
    };
    assert_eq!(value("0"), "0");
    assert_eq!(value("9007199254740991"), "9007199254740991");
    // Past what a reader of doubles keeps, with a leading zero, a sign of its own or no digits: text, as it is.
    for text in [
        "9007199254740992",
        "18446744073709551615",
        "007",
        "+5",
        "-0",
        "",
        "1.0",
        "0x10",
        " 1",
    ] {
        assert_eq!(value(text), format!("\"{text}\""), "{text}");
        assert_eq!(
            json_lines(&written(text)).unwrap()[1],
            row(&[text]),
            "{text}"
        );
    }
    assert_eq!(value("-9007199254740991"), "-9007199254740991");
    // A text column's digits stay text: "007" of a name is not the number 7.
    assert_eq!(
        format_json(&keys, &[CellKind::Utf8], &[row(&["7"])]),
        "[\r\n  {\"n\": \"7\"}\r\n]"
    );
}

#[test]
fn one_object_is_one_record_and_numbers_and_yes_no_are_read_as_their_text() {
    assert_eq!(
        json_lines(
            " {\"id\": 18446744073709551615, \"name\": \"A\", \"open\": true, \"rate\": 1.5}"
        )
        .unwrap(),
        vec![
            row(&["id", "name", "open", "rate"]),
            row(&["18446744073709551615", "A", "true", "1.5"])
        ]
    );
    // The names may come in another order in a later record: each value goes under its own name.
    assert_eq!(
        json_lines("[{\"a\": 1, \"b\": 2}, {\"b\": 4, \"a\": 3}]").unwrap(),
        vec![row(&["a", "b"]), row(&["1", "2"]), row(&["3", "4"])]
    );
}

#[test]
fn what_is_not_records_is_refused_by_its_record_and_name() {
    assert!(refusal("[{\"a\": 1},").starts_with("the clipboard starts like JSON but is not: "));
    assert!(refusal("[1, 2]").contains("a record: an object of column names and their values"));
    assert_eq!(
        refusal("[]"),
        "the clipboard holds a JSON list with no records"
    );
    assert_eq!(refusal("{}"), "record 1 names no column");
    assert_eq!(
        refusal("[{\"a\": 1, \"b\": 2}, {\"a\": 3}]"),
        "record 2 has no \"b\", which record 1 has: every record names the same columns"
    );
    assert_eq!(
        refusal("[{\"a\": 1}, {\"a\": 3, \"c\": 4}]"),
        "record 2 names \"c\", which record 1 does not: every record names the same columns"
    );
    // A map would keep the last of two without a word.
    assert_eq!(
        refusal("{\"a\": 1, \"a\": 2}"),
        "record 1 names \"a\" twice"
    );
    assert_eq!(
        refusal("[{\"a\": null}]"),
        "record 1: \"a\" is null: a value is text, a number, true or false"
    );
    assert!(refusal("[{\"a\": [1]}]").contains("\"a\" is a list"));
    assert!(refusal("[{\"a\": {\"b\": 1}}]").contains("\"a\" is an object"));
}

#[test]
fn only_a_list_or_an_object_is_read_as_json() {
    assert!(is_json("  [{\"a\": 1}]"));
    assert!(is_json("\r\n{\"a\": 1}"));
    // Tab-separated records start with a column key.
    assert!(!is_json("id\tname\r\n1\tA"));
    assert!(!is_json(""));
}

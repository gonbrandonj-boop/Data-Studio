//! What a text is in its file, and the marks two languages' texts are compared by.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

fn page(label: &str) -> CodePage {
    CodePage::from_label(label).unwrap()
}

#[test]
fn a_texts_length_is_its_bytes_in_the_code_page_not_its_letters() {
    // Three letters of Western European are three bytes; of Korean, two bytes each.
    assert_eq!(facts("Grüße", page("windows-1252")).bytes, 5);
    assert_eq!(facts("검의 힘", page("euc-kr")).bytes, 7);
    assert_eq!(facts("", page("windows-1252")), Facts::default());
}

#[test]
fn the_letters_a_code_page_cannot_hold_are_named_once_each_and_never_counted() {
    let seen = facts("Żółw żółw ok", page("windows-1252"));
    assert_eq!(seen.unheld, ['Ż', 'ł', 'ż']);
    // What the page holds of it: "ów ów ok" with its three spaces.
    assert_eq!(seen.bytes, "ów ów ok".len() - 2);
    assert!(facts("Żółw", page("windows-1250")).unheld.is_empty());
}

#[test]
fn bytes_shown_as_hex_are_not_measured_as_a_text() {
    assert_eq!(facts("#C4E3", page("windows-1252")), Facts::default());
}

#[test]
fn the_marks_are_codes_in_braces_names_in_angles_typed_breaks_and_percent_letters() {
    let text = "{C3}Fire{/c} deals %d to <Target>\\nfor %2d s, 100% sure";
    assert_eq!(
        marks(text),
        ["{c3}", "{/c}", "%d", "<Target>", "\\n", "%2d"]
    );
    // An open brace, an empty pair and a lone percent sign are text.
    assert!(marks("a {} b <> c 50 % of {").is_empty());
    assert_eq!(marks("{a{b}"), ["{b}"]);
}

#[test]
fn marks_differ_by_how_often_each_stands_and_not_by_their_order() {
    let (base, same) = (marks("{c1}%d of %s{/c}"), marks("{c1}%s: %d{/c}"));
    assert!(marks_differ(&base, &same).is_empty());
    let fewer = marks("{c1}%s");
    let differ = marks_differ(&base, &fewer);
    assert_eq!(differ, [("%d".to_owned(), 1, 0), ("{/c}".to_owned(), 1, 0)]);
}

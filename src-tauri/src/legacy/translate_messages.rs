//! The client's message file, `sysmsg-uni.txt`, as texts for the translator's sheet ([`super::translate`]): each line
//! that is a number and one text in quotes is a text found by its number.
//!
//! The line form is what the studio's own readers of the file go by (`map_sources.rs`, a line's leading number and its
//! text out of its quotes) and what the sample clients' files hold. How the game reads a quote inside a text, or a
//! text over two lines, is not known here, so neither can be typed: a text with a quote or a line break is refused,
//! and a line of any other form (two of the Episode 6 sample's 1,619 hold a quote inside their text, three end in
//! more than the closing quote, one has none) is shown and cannot be typed into. A change rewrites the text between
//! the quotes of its own line and nothing else: every other line, the line breaks and the byte order mark stay as
//! they are, which the caller checks again on the bytes it would save.

use std::collections::{HashMap, HashSet};

use studio_formats::tables::text_sheet::SheetCell;

/// The file's name, in `Data` or in Episode 8's `data\`.
pub(crate) const FILE: &str = "sysmsg-uni.txt";

/// What is said of a line that is not a number and one text in quotes.
const OTHER_FORM: &str = "This line is not a number and one text in quotes, so the sheet leaves it as it is. Change \
     it in the file's text editor.";
const DOUBLED: &str = "Two lines of the file have this number, so the sheet cannot tell which one the game shows. Change them in \
     the file's text editor.";

pub(super) fn is_messages(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.eq_ignore_ascii_case(FILE)
}

/// One line with a leading number: where its text lies in the file's text, when it is one text in quotes.
struct Line<'a> {
    number: &'a str,
    /// The line after its number, as shown for a line that cannot be typed into.
    rest: &'a str,
    /// The byte range of the text between the quotes, in the whole text.
    quoted: Option<std::ops::Range<usize>>,
}

/// The numbered lines of `text`, in order.
fn lines(text: &str) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    for whole in text.split_inclusive('\n') {
        let start = at;
        at += whole.len();
        let line = whole.trim_end_matches(['\r', '\n']);
        let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
        let digits = line[lead..].bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        let number = &line[lead..lead + digits];
        let after = &line[lead + digits..];
        let rest = after.trim_matches([' ', '\t']);
        let gap = after.len() - after.trim_start_matches([' ', '\t']).len();
        let inner = (rest.len() >= 2 && rest.starts_with('"') && rest.ends_with('"'))
            .then(|| &rest[1..rest.len() - 1])
            .filter(|inner| gap > 0 && !inner.contains('"'));
        let open = start + lead + digits + gap + 1;
        out.push(Line {
            number,
            rest,
            quoted: inner.map(|inner| open..open + inner.len()),
        });
    }
    out
}

/// A line's number as a number: `01` is `1`. Two lines of one number are one message written twice, however each
/// writes it, and neither is typed into.
fn value(number: &str) -> &str {
    match number.trim_start_matches('0') {
        "" => "0",
        digits => digits,
    }
}

/// The file's texts as the sheet's cells: a text by its line's number.
pub(super) fn cells(text: &str) -> Vec<SheetCell> {
    let lines = lines(text);
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for line in &lines {
        *seen.entry(value(line.number)).or_default() += 1;
    }
    let cell = |line: &Line<'_>| {
        let doubled = seen[value(line.number)] > 1;
        let (shown, locked) = match (&line.quoted, doubled) {
            (Some(range), false) => (&text[range.clone()], None),
            (Some(range), true) => (&text[range.clone()], Some(DOUBLED)),
            (None, _) => (line.rest, Some(OTHER_FORM)),
        };
        SheetCell {
            id: line.number.to_owned(),
            record: line.number.to_owned(),
            field: String::new(),
            path: Vec::new(),
            text: shown.to_owned(),
            locked: locked.map(str::to_owned),
            doubled,
        }
    };
    lines.iter().map(cell).collect()
}

/// Why `typed` cannot be a message's text, when it cannot.
pub(super) fn unfit(typed: &str) -> Option<&'static str> {
    if typed.contains('"') {
        return Some(
            "A message's text stands between two quotes in its file, and how the game reads a quote inside it \
             is not known here. Leave the quote out.",
        );
    }
    typed.contains(['\r', '\n']).then_some(
        "A message is one line of its file. For a line break in the game, the file's own texts write \\n.",
    )
}

/// `text` with the messages of `typed` (by number) between their quotes; `None` when a number is not a line that can
/// be typed into, or a text is [`unfit`].
pub(super) fn with(text: &str, typed: &HashMap<&str, &str>) -> Option<String> {
    let lines = lines(text);
    let mut times: HashMap<&str, usize> = HashMap::new();
    for line in &lines {
        *times.entry(value(line.number)).or_default() += 1;
    }
    // A number on two lines is typed into in neither.
    let known: HashSet<&str> = (lines.iter())
        .filter(|l| l.quoted.is_some() && times[value(l.number)] == 1)
        .map(|l| l.number)
        .collect();
    if typed
        .iter()
        .any(|(number, new)| !known.contains(number) || unfit(new).is_some())
    {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for line in &lines {
        let (Some(range), Some(new)) = (&line.quoted, typed.get(line.number)) else {
            continue;
        };
        out.push_str(&text[from..range.start]);
        out.push_str(new);
        from = range.end;
    }
    out.push_str(&text[from..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const TEXT: &str = "// messages\r\n1\t\t\"Hello <name>\"\r\n\r\n2     \t\"Two\\nlines\"\r\n3\t\"say \"hi\" now\"\r\n4\t\"dot\".\r\n5\t\"open\r\n6\t\"\"\r\n7\t\"last\"";

    #[test]
    fn a_numbered_line_with_one_text_in_quotes_is_a_text_and_any_other_is_shown_and_locked() {
        let found = cells(TEXT);
        let seen: Vec<(&str, &str, bool)> = (found.iter())
            .map(|c| (c.id.as_str(), c.text.as_str(), c.locked.is_some()))
            .collect();
        assert_eq!(
            seen,
            [
                ("1", "Hello <name>", false),
                ("2", "Two\\nlines", false),
                ("3", "\"say \"hi\" now\"", true),
                ("4", "\"dot\".", true),
                ("5", "\"open", true),
                ("6", "", false),
                ("7", "last", false),
            ]
        );
        assert!(is_messages(r"Data\sysmsg-uni.txt") && is_messages("SYSMSG-UNI.TXT"));
        assert!(!is_messages(r"Data\sysmsg-uni.txt.bak") && !is_messages("sysmsg.txt"));
    }

    #[test]
    fn a_typed_text_changes_its_own_line_between_its_quotes_and_nothing_else() {
        let typed = HashMap::from([("2", "Zwei"), ("7", ""), ("6", "six")]);
        let new = with(TEXT, &typed).unwrap();
        assert_eq!(
            new,
            TEXT.replace("\"Two\\nlines\"", "\"Zwei\"")
                .replace("7\t\"last\"", "7\t\"\"")
                .replace("6\t\"\"", "6\t\"six\"")
        );
        // Typed back, the file's text is what it was, byte for byte.
        let back = HashMap::from([("2", "Two\\nlines"), ("7", "last"), ("6", "")]);
        assert_eq!(with(&new, &back).unwrap(), TEXT);
        assert_eq!(with(TEXT, &HashMap::new()).unwrap(), TEXT);
    }

    #[test]
    fn a_quote_a_line_break_a_locked_line_and_an_unknown_number_are_refused_whole() {
        for (number, text) in [
            ("1", "a \"b\""),
            ("1", "a\nb"),
            ("3", "x"),
            ("5", "x"),
            ("99", "x"),
        ] {
            assert!(
                with(TEXT, &HashMap::from([(number, text)])).is_none(),
                "{number}"
            );
        }
        assert!(unfit("plain \\n text <b>").is_none());
    }

    #[test]
    fn a_number_on_two_lines_is_said_and_cannot_be_typed_into() {
        let found = cells("1 \"a\"\n1 \"b\"\n2 \"c\"\n");
        assert!(found[0].doubled && found[1].doubled && !found[2].doubled);
        assert!(found[0].locked.is_some() && found[2].locked.is_none());
    }

    #[test]
    fn one_number_written_two_ways_is_one_message_twice_and_neither_line_is_typed_into() {
        let text = "1\t\"one\"\r\n01\t\"uno\"\r\n2\t\"two\"\r\n";
        let found = cells(text);
        let locked: Vec<(&str, bool, bool)> = (found.iter())
            .map(|c| (c.id.as_str(), c.doubled, c.locked.is_some()))
            .collect();
        assert_eq!(
            locked,
            [("1", true, true), ("01", true, true), ("2", false, false)]
        );
        assert!(with(text, &HashMap::from([("1", "x")])).is_none());
        assert!(with(text, &HashMap::from([("01", "x")])).is_none());
        assert!(with(text, &HashMap::from([("2", "zwei")])).is_some());
    }
}

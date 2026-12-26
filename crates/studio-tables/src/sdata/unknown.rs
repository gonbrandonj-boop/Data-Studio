//! What a table file the studio has no form for holds, in words, for the refusal that says so: its size, whether it
//! is in the game's envelope, and which of the two forms a table comes in its bytes read as. Nothing is opened from
//! it. An Episode 8 table names its own columns and is opened by them ([`super::ep8_own`]); one that is not is said
//! with them and with why. An older one is a count and equal records when its length says so, which is all its bytes
//! say of themselves.

use super::envelope;
use super::ep8::{Data, Held};
use super::ep8_own;

/// The column names said before "and N more".
const SHOWN: usize = 8;

/// The file `name` of bytes `bytes`, in words that end a sentence starting "This file is".
pub(super) fn words(name: &str, bytes: &[u8]) -> String {
    let kept = match envelope::is_enveloped(bytes) {
        true => "in the game's envelope",
        false => "not in an envelope",
    };
    let size = format!("{} bytes, {kept}", bytes.len());
    let held = Held::read(name.to_owned(), bytes);
    if let Some(table) = Data::parse(&held.body).ok().filter(named) {
        // One that is opened by its columns is said without a reason: who asks did not open it that way.
        let why = ep8_own::refused(&held, &table);
        let why = why.map_or_else(String::new, |why| {
            format!(", and it is not opened by them: {why}")
        });
        let more = table.columns.len().saturating_sub(SHOWN);
        let mut columns = table.columns[..table.columns.len() - more].join(", ");
        if more > 0 {
            columns.push_str(&format!(" and {more} more"));
        }
        return format!(
            "{size}. It reads as an Episode 8 table that names its own {} columns ({columns}) and holds {} rows{why}",
            table.columns.len(),
            table.rows.len()
        );
    }
    // An older table's body, out of its envelope when that opens.
    let body = envelope::open(bytes).unwrap_or(held.body);
    match records(&body) {
        Some((count, record)) => format!(
            "{size}. Its body starts with the number {count} and is as long as that many records of {record} bytes \
             after it; what a record holds, its bytes do not say"
        ),
        None => format!(
            "{size}. Its body is not a count followed by that many equal records, so its form is not known"
        ),
    }
}

/// Whether every column of `table` has a name a table's column has: letters, digits and `_`.
fn named(table: &Data) -> bool {
    let word = |name: &String| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    table.columns.iter().all(word)
}

/// The count `body` starts with and the length of each record after it, when the rest is that many equal records.
fn records(body: &[u8]) -> Option<(usize, usize)> {
    let (count, rest) = body.split_first_chunk::<4>()?;
    let count = usize::try_from(u32::from_le_bytes(*count)).ok()?;
    (count > 0 && !rest.is_empty() && rest.len() % count == 0).then(|| (count, rest.len() / count))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::tables::LayoutStore;
    use crate::tables::text::CodePage;

    /// An Episode 8 table: its header, its columns' names, its rows of 8-byte cells.
    fn db(columns: &[&str], rows: &[&[i64]]) -> Vec<u8> {
        let mut out = vec![0; 0x80];
        out.extend((columns.len() as u32).to_le_bytes());
        for name in columns {
            out.push(name.len() as u8);
            out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        }
        out.extend((rows.len() as u32).to_le_bytes());
        for row in rows {
            out.extend(row.iter().flat_map(|cell| cell.to_le_bytes()));
        }
        out
    }

    #[test]
    fn an_episode_8_table_is_said_with_the_columns_it_names_itself() {
        let bytes = db(&["id", "grade", "bonus"], &[&[1, 2, 3], &[4, 5, 6]]);
        let words = words("DBMysteryData.SData", &bytes);
        assert!(
            words.starts_with(&format!("{} bytes, not in an envelope. ", bytes.len())),
            "{words}"
        );
        assert!(
            words.contains("names its own 3 columns (id, grade, bonus) and holds 2 rows"),
            "{words}"
        );
        // Many columns: the first few, and how many more.
        let many: Vec<String> = (0..11).map(|i| format!("c{i}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let words = super::words("DBWide.SData", &db(&many, &[]));
        assert!(
            words.contains(
                "11 columns (c0, c1, c2, c3, c4, c5, c6, c7 and 3 more) and holds 0 rows"
            ),
            "{words}"
        );
    }

    #[test]
    fn an_older_table_is_said_as_a_count_and_equal_records_when_its_length_says_so() {
        let mut plain = 3u32.to_le_bytes().to_vec();
        plain.extend([7u8; 3 * 20]);
        let words = words("Mystery.SData", &plain);
        assert!(
            words.contains("starts with the number 3") && words.contains("records of 20 bytes"),
            "{words}"
        );
        // In the game's envelope it is read out of it first.
        let sealed = envelope::seal(&plain).unwrap();
        let words = super::words("Mystery.SData", &sealed);
        assert!(
            words.starts_with(&format!("{} bytes, in the game's envelope. ", sealed.len())),
            "{words}"
        );
        assert!(
            words.contains("starts with the number 3") && words.contains("records of 20 bytes"),
            "{words}"
        );
    }

    #[test]
    fn bytes_of_no_known_form_are_said_so_and_nothing_is_guessed() {
        for junk in [
            &b""[..],
            &b"ab"[..],
            &[0, 0, 0, 0, 1, 2, 3][..],
            &[5, 0, 0, 0, 1, 2, 3][..],
        ] {
            let words = words("Junk.SData", junk);
            assert!(words.ends_with("so its form is not known"), "{words}");
        }
    }

    #[test]
    fn the_refusal_of_a_table_by_an_unknown_name_says_what_the_file_holds() {
        let bytes = db(&["id", "grade"], &[&[1, 2]]);
        let store = LayoutStore::default();
        let why = super::super::file::open(
            "DBMysteryData.SData",
            &bytes,
            0,
            &store,
            CodePage::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            why.starts_with("DBMysteryData.SData: a table is known by its file name"),
            "{why}"
        );
        assert!(
            why.contains("This file is ") && why.contains("names its own 2 columns (id, grade)"),
            "{why}"
        );
    }
}

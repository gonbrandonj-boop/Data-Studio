//! Spreadsheet clipboard text (Excel and Google Sheets): tab-separated rows, with quoting for fields that hold
//! tabs, line breaks or a leading quote; and CSV files (RFC 4180) for import and export.

/// Parses clipboard text into rows of cells. A quoted field (one that starts with `"`) may hold tabs and line
/// breaks; `""` inside it is one `"`. A `"` anywhere else is literal.
pub fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut field_start = true;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if field_start && c == '"' {
            i += 1;
            while let Some(&ch) = chars.get(i) {
                if ch == '"' && chars.get(i + 1) == Some(&'"') {
                    field.push('"');
                    i += 2;
                } else if ch == '"' && closes_quote(&chars, i + 1) {
                    i += 1;
                    break;
                } else {
                    field.push(ch);
                    i += 1;
                }
            }
            field_start = false;
        } else if c == '\t' {
            row.push(std::mem::take(&mut field));
            field_start = true;
            i += 1;
        } else if c == '\n' || (c == '\r' && chars.get(i + 1) == Some(&'\n')) {
            if c == '\r' {
                i += 1;
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            field_start = true;
            i += 1;
        } else {
            field.push(c);
            field_start = false;
            i += 1;
        }
    }
    // A final line break adds no row, but text after the last one (or a trailing tab) does.
    if !field_start || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Whether a closing quote at `at` is followed by a tab, a line break or the end of the text.
fn closes_quote(chars: &[char], at: usize) -> bool {
    match chars.get(at) {
        None | Some('\t' | '\n') => true,
        Some('\r') => chars.get(at + 1) == Some(&'\n'),
        Some(_) => false,
    }
}

/// Formats rows as clipboard text: `\r\n` between rows, no final line break, and a field quoted only when it
/// holds a tab, a line break or a leading quote.
pub fn format_tsv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|field| format_field(field))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn format_field(field: &str) -> String {
    if field.contains(['\t', '\n', '\r']) || field.starts_with('"') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// CSV text (RFC 4180) as records, each with the 1-based file line it starts on (a quoted line break makes a record
/// span lines), and the line a quote opened on when it is never closed (the last record then holds the rest of the
/// text). Fields are separated by commas and records by CRLF, LF or a lone CR; a field that starts with `"` is quoted
/// and may hold commas and line breaks (kept as written), `""` inside it is one `"`. A leading BOM is dropped; a final
/// line break adds no record.
pub fn csv_records(text: &str) -> (Vec<(usize, Vec<String>)>, Option<usize>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = Vec::new();
    let (mut row, mut field) = (Vec::new(), String::new());
    let (mut line, mut start, mut opened) = (1, 1, 1);
    // `ended`: nothing read since the last record ended.
    let (mut quoted, mut ended) = (false, true);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        ended = false;
        // LF, a lone CR, and CRLF at its LF end a file line.
        let breaks = c == '\n' || (c == '\r' && chars.peek() != Some(&'\n'));
        match c {
            '"' if quoted => {
                if chars.next_if_eq(&'"').is_some() {
                    field.push('"');
                } else {
                    quoted = false;
                }
            }
            '"' if field.is_empty() => (quoted, opened) = (true, line),
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\r' | '\n' if !quoted => {
                if breaks {
                    row.push(std::mem::take(&mut field));
                    records.push((start, std::mem::take(&mut row)));
                    line += 1;
                    start = line;
                    ended = true;
                }
            }
            c => {
                line += usize::from(breaks);
                field.push(c);
            }
        }
    }
    if !ended {
        row.push(field);
        records.push((start, row));
    }
    (records, quoted.then_some(opened))
}

/// CSV text as rows of cells ([`csv_records`] without the line numbers; a quote never closed runs to the end). Tests
/// only: production reads go through `csv_records`, which reports that quote.
#[cfg(test)]
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    csv_records(text)
        .0
        .into_iter()
        .map(|(_, row)| row)
        .collect()
}

/// Rows as CSV text: a field holding `,`, `"`, CR or LF, or starting or ending with a space, is quoted (`"` doubled);
/// every row ends with CRLF.
pub fn format_csv(rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for row in rows {
        for (i, field) in row.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            if field.contains([',', '"', '\r', '\n'])
                || field.starts_with(' ')
                || field.ends_with(' ')
            {
                out.push('"');
                out.push_str(&field.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(field);
            }
        }
        out.push_str("\r\n");
    }
    out
}

/// A file's bytes as text: UTF-8 only (a leading BOM is dropped). Other text (Excel's plain "CSV" is the Windows code
/// page) is refused with how to save it as UTF-8, never guessed.
pub fn utf8_text(bytes: &[u8]) -> std::result::Result<&str, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    std::str::from_utf8(bytes)
        .map_err(|_| "the file is not UTF-8 text: in Excel use Save As → CSV UTF-8".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|row| row.iter().map(|field| (*field).to_owned()).collect())
            .collect()
    }

    #[test]
    fn parse_reads_excel_crlf_and_drops_the_final_newline() {
        assert_eq!(
            parse_tsv("a\tb\r\nc\td\r\n"),
            grid(&[&["a", "b"], &["c", "d"]])
        );
    }

    #[test]
    fn parse_keeps_quoted_tabs_newlines_and_quotes() {
        assert_eq!(
            parse_tsv("\"x\ty\"\t\"line1\nline2\"\t\"say \"\"hi\"\"\""),
            vec![vec![
                "x\ty".to_owned(),
                "line1\nline2".to_owned(),
                "say \"hi\"".to_owned()
            ]]
        );
    }

    #[test]
    fn parse_keeps_empty_cells_and_inner_quotes() {
        assert_eq!(
            parse_tsv("a\t\tb\n\tc\"d"),
            grid(&[&["a", "", "b"], &["", "c\"d"]])
        );
    }

    #[test]
    fn parse_of_nothing_is_empty() {
        assert!(parse_tsv("").is_empty());
    }

    #[test]
    fn format_quotes_only_what_needs_it() {
        let rows: Vec<Vec<String>> = vec![
            vec!["plain".into(), "has\ttab".into()],
            vec!["multi\nline".into(), "\"lead".into()],
        ];
        assert_eq!(
            format_tsv(&rows),
            "plain\t\"has\ttab\"\r\n\"multi\nline\"\t\"\"\"lead\""
        );
    }

    #[test]
    fn format_then_parse_round_trips() {
        let rows: Vec<Vec<String>> = vec![
            vec!["".into(), "a\"b".into(), "\"q\"".into()],
            vec!["x\r\ny".into(), "1".into(), "".into()],
        ];
        assert_eq!(parse_tsv(&format_tsv(&rows)), rows);
    }

    #[test]
    fn csv_parse_reads_quoted_commas_quotes_and_line_breaks() {
        assert_eq!(
            parse_csv("a,\"b,c\",\"say \"\"hi\"\"\"\r\n\"x\ny\",,z\r\n"),
            grid(&[&["a", "b,c", "say \"hi\""], &["x\ny", "", "z"]])
        );
    }

    #[test]
    fn csv_parse_drops_a_bom_and_the_final_line_break() {
        assert_eq!(parse_csv("\u{feff}a,b\n"), grid(&[&["a", "b"]]));
    }

    #[test]
    fn csv_format_quotes_what_needs_it_and_round_trips() {
        let rows: Vec<Vec<String>> = vec![
            vec!["plain".into(), "a,b".into(), "q\"".into(), " lead".into()],
            vec!["x\ny".into(), "".into(), "1".into(), "2".into()],
        ];
        assert_eq!(
            format_csv(&rows[..1]),
            "plain,\"a,b\",\"q\"\"\",\" lead\"\r\n"
        );
        assert_eq!(parse_csv(&format_csv(&rows)), rows);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn utf8_text_drops_a_bom_and_refuses_other_text() {
        assert_eq!(utf8_text(b"\xEF\xBB\xBFa,b"), Ok("a,b"));
        assert!(utf8_text(b"caf\xE9").unwrap_err().contains("UTF-8"));
    }

    #[test]
    fn csv_lone_cr_ends_a_line_outside_quotes_only() {
        assert_eq!(
            parse_csv("a,b\rc,\"d\re\"\r"),
            grid(&[&["a", "b"], &["c", "d\re"]])
        );
        assert_eq!(parse_csv("a,b\r\nc\r"), grid(&[&["a", "b"], &["c"]]));
    }

    #[test]
    fn csv_records_name_the_line_of_a_quote_never_closed() {
        assert_eq!(csv_records("#,name\n0,\"Sword\n1,Axe\n").1, Some(2));
        assert_eq!(csv_records("a\r\"b\rc\"\r").1, None);
        let lines: Vec<usize> = csv_records("h\r\"x\ry\"\rz")
            .0
            .iter()
            .map(|r| r.0)
            .collect();
        assert_eq!(lines, vec![1, 2, 4]);
    }

    #[test]
    fn csv_records_start_at_their_first_file_line() {
        let lines: Vec<usize> = csv_records("h\r\n\"two\r\nlines\"\nx\n")
            .0
            .iter()
            .map(|(line, _)| *line)
            .collect();
        assert_eq!(lines, vec![1, 2, 4]);
    }
}

//! An old client's text files: `.txt`, `.ini`, `.cfg`, `.xml`, `.fx`, `.lua`, `.json` and `.sql`, shown as
//! text and saved back. A byte order mark names the encoding (UTF-8, or UTF-16 as `sysmsg-uni.txt` has it); without one
//! an XML file is in the encoding its declaration names (UTF-8 when it names none), and any other file in the place's
//! code page, Korean (949) unless another is set, or UTF-8 when only UTF-8 reads it exactly. The text holds every line
//! break as the file has it and no mark; the mark is written back as it was read, so line endings, a missing last
//! newline and the mark stay as they were.
//!
//! A file is shown for editing only when its bytes come back exactly from its text: then every line that was not edited
//! saves back byte for byte. One that does not (bytes its encoding has no character for) is shown read only, naming its
//! first such line. A typed character the encoding cannot store refuses the save and names its line: nothing is written.

use encoding_rs::{DecoderResult, Encoding};

use crate::error::{FormatError, Result};
use crate::tables::text::{CODE_PAGES, CodePage};

/// The extensions opened as text.
pub const TEXT_EXTENSIONS: [&str; 8] = ["txt", "ini", "cfg", "xml", "fx", "lua", "json", "sql"];

/// Whether the file `name` (a name or a path, `\` or `/`) opens as text: one of [`TEXT_EXTENSIONS`], in any case.
pub fn is_text_name(name: &str) -> bool {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    match file.rfind('.') {
        Some(dot) if dot > 0 => TEXT_EXTENSIONS
            .iter()
            .any(|e| e.eq_ignore_ascii_case(&file[dot + 1..])),
        _ => false,
    }
}

/// The code page of an old client's texts when its place sets none: Korean (949), as the samples' texts are
/// and as the Korean builds the clients come from read them.
pub fn default_page() -> CodePage {
    CodePage::from_label("euc-kr").unwrap_or_default()
}

/// How a file's bytes after its mark are text.
#[derive(Clone, Copy)]
enum Form {
    Page(&'static Encoding),
    Utf8,
    Utf16 { big: bool },
}

/// The file's byte order mark and the form of the bytes after it. Without a mark, an XML file is read in the encoding
/// its declaration names, UTF-8 when it names none (XML 1.0 §4.3.3: the samples' Excel XML files); any other file in
/// `page`, or as UTF-8 when `page` cannot read it exactly and UTF-8 can (EP8's WorldMap.cfg).
fn form_of(bytes: &[u8], page: CodePage) -> (usize, Form) {
    match bytes {
        [0xEF, 0xBB, 0xBF, ..] => (3, Form::Utf8),
        [0xFF, 0xFE, ..] => (2, Form::Utf16 { big: false }),
        [0xFE, 0xFF, ..] => (2, Form::Utf16 { big: true }),
        _ if bytes.starts_with(b"<?xml") => (0, declared(bytes)),
        _ => {
            let page = Form::Page(
                Encoding::for_label(page.label().as_bytes()).unwrap_or(encoding_rs::EUC_KR),
            );
            let utf8 = decoded(bytes, page).1.is_some() && std::str::from_utf8(bytes).is_ok();
            (0, if utf8 { Form::Utf8 } else { page })
        }
    }
}

/// The encoding an XML declaration names (`encoding="…"`), UTF-8 when it names none or one not known here.
fn declared(bytes: &[u8]) -> Form {
    let head = &bytes[..bytes.len().min(200)];
    let end = head
        .windows(2)
        .position(|w| w == b"?>")
        .unwrap_or(head.len());
    let declaration = String::from_utf8_lossy(&head[..end]);
    let label = declaration.split_once("encoding").and_then(|(_, rest)| {
        let rest = rest.trim_start().strip_prefix('=')?.trim_start();
        let quote = rest.chars().next().filter(|q| *q == '"' || *q == '\'')?;
        rest[1..].split(quote).next()
    });
    match label.and_then(|l| Encoding::for_label(l.trim().as_bytes())) {
        Some(encoding) if encoding.is_ascii_compatible() && encoding != encoding_rs::UTF_8 => {
            Form::Page(encoding)
        }
        _ => Form::Utf8,
    }
}

fn words_of(mark: usize, form: Form) -> String {
    match form {
        Form::Utf8 if mark == 0 => "UTF-8".to_owned(),
        Form::Utf8 => "UTF-8 with a byte order mark".to_owned(),
        Form::Utf16 { big: false } => "UTF-16 (little-endian) with a byte order mark".to_owned(),
        Form::Utf16 { big: true } => "UTF-16 (big-endian) with a byte order mark".to_owned(),
        Form::Page(encoding) => CODE_PAGES
            .iter()
            .find(|(label, _)| label.eq_ignore_ascii_case(encoding.name()))
            .map_or_else(
                || encoding.name().to_owned(),
                |(_, words)| (*words).to_owned(),
            ),
    }
}

/// The 1-based line of position `at` of `symbols` (bytes or UTF-16 units): one more than the line breaks (CR LF, CR or
/// LF) before it. CR and LF are never part of a longer character in any of these encodings.
fn line_at<T: Copy + Into<u32>>(symbols: &[T], at: usize) -> usize {
    let before = &symbols[..at.min(symbols.len())];
    let breaks = (0..before.len())
        .filter(|&i| match before[i].into() {
            0x0A => true,
            0x0D => before.get(i + 1).map(|&s| s.into()) != Some(0x0A),
            _ => false,
        })
        .count();
    breaks + 1
}

/// The text of `body`, and where its first byte (or unit) with no character is, if any.
fn decoded(body: &[u8], form: Form) -> (String, Option<usize>) {
    match form {
        Form::Utf8 => match std::str::from_utf8(body) {
            Ok(text) => (text.to_owned(), None),
            Err(e) => (
                String::from_utf8_lossy(body).into_owned(),
                Some(line_at(body, e.valid_up_to())),
            ),
        },
        Form::Utf16 { big } => {
            let units: Vec<u16> = (body.as_chunks::<2>().0.iter())
                .map(|&p| match big {
                    true => u16::from_be_bytes(p),
                    false => u16::from_le_bytes(p),
                })
                .collect();
            let text = char::decode_utf16(units.iter().copied())
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect();
            let bad = unpaired(&units).or((body.len() % 2 == 1).then_some(units.len()));
            (text, bad.map(|at| line_at(&units, at)))
        }
        Form::Page(encoding) => {
            let (text, _) = encoding.decode_without_bom_handling(body);
            let mut decoder = encoding.new_decoder_without_bom_handling();
            let room = decoder
                .max_utf8_buffer_length_without_replacement(body.len())
                .unwrap_or(0);
            let mut exact = String::with_capacity(room);
            let bad = match decoder.decode_to_string_without_replacement(body, &mut exact, true) {
                (DecoderResult::Malformed(bad, extra), read) => {
                    Some(read - usize::from(extra) - usize::from(bad))
                }
                // Not with the room asked for: counted as not shown exactly.
                (DecoderResult::OutputFull, read) => Some(read),
                (DecoderResult::InputEmpty, _) => {
                    // Decoded: the bytes must also come back from the text, or the first that does not is named.
                    let (back, _, _) = encoding.encode(&exact);
                    (back.as_ref() != body).then(|| {
                        body.iter()
                            .zip(back.iter())
                            .take_while(|(a, b)| a == b)
                            .count()
                    })
                }
            };
            (text.into_owned(), bad.map(|at| line_at(body, at)))
        }
    }
}

/// The first UTF-16 unit that is half of a surrogate pair without its other half.
fn unpaired(units: &[u16]) -> Option<usize> {
    let mut i = 0;
    while i < units.len() {
        match units[i] {
            0xD800..=0xDBFF if matches!(units.get(i + 1), Some(0xDC00..=0xDFFF)) => i += 2,
            0xD800..=0xDFFF => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// `text` in `form`; `None` when a character of it has no bytes there.
fn encoded(text: &str, form: Form) -> Option<Vec<u8>> {
    match form {
        Form::Utf8 => Some(text.as_bytes().to_vec()),
        Form::Utf16 { big } => Some(
            text.encode_utf16()
                .flat_map(|u| match big {
                    true => u.to_be_bytes(),
                    false => u.to_le_bytes(),
                })
                .collect(),
        ),
        Form::Page(encoding) => {
            let (bytes, _, errors) = encoding.encode(text);
            (!errors).then(|| bytes.into_owned())
        }
    }
}

/// Names the first character of `text` that `form` cannot store, with its line.
fn refused_character(text: &str, mark: usize, form: Form) -> FormatError {
    let mut buf = [0u8; 4];
    let found = text
        .char_indices()
        .find(|(_, c)| encoded(c.encode_utf8(&mut buf), form).is_none());
    let Some((at, c)) = found else {
        return FormatError::invalid("The text could not be encoded. Nothing was saved.");
    };
    FormatError::invalid(format!(
        "Line {} has \u{2018}{c}\u{2019} (U+{:04X}), which {} cannot store. Nothing was saved: change or remove it.",
        line_at(text.as_bytes(), at),
        u32::from(c),
        words_of(mark, form)
    ))
}

/// A text file as the editor shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyText {
    /// The text after the byte order mark, every line break as the file has it.
    pub text: String,
    /// The encoding, in words.
    pub encoding: String,
    /// Why the file opens read only, naming its first line the encoding cannot show; `None` when it can be saved.
    pub read_only: Option<String>,
}

/// Whether `page` is what reads `bytes`: a file with no byte order mark that is not XML and not plain UTF-8. Only then
/// does another page show other letters for the same bytes.
pub fn read_in_page(bytes: &[u8], page: CodePage) -> bool {
    matches!(form_of(bytes, page), (0, Form::Page(_)))
}

/// The encoding [`decode_legacy_text`] reads `bytes` in, in its words, and what chose it when no byte order mark did.
pub fn encoding_words(bytes: &[u8], page: CodePage) -> String {
    let (mark, form) = form_of(bytes, page);
    let why = match form {
        _ if mark > 0 => "",
        Form::Utf8 if bytes.starts_with(b"<?xml") => " (the XML default)",
        _ if bytes.starts_with(b"<?xml") => ", named in its XML declaration",
        Form::Utf8 => " (not the client's code page)",
        _ => ", the client's code page",
    };
    format!("{}{why}", words_of(mark, form))
}

/// Shows `bytes` as text: by its byte order mark, else in `page`.
pub fn decode_legacy_text(bytes: &[u8], page: CodePage) -> LegacyText {
    let (mark, form) = form_of(bytes, page);
    let (text, bad) = decoded(&bytes[mark..], form);
    let encoding = words_of(mark, form);
    let read_only = bad.map(|line| {
        format!(
            "Line {line} has bytes that {encoding} has no character for, so the file opens read only: saved from \
             here it would not stay as it is. The hex view shows its bytes."
        )
    });
    LegacyText {
        text,
        encoding,
        read_only,
    }
}

/// The bytes of `text`, edited from the file `original`, in that file's encoding with its byte order mark. Refused when
/// `original` opens read only, or when `text` holds a character the encoding cannot store (the words name its line).
pub fn encode_legacy_text(original: &[u8], page: CodePage, text: &str) -> Result<Vec<u8>> {
    let (mark, form) = form_of(original, page);
    if let (_, Some(line)) = decoded(&original[mark..], form) {
        return Err(FormatError::invalid(format!(
            "The file opens read only (line {line} has bytes that {} has no character for). Nothing was saved.",
            words_of(mark, form)
        )));
    }
    let body = encoded(text, form).ok_or_else(|| refused_character(text, mark, form))?;
    Ok([&original[..mark], &body].concat())
}

/// How many bytes each of `texts` takes in the encoding of the file `original` (read in `page` without a byte order
/// mark), or the characters of it that encoding cannot store, each once. For measuring a text before it is saved:
/// nothing is written.
pub fn text_lens(
    original: &[u8],
    page: CodePage,
    texts: &[&str],
) -> Vec<std::result::Result<usize, Vec<char>>> {
    let (_, form) = form_of(original, page);
    let one = |text: &&str| match encoded(text, form) {
        Some(bytes) => Ok(bytes.len()),
        None => {
            let (mut buf, mut unheld) = ([0u8; 4], Vec::new());
            for c in text.chars() {
                if encoded(c.encode_utf8(&mut buf), form).is_none() && !unheld.contains(&c) {
                    unheld.push(c);
                }
            }
            Err(unheld)
        }
    };
    texts.iter().map(one).collect()
}

/// [`encode_legacy_text`] in the encoding the editor read the file in (`read_as`, in words), so that every line not edited
/// keeps its bytes (review n1). Without a byte order mark, the file's bytes now may read in another encoding than when
/// the editor read them: a file read as UTF-8 because `page` could not read it, once its own save removed the bytes
/// `page` could not read, or an XML file whose declaration was edited. It is saved again as it was read, as long as its
/// bytes still read exactly that way; otherwise the save is refused.
pub fn encode_legacy_text_as(
    original: &[u8],
    page: CodePage,
    read_as: &str,
    text: &str,
) -> Result<Vec<u8>> {
    let (mark, found) = form_of(original, page);
    if words_of(mark, found) == read_as {
        return encode_legacy_text(original, page, text);
    }
    let pages = CODE_PAGES
        .iter()
        .filter_map(|(label, _)| Encoding::for_label(label.as_bytes()));
    let as_read = (mark == 0)
        .then(|| std::iter::once(Form::Utf8).chain(pages.map(Form::Page)))
        .into_iter()
        .flatten()
        .find(|&form| words_of(0, form) == read_as && decoded(original, form).1.is_none());
    match as_read {
        Some(form) => encoded(text, form).ok_or_else(|| refused_character(text, 0, form)),
        None => Err(FormatError::invalid(format!(
            "The file was read as {read_as}, and its bytes no longer read that way (they read as {}). Nothing was \
             saved: close the tab and open the file again.",
            words_of(mark, found)
        ))),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn korean() -> CodePage {
        default_page()
    }

    /// "한국어 텍스트" in CP949, then a line in plain ASCII.
    const CP949: &[u8] = b"\xc7\xd1\xb1\xb9\xbe\xee \xc5\xd8\xbd\xba\xc6\xae\r\nname=value";

    /// Review n1: a file saves in the encoding it was read in, while its bytes still read that way.
    #[test]
    fn a_file_saves_in_the_encoding_it_was_read_in() {
        // UTF-8 "é", whose two bytes Korean (949) also reads (as another letter).
        let utf8 = encode_legacy_text_as("\u{e9}\n".as_bytes(), korean(), "UTF-8", "\u{e9}\nx");
        assert_eq!(utf8.unwrap(), "\u{e9}\nx".as_bytes());
        // An XML file read in Korean, its declaration since edited to name UTF-8.
        let xml = b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\xc7\xd1";
        let text = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\u{d55c}!";
        let saved = encode_legacy_text_as(xml, korean(), "Korean (949)", text).unwrap();
        assert_eq!(saved, [&xml[..], b"!"].concat());
        // Bytes that no longer read as the editor read them are refused.
        let why = encode_legacy_text_as(b"\xff\xfea\x00", korean(), "UTF-8", "b")
            .unwrap_err()
            .to_string();
        assert!(why.contains("no longer read that way"), "{why}");
    }

    #[test]
    fn cp949_round_trips_byte_for_byte() {
        let shown = decode_legacy_text(CP949, korean());
        assert_eq!(shown.text, "한국어 텍스트\r\nname=value");
        assert_eq!(shown.encoding, "Korean (949)");
        assert_eq!(shown.read_only, None);
        assert_eq!(
            encode_legacy_text(CP949, korean(), &shown.text).unwrap(),
            CP949
        );
    }

    #[test]
    fn a_character_the_code_page_lacks_is_refused_with_its_line() {
        let text = "한국어 텍스트\r\nname=caf\u{e9} \u{1F600}\r\nend";
        let why = encode_legacy_text(CP949, korean(), text)
            .unwrap_err()
            .to_string();
        assert!(why.contains("Line 2"), "{why}");
        assert!(why.contains("Korean (949)"), "{why}");
        assert!(why.contains("Nothing was saved"), "{why}");
        // A character on the first line is named there.
        let why = encode_legacy_text(CP949, korean(), "\u{1F600}")
            .unwrap_err()
            .to_string();
        assert!(why.contains("Line 1"), "{why}");
    }

    #[test]
    fn one_line_edited_changes_only_its_bytes() {
        let original = b"[Window]\r\nWidth=800\r\nHeight=600\r\n; \xc5\xd8\xbd\xba\xc6\xae\r\nlast";
        let shown = decode_legacy_text(original, korean());
        let edited = shown.text.replace("Width=800", "Width=1024");
        let saved = encode_legacy_text(original, korean(), &edited).unwrap();
        assert_eq!(
            saved,
            b"[Window]\r\nWidth=1024\r\nHeight=600\r\n; \xc5\xd8\xbd\xba\xc6\xae\r\nlast"
        );
    }

    #[test]
    fn line_endings_a_missing_last_newline_and_the_mark_are_kept() {
        for original in [
            &b"a\r\nb\nc\rd"[..],
            b"a\nb\n",
            b"",
            b"\r\n\r\n",
            b"\xEF\xBB\xBFkey=\xec\x98\x88\r\nlast",
        ] {
            let shown = decode_legacy_text(original, korean());
            assert_eq!(shown.read_only, None, "{original:?}");
            assert!(
                !shown.text.starts_with('\u{FEFF}'),
                "the mark is not in the text"
            );
            assert_eq!(
                encode_legacy_text(original, korean(), &shown.text).unwrap(),
                original
            );
        }
        let shown = decode_legacy_text(b"\xEF\xBB\xBFkey=\xec\x98\x88", korean());
        assert_eq!(
            (shown.text.as_str(), shown.encoding.as_str()),
            ("key=예", "UTF-8 with a byte order mark")
        );
    }

    #[test]
    fn utf16_with_its_mark_round_trips_in_both_byte_orders() {
        let text = "시스템\r\n메시지 \u{1F600}\r\n";
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        for (bytes, words) in [
            (le, "UTF-16 (little-endian) with a byte order mark"),
            (be, "UTF-16 (big-endian) with a byte order mark"),
        ] {
            let shown = decode_legacy_text(&bytes, korean());
            assert_eq!(
                (shown.text.as_str(), shown.encoding.as_str()),
                (text, words)
            );
            assert_eq!(shown.read_only, None);
            assert_eq!(encode_legacy_text(&bytes, korean(), text).unwrap(), bytes);
            // Any character fits UTF-16: an emoji added is saved.
            let more = format!("{text}\u{1F601}");
            let saved = encode_legacy_text(&bytes, korean(), &more).unwrap();
            assert_eq!(decode_legacy_text(&saved, korean()).text, more);
        }
    }

    #[test]
    fn bytes_the_encoding_cannot_show_open_read_only_naming_their_line() {
        // A lone lead byte (0xC7 then a line break) on line 3 of a code page file.
        let page = b"one\r\ntwo\r\n\xc7\r\nfour";
        // An odd UTF-16 length (a lone last byte on line 2), and an unpaired surrogate on line 2.
        let odd = b"\xFF\xFEa\x00\n\x00b";
        let surrogate = b"\xFF\xFEa\x00\n\x00\x00\xD8b\x00";
        // Bytes after a UTF-8 mark that are not UTF-8, on line 2.
        let utf8 = b"\xEF\xBB\xBFa\r\n\xff";
        for (bytes, line) in [(&page[..], 3), (odd, 2), (surrogate, 2), (utf8, 2)] {
            let shown = decode_legacy_text(bytes, korean());
            let why = shown.read_only.expect("read only");
            assert!(why.contains(&format!("Line {line}")), "{why}");
            assert!(encode_legacy_text(bytes, korean(), &shown.text).is_err());
        }
    }

    /// The Excel XML files of EP6 and EP8 have no mark and no encoding in their declaration, and are UTF-8 (an author's
    /// name in Korean on line 9): XML 1.0 §4.3.3 reads such a file as UTF-8. A declared encoding is read in.
    #[test]
    fn an_xml_without_a_mark_is_read_by_its_declaration_and_as_utf8_when_it_names_none() {
        let excel = "<?xml version=\"1.0\"?>\r\n<Author>정영민</Author>\r\n";
        let shown = decode_legacy_text(excel.as_bytes(), korean());
        assert_eq!(
            (shown.text.as_str(), shown.encoding.as_str()),
            (excel, "UTF-8")
        );
        assert_eq!(shown.read_only, None);
        assert_eq!(
            encode_legacy_text(excel.as_bytes(), korean(), excel).unwrap(),
            excel.as_bytes()
        );
        let declared = b"<?xml version='1.0' encoding='euc-kr'?>\n<a>\xc7\xd1</a>";
        let shown = decode_legacy_text(declared, CodePage::default());
        assert_eq!(
            (shown.text.as_str(), shown.encoding.as_str()),
            (
                "<?xml version='1.0' encoding='euc-kr'?>\n<a>한</a>",
                "Korean (949)"
            )
        );
    }

    /// EP8's WorldMap.cfg and Dungeon_MiniMap.cfg are not Korean (949) but are UTF-8 throughout (their comments hold
    /// U+FFFD from an earlier conversion): such a file opens as UTF-8. One that is neither stays read only.
    #[test]
    fn a_file_the_code_page_cannot_read_but_utf8_can_opens_as_utf8() {
        let cfg = "#MapNum=\u{FFFD} \u{1F4} map\r\n0 1 2\r\n".as_bytes();
        let shown = decode_legacy_text(cfg, korean());
        assert_eq!(shown.encoding, "UTF-8");
        assert_eq!(shown.read_only, None);
        let edited = shown.text.replace("0 1 2", "0 1 3");
        assert_eq!(
            encode_legacy_text(cfg, korean(), &edited).unwrap(),
            "#MapNum=\u{FFFD} \u{1F4} map\r\n0 1 3\r\n".as_bytes()
        );
        // Plain Korean (949) is still read in it, though some of it would be UTF-8 too.
        assert_eq!(
            decode_legacy_text(b"\xc3\xa9", korean()).encoding,
            "Korean (949)"
        );
    }

    #[test]
    fn another_code_page_reads_and_writes_in_it() {
        let page = CodePage::from_label("windows-1252").unwrap();
        let original = b"Gr\xf6\xdfe=\xe9t\xe9";
        let shown = decode_legacy_text(original, page);
        assert_eq!(shown.text, "Größe=été");
        assert_eq!(shown.encoding, "Western European (1252)");
        assert_eq!(
            encode_legacy_text(original, page, "Größe=ete").unwrap(),
            b"Gr\xf6\xdfe=ete"
        );
    }

    #[test]
    fn the_text_kinds_are_known_by_their_extension_in_any_case() {
        for name in [
            "notice.txt",
            "CONFIG.INI",
            "Data\\World\\WorldMap.cfg",
            "a/b.XML",
            "x.fx",
            "Lua\\x.lua",
            "Data\\list.JSON",
            "make.sql",
        ] {
            assert!(is_text_name(name), "{name}");
        }
        for name in [
            "x.dds",
            "txt",
            "x.txt.bak",
            "data.sah",
            "x.SData",
            "dir.txt\\x",
        ] {
            assert!(!is_text_name(name), "{name}");
        }
    }
}

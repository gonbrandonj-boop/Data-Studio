#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::box_labels::{
    Encoding, decode, is_label_of, is_label_text, moved_rows, relabel, rows_past,
};

fn utf16(text: &str) -> Vec<u8> {
    let mut b = vec![0xFF, 0xFE];
    b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    b
}

#[test]
fn label_files_are_the_maps_own_txt_and_its_language_copies() {
    assert!(is_label_of("world/0.wld", "world/0.txt"));
    assert!(is_label_of("World\\0.WLD", "world/0_USA.txt"));
    assert!(!is_label_of("world/0.wld", "world/10_USA.txt"));
    assert!(!is_label_of("world/0.wld", "world/01.txt"));
    assert!(!is_label_of("world/0.wld", "other/0.txt"));
    assert!(!is_label_of("world/0.wld", "world/0.svmap"));
}

#[test]
fn rows_after_the_one_taken_out_move_up_and_its_lines_go() {
    // Box 1 of 4 out; a box added after does not move them.
    let moved = moved_rows(4, [(true, 0), (false, 1)]);
    assert_eq!(moved, [Some(0), None, Some(1), Some(2)]);
    let was = utf16("0\tGate\r\n1\tGone\r\n2\tHill\r\n 3\tLake\r\n\r\n9\tPast\r\n3\tLake again");
    let now = relabel(&was, &moved).unwrap();
    assert_eq!(
        now,
        utf16("0\tGate\r\n1\tHill\r\n 2\tLake\r\n\r\n9\tPast\r\n2\tLake again")
    );
}

#[test]
fn nothing_moved_writes_nothing_and_lines_with_no_row_are_kept_as_they_were() {
    let file = utf16("0\tGate\r\n1\tHill");
    assert_eq!(relabel(&file, &moved_rows(2, [(true, 0)])), None);
    let moved = moved_rows(3, [(false, 0)]);
    let odd = utf16("Gate\t0\r\n-1\tGate\r\n2\tHill\r\nnotes");
    assert_eq!(
        relabel(&odd, &moved).unwrap(),
        utf16("Gate\t0\r\n-1\tGate\r\n1\tHill\r\nnotes")
    );
}

#[test]
fn every_encoding_is_read_and_written_back_as_it_came() {
    let moved = moved_rows(3, [(false, 1)]);
    // The client's ANSI code page: bytes past 0x7F are kept, never decoded.
    let ansi = b"0\tGate\r\n1\tGone\r\n2\tPortal f\xfcr\r\n";
    assert_eq!(
        relabel(ansi, &moved).unwrap(),
        b"0\tGate\r\n1\tPortal f\xfcr\r\n"
    );
    let utf8 = "\u{feff}0\tGate\r\n2\tH\u{fc}gel".as_bytes();
    assert_eq!(
        relabel(utf8, &moved).unwrap(),
        "\u{feff}0\tGate\r\n1\tH\u{fc}gel".as_bytes()
    );
    let bare = |t: &str| utf16(t)[2..].to_vec();
    assert_eq!(relabel(&bare("2\tHill"), &moved).unwrap(), bare("1\tHill"));
    let big = |t: &str, mark: bool| {
        let mut b = if mark { vec![0xFE, 0xFF] } else { Vec::new() };
        b.extend(t.encode_utf16().flat_map(u16::to_be_bytes));
        b
    };
    for mark in [true, false] {
        assert_eq!(
            relabel(&big("2\tHill", mark), &moved).unwrap(),
            big("1\tHill", mark)
        );
    }
    // A stray last byte stays.
    let mut odd = utf16("2\tHill");
    odd.push(0x41);
    let mut want = utf16("1\tHill");
    want.push(0x41);
    assert_eq!(relabel(&odd, &moved).unwrap(), want);
}

#[test]
fn a_stray_nul_in_ansi_or_utf8_text_leaves_it_one_byte_per_unit() {
    let moved = moved_rows(3, [(false, 1)]);
    // Odd and even places alike: one NUL is no UTF-16.
    for text in [&b"0\tGate\0\r\n2\tHill\r\n"[..], b"0\tGat\0\r\n2\tHill\r\n"] {
        assert_eq!(decode(text).encoding, Encoding::Bytes { mark: false });
        let mut want = text.to_vec();
        let at = want.len() - 8;
        want[at] = b'1';
        assert_eq!(relabel(text, &moved).unwrap(), want);
    }
    let utf8 = "\u{feff}0\tGate\0\r\n2\tH\u{fc}gel".as_bytes();
    assert_eq!(decode(utf8).encoding, Encoding::Bytes { mark: true });
    // UTF-16 without its mark, Korean names included: the zeros of its ASCII take at least half of one side.
    let korean: Vec<u8> = "2\t\u{d55c}\u{ad6d}\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(
        decode(&korean).encoding,
        Encoding::Utf16 {
            big: false,
            mark: false
        }
    );
}

#[test]
fn a_stray_character_before_the_row_keeps_its_place() {
    let moved = moved_rows(3, [(false, 0)]);
    assert_eq!(
        relabel(&utf16("w0\tGate\r\nw2\tLake"), &moved).unwrap(),
        utf16("w1\tLake")
    );
}

#[test]
fn lines_past_the_last_box_are_listed_and_label_text_is_known() {
    let file = utf16("0\tGate\r\n\r\n5\tPast\r\nw7\tAlso\r\nnotes");
    assert_eq!(rows_past(&file, 2), [(3, 5), (4, 7)]);
    assert!(rows_past(&file, 8).is_empty());
    assert!(is_label_text(&file));
    assert!(is_label_text(b"\r\n"));
    assert!(!is_label_text(b"my notes"));
}

#[test]
fn a_removed_added_box_moves_no_label() {
    // Added after the last, then taken out again: every row is where it was.
    assert_eq!(moved_rows(2, [(true, 0), (false, 2)]), [Some(0), Some(1)]);
}

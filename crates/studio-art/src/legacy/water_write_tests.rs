#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

/// A layout of two frames, with `after` following its last name.
fn layout(tile: f32, after: &[u8]) -> Vec<u8> {
    let mut out = tile.to_le_bytes().to_vec();
    out.extend(0x80ff_ffffu32.to_le_bytes());
    out.extend(120i32.to_le_bytes());
    out.extend(2i32.to_le_bytes());
    for name in [b"water01.tga".as_slice(), b"water02.tga"] {
        let mut slot = [0u8; 256];
        slot[..name.len()].copy_from_slice(name);
        out.extend(slot);
    }
    out.extend(after);
    out
}

#[test]
fn a_copy_with_another_tile_size_differs_in_its_first_four_bytes_alone() {
    let before = layout(16.0, b"left over");
    let after = with_tile(&before, 40.5).unwrap();
    assert_eq!(after.len(), before.len());
    assert_eq!(after[..4], 40.5f32.to_le_bytes());
    assert_eq!(after[4..], before[4..]);
    let read = read(&after).unwrap();
    assert_eq!(
        (read.tile, read.color, read.interval),
        (40.5, 0x80ff_ffff, 120)
    );
    assert_eq!(
        read.textures,
        [b"water01.dds".to_vec(), b"water02.dds".to_vec()]
    );
    // What it was made from is as it was.
    assert_eq!(before, layout(16.0, b"left over"));
    assert_eq!(read_length(&before).unwrap(), 16 + 2 * 256);
}

#[test]
fn a_tile_size_the_client_cannot_divide_by_or_no_number_is_refused_and_nothing_is_made() {
    let before = layout(16.0, b"");
    for tile in [0.0, -4.0, f32::NAN, f32::INFINITY, 0.001, 1.0e9] {
        assert!(with_tile(&before, tile).is_err(), "{tile}");
    }
    assert!(with_tile(&before, TILE_LEAST).is_ok());
    assert!(with_tile(&before, TILE_MOST).is_ok());
}

#[test]
fn what_does_not_read_as_a_layout_is_never_copied() {
    // Cut inside its second name, a count past the limit, and a tile size of 0.
    let whole = layout(16.0, b"");
    assert!(with_tile(&whole[..whole.len() - 1], 8.0).is_err());
    let mut many = whole.clone();
    many[12..16].copy_from_slice(&0x10001i32.to_le_bytes());
    assert!(with_tile(&many, 8.0).is_err());
    assert!(with_tile(&layout(0.0, b""), 8.0).is_err());
    assert!(with_tile(b"", 8.0).is_err());
}

/// Where two files of one length differ.
fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// A layout whose second name has bytes after its NUL, as a place written over a longer name has.
fn stale() -> Vec<u8> {
    let mut out = layout(16.0, b"left over");
    out[16 + 256 + 12..16 + 256 + 15].copy_from_slice(b"old");
    out
}

#[test]
fn a_layout_written_with_nothing_changed_is_the_same_bytes() {
    let before = stale();
    let read = read(&before).unwrap();
    assert_eq!(with_tile(&before, read.tile).unwrap(), before);
    assert_eq!(with_color(&before, read.color).unwrap(), before);
    assert_eq!(with_interval(&before, read.interval).unwrap(), before);
    // A frame given the name it has keeps its place, the bytes after its NUL too.
    assert_eq!(with_name(&before, 0, b"water01.tga").unwrap(), before);
    assert_eq!(with_name(&before, 1, b"water02.tga").unwrap(), before);
    // A frame added and taken away again leaves the file as it was.
    let more = with_frame_added(&before, b"water03.tga").unwrap();
    assert_eq!(without_last_frame(&more).unwrap(), before);
}

#[test]
fn a_colour_or_a_frame_time_changes_its_four_bytes_alone() {
    let before = stale();
    for color in [0, 0x1234_5678, u32::MAX] {
        let after = with_color(&before, color).unwrap();
        assert!(diff(&before, &after).iter().all(|i| (4..8).contains(i)));
        assert_eq!(after[4..8], color.to_le_bytes());
        let read = read(&after).unwrap();
        assert_eq!((read.tile, read.color, read.interval), (16.0, color, 120));
        assert_eq!(read.textures.len(), 2);
    }
    // The reader checks a frame time for nothing, so none is refused.
    for interval in [i32::MIN, -1, 0, 1, 250, i32::MAX] {
        let after = with_interval(&before, interval).unwrap();
        assert!(diff(&before, &after).iter().all(|i| (8..12).contains(i)));
        assert_eq!(after[8..12], interval.to_le_bytes());
        let read = read(&after).unwrap();
        assert_eq!(
            (read.tile, read.color, read.interval),
            (16.0, 0x80ff_ffff, interval)
        );
    }
    assert_eq!(before, stale());
}

#[test]
fn a_frames_name_changes_its_256_bytes_alone_and_reads_as_the_client_reads_it() {
    let before = stale();
    let second = 16 + 256..16 + 512;
    let after = with_name(&before, 1, b"sea.tga").unwrap();
    assert!(diff(&before, &after).iter().all(|i| second.contains(i)));
    // The name, then zeros: nothing of the name before is left after it.
    assert_eq!(after[second.start..second.start + 7], *b"sea.tga");
    assert!(after[second.start + 7..second.end].iter().all(|&b| b == 0));
    assert_eq!(
        read(&after).unwrap().textures,
        [b"water01.dds".to_vec(), b"sea.dds".to_vec()]
    );
    assert_eq!(name_as_read(b"sea.tga"), b"sea.dds");
    // The first frame's, with the second and what follows the names as they were.
    let first = with_name(&before, 0, b"a").unwrap();
    assert!(
        diff(&before, &first)
            .iter()
            .all(|i| (16..16 + 256).contains(i))
    );
    assert_eq!(first[16 + 256..], before[16 + 256..]);
    // An empty name keeps its place; one or two bytes are read as written; three or more end in "dds".
    for (name, as_read) in [
        (b"".as_slice(), b"".as_slice()),
        (b"a", b"a"),
        (b"ab", b"ab"),
        (b"abc", b"dds"),
        (b"water", b"wadds"),
        (b"\xb9\xb0.tga", b"\xb9\xb0.dds"),
    ] {
        let after = with_name(&before, 0, name).unwrap();
        let read = read(&after).unwrap();
        assert_eq!(read.textures[0], as_read);
        assert_eq!(read.textures[0], name_as_read(name));
        assert_eq!(read.textures[1], b"water02.dds");
    }
    // A name that fills its place has no NUL after it, and is read whole.
    let full = [b'w'; 256];
    let after = with_name(&before, 0, &full).unwrap();
    assert_eq!(after[16..16 + 256], full);
    assert_eq!(read(&after).unwrap().textures[0], name_as_read(&full));
    assert_eq!(read_length(&after).unwrap(), 16 + 2 * 256);
}

#[test]
fn a_frame_is_added_after_the_last_name_and_the_last_frame_is_taken_away() {
    let before = stale();
    let end = 16 + 2 * 256;
    let more = with_frame_added(&before, b"water03.tga").unwrap();
    assert_eq!(more.len(), before.len() + 256);
    assert_eq!(more[..12], before[..12]);
    assert_eq!(more[12..16], 3i32.to_le_bytes());
    assert_eq!(more[16..end], before[16..end]);
    assert_eq!(more[end..end + 11], *b"water03.tga");
    assert!(more[end + 11..end + 256].iter().all(|&b| b == 0));
    // What followed the last name follows the new one.
    assert_eq!(more[end + 256..], *b"left over");
    let read_more = read(&more).unwrap();
    assert_eq!(
        (read_more.tile, read_more.color, read_more.interval),
        (16.0, 0x80ff_ffff, 120)
    );
    assert_eq!(
        read_more.textures,
        [
            b"water01.dds".to_vec(),
            b"water02.dds".to_vec(),
            b"water03.dds".to_vec()
        ]
    );
    assert_eq!(read_length(&more).unwrap(), end + 256);

    let fewer = without_last_frame(&before).unwrap();
    assert_eq!(fewer.len(), before.len() - 256);
    assert_eq!(fewer[..12], before[..12]);
    assert_eq!(fewer[12..16], 1i32.to_le_bytes());
    assert_eq!(fewer[16..16 + 256], before[16..16 + 256]);
    assert_eq!(fewer[16 + 256..], *b"left over");
    assert_eq!(read(&fewer).unwrap().textures, [b"water01.dds".to_vec()]);
    // Down to no frame, and up again from none.
    let none = without_last_frame(&fewer).unwrap();
    assert_eq!(none[12..16], 0i32.to_le_bytes());
    assert_eq!(none[16..], *b"left over");
    assert!(read(&none).unwrap().textures.is_empty());
    let one = with_frame_added(&none, b"water01.tga").unwrap();
    assert_eq!(one, fewer);
    assert_eq!(before, stale());
}

#[test]
fn a_refused_change_of_a_name_or_a_frame_makes_nothing() {
    let before = stale();
    let words = |made: Result<Vec<u8>>| made.unwrap_err().to_string();
    // A frame the layout does not have.
    assert!(words(with_name(&before, 2, b"sea.tga")).contains("no frame 3"));
    // A name longer than its place, and one with a NUL in it, which would be read as less.
    for bad in [[b'w'; 257].as_slice(), b"se\0a.tga", b"\0"] {
        assert!(words(with_name(&before, 0, bad)).contains("at most 256 bytes and no NUL"));
        assert!(words(with_frame_added(&before, bad)).contains("at most 256 bytes and no NUL"));
    }
    // No frame to take away.
    let none = without_last_frame(&without_last_frame(&before).unwrap()).unwrap();
    assert!(words(without_last_frame(&none)).contains("no frame to take away"));
    assert!(words(with_name(&none, 0, b"sea.tga")).contains("no frame 1"));
    // What does not read as a layout is never copied: cut inside its second name, and a tile size of 0.
    let cut = &before[..16 + 511];
    let zero = layout(0.0, b"");
    for bytes in [cut, zero.as_slice(), b"".as_slice()] {
        assert!(with_color(bytes, 1).is_err());
        assert!(with_interval(bytes, 1).is_err());
        assert!(with_name(bytes, 0, b"sea.tga").is_err());
        assert!(with_frame_added(bytes, b"sea.tga").is_err());
        assert!(without_last_frame(bytes).is_err());
    }
    assert_eq!(before, stale());
}

#[test]
fn a_layout_takes_no_frame_past_the_most_the_reader_reads() {
    // The reader's limit of frames, each name empty: one more is refused, and the count stays.
    let mut full = 16.0f32.to_le_bytes().to_vec();
    full.extend(0u32.to_le_bytes());
    full.extend(120i32.to_le_bytes());
    full.extend((FRAMES_MOST as i32).to_le_bytes());
    full.resize(16 + FRAMES_MOST * 256, 0);
    assert_eq!(read(&full).unwrap().textures.len(), FRAMES_MOST);
    let why = with_frame_added(&full, b"sea.tga").unwrap_err().to_string();
    assert!(why.contains("at most 65536 frames"), "{why}");
    let fewer = without_last_frame(&full).unwrap();
    assert_eq!(fewer.len(), full.len() - 256);
    let again = with_frame_added(&fewer, b"").unwrap();
    assert_eq!(again, full);
}

#[test]
fn the_check_of_what_was_kept_sees_a_byte_changed_outside_the_change() {
    let before = stale();
    let own = [(4..8, 4)];
    let mut after = before.clone();
    after[5] ^= 1;
    assert!(kept(&before, &after, &own));
    for at in [0, 3, 8, 16, before.len() - 1] {
        let mut other = after.clone();
        other[at] ^= 1;
        assert!(!kept(&before, &other, &own), "{at}");
    }
    // A longer or shorter copy is not the file either, nor is a stretch past the file's end.
    assert!(!kept(&before, &[after.as_slice(), b"x"].concat(), &own));
    assert!(!kept(&before, &after[..after.len() - 1], &own));
    assert!(!kept(&before, &after, &[(4..before.len() + 1, 4)]));
    // A stretch put in and one taken out.
    let mut longer = before.clone();
    longer.splice(20..20, *b"new");
    assert!(kept(&before, &longer, &[(20..20, 3)]));
    assert!(!kept(&before, &longer, &[(21..21, 3)]));
    let mut shorter = before.clone();
    shorter.drain(20..24);
    assert!(kept(&before, &shorter, &[(20..24, 0)]));
    assert!(!kept(&before, &shorter, &[(20..23, 0)]));
}

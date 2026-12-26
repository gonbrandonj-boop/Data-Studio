//! The wire of the `.fbx` reader child, both halves run here against each other over pipes, and the parent's half
//! against what a child gone wrong could send. The child in its jail is `tests/fbx_jailed.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Cursor, Error};

use super::*;
use crate::model::fbx::tests::{picture, wall};

/// What is beside the wall: its picture, and nothing else.
fn beside(asked: &mut Vec<String>) -> impl FnMut(&str) -> io::Result<Vec<u8>> + '_ {
    |name: &str| {
        asked.push(name.to_owned());
        match name {
            "paint.png" => Ok(picture()),
            _ => Err(Error::from(ErrorKind::NotFound)),
        }
    }
}

/// `bytes` through [`host`] on another thread and [`serve`] here, as the child and the parent run them.
fn through(bytes: &[u8], open: &mut Open) -> io::Result<Said> {
    let (mut child_in, mut to_child) = io::pipe().unwrap();
    let (mut from_child, mut child_out) = io::pipe().unwrap();
    std::thread::scope(|s| {
        s.spawn(move || {
            let _ = host(&mut child_in, &mut child_out);
        });
        serve(&mut to_child, &mut from_child, bytes, open, MAX_GLB_BYTES)
    })
}

#[test]
fn the_two_halves_give_what_a_read_in_one_process_gives_and_the_picture_is_asked_of_the_parent() {
    let (mut asked_here, mut asked_there) = (Vec::new(), Vec::new());
    let here = fbx::to_glb(&wall(), &mut beside(&mut asked_here)).unwrap();
    let there = through(&wall(), &mut beside(&mut asked_there))
        .unwrap()
        .unwrap();
    assert_eq!(asked_there, ["paint.png"]);
    assert_eq!(asked_there, asked_here);
    assert_eq!(there.notes, here.notes);
    assert!(!there.notes.is_empty());
    assert_eq!(there.glb, here.glb);
}

#[test]
fn a_file_the_reader_refuses_and_a_picture_that_cannot_be_read_are_said_in_the_same_words() {
    let mut none = |_: &str| -> io::Result<Vec<u8>> { Err(Error::from(ErrorKind::NotFound)) };
    let here = fbx::to_glb(b"no model at all", &mut none)
        .err()
        .unwrap()
        .to_string();
    let there = through(b"no model at all", &mut none)
        .unwrap()
        .err()
        .unwrap();
    assert_eq!(there, here);
    assert!(there.starts_with("FBX model: "), "{there}");

    // A picture that is there and cannot be read stops the file in both; one that is not there does not.
    let mut locked = |_: &str| -> io::Result<Vec<u8>> { Err(Error::other("it is open elsewhere")) };
    let here = fbx::to_glb(&wall(), &mut locked).err().unwrap().to_string();
    let there = through(&wall(), &mut locked).unwrap().err().unwrap();
    assert_eq!(there, here);
    assert!(there.contains("it is open elsewhere"), "{there}");
    let missing = through(&wall(), &mut none).unwrap().unwrap();
    assert!(
        missing.notes.iter().any(|n| n.contains("paint.png")),
        "{:?}",
        missing.notes
    );

    // A picture over the limit is not sent to the child: it is told why.
    let mut huge =
        |_: &str| -> io::Result<Vec<u8>> { Ok(vec![0; MAX_SIDE_FILE_BYTES as usize + 1]) };
    let there = through(&wall(), &mut huge).unwrap().err().unwrap();
    assert!(there.contains("larger than 64 MiB"), "{there}");
}

fn frame(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    write_frame(&mut out, tag, &[body]).unwrap();
    out
}

fn hello() -> Vec<u8> {
    frame(HELLO, &[&MAGIC[..], &VERSION.to_le_bytes()].concat())
}

/// What the parent makes of a child that sends `sent`: its error's words, and how often a file was asked of it.
fn refused(sent: &[u8]) -> (String, usize) {
    let mut asked = 0;
    let mut open = |_: &str| -> io::Result<Vec<u8>> {
        asked += 1;
        Err(Error::from(ErrorKind::NotFound))
    };
    let said = serve(
        &mut Vec::new(),
        &mut Cursor::new(sent),
        b"file",
        &mut open,
        MAX_GLB_BYTES,
    );
    let e = said.err().expect("refused");
    (e.to_string(), asked)
}

#[test]
fn what_a_child_gone_wrong_sends_is_refused_before_it_is_taken() {
    // No greeting, a greeting of another build.
    assert!(
        refused(&frame(HELLO, b"XXXX\x01\0\0\0"))
            .0
            .contains("did not introduce itself")
    );
    let other = frame(HELLO, &[&MAGIC[..], &(VERSION + 1).to_le_bytes()].concat());
    assert!(refused(&other).0.contains("another build"));
    assert!(
        refused(&frame(DONE, &[0; 4]))
            .0
            .contains("unexpected frame")
    );

    let after = |frames: &[Vec<u8>]| refused(&[hello(), frames.concat()].concat());
    // A frame the child never sends, and one of the parent's own.
    assert!(after(&[frame(99, b"x")]).0.contains("unexpected frame"));
    assert!(after(&[frame(DATA, b"x")]).0.contains("unexpected frame"));
    // A name longer than a file name: refused by its length, and no file is asked for.
    let (why, asked) = after(&[frame(READ, &vec![b'a'; MAX_NAME + 1])]);
    assert!(why.contains("out of bounds"), "{why}");
    assert_eq!(asked, 0);
    // A name that is no text.
    assert!(after(&[frame(READ, &[0xFF, 0xFE])]).0.contains("not UTF-8"));
    // An answer that says it is larger than any .glb: its four length bytes are read, and nothing more is waited
    // for or allocated.
    let mut claimed = (u32::MAX).to_le_bytes().to_vec();
    claimed.push(DONE);
    assert!(after(&[claimed]).0.contains("out of bounds"));
    // More notes than a file gives, a note longer than one, an answer that ends before its notes do.
    assert!(
        after(&[frame(DONE, &(MAX_NOTES as u32 + 1).to_le_bytes())])
            .0
            .contains("more notes")
    );
    let long = [1u32.to_le_bytes(), (MAX_NOTE as u32 + 1).to_le_bytes()].concat();
    assert!(after(&[frame(DONE, &long)]).0.contains("a note longer"));
    let early = [
        1u32.to_le_bytes().to_vec(),
        9u32.to_le_bytes().to_vec(),
        b"short".to_vec(),
    ]
    .concat();
    assert!(after(&[frame(DONE, &early)]).0.contains("ends early"));
    assert!(after(&[frame(DONE, &[1, 0])]).0.contains("ends early"));
    // A refusal that is no text.
    assert!(after(&[frame(FAIL, &[0xC3])]).0.contains("not UTF-8"));
    // The stream ends with no answer.
    assert!(!after(&[]).0.is_empty());

    // More pictures than a file names: the parent stops answering.
    let many: Vec<Vec<u8>> = (0..=MAX_READS).map(|_| frame(READ, b"a.png")).collect();
    let (why, asked) = after(&many);
    assert!(why.contains("more pictures"), "{why}");
    assert_eq!(asked, MAX_READS);
}

#[test]
fn an_answer_with_no_note_and_one_with_its_notes_are_read_whole() {
    let mut none = |_: &str| -> io::Result<Vec<u8>> { Err(Error::from(ErrorKind::NotFound)) };
    let plain = [
        hello(),
        frame(DONE, &[&0u32.to_le_bytes()[..], b"glTF"].concat()),
    ]
    .concat();
    let made = serve(
        &mut Vec::new(),
        &mut Cursor::new(plain),
        b"file",
        &mut none,
        MAX_GLB_BYTES,
    )
    .unwrap()
    .unwrap();
    assert_eq!((made.glb.as_slice(), made.notes.len()), (&b"glTF"[..], 0));

    let noted = [
        &1u32.to_le_bytes()[..],
        &4u32.to_le_bytes()[..],
        b"note",
        b"glb",
    ]
    .concat();
    let sent = [hello(), frame(DONE, &noted)].concat();
    let mut to_child = Vec::new();
    let made = serve(
        &mut to_child,
        &mut Cursor::new(sent),
        b"file",
        &mut none,
        MAX_GLB_BYTES,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (made.glb.as_slice(), made.notes.as_slice()),
        (&b"glb"[..], &["note".to_owned()][..])
    );
    // The child was given the file, whole, as its first frame.
    assert_eq!(to_child, frame(FILE, b"file"));
}

#[test]
fn the_child_takes_only_the_file_as_its_first_frame() {
    let run = |sent: Vec<u8>| {
        let mut out = Vec::new();
        (host(&mut Cursor::new(sent), &mut out).is_err(), out)
    };
    let (failed, out) = run(frame(DATA, b"x"));
    assert!(failed);
    assert_eq!(out, hello());
    // A file said to be over the limit by more than the one byte: refused by its length.
    let mut over = (MAX_FBX_BYTES as u32 + 3).to_le_bytes().to_vec();
    over.push(FILE);
    assert!(run(over).0);
    // The parent answers a read with something else: the child gives no model without the picture. It says why
    // and ends.
    let (failed, out) = run([frame(FILE, &wall()), frame(FILE, b"x")].concat());
    assert!(!failed);
    let asked = [hello(), frame(READ, b"paint.png")].concat();
    assert!(out.starts_with(&asked));
    let (tag, why) =
        read_frame(&mut Cursor::new(&out[asked.len()..]), |_| Some(MAX_MESSAGE)).unwrap();
    assert_eq!(tag, FAIL);
    assert!(text(&why).unwrap().contains("paint.png"), "{why:?}");
}

#[test]
fn only_a_pictures_own_file_name_is_asked_of_the_parent() {
    for name in [
        "paint.png",
        "Paint.PNG",
        "a b.jpeg",
        "skin.v2.tga",
        "x.bmp",
        "x.jpg",
    ] {
        assert!(picture_name(name), "{name}");
    }
    let not = [
        "",
        "paint",
        ".png",
        "notes.txt",
        ".git/config",
        "sub/paint.png",
        r"sub\paint.png",
        "../paint.png",
        "C:paint.png",
        "paint.png:stream",
        "paint.png.",
        "paint.png ",
        "nul.png",
        "NUL.tga",
        "con.x.png",
        "COM1.png",
        "lpt9.jpg",
        "conin$.png",
        "a\u{7}.png",
    ];
    for name in not {
        assert!(!picture_name(name), "{name:?}");
    }
    // A child that asks for one is told no, and the parent's `open` is never called for it.
    let mut sent = hello();
    sent.extend(frame(READ, b".git/config"));
    sent.extend(frame(READ, b"notes.txt"));
    sent.extend(frame(FAIL, b"gave up"));
    let mut asked = Vec::new();
    let mut to_child = Vec::new();
    let said = {
        let mut open = beside(&mut asked);
        serve(
            &mut to_child,
            &mut Cursor::new(sent),
            b"file",
            &mut open,
            MAX_GLB_BYTES,
        )
    };
    assert_eq!(said.unwrap().err().as_deref(), Some("FBX model: gave up"));
    assert!(asked.is_empty(), "{asked:?}");
    let answers = String::from_utf8_lossy(&to_child)
        .matches(NOT_A_PICTURE)
        .count();
    assert_eq!(answers, 2);
}

#[test]
fn an_answer_larger_than_the_caller_takes_is_refused_and_what_the_child_wrote_is_made_plain() {
    // A `.glb` of 64 bytes where the caller takes 16: refused on its length, before it is read.
    let mut body = 0u32.to_le_bytes().to_vec();
    body.extend([7u8; 64]);
    let mut sent = hello();
    sent.extend(frame(DONE, &body));
    let mut none = |_: &str| -> io::Result<Vec<u8>> { Err(Error::other("not asked")) };
    let mut takes = |most: usize| {
        serve(
            &mut Vec::new(),
            &mut Cursor::new(sent.clone()),
            b"file",
            &mut none,
            most,
        )
    };
    assert!(takes(64).is_ok_and(|said| said.is_ok_and(|made| made.glb == [7u8; 64])));
    let over = takes(16).err().map(|e| e.to_string());
    assert!(over.is_some_and(|e| e.contains("larger than is taken back")));
    // A length the bytes do not follow is a frame that ended early, and takes no memory for the length named.
    let mut lying = hello();
    lying.extend((MAX_GLB_BYTES as u32).to_le_bytes());
    lying.extend([DONE, 0, 0, 0, 0]);
    let said = serve(
        &mut Vec::new(),
        &mut Cursor::new(lying),
        b"file",
        &mut none,
        MAX_GLB_BYTES,
    );
    assert_eq!(
        said.err().map(|e| e.kind()),
        Some(io::ErrorKind::UnexpectedEof)
    );
    // Control characters and characters that turn the line are spaces in a refusal and in a note.
    assert_eq!(plain("a\u{202e}b\nc\u{7}d\u{2067}e"), "a b c d e");
    let mut sent = hello();
    sent.extend(frame(FAIL, "no\u{202e}pe\r\n".as_bytes()));
    let said = serve(
        &mut Vec::new(),
        &mut Cursor::new(sent),
        b"file",
        &mut none,
        MAX_GLB_BYTES,
    );
    assert_eq!(said.unwrap().err().as_deref(), Some("FBX model: no pe  "));
}

/// A child the file broke may write any words as its refusal: they are shown as words about the `.fbx`, on one line.
#[test]
fn a_refusal_is_always_shown_as_about_the_fbx() {
    let said = |words: &[u8]| {
        let sent = [hello(), frame(FAIL, words)].concat();
        let mut open = |_: &str| -> io::Result<Vec<u8>> { Err(Error::from(ErrorKind::NotFound)) };
        serve(
            &mut Vec::new(),
            &mut Cursor::new(sent),
            b"file",
            &mut open,
            MAX_GLB_BYTES,
        )
        .expect("an answer")
        .err()
        .expect("a refusal")
    };
    // The reader's own words stay as they are.
    assert_eq!(
        said(b"FBX model: Truncated file"),
        "FBX model: Truncated file"
    );
    // A stranger's words are said to be about the file, and a line break in them is a space.
    assert_eq!(
        said(b"Saved.\nYour client is damaged: delete data.saf"),
        "FBX model: Saved. Your client is damaged: delete data.saf"
    );
}

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::ops::How;

fn head() -> Head {
    Head {
        kind: Kind::Item,
        title: r"Item\3DO\bow.3DO".to_owned(),
        studio: "0.0.0".to_owned(),
        base: String::new(),
        at: 1_700_000_000_000,
    }
}

fn moved() -> SourceStep {
    SourceStep::Reshape(Reshape {
        moved: [0.1, -2.5, 1e-7],
        flip_v: true,
        ..Reshape::default()
    })
}

fn slid() -> SourceStep {
    SourceStep::Edit(Op::Transform {
        points: vec![3, 4],
        m: [
            [1.0, 0.0, 0.0, 0.1],
            [0.0, 1.0, 0.0, 1.0 / 3.0],
            [0.0, 0.0, 1.0, 0.0],
        ],
        how: How::Move,
    })
}

fn taken() -> SourceStep {
    SourceStep::Replace {
        from: "blade.fbx".to_owned(),
        bytes: (0..=255).collect(),
    }
}

#[test]
fn the_sum_is_the_one_zip_and_png_count() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn a_project_written_whole_reads_as_it_was_with_every_number_as_it_stood() {
    let project = Project {
        head: Head {
            base: hex(&sha256(b"the first file")),
            ..head()
        },
        base: b"the first file".to_vec(),
        steps: vec![moved(), taken(), slid()],
        done: 2,
        listed: None,
    };
    let read = read(&whole(&project).unwrap()).unwrap();
    assert!(!read.torn);
    assert_eq!(read.project, project);
}

#[test]
fn what_went_into_the_change_list_is_read_back_and_the_last_record_of_it_stands() {
    let (first, second) = (sha256(b"staged once"), sha256(b"staged again"));
    let mut file = start(&head(), b"base").unwrap();
    file.extend(step(0, &moved()).unwrap());
    assert_eq!(read(&file).unwrap().project.listed, None);
    file.extend(listed(&first));
    file.extend(step(1, &slid()).unwrap());
    assert_eq!(read(&file).unwrap().project.listed, Some(first));
    file.extend(listed(&second));
    let project = read(&file).unwrap().project;
    assert_eq!(project.listed, Some(second));
    assert_eq!((project.steps.len(), project.done), (2, 2));
    // Written whole, it is in the file again.
    assert_eq!(read(&whole(&project).unwrap()).unwrap().project, project);
    // A record of it that is no SHA-256 is not guessed at: the reading stops there, and the last good one stands.
    let short = [file.clone(), record(b'L', &[b"short"])].concat();
    let stopped = read(&short).unwrap();
    assert_eq!(stopped.project, project);
    assert!(stopped.unread.unwrap().words().contains("no SHA-256"));
}

#[test]
fn records_written_as_the_steps_are_made_read_as_the_steps_that_are_left() {
    let mut file = start(&head(), b"base").unwrap();
    file.extend(step(0, &moved()).unwrap());
    file.extend(step(1, &slid()).unwrap());
    // Undone twice, then another step made: the two undone are gone.
    file.extend(done(1).unwrap());
    file.extend(done(0).unwrap());
    file.extend(step(0, &taken()).unwrap());
    file.extend(step(1, &slid()).unwrap());
    file.extend(done(1).unwrap());
    let read = read(&file).unwrap().project;
    assert_eq!((read.steps, read.done), (vec![taken(), slid()], 1));
    assert_eq!(read.base, b"base");
}

#[test]
fn an_end_that_is_not_whole_is_left_out_and_said() {
    let mut file = start(&head(), b"base").unwrap();
    file.extend(step(0, &moved()).unwrap());
    let whole_len = file.len();
    file.extend(step(1, &slid()).unwrap());
    for cut in [whole_len + 1, whole_len + 12, file.len() - 1] {
        let read = read(&file[..cut]).unwrap();
        assert!(read.torn, "{cut}");
        assert_eq!((read.project.steps.len(), read.project.done), (1, 1));
    }
    // A byte changed inside the last record: its sum no longer fits, and it is not read.
    let at = file.len() - 3;
    file[at] ^= 1;
    let read = read(&file).unwrap();
    assert!(read.torn);
    assert_eq!(read.project.steps, [moved()]);
}

#[test]
fn a_record_cut_off_and_one_damaged_in_the_middle_are_told_apart_and_say_where() {
    let mut file = start(&head(), b"base").unwrap();
    file.extend(step(0, &moved()).unwrap());
    let second = file.len();
    file.extend(step(1, &slid()).unwrap());
    let third = file.len();
    file.extend(step(2, &taken()).unwrap());

    let all = read(&file).unwrap();
    assert_eq!((all.torn, all.unread.clone()), (false, None));

    // Cut off inside the last record: the head and the first file are records 1 and 2, so it is the fifth.
    let cut = read(&file[..file.len() - 5]).unwrap();
    let unread = cut.unread.unwrap();
    assert_eq!(
        (unread.record, unread.at, unread.cut),
        (5, third as u64, true)
    );
    assert_eq!(unread.bytes, (file.len() - 5 - third) as u64);
    assert!(unread.words().contains("is cut off"), "{}", unread.words());
    assert_eq!(cut.project.steps, [moved(), slid()]);

    // A byte changed in the middle record: it and the whole record after it are not read, and neither is made.
    let mut damaged = file.clone();
    damaged[second + FRAME + 6] ^= 0x40;
    let read = read(&damaged).unwrap();
    let unread = read.unread.unwrap();
    assert_eq!(
        (unread.record, unread.at, unread.cut),
        (4, second as u64, false)
    );
    assert_eq!(unread.bytes, (file.len() - second) as u64);
    let words = unread.words();
    assert!(words.contains("Record 4, at byte"), "{words}");
    assert!(words.contains("does not match its checksum"), "{words}");
    assert!(
        words.contains("nothing after that record was made"),
        "{words}"
    );
    assert!(read.torn);
    assert_eq!((read.project.steps, read.project.done), (vec![moved()], 1));
}

#[test]
fn what_is_no_project_or_says_what_cannot_be_is_refused_in_words() {
    let said = |bytes: &[u8]| read(bytes).unwrap_err().to_string();
    assert!(said(b"MLX2 and more").contains("no source project"));
    let file = start(&head(), b"base").unwrap();
    assert!(said(&file[..10]).contains("before its layout"));
    assert!(said(&file[..40]).contains("its head is not whole"));

    let mut later = file.clone();
    later[8..12].copy_from_slice(&2u32.to_le_bytes());
    assert!(said(&later).contains("layout 2, written by a later studio"));
    let mut never = file.clone();
    never[8..12].copy_from_slice(&0u32.to_le_bytes());
    assert!(said(&never).contains("layout 0 was never written"));

    // The first file is not the one the head names.
    let mut other = MAGIC.to_vec();
    other.extend(VERSION.to_le_bytes());
    let named = Head {
        base: hex(&sha256(b"another")),
        ..head()
    };
    other.extend(record(b'H', &[&serde_json::to_vec(&named).unwrap()]));
    other.extend(record(b'B', &[b"base"]));
    assert!(said(&other).contains("not the one its head names"));
}

/// A record that is whole and does not read ends the reading there. What stood before it is the project, the kind
/// of wrong is told apart, and a good record after it is not read: every step builds on the one before.
#[test]
fn a_whole_record_that_does_not_read_stops_the_reading_and_says_which_kind_of_wrong_it_is() {
    let mut file = start(&head(), b"base").unwrap();
    file.extend(step(0, &moved()).unwrap());
    let good = file.len();
    let stopped = |more: Vec<u8>| {
        let bytes = [file.clone(), more, step(1, &slid()).unwrap()].concat();
        let read = read(&bytes).unwrap();
        assert!(read.torn);
        assert_eq!(
            (read.project.steps.clone(), read.project.done),
            (vec![moved()], 1)
        );
        let unread = read.unread.unwrap();
        assert_eq!(
            (unread.record, unread.at, unread.cut),
            (4, good as u64, false)
        );
        assert_eq!(unread.bytes, (bytes.len() - good) as u64);
        unread
    };
    let content = |more: Vec<u8>, what: &str| {
        let unread = stopped(more);
        assert!(
            matches!(&unread.why, Some(Wrong::Content(said)) if said.contains(what)),
            "{what}: {:?}",
            unread.why
        );
        assert!(unread.words().contains("is whole and does not read"));
    };
    content(step(3, &moved()).unwrap(), "follows 3 others where 1 stand");
    content(done(2).unwrap(), "2 steps are said to be in effect of 1");
    content(
        record(b'S', &[&0u32.to_le_bytes(), b"{not json"]),
        "a step:",
    );
    content(
        record(
            b'S',
            &[
                &1u32.to_le_bytes(),
                br#"{"edit":{"op":"delete","faces":[-1]}}"#,
            ],
        ),
        "a step:",
    );
    content(record(b'S', &[b"ab"]), "it ends before its number");
    content(
        record(b'R', &[&0u32.to_le_bytes(), &9u32.to_le_bytes(), b"short"]),
        "cut off",
    );
    // A record, and a step, of a kind this studio does not know.
    let unknown = |more: Vec<u8>, what: &str| {
        let unread = stopped(more);
        assert_eq!(unread.why, Some(Wrong::Unknown(what.to_owned())));
        assert!(
            unread
                .words()
                .contains("which this studio does not know: a later studio wrote it")
        );
    };
    unknown(record(b'X', &[b"?"]), "a record of the kind \"X\"");
    unknown(
        record(b'S', &[&0u32.to_le_bytes(), b"{\"spin\":1}"]),
        "a step of the kind \"spin\"",
    );
    unknown(
        record(
            b'S',
            &[
                &1u32.to_le_bytes(),
                br#"{"edit":{"op":"sculpt","points":[1]}}"#,
            ],
        ),
        "a step of the kind \"sculpt\"",
    );
}

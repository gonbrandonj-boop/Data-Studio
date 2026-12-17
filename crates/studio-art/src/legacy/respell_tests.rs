//! The other form of a clip, an effect and a `.Seff`, on the synthetic files of their readers' tests.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::ani::{self, tests::clip as plain_clip};
use super::super::effect::tests::{eft_file, seff_file};
use super::super::effect::{eft as read_eft, seff as read_seff};
use super::{Respelled, clip, eft, seff};
use crate::model::anim::sample_frame;

fn words(r: crate::error::Result<Respelled>) -> String {
    r.unwrap_err().to_string()
}

/// [`plain_clip`] with its root's second key at frame `at` instead of 20.
fn keyed(at: u32) -> Vec<u8> {
    let mut c = plain_clip();
    // The header, the root's parent, matrix and rotation count, its position count, the first key.
    let key = 10 + 4 + 64 + 4 + 4 + 16;
    assert_eq!(c[key..key + 4], 20u32.to_le_bytes());
    c[key..key + 4].copy_from_slice(&at.to_le_bytes());
    c
}

#[test]
fn a_clip_gets_and_loses_its_signature_and_keeps_every_other_byte() {
    let mut file = keyed(20);
    file.extend(b"after");
    let v2 = clip(&file, true).unwrap();
    assert_eq!(
        (&v2.bytes[..6], &v2.bytes[6..]),
        (&b"ANI_V2"[..], &file[..])
    );
    assert!(v2.lost.is_empty() && v2.filled.is_empty() && v2.notes.is_empty());
    assert_eq!(ani::read(&v2.bytes).unwrap().key_offset, 1);
    assert_eq!(clip(&v2.bytes, false).unwrap().bytes, file);
    assert!(words(clip(&file, false)).contains("already"));
    assert!(words(clip(&v2.bytes, true)).contains("ANI_V2 already"));
}

#[test]
fn only_a_clip_with_keys_one_frame_apart_moves_otherwise_and_the_note_says_so() {
    let x = |bytes: &[u8], frame: f32| {
        sample_frame(&ani::read(bytes).unwrap(), frame).joints[0].global[12]
    };
    for (apart, moves) in [(1, true), (2, false), (3, false), (20, false)] {
        let file = keyed(apart);
        let v2 = clip(&file, true).unwrap();
        let differ = (0..=80).any(|f| {
            let f = f as f32 / 4.0;
            x(&file, f) != x(&v2.bytes, f)
        });
        assert_eq!(differ, moves, "{apart} frames apart");
        assert_eq!(v2.notes.len(), usize::from(moves), "{apart}");
        assert_eq!(clip(&v2.bytes, false).unwrap().notes, v2.notes);
    }
    assert!(clip(&keyed(1), true).unwrap().notes[0].starts_with("1 of 2 bones have keys"));
}

#[test]
fn a_clip_whose_first_bytes_spell_a_signature_is_not_made() {
    // Behind its signature the first frame and half the last one are "ANI_V2" again.
    let mut twice = b"ANI_V2".to_vec();
    twice.extend(plain_clip());
    twice[6..12].copy_from_slice(b"ANI_V2");
    twice[12..14].copy_from_slice(&[0, 0]);
    let said = words(clip(&twice, false));
    assert!(said.contains("nothing was made"), "{said}");
    let mut v8 = plain_clip();
    v8.splice(0..0, *b"ANI_V8");
    assert!(words(clip(&v8, true)).starts_with("ANI_V8: "));
}

#[test]
fn eft_and_ef2_differ_in_their_name_alone() {
    let file = eft_file(b"EFT", None);
    let two = eft(&file, "EF2").unwrap();
    assert_eq!(two.bytes, eft_file(b"EF2", None));
    assert!(two.lost.is_empty() && two.filled.is_empty());
    assert!(two.notes[0].contains("reads EFT and EF2 alike"));
    assert_eq!(eft(&two.bytes, "EFT").unwrap().bytes, file);
    assert!(words(eft(&file, "EFT")).contains("EFT already"));
    assert!(words(eft(&file, "EF4")).contains("EFT, EF2 or EF3"));
}

#[test]
fn ef3_gives_each_record_two_words_of_0_and_names_the_words_it_loses() {
    for old in ["EFT", "EF2"] {
        let file = eft_file(old.as_bytes().try_into().unwrap(), None);
        let three = eft(&file, "EF3").unwrap();
        assert_eq!(three.bytes, eft_file(b"EF3", Some([0, 0])), "{old}");
        assert_eq!(three.filled, ["Both EF3 words, as 0: 1 record"]);
        assert!(three.lost.is_empty() && three.notes.is_empty());
        let back = eft(&three.bytes, old).unwrap();
        assert_eq!(back.bytes, file);
        assert!(back.lost.is_empty() && back.filled.is_empty());
    }
    let both = eft(&eft_file(b"EF3", Some([7, 1])), "EFT").unwrap();
    assert_eq!(both.bytes, eft_file(b"EFT", None));
    assert_eq!(
        both.lost,
        [
            "First EF3 word (a mesh hides what is behind it): 1 record (0)",
            "Second EF3 word (1: drawn on the ground): 1 record (0)"
        ]
    );
    let ground = eft(&eft_file(b"EF3", Some([0, 1])), "EF2").unwrap();
    assert_eq!(ground.lost.len(), 1);
    assert!(ground.lost[0].starts_with("Second"));
    assert_eq!(read_eft(&ground.bytes).unwrap().signature, b"EF2");
}

/// [`seff_file`] with only its first record, and bytes after it, which the client does not read.
fn one_seff(format: u32) -> Vec<u8> {
    let mut file = seff_file(format);
    file[16..20].copy_from_slice(&1i32.to_le_bytes());
    let body = (file.len() - 20 - 4) / 2;
    file.truncate(20 + body);
    file.extend(b"after");
    file
}

#[test]
fn a_seff_gets_and_loses_each_emitters_last_word() {
    let (five, seven) = (one_seff(5), one_seff(7));
    let down = seff(&seven, 5).unwrap();
    assert_eq!(down.bytes, five);
    assert_eq!(
        down.lost,
        ["Last word (the client does not use it): 1 emitter (0:0)"]
    );
    assert!(down.filled.is_empty());
    let up = seff(&five, 7).unwrap();
    assert_eq!(up.filled, ["Last word, as 0: 1 emitter"]);
    assert!(up.lost.is_empty());
    let made = &read_seff(&up.bytes).unwrap().groups[0].emitters[0];
    assert_eq!((made.stretch, made.lift, made.trailing), (0.125, 4.0, 0));
    let back = seff(&up.bytes, 5).unwrap();
    assert!(back.lost.is_empty());
    assert_eq!(back.bytes, five);
}

#[test]
fn a_seff_with_a_skipped_record_or_another_format_is_refused() {
    // Its second record's id is not its slot, so the client reads on in that record's body.
    for (format, to) in [(5, 7), (7, 5)] {
        assert!(words(seff(&seff_file(format), to)).contains("skips it unread"));
        // The same after the last record read: the file counts one more than it gives.
        let mut more = one_seff(format);
        more[16..20].copy_from_slice(&2i32.to_le_bytes());
        more.truncate(more.len() - 5);
        more.extend(std::iter::repeat_n(0xFF, 999 * 4));
        assert_eq!(read_seff(&more).unwrap().groups.len(), 1);
        assert!(words(seff(&more, to)).contains("skips it unread"));
    }
    assert!(words(seff(&one_seff(3), 7)).contains("is format 3"));
    assert!(words(seff(&one_seff(5), 5)).contains("format 5 already"));
    assert!(words(seff(&one_seff(5), 6)).contains("format 5 or 7"));
}

#[test]
fn cut_and_changed_files_give_an_error_or_a_file_the_client_reads() {
    type Change = fn(&[u8]) -> crate::error::Result<Respelled>;
    let files: [(Vec<u8>, &[Change]); 3] = [
        (keyed(1), &[|b| clip(b, true), |b| clip(b, false)]),
        (
            eft_file(b"EF3", Some([7, 1])),
            &[|b| eft(b, "EFT"), |b| eft(b, "EF2"), |b| eft(b, "EF3")],
        ),
        (one_seff(7), &[|b| seff(b, 5), |b| seff(b, 7)]),
    ];
    let (mut made, mut refused) = (0, 0);
    for (file, changes) in &files {
        let cut = (0..file.len()).map(|n| file[..n].to_vec());
        let changed = (0..file.len()).flat_map(|at| {
            [0x00, 0x7F, 0x80, 0xFF].map(|byte| {
                let mut b = file.clone();
                b[at] = byte;
                b
            })
        });
        for bytes in cut.chain(changed) {
            for change in *changes {
                match change(&bytes) {
                    Ok(r) => {
                        made += 1;
                        assert!(r.bytes.len() <= bytes.len() + 8);
                    }
                    Err(_) => refused += 1,
                }
            }
        }
    }
    assert!(made > 0 && refused > 0, "{made} made, {refused} refused");
}

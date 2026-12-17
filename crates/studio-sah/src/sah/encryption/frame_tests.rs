//! A cipher layer's recipe in every mode, cipher and padding, its framing (chunks, nonce rules, additional data, size
//! fields, tags) and its negatives: what is written reads back, a wrong key or a changed byte does not.

use studio_crypt::block::{BlockSpec, CipherId, key_lengths};
use studio_crypt::mode::Counter;
use studio_crypt::pad::Padding;
use studio_crypt::stream::Rounds;
use zeroize::Zeroizing;

use super::doc::RecipeDoc;
use super::recipe::{
    Aad, Chunk, Int, Iv, Kdf, Mode, NonceOp, NonceRule, Pos, Range, Recipe, SizeCounts, SizeField,
    SizeTable, Step, StreamSpec, Tags, Xts,
};

fn plain(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 31 % 251) as u8 | 1).collect()
}

/// `r` with its IV at the start (when it takes one) and its tag at the end (when it has one).
fn framed(mut r: Recipe) -> Recipe {
    let iv = r.iv_len();
    if iv > 0 && r.chunk.is_none_or(|c| c.nonce != Step::Stored) {
        r.iv = Iv::At { pos: Pos::start(0) };
        r.header = iv;
    }
    if r.aead() && r.chunk.is_none() {
        r.tag = Some(Pos::end(r.tag_len()));
        r.trailer = r.tag_len();
    }
    r
}

fn seal(r: &Recipe, key: &[u8], data: &[u8]) -> Vec<u8> {
    let key = key.to_vec();
    r.encrypt(
        &vec![0xA5; r.header],
        &vec![0x5A; r.trailer],
        &|_| Some((Zeroizing::new(key.clone()), None)),
        data,
    )
    .unwrap_or_else(|e| panic!("{e}: {}", r.words(key.len() * 8)))
}

/// Sealed and opened again: the same bytes.
fn round_trip(r: &Recipe, key: &[u8], data: &[u8]) -> Vec<u8> {
    r.check()
        .unwrap_or_else(|e| panic!("{e}: {}", r.words(key.len() * 8)));
    let file = seal(r, key, data);
    let back = r
        .decrypt(&file, key, None)
        .unwrap_or_else(|| panic!("{}", r.words(key.len() * 8)));
    assert_eq!(&back[..], data, "{}", r.words(key.len() * 8));
    file
}

fn key_for(r: &Recipe) -> Vec<u8> {
    let n = match (r.mode, &r.stream) {
        (_, Some(StreamSpec::Rc4 { .. })) => 16,
        (_, Some(_)) => 32,
        (Mode::Xts | Mode::Siv, _) => 2 * *key_lengths(&r.cipher).last().unwrap_or(&16),
        (Mode::GcmSiv, _) => 32,
        _ => *key_lengths(&r.cipher)
            .iter()
            .rfind(|&&n| n <= 32)
            .unwrap_or(&16),
    };
    (0..n as u8)
        .map(|i| i.wrapping_mul(7).wrapping_add(3))
        .collect()
}

const MODES_128: [Mode; 16] = [
    Mode::Ecb,
    Mode::Cbc,
    Mode::CbcCs1,
    Mode::CbcCs2,
    Mode::CbcCs3,
    Mode::Pcbc,
    Mode::Cfb,
    Mode::Ofb,
    Mode::Ctr,
    Mode::Ige,
    Mode::Xts,
    Mode::Gcm,
    Mode::Ccm,
    Mode::Eax,
    Mode::Ocb,
    Mode::Siv,
];

/// Every mode for a few 128-bit ciphers, the 64-bit block modes for a few 64-bit ones, each padding of the padded.
#[test]
fn every_mode_cipher_and_padding_round_trips() {
    let ciphers128 = [
        CipherId::Aes,
        CipherId::Camellia,
        CipherId::Twofish,
        CipherId::Sm4,
    ];
    let ciphers64 = [
        CipherId::Des,
        CipherId::TripleDes,
        CipherId::Blowfish,
        CipherId::Rc2,
    ];
    let paddings = [
        Padding::Pkcs7,
        Padding::AnsiX923,
        Padding::Iso10126,
        Padding::Iso7816,
        Padding::Zero,
    ];
    let mut n = 0;
    let modes = MODES_128.iter().copied().chain([Mode::GcmSiv]);
    for (cipher, mode) in ciphers128
        .iter()
        .flat_map(|&c| modes.clone().map(move |m| (c, m)))
        .chain(ciphers64.iter().flat_map(|&c| {
            [
                Mode::Ecb,
                Mode::Cbc,
                Mode::CbcCs3,
                Mode::Pcbc,
                Mode::Cfb,
                Mode::Ofb,
                Mode::Ctr,
                Mode::Ige,
            ]
            .into_iter()
            .map(move |m| (c, m))
        }))
    {
        if mode == Mode::GcmSiv && cipher != CipherId::Aes {
            continue;
        }
        let base = Recipe {
            mode,
            cipher: BlockSpec::new(cipher),
            ..Recipe::default()
        };
        let pads: Vec<Option<Padding>> = match mode.whole_blocks() {
            true => paddings.iter().copied().map(Some).collect(),
            false => vec![None],
        };
        for padding in pads {
            let r = framed(Recipe {
                padding,
                ..base.clone()
            });
            let key = key_for(&r);
            for len in [17, 100, 1000] {
                round_trip(&r, &key, &plain(len));
                n += 1;
            }
        }
        // No padding: whole blocks only.
        if mode.whole_blocks() {
            let r = framed(Recipe {
                padding: Some(Padding::None),
                ..base.clone()
            });
            let bs = r.bs();
            round_trip(&r, &key_for(&r), &plain(bs * 5));
        }
    }
    assert!(n > 300, "{n}");
}

#[test]
fn every_stream_cipher_round_trips() {
    let streams = [
        StreamSpec::Rc4 { drop: 768 },
        StreamSpec::ChaCha {
            rounds: Rounds::R20,
            counter: 1,
        },
        StreamSpec::ChaChaDjb {
            rounds: Rounds::R8,
            counter: 0,
        },
        StreamSpec::XChaCha20 { counter: 0 },
        StreamSpec::Salsa {
            rounds: Rounds::R20,
            counter: 0,
        },
        StreamSpec::XSalsa20 { counter: 0 },
        StreamSpec::ChaCha20Poly1305,
        StreamSpec::XChaCha20Poly1305,
    ];
    for s in streams {
        let r = framed(Recipe {
            mode: Mode::Stream,
            stream: Some(s.clone()),
            ..Recipe::default()
        });
        let key = key_for(&r);
        let file = round_trip(&r, &key, &plain(999));
        if s.aead().is_some() {
            let mut bad = file.clone();
            bad[r.header + 3] ^= 1;
            assert!(r.decrypt(&bad, &key, None).is_none(), "{s:?} tampered");
            let mut other = key.clone();
            other[0] ^= 1;
            assert!(r.decrypt(&file, &other, None).is_none(), "{s:?} wrong key");
        }
    }
    // Salsa20 takes a 16-byte key too.
    let r = framed(Recipe {
        mode: Mode::Stream,
        stream: Some(StreamSpec::Salsa {
            rounds: Rounds::R12,
            counter: 0,
        }),
        kdf: Kdf::Sha256 { len: 16 },
        ..Recipe::default()
    });
    r.check().unwrap();
    round_trip(&r, &[1; 16], &plain(70));
}

/// A wrong key is refused by every tagged mode, and by every padding that can tell (a zero IV: deterministic).
#[test]
fn a_wrong_key_is_refused_by_every_tagged_and_padded_mode() {
    for mode in MODES_128.iter().copied().chain([Mode::GcmSiv]) {
        let padded = mode.whole_blocks();
        if !(mode.aead() || padded) {
            continue;
        }
        let r = framed(Recipe {
            mode,
            padding: padded.then_some(Padding::Pkcs7),
            ..Recipe::default()
        });
        let r = Recipe {
            iv: if r.iv_len() > 0 { Iv::Zero } else { r.iv },
            header: if matches!(r.iv, Iv::At { .. }) {
                0
            } else {
                r.header
            },
            ..r
        };
        let key = key_for(&r);
        let file = round_trip(&r, &key, &plain(64 + 5));
        for flip in [0usize, 7, 31] {
            let mut other = key.clone();
            other[flip % key.len()] ^= 0x40;
            assert!(r.decrypt(&file, &other, None).is_none(), "{mode:?} {flip}");
        }
    }
}

/// A tag is sliced exactly as long as said, for each length a mode takes.
#[test]
fn tags_of_every_length_round_trip_and_are_checked() {
    for (mode, lens) in [
        (Mode::Gcm, (4..=16).collect::<Vec<_>>()),
        (Mode::Ccm, vec![4, 6, 8, 10, 12, 14, 16]),
        (Mode::Eax, (4..=16).collect()),
        (Mode::Ocb, (4..=16).collect()),
    ] {
        for tl in lens {
            let r = framed(Recipe {
                mode,
                tag_len: Some(tl),
                ..Recipe::default()
            });
            assert_eq!(r.trailer, tl);
            let key = key_for(&r);
            let file = round_trip(&r, &key, &plain(50));
            let mut bad = file.clone();
            let last = bad.len() - 1;
            bad[last] ^= 1;
            assert!(r.decrypt(&bad, &key, None).is_none(), "{mode:?} {tl}");
            // A longer tag than written takes bytes that are not the tag.
            if tl < 16 && mode != Mode::Ccm {
                let long = Recipe {
                    tag_len: Some(tl + 1),
                    trailer: tl + 1,
                    tag: Some(Pos::end(tl + 1)),
                    ..r.clone()
                };
                assert!(long.decrypt(&file, &key, None).is_none(), "{mode:?} {tl}");
            }
        }
    }
    assert!(
        framed(Recipe {
            mode: Mode::Ccm,
            tag_len: Some(5),
            ..Recipe::default()
        })
        .check()
        .is_err()
    );
    assert!(
        framed(Recipe {
            mode: Mode::Gcm,
            tag_len: Some(3),
            ..Recipe::default()
        })
        .check()
        .is_err()
    );
    assert!(
        framed(Recipe {
            mode: Mode::Cbc,
            tag_len: Some(8),
            ..Recipe::default()
        })
        .check()
        .is_err()
    );
}

#[test]
fn ctr_counters_cfb_segments_nonce_lengths_and_xts_sectors_round_trip() {
    let key = [9u8; 16];
    for (counter, nonce_len) in [
        (
            Counter {
                offset: 12,
                width: 4,
                big_endian: true,
            },
            Some(12),
        ),
        (
            Counter {
                offset: 0,
                width: 8,
                big_endian: false,
            },
            None,
        ),
    ] {
        let r = framed(Recipe {
            mode: Mode::Ctr,
            counter: Some(counter),
            nonce_len,
            ..Recipe::default()
        });
        round_trip(&r, &key, &plain(300));
    }
    for segment in [1, 8, 16] {
        round_trip(
            &framed(Recipe {
                mode: Mode::Cfb,
                segment: Some(segment),
                ..Recipe::default()
            }),
            &key,
            &plain(77),
        );
    }
    for (mode, n) in [
        (Mode::Gcm, 8),
        (Mode::Gcm, 16),
        (Mode::Ccm, 7),
        (Mode::Ccm, 13),
        (Mode::Eax, 24),
        (Mode::Ocb, 15),
        (Mode::Siv, 12),
    ] {
        let r = framed(Recipe {
            mode,
            nonce_len: Some(n),
            ..Recipe::default()
        });
        round_trip(&r, &key_for(&r), &plain(40));
    }
    let r = Recipe {
        mode: Mode::Xts,
        xts: Some(Xts {
            sector: 512,
            first: 7,
        }),
        ..Recipe::default()
    };
    round_trip(&r, &[5; 32], &plain(512 * 3 + 100));
    assert!(
        Recipe {
            mode: Mode::Cbc,
            xts: Some(Xts {
                sector: 512,
                first: 0
            }),
            ..Recipe::default()
        }
        .check()
        .is_err()
    );
    assert!(
        framed(Recipe {
            mode: Mode::Cfb,
            segment: Some(17),
            ..Recipe::default()
        })
        .check()
        .is_err()
    );
}

fn gcm_chunks(chunk: Chunk) -> Recipe {
    Recipe {
        mode: Mode::Gcm,
        // Room for a size table of up to 20 chunks after the nonce.
        header: 16 + 2 + 4 * 20,
        iv: if chunk.nonce == Step::Stored {
            Iv::Zero
        } else {
            Iv::At { pos: Pos::start(4) }
        },
        chunk: Some(chunk),
        ..Recipe::default()
    }
}

/// Chunks in every layout: their size counting the tag or not, a table of sizes, a length before each, any nonce rule,
/// tags after each, after each nonce or at the end.
#[test]
fn every_chunk_layout_round_trips() {
    let key = [4u8; 32];
    let base = Chunk::new(100, Step::XorBe);
    let rule = |op, big_endian, at, width| NonceRule {
        op,
        big_endian,
        at,
        width,
    };
    let layouts = [
        base,
        // The tag before each chunk's data, no nonce of its own.
        Chunk {
            tags: Tags::AfterNonce,
            ..base
        },
        Chunk {
            tags: Tags::End,
            ..base
        },
        Chunk {
            counts_tag: true,
            size: 116,
            ..base
        },
        Chunk {
            first: 5,
            nonce: Step::XorLe,
            ..base
        },
        Chunk {
            nonce: Step::AddBe,
            ..base
        },
        Chunk {
            nonce: Step::Stored,
            ..base
        },
        Chunk {
            nonce: Step::Stored,
            tags: Tags::AfterNonce,
            ..base
        },
        Chunk {
            nonce: Step::Stored,
            tags: Tags::End,
            ..base
        },
        Chunk {
            rule: Some(rule(NonceOp::Add, false, 0, 4)),
            ..base
        },
        Chunk {
            rule: Some(rule(NonceOp::Xor, true, 8, 4)),
            ..base
        },
        Chunk {
            table: Some(SizeTable {
                pos: Pos::start(16),
                count: Int::le(2),
                entry: Int::le(4),
            }),
            ..Chunk::new(100, Step::XorBe)
        },
        Chunk {
            prefix: Some(Int {
                width: 4,
                big_endian: true,
            }),
            ..base
        },
    ];
    for c in layouts {
        let r = gcm_chunks(c);
        for n in [0, 1, 100, 250, 1000] {
            let file = round_trip(&r, &key, &plain(n));
            if n > 150 {
                let mut bad = file.clone();
                let mid = file.len() / 2;
                bad[mid] ^= 1;
                assert!(r.decrypt(&bad, &key, None).is_none(), "{c:?} tampered");
                assert!(
                    r.decrypt(&file[..file.len() - 1], &key, None).is_none(),
                    "{c:?} truncated"
                );
            }
        }
    }
    // CBC in chunks with a table, and CTR chunks with a length before each.
    let cbc = Recipe {
        mode: Mode::Cbc,
        header: 16 + 1 + 4 * 16,
        iv: Iv::At { pos: Pos::start(0) },
        padding: Some(Padding::Pkcs7),
        chunk: Some(Chunk {
            table: Some(SizeTable {
                pos: Pos::start(16),
                count: Int::le(1),
                entry: Int::le(4),
            }),
            ..Chunk::new(64, Step::AddBe)
        }),
        ..Recipe::default()
    };
    round_trip(&cbc, &key, &plain(500));
}

/// A table that claims more chunks than the file holds, or a length past it, is refused before anything is made.
#[test]
fn absurd_chunk_sizes_and_size_fields_are_refused() {
    let key = [4u8; 32];
    let r = gcm_chunks(Chunk {
        table: Some(SizeTable {
            pos: Pos::start(16),
            count: Int::le(4),
            entry: Int::le(4),
        }),
        ..Chunk::new(100, Step::XorBe)
    });
    let mut file = round_trip(&r, &key, &plain(300));
    file[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(r.decrypt(&file, &key, None).is_none());
    let p = gcm_chunks(Chunk {
        prefix: Some(Int::le(8)),
        ..Chunk::new(100, Step::XorBe)
    });
    let mut file = round_trip(&p, &key, &plain(300));
    let at = p.header;
    file[at..at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(p.decrypt(&file, &key, None).is_none());
    let s = framed(Recipe {
        mode: Mode::Ctr,
        header: 24,
        size: Some(SizeField::le(Pos::start(16), 8)),
        ..Recipe::default()
    });
    let s = Recipe { header: 24, ..s };
    let mut file = round_trip(&s, &key, &plain(90));
    file[16..24].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(s.decrypt(&file, &key, None).is_none());
    assert!(s.decrypt(&file[..10], &key, None).is_none());
    assert!(s.decrypt(&[], &key, None).is_none());
}

#[test]
fn size_fields_of_every_kind_round_trip_and_must_agree() {
    let key = [6u8; 16];
    for (width, big_endian, counts) in [
        (1, false, SizeCounts::Plain),
        (2, true, SizeCounts::Plain),
        (4, true, SizeCounts::Cipher),
        (8, false, SizeCounts::Rest),
        (4, false, SizeCounts::Rest),
    ] {
        let r = Recipe {
            mode: Mode::Cbc,
            header: 24,
            iv: Iv::At { pos: Pos::start(0) },
            padding: Some(Padding::Pkcs7),
            size: Some(SizeField {
                pos: Pos::start(16),
                width,
                big_endian,
                counts,
            }),
            ..Recipe::default()
        };
        let file = round_trip(&r, &key, &plain(200));
        let mut bad = file.clone();
        bad[16 + if big_endian { width - 1 } else { 0 }] ^= 1;
        assert!(r.decrypt(&bad, &key, None).is_none(), "{width} {counts:?}");
    }
    // A size that does not fit its field is refused when written.
    let r = Recipe {
        mode: Mode::Ctr,
        header: 17,
        iv: Iv::At { pos: Pos::start(0) },
        size: Some(SizeField::le(Pos::start(16), 1)),
        ..Recipe::default()
    };
    assert!(
        r.encrypt(
            &[0; 17],
            &[],
            &|_| Some((Zeroizing::new(key.to_vec()), None)),
            &plain(300)
        )
        .is_err()
    );
}

/// Additional data from ranges, with zeroed parts: the tag covers them, and the zeroed bytes may change.
#[test]
fn additional_data_ranges_are_covered_and_zeroed_ranges_are_not() {
    let key = [8u8; 16];
    let r = Recipe {
        mode: Mode::Gcm,
        header: 40,
        iv: Iv::At { pos: Pos::start(0) },
        tag: Some(Pos::start(12)),
        aad: Some(Aad {
            ranges: vec![
                Range {
                    from: Pos::start(0),
                    to: Pos::start(40),
                },
                Range {
                    from: Pos::end(4),
                    to: Pos::end(0),
                },
            ],
            zero: vec![Range {
                from: Pos::start(30),
                to: Pos::start(34),
            }],
            outer: Vec::new(),
            hex: None,
        }),
        trailer: 4,
        ..Recipe::default()
    };
    let file = round_trip(&r, &key, &plain(100));
    for (at, opens) in [
        (29, false),
        (31, true),
        (file.len() - 2, false),
        (35, false),
    ] {
        let mut changed = file.clone();
        changed[at] ^= 1;
        assert_eq!(r.decrypt(&changed, &key, None).is_some(), opens, "{at}");
    }
    let header = Recipe {
        aad_header: true,
        aad: None,
        trailer: 0,
        ..r.clone()
    };
    let file = round_trip(&header, &key, &plain(100));
    let mut changed = file.clone();
    changed[35] ^= 1;
    assert!(header.decrypt(&changed, &key, None).is_none());
}

/// Every old layout (each mode, key derivation, IV place, chunking and size field the Keys dialog saved) reads as it
/// was saved, and goes through a recipe file and back unchanged: nothing new is written for it.
#[test]
fn every_old_layout_reads_and_round_trips_through_a_recipe_file() {
    use serde_json::json;
    let modes = ["gcm", "ecb", "cbc", "ctr", "cfb", "ofb", "eax"];
    let kdfs = [
        json!({"kind": "raw"}),
        json!({"kind": "sha256", "len": 32}),
        json!({"kind": "hkdf", "salt": {"pos": {"at": 0}, "len": 16}, "info": "sah", "len": 32}),
        json!({"kind": "hkdf", "salt": null, "len": 16, "infoBy": {"at": 3, "values": {"H": "a/sah"}}}),
        json!({"kind": "pbkdf2", "salt": {"pos": {"at": 4, "fromEnd": true}, "len": 8}, "iterations": 1000, "len": 32}),
        json!({"kind": "pbkdf2", "salt": null, "iterations": 10, "len": 16, "prf": "sha1"}),
        json!({"kind": "digest", "hash": "md5", "len": 16}),
        json!({"kind": "evp", "hash": "sha256", "salt": {"pos": {"at": 8}, "len": 8}, "len": 32}),
    ];
    let ivs = [
        json!({"kind": "at", "pos": {"at": 16}}),
        json!({"kind": "at", "pos": {"at": 12, "fromEnd": true}}),
        json!({"kind": "fromKey"}),
        json!({"kind": "zero"}),
        json!({"kind": "kdfTail"}),
        json!({"kind": "keyHead"}),
        json!({"kind": "keyMd5"}),
        json!({"kind": "inputHead"}),
    ];
    let chunks = [
        json!(null),
        json!({"size": 65536, "nonce": "xorBe"}),
        json!({"size": 4096, "nonce": "stored", "tags": "afterNonce", "first": 1}),
        json!({"sizeAt": {"pos": {"at": 4}, "width": 4}, "nonce": "addBe", "tags": "end"}),
    ];
    let sizes = [
        json!(null),
        json!({"pos": {"at": 8}, "width": 8}),
        json!({"pos": {"at": 4, "fromEnd": true}, "width": 4}),
    ];
    let mut n = 0;
    for mode in modes {
        for kdf in &kdfs {
            for iv in &ivs {
                for chunk in &chunks {
                    for size in &sizes {
                        for (padded, fresh) in [(false, false), (true, true)] {
                            let mut old = json!({
                                "mode": mode, "kdf": kdf, "header": 32, "trailer": 0, "iv": iv,
                                "tag": if matches!(mode, "gcm" | "eax") && chunk.is_null() { json!({"at": 16, "fromEnd": true}) } else { json!(null) },
                                "aadHeader": mode == "gcm", "aadZeroSize": false, "padded": padded,
                                "chunk": chunk, "size": size, "freshSalt": fresh,
                            });
                            if mode == "ctr" {
                                old["nonceLen"] = json!(8);
                            }
                            let r: Recipe = serde_json::from_value(old.clone())
                                .unwrap_or_else(|e| panic!("{e}: {old}"));
                            // What it writes reads as itself and has no field an old layout lacked.
                            let again = serde_json::to_value(&r).unwrap();
                            for k in again.as_object().unwrap().keys() {
                                assert!(old.get(k).is_some(), "{k} new in {old}");
                            }
                            assert_eq!(serde_json::from_value::<Recipe>(again).unwrap(), r);
                            let doc = RecipeDoc::single(r.clone());
                            let back = RecipeDoc::from_json(doc.to_json().unwrap().as_bytes());
                            if r.check().is_ok() {
                                let back = back.unwrap_or_else(|e| panic!("{e}: {old}"));
                                let super::doc::Layer::Cipher { recipe, .. } = &back.layers[0]
                                else {
                                    panic!("not a cipher layer");
                                };
                                assert_eq!(*recipe, r);
                                n += 1;
                            } else {
                                assert!(back.is_err());
                            }
                            let parsed: RecipeDoc =
                                serde_json::from_str(&doc.to_json().unwrap()).unwrap();
                            assert_eq!(parsed, doc);
                        }
                    }
                }
            }
        }
    }
    assert!(n > 500, "{n} layouts checked");
    // An older recipe file's `aes` layer reads as a cipher layer.
    let old = br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"aes","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}},{"kind":"inflate","codec":"zlib"},{"kind":"reverse"}]}"#;
    let doc = RecipeDoc::from_json(old).unwrap();
    assert!(matches!(doc.layers[0], super::doc::Layer::Cipher { .. }));
    assert!(matches!(
        doc.layers[2],
        super::doc::Layer::Reverse { bits: false }
    ));
}

/// Hostile recipes and files never panic: random layouts over random files.
#[test]
fn random_layouts_over_random_files_never_panic() {
    let mut seed = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..3000 {
        let mode = MODES_128[(next() % 16) as usize];
        let r = Recipe {
            mode,
            header: (next() % 64) as usize,
            trailer: (next() % 32) as usize,
            iv: if next() % 2 == 0 {
                Iv::At {
                    pos: Pos::start((next() % 40) as usize),
                }
            } else {
                Iv::Zero
            },
            tag: (next() % 2 == 0).then(|| Pos::end((next() % 40) as usize)),
            tag_len: (next() % 3 == 0).then(|| (next() % 20) as usize),
            nonce_len: (next() % 4 == 0).then(|| (next() % 20) as usize),
            chunk: (next() % 3 == 0).then(|| Chunk {
                prefix: (next() % 2 == 0).then_some(Int::le(2)),
                ..Chunk::new(16 + (next() % 64) as usize, Step::XorBe)
            }),
            size: (next() % 3 == 0).then(|| {
                SizeField::le(
                    Pos::start((next() % 64) as usize),
                    [1, 2, 4, 8][(next() % 4) as usize],
                )
            }),
            ..Recipe::default()
        };
        let file: Vec<u8> = (0..(next() % 400)).map(|_| next() as u8).collect();
        let key = key_for(&r);
        let _ = r.check();
        let _ = r.decrypt(&file, &key, None);
        let _ = r.encrypt(
            file.get(..r.header).unwrap_or_default(),
            &[],
            &|_| Some((Zeroizing::new(key.clone()), None)),
            &file,
        );
    }
}

/// SIV's tag comes first by default (RFC 5297, V || C: the header's last bytes), or wherever the recipe says.
#[test]
fn siv_puts_its_tag_first_unless_told_otherwise() {
    let key = [3u8; 32];
    let first = Recipe {
        mode: Mode::Siv,
        header: 16,
        iv: Iv::Zero,
        ..Recipe::default()
    };
    first.check().unwrap();
    assert!(
        first.words(256).contains("its tag at"),
        "{}",
        first.words(256)
    );
    let file = round_trip(&first, &key, &plain(90));
    assert_eq!(file.len(), 16 + 90);
    let stated = Recipe {
        tag: Some(Pos::start(0)),
        ..first.clone()
    };
    assert_eq!(
        &stated.decrypt(&file, &key, None).unwrap()[..],
        &plain(90)[..]
    );
    let mut bad = file.clone();
    bad[3] ^= 1;
    assert!(first.decrypt(&bad, &key, None).is_none());
    // At the end, with a nonce before the data.
    let end = Recipe {
        mode: Mode::Siv,
        nonce_len: Some(16),
        header: 16,
        iv: Iv::At { pos: Pos::start(0) },
        trailer: 16,
        tag: Some(Pos::end(16)),
        ..Recipe::default()
    };
    round_trip(&end, &key, &plain(90));
    // No room for it in the header: refused.
    assert!(Recipe { header: 8, ..first }.check().is_err());
}

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::io::{Read, Write};

use super::*;

/// Plaintexts and streams written by independent implementations (C zlib, liblzma, lz4, zstd, brotli, snappy, LZO
/// through Python; see tests/vectors/codec/gen_vectors.py for the exact calls and versions).
const PLAINS: &str = include_str!("../../tests/vectors/codec/plains.tsv");
const XCHECK: &str = include_str!("../../tests/vectors/codec/python_xcheck.tsv");

fn plains() -> HashMap<&'static str, Vec<u8>> {
    PLAINS
        .lines()
        .map(|l| {
            let (name, hex) = l.split_once('\t').unwrap();
            (name, hex::decode(hex).unwrap())
        })
        .collect()
}

/// (codec, plain name, stream, source)
fn xcheck() -> Vec<(Codec, &'static str, Vec<u8>, &'static str)> {
    XCHECK
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (
                serde_json::from_str(f[0]).unwrap(),
                f[1],
                hex::decode(f[2]).unwrap(),
                f[3],
            )
        })
        .collect()
}

pub(super) fn all_codecs() -> Vec<Codec> {
    vec![
        Codec::Zlib { level: None },
        Codec::Zlib { level: Some(0) },
        Codec::Deflate { level: Some(9) },
        Codec::Gzip { level: Some(1) },
        Codec::Lz4Frame,
        Codec::Lz4Block {
            size_prefix: SizePrefix::None,
        },
        Codec::Lz4Block {
            size_prefix: SizePrefix::U32le,
        },
        Codec::Lz4Block {
            size_prefix: SizePrefix::U32be,
        },
        Codec::Lz4Block {
            size_prefix: SizePrefix::U64le,
        },
        Codec::Zstd { level: None },
        Codec::Zstd { level: Some(19) },
        Codec::Lzma,
        Codec::Lzma2Raw,
        Codec::Xz,
        Codec::Lzo1x {
            size_prefix: SizePrefix::None,
        },
        Codec::Lzo1x {
            size_prefix: SizePrefix::U32le,
        },
        Codec::Lzo1x {
            size_prefix: SizePrefix::U64le,
        },
        Codec::Snappy,
        Codec::SnappyFramed,
        Codec::Brotli { quality: Some(5) },
        Codec::Brotli { quality: None },
        Codec::Bzip2 { level: Some(1) },
        Codec::Bzip2 { level: None },
    ]
}

pub(super) fn streams(codec: &Codec) -> bool {
    !matches!(
        codec,
        Codec::Lz4Block { .. } | Codec::Lzo1x { .. } | Codec::Snappy
    )
}

#[test]
fn independent_streams_decode() {
    let plains = plains();
    let cases = xcheck();
    assert_eq!(cases.len(), 105);
    for (codec, name, stream, source) in cases {
        let plain = &plains[name];
        let got = decode(&codec, &stream, plain.len())
            .unwrap_or_else(|e| panic!("{source} / {name}: {e}"));
        assert_eq!(&got, plain, "{source} / {name}");
        if !plain.is_empty() {
            let err = decode(&codec, &stream, plain.len() - 1).unwrap_err();
            assert_eq!(
                err,
                CryptError::TooLarge(plain.len() - 1),
                "{source} / {name}"
            );
        }
        if streams(&codec) {
            let mut out = Vec::new();
            decoder(&codec, Box::new(stream.as_slice()), plain.len() as u64)
                .unwrap()
                .read_to_end(&mut out)
                .unwrap();
            assert_eq!(&out, plain, "streaming {source} / {name}");
        }
    }
}

/// Canonical tiny streams, as the reference libraries write them (C zlib `compress(b"")`, Python `gzip.compress(b"", mtime=0)`).
#[test]
fn canonical_empty_streams() {
    assert_eq!(
        decode(
            &Codec::Zlib { level: None },
            &hex::decode("789c030000000001").unwrap(),
            0
        )
        .unwrap(),
        b""
    );
    let gz = hex::decode("1f8b08000000000002ff03000000000000000000").unwrap();
    assert_eq!(decode(&Codec::Gzip { level: None }, &gz, 0).unwrap(), b"");
    // RFC 1951 section 3.2.4: a final stored block of length 0 (LEN 0000, NLEN ffff).
    assert_eq!(
        decode(
            &Codec::Deflate { level: None },
            &hex::decode("010000ffff").unwrap(),
            0
        )
        .unwrap(),
        b""
    );
}

#[test]
fn round_trips_and_streaming_encoders() {
    let plains = plains();
    for codec in all_codecs() {
        for (name, plain) in &plains {
            let enc = encode(&codec, plain).unwrap();
            assert_eq!(
                &decode(&codec, &enc, plain.len()).unwrap(),
                plain,
                "{codec:?} / {name}"
            );
            if streams(&codec) {
                let mut out = Vec::new();
                let mut w = encoder(&codec, Box::new(&mut out)).unwrap();
                for piece in plain.chunks(777) {
                    w.write_all(piece).unwrap();
                }
                w.finish().unwrap();
                assert_eq!(
                    &decode(&codec, &out, plain.len()).unwrap(),
                    plain,
                    "stream {codec:?} / {name}"
                );
            }
        }
    }
}

#[test]
fn block_codecs_do_not_stream() {
    for codec in all_codecs().into_iter().filter(|c| !streams(c)) {
        assert!(matches!(
            decoder(&codec, Box::new(&b""[..]), 10),
            Err(CryptError::Param(_))
        ));
        let mut sink = Vec::new();
        assert!(matches!(
            encoder(&codec, Box::new(&mut sink)),
            Err(CryptError::Param(_))
        ));
    }
}

#[test]
fn levels_are_bounded() {
    let bad = [
        Codec::Zlib { level: Some(10) },
        Codec::Deflate { level: Some(10) },
        Codec::Gzip { level: Some(99) },
        Codec::Zstd { level: Some(0) },
        Codec::Zstd { level: Some(23) },
        Codec::Brotli { quality: Some(12) },
    ];
    for codec in bad {
        assert!(
            matches!(encode(&codec, b"x"), Err(CryptError::Param(_))),
            "{codec:?}"
        );
        assert!(
            matches!(decode(&codec, b"x", 10), Err(CryptError::Param(_))),
            "{codec:?}"
        );
    }
    for codec in [
        Codec::Zlib { level: Some(9) },
        Codec::Zstd { level: Some(22) },
        Codec::Brotli { quality: Some(0) },
    ] {
        assert_eq!(
            decode(&codec, &encode(&codec, b"abc").unwrap(), 3).unwrap(),
            b"abc"
        );
    }
}

#[test]
fn serde_shape() {
    let c: Codec = serde_json::from_str(r#"{"codec":"lz4Block","sizePrefix":"u32le"}"#).unwrap();
    assert_eq!(
        c,
        Codec::Lz4Block {
            size_prefix: SizePrefix::U32le
        }
    );
    let c: Codec = serde_json::from_str(r#"{"codec":"zlib"}"#).unwrap();
    assert_eq!(c, Codec::Zlib { level: None });
    assert_eq!(
        serde_json::to_string(&Codec::Brotli { quality: Some(4) }).unwrap(),
        r#"{"codec":"brotli","quality":4}"#
    );
    assert_eq!(
        serde_json::to_string(&Codec::SnappyFramed).unwrap(),
        r#"{"codec":"snappyFramed"}"#
    );
    for bad in [
        r#"{"codec":"zlib","levle":3}"#,
        r#"{"codec":"bzip3"}"#,
        r#"{"codec":"lzo1x"}"#,
    ] {
        assert!(serde_json::from_str::<Codec>(bad).is_err(), "{bad}");
    }
    for codec in all_codecs() {
        let back: Codec = serde_json::from_str(&serde_json::to_string(&codec).unwrap()).unwrap();
        assert_eq!(back, codec);
    }
}

#[test]
fn size_prefixes_are_checked_before_allocating() {
    let lz4 = Codec::Lz4Block {
        size_prefix: SizePrefix::U32le,
    };
    let lzo = Codec::Lzo1x {
        size_prefix: SizePrefix::U64le,
    };
    // A prefix above the cap: refused, nothing allocated.
    assert_eq!(
        decode(&lz4, &[0xff, 0xff, 0xff, 0xff, 0], 1000),
        Err(CryptError::TooLarge(1000))
    );
    assert_eq!(
        decode(&lzo, &[0xff; 9], usize::MAX >> 1),
        Err(CryptError::TooLarge(usize::MAX >> 1))
    );
    // A prefix below the cap but beyond what the block can produce.
    assert!(matches!(
        decode(&lz4, &[0, 0, 0, 0x10, 0], usize::MAX),
        Err(CryptError::Data(_))
    ));
    // Short prefix, wrong stated size.
    assert!(matches!(
        decode(&lz4, &[1, 0], 10),
        Err(CryptError::Data(_))
    ));
    let mut wrong = encode(&lz4, b"hello hello hello").unwrap();
    wrong[0] -= 1;
    assert!(matches!(
        decode(&lz4, &wrong, 100),
        Err(CryptError::Data(_))
    ));
    let mut wrong = encode(&lzo, b"hello hello hello").unwrap();
    wrong[0] += 1;
    assert!(matches!(
        decode(&lzo, &wrong, 100),
        Err(CryptError::Data(_))
    ));
    // An LZMA header stating more than the cap, a snappy length above the cap.
    let lzma = encode(&Codec::Lzma, &[7u8; 5000]).unwrap();
    assert_eq!(
        decode(&Codec::Lzma, &lzma, 4999),
        Err(CryptError::TooLarge(4999))
    );
    assert_eq!(
        decode(&Codec::Snappy, &[0xff, 0xff, 0xff, 0xff, 0x0f], 1 << 20),
        Err(CryptError::TooLarge(1 << 20))
    );
}

#[test]
fn truncated_streams_are_errors() {
    let plain = &plains()["text"];
    for codec in all_codecs() {
        let enc = encode(&codec, plain).unwrap();
        for cut in [0, 1, enc.len() / 2, enc.len() - 1] {
            // A raw LZ4 block has no end marker and no size: a cut after a whole sequence still decodes (shorter).
            // An empty framed-snappy stream is the empty stream.
            let lz4_raw = codec
                == (Codec::Lz4Block {
                    size_prefix: SizePrefix::None,
                });
            if lz4_raw && cut > 1 || codec == Codec::SnappyFramed && cut == 0 {
                continue;
            }
            let got = decode(&codec, &enc[..cut], plain.len());
            assert!(
                got.as_ref()
                    .is_err_and(|e| matches!(e, CryptError::Data(_))),
                "{codec:?} cut at {cut}: {:?}",
                got.map(|v| v.len())
            );
        }
    }
}

#[test]
fn large_window_brotli_is_refused() {
    // WBITS 1, 000, 001, 0, then window bits 30: Large-Window Brotli, not RFC 7932.
    assert!(matches!(
        decode(
            &Codec::Brotli { quality: None },
            &[0x11, 0x1e, 0x00, 0x00],
            100
        ),
        Err(CryptError::Data(_))
    ));
}

/// Writes this crate's encodings for tests/vectors/codec/verify_rust.py (independent decoders) to $CODEC_XCHECK_OUT.
#[test]
#[ignore]
fn write_encodings_for_python() {
    let path = std::env::var("CODEC_XCHECK_OUT").expect("set CODEC_XCHECK_OUT");
    let mut out = String::new();
    for codec in all_codecs() {
        for (name, plain) in plains() {
            let enc = encode(&codec, &plain).unwrap();
            out += &format!(
                "{}\t{name}\t{}\n",
                serde_json::to_string(&codec).unwrap(),
                hex::encode(enc)
            );
        }
    }
    std::fs::write(path, out).unwrap();
}

/// A prefixless LZ4 block grows its buffer with the output instead of zero-filling the 255x worst case up front.
#[test]
fn lz4_prefixless_memory_tracks_output() {
    let codec = Codec::Lz4Block {
        size_prefix: SizePrefix::None,
    };
    let mut x = 0x1234_5678u32;
    let noise: Vec<u8> = (0..100_000)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .collect();
    let body = encode(&codec, &noise).unwrap();
    let out = lz4::decode_block(&body, SizePrefix::None, 64 << 20).unwrap();
    assert_eq!(out, noise);
    // The old code reserved max_output(body) = 255x the input (about 25 MB here).
    assert!(
        out.capacity() <= lz4::first_guess(body.len()),
        "{}",
        out.capacity()
    );

    let zeros = vec![0u8; 1 << 20];
    let body = encode(&codec, &zeros).unwrap();
    let out = lz4::decode_block(&body, SizePrefix::None, 64 << 20).unwrap();
    assert_eq!(out, zeros);
    assert!(out.capacity() < 2 * zeros.len() + lz4::first_guess(body.len()));
    assert!(matches!(
        lz4::decode_block(&body, SizePrefix::None, 1000),
        Err(CryptError::TooLarge(1000))
    ));
    assert!(matches!(
        lz4::decode_block(&body, SizePrefix::None, zeros.len() - 1),
        Err(CryptError::TooLarge(_))
    ));
    assert_eq!(
        lz4::decode_block(&body, SizePrefix::None, zeros.len()).unwrap(),
        zeros
    );
}

/// A block codec whose size prefix states 0 is empty plain, read stored as the prefix alone or with its empty block
/// (LZO's end-of-stream marker, LZ4's 0 token); written as the compressor writes it, the prefix and its empty block.
#[test]
fn a_size_prefix_of_zero_is_empty_plain_with_or_without_a_block() {
    for prefix in [SizePrefix::U32le, SizePrefix::U32be, SizePrefix::U64le] {
        let width = if prefix == SizePrefix::U64le { 8 } else { 4 };
        for codec in [
            Codec::Lzo1x {
                size_prefix: prefix,
            },
            Codec::Lz4Block {
                size_prefix: prefix,
            },
        ] {
            assert_eq!(
                decode(&codec, &vec![0; width], 0).unwrap(),
                b"",
                "{codec:?}"
            );
            let block: &[u8] = match codec {
                Codec::Lzo1x { .. } => &[0x11, 0, 0],
                _ => &[0],
            };
            let with = [vec![0; width], block.to_vec()].concat();
            assert_eq!(decode(&codec, &with, 0).unwrap(), b"", "{codec:?}");
            // Written as the compressor writes empty input: the prefix and its empty block.
            assert_eq!(encode(&codec, b"").unwrap(), with, "{codec:?}");
        }
    }
}

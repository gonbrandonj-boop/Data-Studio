#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{self, Read};
use std::time::{Duration, Instant};

use super::tests::{all_codecs, streams};
use super::*;

/// splitmix64: a small deterministic generator for test inputs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
    /// Random bytes, compressible text-like runs, or a mix.
    fn data(&mut self, n: usize) -> Vec<u8> {
        match self.below(3) {
            0 => self.bytes(n),
            1 => (0..n)
                .map(|i| b"abcab "[(i / (1 + self.below(4))) % 6])
                .collect(),
            _ => (0..n)
                .map(|_| {
                    if self.below(4) == 0 {
                        self.next() as u8
                    } else {
                        b'x'
                    }
                })
                .collect(),
        }
    }
}

/// Decodes `input` every way, asserting no panic and the cap honoured.
fn decode_all_ways(codec: &Codec, input: &[u8], cap: usize) {
    if let Ok(out) = decode(codec, input, cap) {
        assert!(out.len() <= cap, "{codec:?}");
    }
    if streams(codec)
        && let Ok(mut r) = decoder(codec, Box::new(input), cap as u64)
    {
        let mut out = Vec::new();
        let _ = r.read_to_end(&mut out);
        assert!(out.len() <= cap, "{codec:?}");
    }
}

fn fuzz(rounds: usize, seed: u64) {
    let mut rng = Rng(seed);
    let codecs = all_codecs();
    for round in 0..rounds {
        let codec = &codecs[round % codecs.len()];
        let cap = [0, 1, 100, 4096, 1 << 20][rng.below(5)];
        // Pure noise, and noise behind each magic so the decoders get past their headers.
        let n = rng.below(600);
        let noise = rng.bytes(n);
        decode_all_ways(codec, &noise, cap);
        let mut behind = encode(codec, b"").unwrap();
        behind.truncate(rng.below(behind.len() + 1));
        behind.extend_from_slice(&noise);
        decode_all_ways(codec, &behind, cap);
        // A valid stream with flipped bits, and cut short.
        let n = rng.below(3000);
        let plain = rng.data(n);
        let enc = encode(codec, &plain).unwrap();
        assert_eq!(
            decode(codec, &enc, plain.len()).unwrap(),
            plain,
            "{codec:?} round {round}"
        );
        let mut bad = enc.clone();
        for _ in 0..1 + rng.below(4) {
            let i = rng.below(bad.len());
            if let Some(b) = bad.get_mut(i) {
                *b ^= 1 << rng.below(8);
            }
        }
        decode_all_ways(codec, &bad, plain.len());
        decode_all_ways(codec, &enc[..rng.below(enc.len())], cap);
    }
}

#[test]
fn fuzz_short() {
    fuzz(600, 1);
}

#[test]
#[ignore]
fn fuzz_long() {
    fuzz(60_000, 2);
}

/// Serves `member` over and over until `total` bytes were served: a long input that never sits in memory.
struct Cycle {
    member: Vec<u8>,
    pos: usize,
    left: u64,
}

impl Read for Cycle {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let rest = self.member.get(self.pos..).unwrap_or_default();
        let n = rest
            .len()
            .min(buf.len())
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        buf[..n].copy_from_slice(&rest[..n]);
        self.pos = (self.pos + n) % self.member.len();
        self.left -= n as u64;
        Ok(n)
    }
}

const BOMB_CAP: usize = 16 << 20;
const TEN_GIB: u64 = 10 << 30;
/// Generous for a debug build; the point is "stops at the cap", not "reads 10 GiB".
const QUICK: Duration = Duration::from_secs(20);

/// brotli 1.2.1 (C, Python `brotli`) of 10 GiB of zeros: 16161 bytes. See tests/vectors/codec/gen_bomb.py.
#[test]
fn ten_gib_brotli_bomb_stops_at_the_cap() {
    let bomb = include_bytes!("../../tests/vectors/codec/brotli_bomb_10g.br");
    assert_eq!(bomb.len(), 16161);
    let start = Instant::now();
    let codec = Codec::Brotli { quality: None };
    assert_eq!(
        decode(&codec, bomb, BOMB_CAP),
        Err(CryptError::TooLarge(BOMB_CAP))
    );
    let mut r = decoder(&codec, Box::new(&bomb[..]), 1000).unwrap();
    assert!(r.read_to_end(&mut Vec::new()).is_err());
    assert!(start.elapsed() < QUICK, "{:?}", start.elapsed());
}

/// Concatenated members (gzip members, zstd frames, xz streams, lz4 frames, snappy chunks) of 1 MiB of zeros, served
/// lazily until the decoded size would pass 10 GiB: every streaming decoder stops at the cap.
#[test]
fn ten_gib_concatenated_bombs_stop_at_the_cap() {
    let zeros = vec![0u8; 1 << 20];
    let codecs = [
        Codec::Gzip { level: Some(9) },
        Codec::Zstd { level: None },
        Codec::Xz,
        Codec::Lz4Frame,
    ];
    for codec in codecs.iter().chain([&Codec::SnappyFramed]) {
        let member = encode(codec, &zeros).unwrap();
        // Framed snappy repeats its data chunks, not the stream identifier.
        let (head, member) = if *codec == Codec::SnappyFramed {
            member.split_at(10)
        } else {
            member.split_at(0)
        };
        let total = member.len() as u64 * (TEN_GIB / zeros.len() as u64);
        let input = io::Cursor::new(head.to_vec()).chain(Cycle {
            member: member.to_vec(),
            pos: 0,
            left: total,
        });
        let start = Instant::now();
        let mut r = decoder(codec, Box::new(input), BOMB_CAP as u64).unwrap();
        let mut out = Vec::new();
        let err = r.read_to_end(&mut out).map(|_| codec.clone()).unwrap_err();
        assert!(
            err.get_ref().is_some_and(|e| e.is::<CapExceeded>()),
            "{codec:?}: {err}"
        );
        assert!(out.len() <= BOMB_CAP, "{codec:?}");
        assert!(start.elapsed() < QUICK, "{codec:?}: {:?}", start.elapsed());
    }
}

/// One-shot bombs through `decode`: LZMA with an unknown size and raw LZMA2 (and others) of 4 MiB of zeros, capped at 1 MiB.
#[test]
fn one_shot_bombs_are_refused() {
    let zeros = vec![0u8; 4 << 20];
    for codec in [
        Codec::Lzma2Raw,
        Codec::Zstd { level: Some(1) },
        Codec::Deflate { level: Some(1) },
    ] {
        let bomb = encode(&codec, &zeros).unwrap();
        assert_eq!(
            decode(&codec, &bomb, 1 << 20),
            Err(CryptError::TooLarge(1 << 20)),
            "{codec:?}"
        );
    }
    let mut out = Vec::new();
    let mut w = encoder(&Codec::Lzma, Box::new(&mut out)).unwrap();
    io::Write::write_all(&mut w, &zeros).unwrap();
    w.finish().unwrap();
    assert_eq!(
        decode(&Codec::Lzma, &out, 1 << 20),
        Err(CryptError::TooLarge(1 << 20))
    );
}

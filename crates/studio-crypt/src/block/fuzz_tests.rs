#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::error::CryptError;

/// SplitMix64: a small deterministic PRNG for tests.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub(crate) fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

const ALL: [CipherId; 18] = [
    CipherId::Aes,
    CipherId::Rijndael,
    CipherId::Camellia,
    CipherId::Aria,
    CipherId::Twofish,
    CipherId::Serpent,
    CipherId::Sm4,
    CipherId::Seed,
    CipherId::Blowfish,
    CipherId::Des,
    CipherId::TripleDes,
    CipherId::Rc5,
    CipherId::Rc6,
    CipherId::Tea,
    CipherId::Xtea,
    CipherId::Cast5,
    CipherId::Idea,
    CipherId::Rc2,
];

/// Round trip and wrong-length checks on one keyed cipher.
pub(crate) fn exercise(c: &dyn Block, rng: &mut Rng) {
    let bs = c.block_size();
    let plain = rng.bytes(bs);
    let mut b = plain.clone();
    c.encrypt_block(&mut b);
    c.decrypt_block(&mut b);
    assert_eq!(b, plain);
    // Debug builds stop on a wrong length (see `wrong_length_debug_asserts`); release builds leave it alone.
    if cfg!(debug_assertions) {
        return;
    }
    for n in [0, 1, bs - 1, bs + 1, 2 * bs] {
        let before = rng.bytes(n);
        let mut x = before.clone();
        c.encrypt_block(&mut x);
        c.decrypt_block(&mut x);
        assert_eq!(x, before, "a {n}-byte block must be left alone");
    }
}

fn variants(rng: &mut Rng) -> Vec<Variant> {
    let mut sbox: Vec<u8> = (0..=255).collect();
    for i in (1..256).rev() {
        sbox.swap(i, rng.below(i + 1));
    }
    vec![
        Variant::default(),
        Variant {
            swap_key_words: true,
            ..Variant::default()
        },
        Variant {
            swap_block_words: true,
            ..Variant::default()
        },
        Variant {
            sbox: Some(hex::encode(&sbox)),
            rcon: Some(hex::encode(rng.bytes(130))),
            ..Variant::default()
        },
        Variant {
            rcon: Some(hex::encode({
                let n = 1 + rng.below(20);
                rng.bytes(n)
            })),
            ..Variant::default()
        },
    ]
}

/// Every spec combination, keyed with random key lengths: `new_block` never panics, and what it builds round-trips.
fn every_spec(seed: u64, keys_per_spec: usize) {
    let mut rng = Rng(seed);
    let (mut built, mut refused) = (0, 0);
    for v in variants(&mut rng) {
        for id in ALL {
            for bits in [
                None,
                Some(96),
                Some(128),
                Some(160),
                Some(192),
                Some(224),
                Some(256),
            ] {
                for rounds in [
                    None,
                    Some(0),
                    Some(1),
                    Some(12),
                    Some(64),
                    Some(65),
                    Some(255),
                ] {
                    let spec = BlockSpec {
                        cipher: id,
                        block_bits: bits,
                        rounds,
                        effective_bits: (id == CipherId::Rc2)
                            .then(|| [0, 1, 63, 1024, 1025][rng.below(5)]),
                        variant: v.clone(),
                    };
                    let lens = key_lengths(&spec);
                    for i in 0..keys_per_spec {
                        let n = if i % 2 == 0 {
                            rng.below(300)
                        } else {
                            lens[rng.below(lens.len())]
                        };
                        match new_block(&spec, &rng.bytes(n)) {
                            Ok(c) => {
                                assert_eq!(c.block_size(), block_size(&spec).unwrap());
                                exercise(c.as_ref(), &mut rng);
                                built += 1;
                            }
                            Err(CryptError::Param(_)) => refused += 1,
                            Err(e) => panic!("{spec:?}: unexpected {e:?}"),
                        }
                    }
                }
            }
        }
    }
    assert!(
        built > 300 && refused > 1000,
        "built {built}, refused {refused}"
    );
}

/// Every cipher (and the word-swap wrapper) stops on a wrong-length block in debug builds.
#[test]
#[cfg(debug_assertions)]
fn wrong_length_debug_asserts() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let swapped = BlockSpec {
        variant: Variant {
            swap_block_words: true,
            ..Variant::default()
        },
        ..BlockSpec::new(CipherId::Aes)
    };
    let mut specs: Vec<BlockSpec> = ALL.iter().map(|&id| BlockSpec::new(id)).collect();
    specs.push(swapped);
    for spec in specs {
        let key = vec![
            1u8;
            key_lengths(&spec)[0]
                .max(16)
                .min(*key_lengths(&spec).last().unwrap())
        ];
        let c = new_block(&spec, &key).unwrap();
        let mut short = vec![0u8; c.block_size() - 1];
        let enc = catch_unwind(AssertUnwindSafe(|| c.encrypt_block(&mut short)));
        let dec = catch_unwind(AssertUnwindSafe(|| c.decrypt_block(&mut short)));
        assert!(enc.is_err() && dec.is_err(), "{spec:?}");
    }
}

#[test]
fn fuzz_every_spec() {
    every_spec(1, 8);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_every_spec_long() {
    for seed in 0..50 {
        every_spec(seed, 16);
    }
}

/// Random keys and blocks through every cipher at its default shape: encrypt then decrypt is the identity.
#[test]
fn fuzz_round_trips() {
    let mut rng = Rng(7);
    for id in ALL {
        let spec = BlockSpec::new(id);
        let lens = key_lengths(&spec);
        for _ in 0..1500 {
            let n = lens[rng.below(lens.len())];
            let c = new_block(&spec, &rng.bytes(n)).unwrap();
            exercise(c.as_ref(), &mut rng);
        }
    }
    for _ in 0..2000 {
        let n = 4 * rng.below(40);
        let key: [u8; 16] = rng.bytes(16).try_into().unwrap();
        let plain = rng.bytes(n);
        let mut b = plain.clone();
        match xxtea_encrypt(&mut b, &key) {
            Ok(()) => {
                xxtea_decrypt(&mut b, &key).unwrap();
                assert_eq!(b, plain);
            }
            Err(_) => assert!(n < 8),
        }
        let n = rng.below(64);
        let mut odd = rng.bytes(n);
        let _ = xxtea_encrypt(&mut odd, &key);
        let _ = xxtea_decrypt(&mut odd, &key);
    }
}

/// Specs read from JSON as recipes write them; defaults are skipped when written; unknown fields and bad values are
/// refused.
#[test]
fn spec_json() {
    let s: BlockSpec = serde_json::from_str(r#"{"cipher":"tripleDes"}"#).unwrap();
    assert_eq!(s, BlockSpec::new(CipherId::TripleDes));
    assert_eq!(
        serde_json::to_string(&s).unwrap(),
        r#"{"cipher":"tripleDes"}"#
    );

    let j = r#"{"cipher":"rijndael","blockBits":256,"rounds":20,"variant":{"swapKeyWords":true,"rcon":"01"}}"#;
    let s: BlockSpec = serde_json::from_str(j).unwrap();
    assert_eq!(s.block_bits, Some(256));
    assert!(s.variant.swap_key_words && !s.variant.swap_block_words);
    assert_eq!(serde_json::to_string(&s).unwrap(), j);
    assert!(s.check().is_ok());
    // One round constant is far too few for 20 rounds.
    assert!(matches!(new_block(&s, &[0; 32]), Err(CryptError::Param(_))));

    for bad in [
        r#"{"cipher":"rot13"}"#,
        r#"{"cipher":"aes","extra":1}"#,
        r#"{"cipher":"aes","variant":{"swapWords":true}}"#,
        r#"{"cipher":"aes","rounds":300}"#,
    ] {
        assert!(serde_json::from_str::<BlockSpec>(bad).is_err(), "{bad}");
    }
    for bad in [
        r#"{"cipher":"aes","blockBits":256}"#,
        r#"{"cipher":"rijndael","blockBits":100}"#,
        r#"{"cipher":"des","rounds":8}"#,
        r#"{"cipher":"twofish","variant":{"rcon":"01"}}"#,
        r#"{"cipher":"aes","variant":{"rcon":"0"}}"#,
        r#"{"cipher":"aes","variant":{"rcon":""}}"#,
        r#"{"cipher":"aes","variant":{"sbox":"00"}}"#,
    ] {
        let s: BlockSpec = serde_json::from_str(bad).unwrap();
        assert!(matches!(s.check(), Err(CryptError::Param(_))), "{bad}");
    }
}

#[test]
fn key_lengths_and_sizes() {
    let rij = BlockSpec {
        block_bits: Some(224),
        ..BlockSpec::new(CipherId::Rijndael)
    };
    assert_eq!(key_lengths(&rij), vec![16, 20, 24, 28, 32]);
    assert_eq!(block_size(&rij).unwrap(), 28);
    assert_eq!(
        key_lengths(&BlockSpec::new(CipherId::Aes)),
        vec![16, 24, 32]
    );
    assert_eq!(
        key_lengths(&BlockSpec::new(CipherId::TripleDes)),
        vec![16, 24]
    );
    assert_eq!(key_lengths(&BlockSpec::new(CipherId::Blowfish)).len(), 53);
    assert_eq!(block_size(&BlockSpec::new(CipherId::Idea)).unwrap(), 8);
    // Error messages never quote key bytes.
    let e = new_block(&BlockSpec::new(CipherId::Des), &[0xab; 9])
        .err()
        .unwrap();
    assert!(!e.to_string().to_lowercase().contains("ab"), "{e}");
}

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::type_complexity)]

use super::*;
use crate::hash::test_rng::TestRng;
use chacha20::cipher::{StreamCipher as _, StreamCipherSeek};

fn hx(s: &str) -> Vec<u8> {
    hex::decode(s).unwrap()
}

/// Non-comment lines of a vector file, split on spaces.
fn lines(text: &str) -> Vec<Vec<&str>> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split(' ').collect())
        .collect()
}

fn keystream(key: &[u8], nonce: &[u8], params: &StreamCipher, start: u64, len: usize) -> Vec<u8> {
    let mut data = vec![0u8; len];
    apply(key, nonce, params, start, &mut data).unwrap();
    data
}

fn rounds_of(n: &str) -> Rounds {
    match n {
        "8" => Rounds::R8,
        "12" => Rounds::R12,
        _ => Rounds::R20,
    }
}

/// Every keystream must give the same bytes whether produced in one call or from any start in pieces.
fn assert_random_access(key: &[u8], nonce: &[u8], params: &StreamCipher, whole: &[u8]) {
    let mut rng = TestRng::new(whole.len() as u64);
    for _ in 0..20 {
        let start = rng.below(whole.len());
        let len = rng.below(whole.len() - start + 1);
        let part = keystream(key, nonce, params, start as u64, len);
        assert_eq!(
            part,
            whole[start..start + len],
            "{params:?} at {start}+{len}"
        );
    }
}

/// RFC 6229 section 2, all 252 rows: RC4 keystream at offsets 0..4096 for 7 key lengths.
#[test]
fn rc4_rfc6229() {
    let rows = lines(include_str!("../../tests/vectors/rc4_rfc6229.txt"));
    assert_eq!(rows.len(), 252);
    for row in rows {
        let (key, offset, want) = (hx(row[0]), row[1].parse::<u64>().unwrap(), hx(row[2]));
        assert_eq!(
            keystream(&key, &[], &StreamCipher::Rc4 { drop: 0 }, offset, 16),
            want
        );
        assert_eq!(
            keystream(&key, &[], &StreamCipher::Rc4 { drop: offset }, 0, 16),
            want
        );
    }
}

#[test]
fn rc4_refusals() {
    let rc4 = StreamCipher::Rc4 { drop: 0 };
    let mut d = [0u8; 4];
    assert!(matches!(
        apply(&[], &[], &rc4, 0, &mut d),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        apply(&[1; 257], &[], &rc4, 0, &mut d),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        apply(&[1], &[0], &rc4, 0, &mut d),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        apply(&[1], &[], &rc4, RC4_MAX_SKIP + 1, &mut d),
        Err(CryptError::Param(_))
    ));
    let far = StreamCipher::Rc4 { drop: u64::MAX };
    assert!(matches!(
        apply(&[1], &[], &far, 1, &mut d),
        Err(CryptError::Param(_))
    ));
    assert_eq!(d, [0; 4]);
    assert!(apply(&[1; 256], &[], &rc4, 0, &mut d).is_ok());
}

/// draft-strombergson-chacha-test-vectors-01, all 24 cases with 256-bit keys (8, 12 and 20 rounds). With a zero
/// high counter word the DJB layout equals the IETF one with nonce `00000000 || iv`, so the same rows check both.
#[test]
fn chacha_strombergson() {
    let rows = lines(include_str!(
        "../../tests/vectors/chacha_djb_strombergson.txt"
    ));
    assert_eq!(rows.len(), 24);
    for row in rows {
        let (rounds, key, iv, want) = (rounds_of(row[0]), hx(row[1]), hx(row[2]), hx(row[3]));
        let djb = StreamCipher::ChaChaDjb { rounds, counter: 0 };
        assert_eq!(keystream(&key, &iv, &djb, 0, want.len()), want);
        assert_random_access(&key, &iv, &djb, &want);
        let ietf_nonce = [&[0u8; 4][..], &iv].concat();
        let ietf = StreamCipher::ChaCha { rounds, counter: 0 };
        assert_eq!(keystream(&key, &ietf_nonce, &ietf, 0, want.len()), want);
        let second = StreamCipher::ChaCha { rounds, counter: 1 };
        assert_eq!(keystream(&key, &ietf_nonce, &second, 0, 64), want[64..]);
    }
}

/// RFC 8439 section 2.4.2 ("sunscreen"): key 00..1f, nonce 000000000000004a00000000, block counter 1.
#[test]
fn chacha20_rfc8439() {
    let plain = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, \
sunscreen would be it.";
    let want = hx(
        "6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0bf91b65c5524733ab8f593dabcd62b357\
1639d624e65152ab8f530c359f0861d807ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab77937365af90bbf74a35be6b40b8e\
edf2785e42874d",
    );
    let key: Vec<u8> = (0..32).collect();
    let nonce = hx("000000000000004a00000000");
    let mut data = plain.to_vec();
    apply(
        &key,
        &nonce,
        &StreamCipher::ChaCha {
            rounds: Rounds::R20,
            counter: 1,
        },
        0,
        &mut data,
    )
    .unwrap();
    assert_eq!(data, want);
    // The same bytes from counter 0 starting one block in.
    let mut data = plain.to_vec();
    apply(
        &key,
        &nonce,
        &StreamCipher::ChaCha {
            rounds: Rounds::R20,
            counter: 0,
        },
        64,
        &mut data,
    )
    .unwrap();
    assert_eq!(data, want);
}

#[test]
fn chacha_ietf_counter_end() {
    let key = [7u8; 32];
    let nonce = [1u8; 12];
    let last = StreamCipher::ChaCha {
        rounds: Rounds::R20,
        counter: u32::MAX,
    };
    let mut d = [0u8; 65];
    assert!(apply(&key, &nonce, &last, 0, &mut d[..64]).is_ok());
    assert!(matches!(
        apply(&key, &nonce, &last, 0, &mut d),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        apply(&key, &nonce, &last, 64, &mut d[..1]),
        Err(CryptError::Param(_))
    ));
    let mut z = [0u8; 0];
    assert!(
        apply(&key, &nonce, &last, 1 << 40, &mut z).is_ok(),
        "nothing to encrypt needs no keystream"
    );
}

/// The DJB layout carries the counter from the low into the high word: differential test against the `chacha20`
/// crate's own `ChaCha20Legacy` across the 2^32-block boundary.
#[test]
fn chacha_djb_carries_against_crate() {
    let key = [0x42u8; 32];
    let nonce = [0x24u8; 8];
    let start_block = 0xFFFF_FFFDu64;
    let mut want = vec![0u8; 64 * 6 + 17];
    let mut legacy = chacha20::ChaCha20Legacy::new(&key.into(), &nonce.into());
    legacy.seek(start_block * 64 + 5);
    legacy.apply_keystream(&mut want);
    let djb = StreamCipher::ChaChaDjb {
        rounds: Rounds::R20,
        counter: start_block,
    };
    assert_eq!(keystream(&key, &nonce, &djb, 5, want.len()), want);
    let from_zero = StreamCipher::ChaChaDjb {
        rounds: Rounds::R20,
        counter: 0,
    };
    assert_eq!(
        keystream(&key, &nonce, &from_zero, start_block * 64 + 5, want.len()),
        want
    );
    let end = StreamCipher::ChaChaDjb {
        rounds: Rounds::R20,
        counter: u64::MAX,
    };
    assert!(apply(&key, &nonce, &end, 0, &mut [0u8; 64]).is_ok());
    assert!(matches!(
        apply(&key, &nonce, &end, 0, &mut [0u8; 65]),
        Err(CryptError::Param(_))
    ));
}

/// draft-irtf-cfrg-xchacha-03 A.3.2.1 (304 keystream bytes, counter 0); counter 1 equals the stream one block in.
#[test]
fn xchacha20_draft() {
    let rows = lines(include_str!("../../tests/vectors/xchacha20_draft03.txt"));
    let (key, nonce, want) = (hx(rows[0][0]), hx(rows[0][1]), hx(rows[0][2]));
    let x = StreamCipher::XChaCha20 { counter: 0 };
    assert_eq!(keystream(&key, &nonce, &x, 0, want.len()), want);
    assert_random_access(&key, &nonce, &x, &want);
    assert_eq!(
        keystream(&key, &nonce, &StreamCipher::XChaCha20 { counter: 1 }, 0, 64),
        want[64..128]
    );
    let mut crate_ks = vec![0u8; want.len()];
    let mut c = chacha20::XChaCha20::new(
        key.as_slice().try_into().unwrap(),
        nonce.as_slice().try_into().unwrap(),
    );
    c.apply_keystream(&mut crate_ks);
    assert_eq!(crate_ks, want);
}

/// eSTREAM Salsa20/20 (Set 3 #243 at blocks 0, 3, 7; across the 32-bit counter boundary) and the 256-bit-key
/// Salsa20/8 and /12 rows described in `salsa_reduced_256.txt`.
#[test]
fn salsa_vectors() {
    let mut rows = lines(include_str!("../../tests/vectors/salsa20_estream.txt"));
    rows.extend(lines(include_str!(
        "../../tests/vectors/salsa_reduced_256.txt"
    )));
    assert_eq!(rows.len(), 10);
    for row in rows {
        let (rounds, key, iv, block, want) = (
            rounds_of(row[0]),
            hx(row[1]),
            hx(row[2]),
            row[3].parse::<u64>().unwrap(),
            hx(row[4]),
        );
        let at_counter = StreamCipher::Salsa {
            rounds,
            counter: block,
        };
        assert_eq!(keystream(&key, &iv, &at_counter, 0, want.len()), want);
        let from_zero = StreamCipher::Salsa { rounds, counter: 0 };
        assert_eq!(
            keystream(&key, &iv, &from_zero, block * 64, want.len()),
            want
        );
        assert_random_access(&key, &iv, &at_counter, &want);
    }
}

/// Salsa20/20, /12, /8 with 128-bit keys: eSTREAM Set 1 vector#0 (see `salsa_128bit_estream.txt`), each block reached
/// at its counter and from counter 0 at the byte offset.
#[test]
fn salsa_128bit_key_estream() {
    let rows = lines(include_str!("../../tests/vectors/salsa_128bit_estream.txt"));
    assert_eq!(rows.len(), 6);
    for row in rows {
        let (rounds, key, iv, block, want) = (
            rounds_of(row[0]),
            hx(row[1]),
            hx(row[2]),
            row[3].parse::<u64>().unwrap(),
            hx(row[4]),
        );
        let at_counter = StreamCipher::Salsa {
            rounds,
            counter: block,
        };
        assert_eq!(keystream(&key, &iv, &at_counter, 0, 64), want, "{rounds:?}");
        let from_zero = StreamCipher::Salsa { rounds, counter: 0 };
        assert_eq!(keystream(&key, &iv, &from_zero, block * 64, 64), want);
        assert_random_access(&key, &iv, &at_counter, &want);
        // A 16-byte key is not the 32-byte key padded or doubled under "expand 32-byte k".
        let doubled = [key.clone(), key.clone()].concat();
        assert_ne!(keystream(&doubled, &iv, &at_counter, 0, 64), want);
    }
    let s = StreamCipher::Salsa {
        rounds: Rounds::R20,
        counter: 0,
    };
    for n in [0, 15, 17, 31, 33] {
        let mut d = [0u8; 4];
        assert!(matches!(
            apply(&vec![0; n], &[0; 8], &s, 0, &mut d),
            Err(CryptError::Param(_))
        ));
    }
    let mut d = [0u8; 4];
    assert!(matches!(
        apply(&[0; 16], &[0; 7], &s, 0, &mut d),
        Err(CryptError::Param(_))
    ));
    let end = StreamCipher::Salsa {
        rounds: Rounds::R8,
        counter: u64::MAX - 1,
    };
    for key in [&[0u8; 16][..], &[0u8; 32]] {
        assert!(apply(key, &[0; 8], &end, 0, &mut [0u8; 64]).is_ok());
        assert!(matches!(
            apply(key, &[0; 8], &end, 0, &mut [0u8; 65]),
            Err(CryptError::Param(_))
        ));
    }
}

/// XSalsa20: the first vector of Crypto++ TestVectors/salsa.txt (made by Wei Dai with naclcrypto-20090308),
/// 139 bytes of keystream.
#[test]
fn xsalsa20_nacl() {
    let key = hx("1b27556473e985d462cd51197a9a46c76009549eac6474f206c4ee0844f68389");
    let nonce = hx("69696ee955b62b73cd62bda875fc73d68219e0036b7a0b37");
    let want = hx(
        "eea6a7251c1e72916d11c2cb214d3c252539121d8e234e652d651fa4c8cff880309e645a74e9e0a60d8243acd9177ab5\
1a1beb8d5a2f5d700c093c5e5585579625337bd3ab619d615760d8c5b224a85b1d0efe0eb8a7ee163abb0376529fcc09bab506c618e13ce777d8\
2c3ae9d1a6f972d4160287cbfe60bf2130fc0a6ff6049d0a5c8a82f429231f0080",
    );
    let x = StreamCipher::XSalsa20 { counter: 0 };
    assert_eq!(keystream(&key, &nonce, &x, 0, want.len()), want);
    assert_random_access(&key, &nonce, &x, &want);
}

#[test]
fn length_refusals() {
    let mut d = [9u8; 3];
    let cases: [(&[u8], &[u8], StreamCipher); 5] = [
        (
            &[0; 16],
            &[0; 12],
            StreamCipher::ChaCha {
                rounds: Rounds::R20,
                counter: 0,
            },
        ),
        (
            &[0; 32],
            &[0; 8],
            StreamCipher::ChaCha {
                rounds: Rounds::R20,
                counter: 0,
            },
        ),
        (
            &[0; 32],
            &[0; 12],
            StreamCipher::ChaChaDjb {
                rounds: Rounds::R8,
                counter: 0,
            },
        ),
        (&[0; 32], &[0; 12], StreamCipher::XChaCha20 { counter: 0 }),
        (
            &[0; 32],
            &[0; 24],
            StreamCipher::Salsa {
                rounds: Rounds::R12,
                counter: 0,
            },
        ),
    ];
    for (key, nonce, params) in cases {
        assert!(
            matches!(
                apply(key, nonce, &params, 0, &mut d),
                Err(CryptError::Param(_))
            ),
            "{params:?}"
        );
    }
    let over = StreamCipher::Salsa {
        rounds: Rounds::R20,
        counter: u64::MAX,
    };
    assert!(matches!(
        apply(&[0; 32], &[0; 8], &over, 64, &mut d),
        Err(CryptError::Param(_))
    ));
    assert_eq!(d, [9; 3]);
}

#[test]
fn serde_shape() {
    let p = StreamCipher::ChaChaDjb {
        rounds: Rounds::R12,
        counter: 3,
    };
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(json, r#"{"kind":"chaChaDjb","rounds":"r12","counter":3}"#);
    assert_eq!(serde_json::from_str::<StreamCipher>(&json).unwrap(), p);
    assert_eq!(
        serde_json::from_str::<StreamCipher>(r#"{"kind":"xSalsa20"}"#).unwrap(),
        StreamCipher::XSalsa20 { counter: 0 }
    );
    assert!(serde_json::from_str::<StreamCipher>(r#"{"kind":"rc4","drop":1,"x":0}"#).is_err());
    assert_eq!(
        serde_json::to_string(&Aead::XChaCha20Poly1305).unwrap(),
        r#""xChaCha20Poly1305""#
    );
}

const SUNSCREEN: &[u8] =
    b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, \
sunscreen would be it.";

/// RFC 8439 section 2.8.2 and draft-irtf-cfrg-xchacha-03 A.3.1 (same key, AAD and plaintext; the outputs were also
/// reproduced with Python `cryptography` and pycryptodome).
#[test]
fn aead_known_answers() {
    let key: Vec<u8> = (0x80..0xa0).collect();
    let aad = hx("50515253c0c1c2c3c4c5c6c7");
    let cases = [
        (
            Aead::ChaCha20Poly1305,
            hx("070000004041424344454647"),
            "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e\
060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b\
61161ae10b594f09e26a7e902ecbd0600691",
        ),
        (
            Aead::XChaCha20Poly1305,
            hx("404142434445464748494a4b4c4d4e4f5051525354555657"),
            "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c\
54c216cb96b72e1213b4522f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff921f9664c97637da9768812f615c68b13\
b52ec0875924c1c7987947deafd8780acf49",
        ),
    ];
    for (aead, nonce, want) in cases {
        let want = hx(want);
        let sealed = seal(aead, &key, &nonce, &aad, SUNSCREEN).unwrap();
        assert_eq!(sealed, want, "{aead:?}");
        assert_eq!(
            open(aead, &key, &nonce, &aad, &sealed).unwrap().as_slice(),
            SUNSCREEN
        );
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert_eq!(open(aead, &key, &nonce, &aad, &bad), Err(CryptError::Auth));
        assert_eq!(
            open(aead, &key, &nonce, b"other aad", &sealed),
            Err(CryptError::Auth)
        );
        assert!(matches!(
            open(aead, &key, &nonce, &aad, &sealed[..15]),
            Err(CryptError::Data(_))
        ));
        assert!(matches!(
            seal(aead, &key[..16], &nonce, &aad, b"x"),
            Err(CryptError::Param(_))
        ));
        assert!(matches!(
            seal(aead, &key, &nonce[..8], &aad, b"x"),
            Err(CryptError::Param(_))
        ));
    }
}

fn random_params(rng: &mut TestRng) -> (usize, usize, StreamCipher) {
    let rounds = [Rounds::R8, Rounds::R12, Rounds::R20][rng.below(3)];
    let counter = rng.next_u64() >> rng.below(64);
    match rng.below(6) {
        0 => (
            1 + rng.below(256),
            0,
            StreamCipher::Rc4 {
                drop: rng.below(3000) as u64,
            },
        ),
        1 => (
            32,
            12,
            StreamCipher::ChaCha {
                rounds,
                counter: counter as u32,
            },
        ),
        2 => (32, 8, StreamCipher::ChaChaDjb { rounds, counter }),
        3 => (
            32,
            24,
            StreamCipher::XChaCha20 {
                counter: counter as u32,
            },
        ),
        4 => (
            [16, 32][rng.below(2)],
            8,
            StreamCipher::Salsa { rounds, counter },
        ),
        _ => (32, 24, StreamCipher::XSalsa20 { counter }),
    }
}

fn fuzz(rounds: usize) {
    let mut rng = TestRng::new(0x5354_5245);
    for _ in 0..rounds {
        let (key_len, nonce_len, params) = random_params(&mut rng);
        // Sometimes a wrong length, to exercise the refusals.
        let key_len = if rng.below(20) == 0 {
            rng.below(300)
        } else {
            key_len
        };
        let nonce_len = if rng.below(20) == 0 {
            rng.below(30)
        } else {
            nonce_len
        };
        let key = rng.bytes(key_len);
        let nonce = rng.bytes(nonce_len);
        let start = match params {
            StreamCipher::Rc4 { .. } => rng.below(5000) as u64,
            _ => rng.next_u64() >> rng.below(64),
        };
        let len = rng.below(300);
        let plain = rng.bytes(len);
        let mut data = plain.clone();
        match apply(&key, &nonce, &params, start, &mut data) {
            Ok(()) => {
                apply(&key, &nonce, &params, start, &mut data).unwrap();
                assert_eq!(data, plain);
            }
            Err(_) => assert_eq!(data, plain),
        }
        let aead = [Aead::ChaCha20Poly1305, Aead::XChaCha20Poly1305][rng.below(2)];
        let aead_nonce_len = [12, 24][rng.below(2)];
        let nonce = rng.bytes(aead_nonce_len);
        let aad = rng.bytes(len % 40);
        if let Ok(sealed) = seal(aead, &key, &nonce, &aad, &plain) {
            assert_eq!(
                open(aead, &key, &nonce, &aad, &sealed).unwrap().as_slice(),
                plain
            );
        }
        let _ = open(aead, &key, &nonce, &aad, &plain);
    }
}

#[test]
fn fuzz_short() {
    fuzz(3_000);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_long() {
    fuzz(300_000);
}

/// A Poly1305 tag cut to its first bytes opens what the crate sealed, and only that.
#[test]
fn cut_poly1305_tags_open() {
    for (aead, nonce) in [
        (Aead::ChaCha20Poly1305, vec![7u8; 12]),
        (Aead::XChaCha20Poly1305, vec![7u8; 24]),
    ] {
        let key = [9u8; 32];
        let plain: Vec<u8> = (0..200u8).collect();
        let sealed = seal(aead, &key, &nonce, b"ad", &plain).unwrap();
        let (ct, tag) = sealed.split_at(plain.len());
        for n in [4, 10, 16] {
            assert_eq!(
                open_truncated(aead, &key, &nonce, b"ad", ct, &tag[..n])
                    .unwrap()
                    .as_slice(),
                plain
            );
        }
        let mut bad = tag[..10].to_vec();
        bad[9] ^= 1;
        assert!(open_truncated(aead, &key, &nonce, b"ad", ct, &bad).is_err());
        assert!(open_truncated(aead, &key, &nonce, b"other", ct, &tag[..10]).is_err());
        assert!(open_truncated(aead, &key, &nonce, b"ad", ct, &tag[..3]).is_err());
    }
}

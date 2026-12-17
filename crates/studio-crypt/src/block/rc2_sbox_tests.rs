#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::fuzz_tests::{Rng, exercise};
use super::*;
use crate::error::CryptError;

fn h(s: &str) -> Vec<u8> {
    hex::decode(s).unwrap()
}

fn rc2(bits: Option<u16>) -> BlockSpec {
    BlockSpec {
        effective_bits: bits,
        ..BlockSpec::new(CipherId::Rc2)
    }
}

fn kat(spec: &BlockSpec, key: &str, plain: &str, cipher: &str) {
    let c = new_block(spec, &h(key)).unwrap();
    let mut b = h(plain);
    c.encrypt_block(&mut b);
    assert_eq!(hex::encode(&b), cipher, "{spec:?} key {key}");
    c.decrypt_block(&mut b);
    assert_eq!(hex::encode(&b), plain);
}

/// RC2: every test vector of RFC 2268 section 5, https://www.rfc-editor.org/rfc/rfc2268#section-5 (key, effective
/// key length T1, plaintext, ciphertext). Also cross-checked with pycryptodome 4.8 `ARC2` (all but the 1-byte key,
/// which it refuses) and the `rc2` crate's own test data.
#[test]
fn rc2_rfc2268_section5() {
    let z = "0000000000000000";
    let k16 = "88bca90e90875a7f0f79c384627bafb2";
    let rows: [(&str, u16, &str, &str); 8] = [
        (z, 63, z, "ebb773f993278eff"),
        (
            "ffffffffffffffff",
            64,
            "ffffffffffffffff",
            "278b27e42e2f0d49",
        ),
        (
            "3000000000000000",
            64,
            "1000000000000001",
            "30649edf9be7d2c2",
        ),
        ("88", 64, z, "61a8a244adacccf0"),
        ("88bca90e90875a", 64, z, "6ccf4308974c267f"),
        (k16, 64, z, "1a807d272bbe5db1"),
        (k16, 128, z, "2269552ab0f85ca6"),
        (
            "88bca90e90875a7f0f79c384627bafb216f80a6f85920584c42fceb0be255daf1e",
            129,
            z,
            "5b78d3a43dfff1f1",
        ),
    ];
    for (k, t1, p, c) in rows {
        kat(&rc2(Some(t1)), k, p, c);
    }
    // The default effective length is the key's bits: rows 2, 3 and 7 again with no effectiveBits.
    kat(
        &rc2(None),
        "ffffffffffffffff",
        "ffffffffffffffff",
        "278b27e42e2f0d49",
    );
    kat(&rc2(None), k16, z, "2269552ab0f85ca6");
    assert_eq!(block_size(&rc2(None)).unwrap(), 8);
    assert_eq!(key_lengths(&rc2(None)), (1..=128).collect::<Vec<_>>());
}

#[test]
fn rc2_bounds_and_json() {
    for bad in [Some(0), Some(1025), Some(u16::MAX)] {
        assert!(matches!(rc2(bad).check(), Err(CryptError::Param(_))));
        assert!(matches!(
            new_block(&rc2(bad), &[1; 8]),
            Err(CryptError::Param(_))
        ));
    }
    for n in [0, 129, 300] {
        assert!(matches!(
            new_block(&rc2(None), &vec![1; n]),
            Err(CryptError::Param(_))
        ));
    }
    // 128-byte key: the default T1 is the 1024-bit maximum.
    assert!(new_block(&rc2(None), &[7; 128]).is_ok());
    assert!(new_block(&rc2(Some(1)), &[7; 1]).is_ok());
    let des = BlockSpec {
        effective_bits: Some(64),
        ..BlockSpec::new(CipherId::Des)
    };
    assert!(matches!(des.check(), Err(CryptError::Param(_))));

    let j = r#"{"cipher":"rc2","effectiveBits":40}"#;
    let s: BlockSpec = serde_json::from_str(j).unwrap();
    assert_eq!(s, rc2(Some(40)));
    assert_eq!(serde_json::to_string(&s).unwrap(), j);
    assert_eq!(
        serde_json::to_string(&rc2(None)).unwrap(),
        r#"{"cipher":"rc2"}"#
    );
}

/// FIPS-197 appendix C.1 (AES-128), https://nvlpubs.nist.gov/nistpubs/FIPS/NIST.FIPS.197-upd1.pdf: the standard
/// S-box handed in at run time gives standard AES.
#[test]
fn runtime_sbox_standard_aes() {
    let key = h("000102030405060708090a0b0c0d0e0f");
    for id in [CipherId::Aes, CipherId::Rijndael] {
        let c = new_block_with_sbox(&BlockSpec::new(id), &key, Some(&AES_SBOX)).unwrap();
        let mut b = h("00112233445566778899aabbccddeeff");
        c.encrypt_block(&mut b);
        assert_eq!(hex::encode(&b), "69c4e0d86a7b0430d8cdb78070b4c55a");
    }
}

/// A run-time S-box gives the same cipher as the same S-box written in the spec.
#[test]
fn runtime_sbox_matches_spec_sbox() {
    let mut rng = Rng(0x5b0c);
    for _ in 0..50 {
        let mut sbox: [u8; 256] = core::array::from_fn(|i| i as u8);
        for i in (1..256).rev() {
            sbox.swap(i, rng.below(i + 1));
        }
        let id = [CipherId::Aes, CipherId::Rijndael][rng.below(2)];
        let n = [16, 24, 32][rng.below(3)];
        let key = rng.bytes(n);
        let in_spec = BlockSpec {
            variant: Variant {
                sbox: Some(hex::encode(sbox)),
                ..Variant::default()
            },
            ..BlockSpec::new(id)
        };
        let a = new_block(&in_spec, &key).unwrap();
        let b = new_block_with_sbox(&BlockSpec::new(id), &key, Some(&sbox)).unwrap();
        let plain = rng.bytes(16);
        let (mut x, mut y) = (plain.clone(), plain.clone());
        a.encrypt_block(&mut x);
        b.encrypt_block(&mut y);
        assert_eq!(x, y);
        b.decrypt_block(&mut y);
        assert_eq!(y, plain);
    }
}

#[test]
fn runtime_sbox_refusals() {
    let key = [0u8; 16];
    for id in [
        CipherId::Twofish,
        CipherId::Des,
        CipherId::Rc2,
        CipherId::Sm4,
    ] {
        let n = key_lengths(&BlockSpec::new(id))[0];
        assert!(matches!(
            new_block_with_sbox(&BlockSpec::new(id), &key[..n], Some(&AES_SBOX)),
            Err(CryptError::Param(_))
        ));
        assert!(new_block_with_sbox(&BlockSpec::new(id), &key[..n], None).is_ok());
    }
    let mut not_perm = AES_SBOX;
    not_perm[0] = not_perm[1];
    assert!(matches!(
        new_block_with_sbox(&BlockSpec::new(CipherId::Aes), &key, Some(&not_perm)),
        Err(CryptError::Param(_))
    ));
    let twice = BlockSpec {
        variant: Variant {
            sbox: Some(hex::encode(AES_SBOX)),
            ..Variant::default()
        },
        ..BlockSpec::new(CipherId::Aes)
    };
    assert!(matches!(
        new_block_with_sbox(&twice, &key, Some(&AES_SBOX)),
        Err(CryptError::Param(_))
    ));
}

fn fuzz(seed: u64, rounds: usize) {
    let mut rng = Rng(seed);
    for _ in 0..rounds {
        let spec = rc2([None, Some(0), Some(1), Some(64), Some(1024), Some(1025)][rng.below(6)]);
        let key = {
            let n = rng.below(140);
            rng.bytes(n)
        };
        match new_block(&spec, &key) {
            Ok(c) => exercise(c.as_ref(), &mut rng),
            Err(CryptError::Param(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
        let mut sbox: [u8; 256] = core::array::from_fn(|_| rng.next() as u8);
        if rng.below(2) == 0 {
            sbox = core::array::from_fn(|i| i as u8);
            for i in (1..256).rev() {
                sbox.swap(i, rng.below(i + 1));
            }
        }
        let id = [CipherId::Aes, CipherId::Rijndael, CipherId::Rc2][rng.below(3)];
        let n = rng.below(40);
        match new_block_with_sbox(&BlockSpec::new(id), &rng.bytes(n), Some(&sbox)) {
            Ok(c) => exercise(c.as_ref(), &mut rng),
            Err(CryptError::Param(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
}

#[test]
fn fuzz_rc2_and_runtime_sbox() {
    fuzz(1, 3_000);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_rc2_and_runtime_sbox_long() {
    fuzz(2, 300_000);
}

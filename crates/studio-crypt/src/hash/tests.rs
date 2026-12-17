#![allow(clippy::unwrap_used, clippy::expect_used, clippy::type_complexity)]

use super::*;
use crate::hash::test_rng::TestRng;

fn hx(s: &str) -> Vec<u8> {
    hex::decode(s).unwrap()
}

const ALL: [HashId; 16] = [
    HashId::Md5,
    HashId::Sha1,
    HashId::Sha224,
    HashId::Sha256,
    HashId::Sha384,
    HashId::Sha512,
    HashId::Sha512_224,
    HashId::Sha512_256,
    HashId::Sha3_224,
    HashId::Sha3_256,
    HashId::Sha3_384,
    HashId::Sha3_512,
    HashId::Keccak256,
    HashId::Blake2b512,
    HashId::Blake2s256,
    HashId::Crc32,
];

/// Known answers. MD5: RFC 1321 A.5. SHA-1/2: FIPS 180-4 examples (NIST CSRC "Examples with Intermediate Values",
/// one-block "abc"). SHA-3: FIPS 202 examples (NIST CSRC, "abc"). Keccak-256 of "": the Keccak team's reference
/// (as used by Ethereum). BLAKE2b-512 / BLAKE2s-256 of "abc": RFC 7693 appendices A and B. CRC-32 check value of
/// "123456789": the catalogue of parametrised CRC algorithms (CRC-32/ISO-HDLC). All also checked against Python 3.14
/// hashlib/zlib (Keccak against pycryptodome).
#[test]
fn known_answers() {
    let cases: &[(HashId, &[u8], &str)] = &[
        (HashId::Md5, b"", "d41d8cd98f00b204e9800998ecf8427e"),
        (HashId::Md5, b"abc", "900150983cd24fb0d6963f7d28e17f72"),
        (
            HashId::Md5,
            b"message digest",
            "f96b697d7cb7938d525a2f31aaf161d0",
        ),
        (
            HashId::Sha1,
            b"abc",
            "a9993e364706816aba3e25717850c26c9cd0d89d",
        ),
        (
            HashId::Sha224,
            b"abc",
            "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7",
        ),
        (
            HashId::Sha256,
            b"abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            HashId::Sha256,
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
        (
            HashId::Sha384,
            b"abc",
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7",
        ),
        (
            HashId::Sha512,
            b"abc",
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
             2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        ),
        (
            HashId::Sha512_224,
            b"abc",
            "4634270f707b6a54daae7530460842e20e37ed265ceee9a43e8924aa",
        ),
        (
            HashId::Sha512_256,
            b"abc",
            "53048e2681941ef99b2e29b76b4c7dabe4c2d0c634fc6d46e0e2f13107e7af23",
        ),
        (
            HashId::Sha3_224,
            b"abc",
            "e642824c3f8cf24ad09234ee7d3c766fc9a3a5168d0c94ad73b46fdf",
        ),
        (
            HashId::Sha3_256,
            b"abc",
            "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532",
        ),
        (
            HashId::Sha3_384,
            b"abc",
            "ec01498288516fc926459f58e2c6ad8df9b473cb0fc08c2596da7cf0e49be4b298d88cea927ac7f539f1edf228376d25",
        ),
        (
            HashId::Sha3_512,
            b"abc",
            "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e\
             10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0",
        ),
        (
            HashId::Keccak256,
            b"",
            "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470",
        ),
        (
            HashId::Blake2b512,
            b"abc",
            "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d1\
             7d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923",
        ),
        (
            HashId::Blake2s256,
            b"abc",
            "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982",
        ),
        (HashId::Crc32, b"123456789", "cbf43926"),
    ];
    for (id, msg, want) in cases {
        assert_eq!(digest(*id, &[msg]), hx(want), "{id:?}");
        assert_eq!(output_len(*id), want.len() / 2, "{id:?}");
    }
}

#[test]
fn parts_are_concatenated() {
    for id in ALL {
        assert_eq!(
            digest(id, &[b"ab", b"", b"c"]),
            digest(id, &[b"abc"]),
            "{id:?}"
        );
        assert_eq!(digest(id, &[]), digest(id, &[b""]), "{id:?}");
    }
}

/// RFC 2202 test case 2 (MD5, SHA-1) and RFC 4231 test cases 2 and 6 (SHA-2, key longer than a block).
/// SHA3-256 and BLAKE2b-512 values were made with Python 3.14 `hmac` (independent implementation).
#[test]
fn hmac_known_answers() {
    let jefe: &[u8] = b"what do ya want for nothing?";
    let cases: &[(HashId, &[u8], &[u8], &str)] = &[
        (
            HashId::Md5,
            b"Jefe",
            jefe,
            "750c783e6ab0b503eaa86e310a5db738",
        ),
        (
            HashId::Sha1,
            b"Jefe",
            jefe,
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79",
        ),
        (
            HashId::Sha224,
            b"Jefe",
            jefe,
            "a30e01098bc6dbbf45690f3a7e9e6d0f8bbea2a39e6148008fd05e44",
        ),
        (
            HashId::Sha256,
            b"Jefe",
            jefe,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        ),
        (
            HashId::Sha384,
            b"Jefe",
            jefe,
            "af45d2e376484031617f78d2b58a6b1b9c7ef464f5a01b47e42ec3736322445e8e2240ca5e69e2c78b3239ecfab21649",
        ),
        (
            HashId::Sha512,
            b"Jefe",
            jefe,
            "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea250554\
             9758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737",
        ),
        (
            HashId::Sha256,
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
        (
            HashId::Sha3_256,
            b"key",
            b"The quick brown fox jumps over the lazy dog",
            "8c6e0683409427f8931711b10ca92a506eb1fafa48fadd66d76126f47ac2c333",
        ),
        (
            HashId::Blake2b512,
            b"key",
            b"The quick brown fox jumps over the lazy dog",
            "92294f92c0dfb9b00ec9ae8bd94d7e7d8a036b885a499f149dfe2fd2199394aa\
             af6b8894a1730cccb2cd050f9bcf5062a38b51b0dab33207f8ef35ae2c9df51b",
        ),
    ];
    for (id, key, msg, want) in cases {
        assert_eq!(hmac(*id, key, &[msg]).unwrap(), hx(want), "{id:?}");
    }
    assert!(matches!(
        hmac(HashId::Crc32, b"k", &[b"m"]),
        Err(CryptError::Param(_))
    ));
}

#[test]
fn serde_names() {
    let names: Vec<String> = ALL
        .iter()
        .map(|id| serde_json::to_string(id).unwrap())
        .collect();
    assert_eq!(
        names.join(","),
        r#""md5","sha1","sha224","sha256","sha384","sha512","sha512_224","sha512_256","sha3_224","sha3_256","sha3_384","sha3_512","keccak256","blake2b512","blake2s256","crc32""#
    );
    for id in ALL {
        let back: HashId = serde_json::from_str(&serde_json::to_string(&id).unwrap()).unwrap();
        assert_eq!(back, id);
    }
}

fn fuzz(rounds: usize) {
    let mut rng = TestRng::new(0x4841_5348);
    for _ in 0..rounds {
        let id = ALL[rng.below(ALL.len())];
        let key_len = rng.below(300);
        let key = rng.bytes(key_len);
        let msg_len = rng.below(600);
        let msg = rng.bytes(msg_len);
        let cut = rng.below(msg.len() + 1);
        let (a, b) = msg.split_at(cut);
        assert_eq!(digest(id, &[a, b]), digest(id, &[&msg]));
        assert_eq!(digest(id, &[&msg]).len(), output_len(id));
        if id != HashId::Crc32 {
            assert_eq!(
                hmac(id, &key, &[a, b]).unwrap(),
                hmac(id, &key, &[&msg]).unwrap()
            );
        }
    }
}

#[test]
fn fuzz_short() {
    fuzz(2_000);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_long() {
    fuzz(200_000);
}

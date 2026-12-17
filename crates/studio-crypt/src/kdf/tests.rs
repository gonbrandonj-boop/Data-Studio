#![allow(clippy::unwrap_used, clippy::expect_used, clippy::type_complexity)]

use super::*;
use crate::hash::test_rng::TestRng;

fn hx(s: &str) -> Vec<u8> {
    hex::decode(s).unwrap()
}

const L: Limits = Limits::DEFAULT;

/// RFC 5869 appendix A, test cases 1 (SHA-256), 3 (SHA-256, no salt or info) and 4 (SHA-1).
#[test]
fn hkdf_rfc5869() {
    let salt: Vec<u8> = (0..13).collect();
    let info: Vec<u8> = (0xf0..0xfa).collect();
    let cases = [
        (
            HashId::Sha256,
            vec![0x0b; 22],
            Some(salt.as_slice()),
            info.as_slice(),
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865",
        ),
        (
            HashId::Sha256,
            vec![0x0b; 22],
            None,
            &[][..],
            "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8",
        ),
        (
            HashId::Sha1,
            vec![0x0b; 11],
            Some(salt.as_slice()),
            info.as_slice(),
            "085a01ea1b10f36933068b56efa5ad81a4f14b822f5b091568a9cdd4f155fda2c22e422478d305f3f896",
        ),
    ];
    for (hash, ikm, salt, info, want) in cases {
        assert_eq!(
            hkdf(hash, &ikm, salt, info, 42).unwrap().as_slice(),
            hx(want)
        );
    }
    assert!(hkdf(HashId::Sha256, b"k", None, b"", 255 * 32).is_ok());
    assert!(matches!(
        hkdf(HashId::Sha256, b"k", None, b"", 255 * 32 + 1),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        hkdf(HashId::Sha256, b"k", None, b"", 0),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        hkdf(HashId::Crc32, b"k", None, b"", 4),
        Err(CryptError::Param(_))
    ));
}

/// RFC 6070 (PBKDF2-HMAC-SHA1) and RFC 7914 section 11 (PBKDF2-HMAC-SHA256).
#[test]
fn pbkdf2_vectors() {
    let cases: [(HashId, &[u8], &[u8], u32, &str); 7] = [
        (
            HashId::Sha1,
            b"password",
            b"salt",
            1,
            "0c60c80f961f0e71f3a9b524af6012062fe037a6",
        ),
        (
            HashId::Sha1,
            b"password",
            b"salt",
            2,
            "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957",
        ),
        (
            HashId::Sha1,
            b"password",
            b"salt",
            4096,
            "4b007901b765489abead49d926f721d065a429c1",
        ),
        (
            HashId::Sha1,
            b"passwordPASSWORDpassword",
            b"saltSALTsaltSALTsaltSALTsaltSALTsalt",
            4096,
            "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038",
        ),
        (
            HashId::Sha1,
            b"pass\0word",
            b"sa\0lt",
            4096,
            "56fa6aa75548099dcc37d7f03425e0c3",
        ),
        (
            HashId::Sha256,
            b"passwd",
            b"salt",
            1,
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783",
        ),
        (
            HashId::Sha256,
            b"Password",
            b"NaCl",
            80000,
            "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d",
        ),
    ];
    for (hash, pass, salt, rounds, want) in cases {
        let want = hx(want);
        assert_eq!(
            pbkdf2(hash, pass, salt, rounds, want.len(), &L)
                .unwrap()
                .as_slice(),
            want
        );
    }
    let tight = Limits {
        max_memory_bytes: 1 << 20,
        max_iterations: 4095,
        cancel: None,
    };
    assert!(matches!(
        pbkdf2(HashId::Sha1, b"p", b"s", 4096, 20, &tight),
        Err(CryptError::Param(_))
    ));
    assert!(
        matches!(
            pbkdf2(HashId::Sha1, b"p", b"s", 2048, 21, &tight),
            Err(CryptError::Param(_))
        ),
        "2 blocks"
    );
    assert!(matches!(
        pbkdf2(HashId::Sha1, b"p", b"s", 1, (1 << 20) + 1, &tight),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pbkdf2(HashId::Sha1, b"p", b"s", 0, 20, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pbkdf2(HashId::Crc32, b"p", b"s", 1, 4, &L),
        Err(CryptError::Param(_))
    ));
}

/// PBKDF1-SHA1 "password" / 78578E5A5D63CB06 / 1000 / 16: the vector in pycryptodome's test suite (from
/// di-mgt.com.au's KDF page); PBKDF1-MD5 made with pycryptodome `Crypto.Protocol.KDF.PBKDF1`.
#[test]
fn pbkdf1_vectors() {
    let k = pbkdf1(
        HashId::Sha1,
        b"password",
        &hx("78578E5A5D63CB06"),
        1000,
        16,
        &L,
    )
    .unwrap();
    assert_eq!(k.as_slice(), hx("dc19847e05c64d2faf10ebfb4a3d2a20"));
    let k = pbkdf1(HashId::Md5, b"password", b"saltsalt", 3, 16, &L).unwrap();
    assert_eq!(k.as_slice(), hx("75071699c61da456a8e98e68221277e2"));
    assert!(matches!(
        pbkdf1(HashId::Sha1, b"p", b"s", 1, 21, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pbkdf1(HashId::Sha256, b"p", b"s", 1, 16, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pbkdf1(HashId::Sha1, b"p", b"s", 0, 16, &L),
        Err(CryptError::Param(_))
    ));
    let tight = Limits {
        max_memory_bytes: 1 << 20,
        max_iterations: 10,
        cancel: None,
    };
    assert!(matches!(
        pbkdf1(HashId::Sha1, b"p", b"s", 11, 16, &tight),
        Err(CryptError::Param(_))
    ));
}

/// Count 1: OpenSSL 3.5.9 `openssl enc -aes-256-cbc -md <md> -S 0102030405060708 -pass pass:password -P` and
/// `openssl enc -des-ede3-cbc -md sha256 -nosalt -pass pass:password -P`. Count 1000: Python hashlib re-run of the
/// algorithm (OpenSSL's CLI has no count option).
#[test]
fn evp_bytes_to_key_vectors() {
    let salt = Some([1, 2, 3, 4, 5, 6, 7, 8]);
    let cases = [
        (
            HashId::Md5,
            salt,
            1,
            32,
            16,
            "e7b0971e52ca5cc8d0539fb3412f6316f7ba2e6ee293d9f3457b99436b51ce02",
            "8d450e2ed75a84a923d4eac9fe49226b",
        ),
        (
            HashId::Sha256,
            salt,
            1,
            32,
            16,
            "2435177f1410536baad2acc155c0f94783d58384573cb0f72157443606285d3f",
            "f96efc044e0f1613bf324245c95e7411",
        ),
        (
            HashId::Sha256,
            None,
            1,
            24,
            8,
            "5e884898da28047151d0e56f8dc6292773603d0d6aabbdd6",
            "2a11ef721d1542d8",
        ),
        (
            HashId::Sha1,
            salt,
            1000,
            32,
            16,
            "87dfb26daf45f63f1ac78f033186d5eacc2a5efb934c3329cd69d3cde7f3d792",
            "c81ffac4a2c2bf9d08d9a15cbb39854f",
        ),
    ];
    for (hash, salt, count, kl, il, key, iv) in cases {
        let (k, i) = evp_bytes_to_key(hash, b"password", salt, count, kl, il, &L).unwrap();
        assert_eq!((k.to_vec(), i.to_vec()), (hx(key), hx(iv)), "{hash:?}");
    }
    let (k, i) = evp_bytes_to_key(HashId::Md5, b"p", None, 1, 16, 0, &L).unwrap();
    assert_eq!((k.len(), i.len()), (16, 0));
    assert!(matches!(
        evp_bytes_to_key(HashId::Md5, b"p", None, 1, 0, 0, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        evp_bytes_to_key(HashId::Md5, b"p", None, 0, 16, 0, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        evp_bytes_to_key(HashId::Md5, b"p", None, 1, usize::MAX, 1, &L),
        Err(CryptError::Param(_))
    ));
}

/// RFC 7914 section 12, all three vectors (the 1 GiB fourth one is over the default limits by design).
#[test]
fn scrypt_rfc7914() {
    let cases: [(&[u8], &[u8], u64, u32, u32, &str); 3] = [
        (
            b"",
            b"",
            16,
            1,
            1,
            "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906",
        ),
        (
            b"password",
            b"NaCl",
            1024,
            8,
            16,
            "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b3731622eaf30d92e22a3886ff109279d9830dac727afb94a83ee6d8360cbdfa2cc0640",
        ),
        (
            b"pleaseletmein",
            b"SodiumChloride",
            16384,
            8,
            1,
            "7023bdcb3afd7348461c06cd81fd38ebfda8fbba904f8e3ea9b543f6545da1f2d5432955613f0fcf62d49705242a9af9e61e85dc0d651e40dfcf017b45575887",
        ),
    ];
    for (pass, salt, n, r, p, want) in cases {
        assert_eq!(
            scrypt(pass, salt, n, r, p, 64, &L).unwrap().as_slice(),
            hx(want)
        );
    }
    // RFC 7914's fourth vector needs 1 GiB: refused before allocating.
    assert!(matches!(
        scrypt(b"pleaseletmein", b"SodiumChloride", 1 << 20, 8, 1, 64, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        scrypt(b"p", b"s", 1000, 1, 1, 64, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        scrypt(b"p", b"s", 1, 1, 1, 64, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        scrypt(b"p", b"s", 16, 0, 1, 64, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        scrypt(b"p", b"s", 1 << 62, u32::MAX, u32::MAX, 64, &L),
        Err(CryptError::Param(_))
    ));
}

/// bcrypt's Base64 (alphabet `./A-Za-z0-9`, no padding), for reading the published hash strings.
fn bcrypt_b64(s: &str) -> Vec<u8> {
    const ABC: &[u8] = b"./ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::new();
    for c in s.bytes() {
        bits = bits << 6 | ABC.iter().position(|&a| a == c).unwrap() as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    out
}

/// Openwall crypt_blowfish's test vectors (`wrapper.c`, the `$2a$05$` rows), also reproduced with Python `bcrypt`
/// 5.x, and a differential check against the `bcrypt` crate at cost 4 for a range of password lengths.
#[test]
fn bcrypt_vectors() {
    let cases: [(&str, &[u8]); 5] = [
        ("$2a$05$CCCCCCCCCCCCCCCCCCCCC.E5YPO9kmyuRGyh0XouQYb4YMJKvyOeW", b"U*U"),
        ("$2a$05$CCCCCCCCCCCCCCCCCCCCC.VGOzA784oUp/Z0DY336zx7pLYAy0lwK", b"U*U*"),
        ("$2a$05$XXXXXXXXXXXXXXXXXXXXXOAcXxm9kjPGEMsLznoKqmqw7tc8WCx4a", b"U*U*U"),
        (
            "$2a$05$abcdefghijklmnopqrstuu5s2v8.iXieOjg/.AySBTTZIIVFJeBui",
            b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789chars after 72 are ignored",
        ),
        ("$2a$05$CCCCCCCCCCCCCCCCCCCCC.7uG0VCzI2bS7j6ymqJi9CdcdxiRTWNy", b""),
    ];
    for (hash, pass) in cases {
        let salt: [u8; 16] = bcrypt_b64(&hash[7..29]).try_into().unwrap();
        let want = bcrypt_b64(&hash[29..]);
        assert_eq!(want.len(), 23);
        assert_eq!(
            bcrypt(pass, 5, &salt, &L).unwrap().as_slice(),
            want,
            "{hash}"
        );
    }
    let salt = [0x5au8; 16];
    for len in [1usize, 7, 71, 72] {
        let pass = vec![b'p'; len];
        let parts = ::bcrypt::hash_with_salt(&pass, 4, salt).unwrap();
        let s = parts.format_for_version(::bcrypt::Version::TwoB);
        assert_eq!(
            bcrypt(&pass, 4, &salt, &L).unwrap().as_slice(),
            bcrypt_b64(&s[29..]),
            "len {len}"
        );
    }
    assert!(matches!(
        bcrypt(b"p", 3, &salt, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        bcrypt(b"p", 32, &salt, &L),
        Err(CryptError::Param(_))
    ));
    assert!(
        matches!(bcrypt(b"p", 24, &salt, &L), Err(CryptError::Param(_))),
        "2^24 > 10 000 000"
    );
}

/// OpenBSD's bcrypt_pbkdf regression vectors (as carried in the `bcrypt-pbkdf` crate's tests).
#[test]
fn bcrypt_pbkdf_openbsd() {
    let cases: [(&[u8], &[u8], u32, &str); 5] = [
        (
            b"password",
            b"salt",
            4,
            "5bbf0cc293587f1c3635555c27796598d47e579071bf427e9d8fbe842aba34d9",
        ),
        (b"password", b"\0", 4, "c12b566235eee04c212598970a579a67"),
        (b"\0", b"salt", 4, "6051be18c2f4f82cbf0efee5471b4bb9"),
        (
            b"password\0",
            b"salt\0",
            4,
            "7410e44cf4fa07bfaac8a928b1727fac001375e7bf7384370f48efd121743050",
        ),
        (
            b"pass\0wor",
            b"sa\0l",
            4,
            "c2bffd9db38f6569efef4372f4de83c0",
        ),
    ];
    for (pass, salt, rounds, want) in cases {
        let want = hx(want);
        assert_eq!(
            bcrypt_pbkdf(pass, salt, rounds, want.len(), &L)
                .unwrap()
                .as_slice(),
            want
        );
    }
    assert!(matches!(
        bcrypt_pbkdf(b"", b"s", 1, 16, &L),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        bcrypt_pbkdf(b"p", b"s", 1, 1025, &L),
        Err(CryptError::Param(_))
    ));
    let tight = Limits {
        max_memory_bytes: 1 << 20,
        max_iterations: 7,
        cancel: None,
    };
    assert!(matches!(
        bcrypt_pbkdf(b"p", b"s", 4, 64, &tight),
        Err(CryptError::Param(_))
    ));
}

/// RFC 9106 section 5 (version 0x13) and the reference implementation's `kats/argon2{d,i,id}` files for version
/// 0x10 (phc-winner-argon2): password 32×01, salt 16×02, secret 8×03, AD 12×04, 32 KiB, 3 passes, 4 lanes.
#[test]
fn argon2_vectors() {
    let cases = [
        (
            Argon2Type::Argon2d,
            Argon2Version::V0x10,
            "96a9d4e5a1734092c85e29f410a45914a5dd1f5cbf08b2670da68a0285abf32b",
        ),
        (
            Argon2Type::Argon2i,
            Argon2Version::V0x10,
            "87aeedd6517ab830cd9765cd8231abb2e647a5dee08f7c05e02fcb763335d0fd",
        ),
        (
            Argon2Type::Argon2id,
            Argon2Version::V0x10,
            "b64615f07789b66b645b67ee9ed3b377ae350b6bfcbb0fc95141ea8f322613c0",
        ),
        (
            Argon2Type::Argon2d,
            Argon2Version::V0x13,
            "512b391b6f1162975371d30919734294f868e3be3984f3c1a13a4db9fabe4acb",
        ),
        (
            Argon2Type::Argon2i,
            Argon2Version::V0x13,
            "c814d9d1dc7f37aa13f0d77f2494bda1c8de6b016dd388d29952a4c4672b6ce8",
        ),
        (
            Argon2Type::Argon2id,
            Argon2Version::V0x13,
            "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659",
        ),
    ];
    for (variant, version, want) in cases {
        let params = Argon2Params {
            variant,
            version,
            memory_kib: 32,
            iterations: 3,
            parallelism: 4,
        };
        let out = argon2(
            &params,
            &[1; 32],
            &[2; 16],
            Some(&[3; 8]),
            Some(&[4; 12]),
            32,
            &L,
        )
        .unwrap();
        assert_eq!(out.as_slice(), hx(want), "{variant:?} {version:?}");
    }
    let p = Argon2Params {
        variant: Argon2Type::Argon2id,
        version: Argon2Version::V0x13,
        memory_kib: 512 * 1024,
        iterations: 1,
        parallelism: 1,
    };
    assert!(
        matches!(
            argon2(&p, b"p", &[0; 16], None, None, 32, &L),
            Err(CryptError::Param(_))
        ),
        "512 MiB"
    );
    let p = Argon2Params {
        memory_kib: 64,
        iterations: 200_000,
        ..p
    };
    assert!(
        matches!(
            argon2(&p, b"p", &[0; 16], None, None, 32, &L),
            Err(CryptError::Param(_))
        ),
        "work"
    );
    let p = Argon2Params { iterations: 1, ..p };
    assert!(
        matches!(
            argon2(&p, b"p", &[0; 7], None, None, 32, &L),
            Err(CryptError::Param(_))
        ),
        "short salt"
    );
    assert!(matches!(
        argon2(&p, b"p", &[0; 16], None, Some(&[0; 33]), 32, &L),
        Err(CryptError::Param(_))
    ));
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(
        json,
        r#"{"variant":"argon2id","version":"v0x13","memoryKib":64,"iterations":1,"parallelism":1}"#
    );
    assert_eq!(serde_json::from_str::<Argon2Params>(&json).unwrap(), p);
}

fn fuzz(rounds: usize) {
    let mut rng = TestRng::new(0x4B44_4630);
    let small = Limits {
        max_memory_bytes: 1 << 20,
        max_iterations: 2_000,
        cancel: None,
    };
    let hashes = [
        HashId::Md5,
        HashId::Sha1,
        HashId::Sha256,
        HashId::Sha3_512,
        HashId::Blake2s256,
        HashId::Crc32,
    ];
    for _ in 0..rounds {
        let hash = hashes[rng.below(hashes.len())];
        let pass_len = rng.below(80);
        let pass = rng.bytes(pass_len);
        let salt_len = rng.below(40);
        let salt = rng.bytes(salt_len);
        let len = rng.below(300);
        let count = rng.below(40) as u32;
        let _ = hkdf(hash, &pass, Some(&salt), &salt, len);
        let _ = pbkdf1(hash, &pass, &salt, count, len % 25, &small);
        if let Ok(k) = pbkdf2(hash, &pass, &salt, count, len, &small) {
            assert_eq!(k.len(), len);
        }
        let mut salt8 = [0u8; 8];
        salt8.copy_from_slice(&rng.bytes(8));
        if let Ok((k, i)) =
            evp_bytes_to_key(hash, &pass, Some(salt8), count, len / 2, len % 17, &small)
        {
            assert_eq!((k.len(), i.len()), (len / 2, len % 17));
        }
        let _ = scrypt(
            &pass,
            &salt,
            1 << rng.below(6),
            1 + rng.below(3) as u32,
            1 + rng.below(2) as u32,
            len,
            &small,
        );
        let _ = bcrypt_pbkdf(&pass, &salt, count % 3, len % 70, &small);
        let _ = bcrypt(&pass, 4, &[count as u8; 16], &small);
        let params = Argon2Params {
            variant: [
                Argon2Type::Argon2d,
                Argon2Type::Argon2i,
                Argon2Type::Argon2id,
            ][rng.below(3)],
            version: [Argon2Version::V0x10, Argon2Version::V0x13][rng.below(2)],
            memory_kib: rng.below(40) as u32,
            iterations: rng.below(3) as u32,
            parallelism: rng.below(3) as u32,
        };
        let _ = argon2(&params, &pass, &salt, Some(&salt), Some(&pass), len, &small);
    }
}

#[test]
fn fuzz_short() {
    fuzz(300);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_long() {
    fuzz(30_000);
}

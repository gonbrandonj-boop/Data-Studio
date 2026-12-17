use studio_crypt::kdf as dkdf;
use studio_crypt::wrap;

use super::*;

fn run_with<'a>(ctx: &'a Context<'a>) -> Run<'a> {
    Run::new(ctx, &[])
}

fn role(bytes: &[u8]) -> Vec<(String, Zeroizing<Vec<u8>>)> {
    vec![("key".into(), Zeroizing::new(bytes.to_vec()))]
}

fn of(steps: &[KeyStep], roles: &[(String, Zeroizing<Vec<u8>>)]) -> Vec<u8> {
    let ctx = Context::new(roles, "data.sah");
    let names: Vec<String> = roles.iter().map(|(n, _)| n.clone()).collect();
    steps_ok(
        steps,
        &Names {
            roles: &names,
            params: &[],
        },
        &mut Cost::default(),
        0,
    )
    .unwrap();
    run_steps(
        steps,
        &run_with(&ctx),
        b"0123456789abcdef0123456789abcdef",
        false,
    )
    .unwrap()
    .to_vec()
}

fn key() -> KeyStep {
    KeyStep::Bytes {
        bytes: Bytes::Role { role: "key".into() },
    }
}

fn salt() -> Bytes {
    Bytes::Hex {
        hex: "00112233445566778899aabbccddeeff".into(),
    }
}

/// Every KDF step gives what `studio_crypt` gives for the same input.
#[test]
fn every_kdf_step_is_studio_crypts() {
    let pass = b"a password";
    let roles = role(pass);
    let s = hex::decode("00112233445566778899aabbccddeeff").unwrap();
    let lim = &LIMITS;
    let cases: Vec<(KeyStep, Vec<u8>)> = vec![
        (
            KeyStep::Hash {
                hash: HashId::Sha3_256,
                before: None,
                after: None,
            },
            studio_crypt::hash::digest(HashId::Sha3_256, &[pass]),
        ),
        (
            KeyStep::Hmac {
                hash: HashId::Sha512,
                key: Some(salt()),
                message: None,
            },
            studio_crypt::hash::hmac(HashId::Sha512, &s, &[pass]).unwrap(),
        ),
        (
            KeyStep::Hkdf {
                hash: HashId::Sha384,
                salt: Some(salt()),
                info: None,
                len: 40,
            },
            dkdf::hkdf(HashId::Sha384, pass, Some(&s), &[], 40)
                .unwrap()
                .to_vec(),
        ),
        (
            KeyStep::Pbkdf1 {
                hash: HashId::Sha1,
                salt: salt(),
                rounds: 100,
                len: 20,
            },
            dkdf::pbkdf1(HashId::Sha1, pass, &s, 100, 20, lim)
                .unwrap()
                .to_vec(),
        ),
        (
            KeyStep::Pbkdf2 {
                prf: HashId::Sha512,
                salt: salt(),
                rounds: 50,
                len: 64,
            },
            dkdf::pbkdf2(HashId::Sha512, pass, &s, 50, 64, lim)
                .unwrap()
                .to_vec(),
        ),
        (
            KeyStep::Scrypt {
                salt: salt(),
                n: 16,
                r: 1,
                p: 1,
                len: 32,
            },
            dkdf::scrypt(pass, &s, 16, 1, 1, 32, lim).unwrap().to_vec(),
        ),
        (
            KeyStep::Bcrypt {
                salt: salt(),
                cost: 4,
            },
            dkdf::bcrypt(pass, 4, &s.clone().try_into().unwrap(), lim)
                .unwrap()
                .to_vec(),
        ),
        (
            KeyStep::BcryptPbkdf {
                salt: salt(),
                rounds: 2,
                len: 32,
            },
            dkdf::bcrypt_pbkdf(pass, &s, 2, 32, lim).unwrap().to_vec(),
        ),
        (
            KeyStep::Argon2 {
                params: Argon2Params {
                    variant: dkdf::Argon2Type::Argon2id,
                    version: dkdf::Argon2Version::V0x13,
                    memory_kib: 64,
                    iterations: 1,
                    parallelism: 1,
                },
                salt: salt(),
                secret: None,
                ad: None,
                len: 32,
            },
            dkdf::argon2(
                &Argon2Params {
                    variant: dkdf::Argon2Type::Argon2id,
                    version: dkdf::Argon2Version::V0x13,
                    memory_kib: 64,
                    iterations: 1,
                    parallelism: 1,
                },
                pass,
                &s,
                None,
                None,
                32,
                lim,
            )
            .unwrap()
            .to_vec(),
        ),
        (
            KeyStep::Evp {
                hash: HashId::Md5,
                salt: Some(Bytes::Hex {
                    hex: "0102030405060708".into(),
                }),
                count: 3,
                len: 48,
            },
            dkdf::evp_bytes_to_key(
                HashId::Md5,
                pass,
                Some([1, 2, 3, 4, 5, 6, 7, 8]),
                3,
                48,
                0,
                lim,
            )
            .unwrap()
            .0
            .to_vec(),
        ),
    ];
    for (step, want) in cases {
        assert_eq!(of(&[key(), step.clone()], &roles), want, "{step:?}");
    }
}

#[test]
fn byte_steps_and_roles_join() {
    let roles = vec![
        ("key".to_string(), Zeroizing::new(vec![1u8, 2, 3, 4])),
        ("b".to_string(), Zeroizing::new(vec![9u8, 8, 7, 6])),
    ];
    let got = |s: Vec<KeyStep>| of(&s, &roles);
    assert_eq!(got(vec![key(), KeyStep::Reverse]), [4, 3, 2, 1]);
    assert_eq!(
        got(vec![key(), KeyStep::ByteSwap { width: 2 }]),
        [2, 1, 4, 3]
    );
    assert_eq!(got(vec![key(), KeyStep::Rotate { bits: 1 }]), [2, 4, 6, 8]);
    assert_eq!(
        got(vec![
            key(),
            KeyStep::Add {
                with: Bytes::Hex { hex: "ff".into() }
            }
        ]),
        [0, 1, 2, 3]
    );
    assert_eq!(got(vec![key(), KeyStep::Slice { at: 1, len: 2 }]), [2, 3]);
    assert_eq!(
        got(vec![KeyStep::Concat {
            roles: vec!["b".into(), "key".into()]
        }]),
        [9, 8, 7, 6, 1, 2, 3, 4]
    );
    assert_eq!(
        got(vec![KeyStep::Interleave {
            roles: vec!["key".into(), "b".into()],
            unit: 1,
        }]),
        [1, 9, 2, 8, 3, 7, 4, 6]
    );
    let text = |t: &str| {
        vec![KeyStep::Bytes {
            bytes: Bytes::Text { text: t.into() },
        }]
    };
    let mut s = text(r#"{"keys": {"sah": "abc", "n": 5}}"#);
    s.push(KeyStep::Field {
        pointer: Some("/keys/sah".into()),
        ini: None,
    });
    assert_eq!(got(s), b"abc");
    let mut s = text("[x]\na=1\n[Crypt]\n Key = \"secret\"\n");
    s.push(KeyStep::Field {
        pointer: None,
        ini: Some("crypt.key".into()),
    });
    assert_eq!(got(s), b"secret");
    let mut s = text("00ff10");
    s.push(KeyStep::Read { form: KeyForm::Hex });
    assert_eq!(got(s), [0, 0xff, 0x10]);
    let mut s = text("pw");
    s.push(KeyStep::Read {
        form: KeyForm::Password {
            encoding: TextEncoding::Utf16Le,
        },
    });
    assert_eq!(got(s), [b'p', 0, b'w', 0]);
}

#[test]
fn names_hash_by_name_or_path_in_any_encoding() {
    let roles = role(b"k");
    let ctx = Context {
        path: "Data/data.sah",
        ..Context::new(&roles, "data.sah")
    };
    let run = run_with(&ctx);
    let name = |of, encoding| Bytes::Name {
        prefix: "/".into(),
        case: NameCase::Upper,
        of,
        encoding,
    };
    assert_eq!(
        &bytes_of(&name(NameOf::Path, TextEncoding::Utf8), &run, &[]).unwrap()[..],
        b"/DATA/DATA.SAH"
    );
    assert_eq!(
        &bytes_of(&name(NameOf::Name, TextEncoding::Utf16Be), &run, &[]).unwrap()[..],
        [
            0, b'/', 0, b'D', 0, b'A', 0, b'T', 0, b'A', 0, b'.', 0, b'S', 0, b'A', 0, b'H'
        ]
    );
}

#[test]
fn keys_unwrap_with_aes_kw_and_kwp_and_a_wrong_kek_is_refused() {
    let kek = [3u8; 16];
    let key = [9u8; 32];
    for (algo, wrapped) in [
        (UnwrapAlgo::AesKw, wrap::aes_kw_wrap(&kek, &key).unwrap()),
        (UnwrapAlgo::AesKwp, wrap::aes_kwp_wrap(&kek, &key).unwrap()),
    ] {
        let roles = vec![
            ("key".to_string(), Zeroizing::new(wrapped)),
            ("kek".to_string(), Zeroizing::new(kek.to_vec())),
        ];
        let steps = [
            key_step(),
            KeyStep::Unwrap {
                algo,
                with: "kek".into(),
                key: Vec::new(),
                password: None,
                label: None,
                len: Some(32),
            },
        ];
        assert_eq!(of(&steps, &roles), key);
        let wrong = vec![
            roles[0].clone(),
            ("kek".to_string(), Zeroizing::new(vec![4u8; 16])),
        ];
        let ctx = Context::new(&wrong, "data.sah");
        assert!(run_steps(&steps, &run_with(&ctx), &[], false).is_err());
    }
}

fn key_step() -> KeyStep {
    key()
}

#[test]
fn a_key_decrypted_under_another_key_reads() {
    let plain = [0x5Au8; 32];
    let kek = [1u8; 16];
    let iv = [2u8; 16];
    let r = decrypt_recipe(&aes(), Mode::Cbc, None, None);
    let sealed = r
        .encrypt(
            &iv,
            &[],
            &|_| Some((Zeroizing::new(kek.to_vec()), None)),
            &plain,
        )
        .unwrap();
    // The IV in the file is the recipe's own new one: the step reads it from its IV steps instead.
    let (file_iv, ct) = sealed.split_at(16);
    let roles = vec![
        ("key".to_string(), Zeroizing::new(ct.to_vec())),
        ("kek".to_string(), Zeroizing::new(kek.to_vec())),
    ];
    let step = |k: u8| KeyStep::Decrypt {
        cipher: aes(),
        mode: Mode::Cbc,
        key: vec![KeyStep::Bytes {
            bytes: Bytes::Hex {
                hex: hex::encode([k; 16]),
            },
        }],
        iv: vec![KeyStep::Bytes {
            bytes: Bytes::Hex {
                hex: hex::encode(file_iv),
            },
        }],
        padding: None,
        tag_len: None,
    };
    assert_eq!(of(&[key(), step(1)], &roles), plain);
    let ctx = Context::new(&roles, "data.sah");
    // The IV is random: about once in 256 runs the wrong key's last block ends in a valid padding, and the step reads.
    let wrong = run_steps(&[key(), step(7)], &run_with(&ctx), &[], false);
    assert!(!wrong.is_ok_and(|k| k[..] == plain[..]));
}

#[test]
fn absurd_steps_are_refused_before_running() {
    let roles = ["key".to_string()];
    let names = Names {
        roles: &roles,
        params: &[],
    };
    let bad = [
        KeyStep::Scrypt {
            salt: salt(),
            n: 1 << 40,
            r: 8,
            p: 1,
            len: 32,
        },
        KeyStep::Scrypt {
            salt: salt(),
            n: 3,
            r: 8,
            p: 1,
            len: 32,
        },
        KeyStep::Bcrypt {
            salt: salt(),
            cost: 31,
        },
        KeyStep::Argon2 {
            params: Argon2Params {
                variant: dkdf::Argon2Type::Argon2id,
                version: dkdf::Argon2Version::V0x13,
                memory_kib: u32::MAX,
                iterations: 1,
                parallelism: 1,
            },
            salt: salt(),
            secret: None,
            ad: None,
            len: 32,
        },
        KeyStep::Pbkdf2 {
            prf: HashId::Sha512,
            salt: salt(),
            rounds: MAX_ROUNDS,
            len: 1024,
        },
        KeyStep::Hkdf {
            hash: HashId::Md5,
            salt: None,
            info: None,
            len: 0,
        },
        KeyStep::Unwrap {
            algo: UnwrapAlgo::RsaPkcs1,
            with: "key".into(),
            key: Vec::new(),
            password: None,
            label: None,
            len: None,
        },
        KeyStep::Take { from: 4, to: 2 },
        KeyStep::Field {
            pointer: None,
            ini: None,
        },
    ];
    for s in bad {
        assert!(
            steps_ok(&[key(), s.clone()], &names, &mut Cost::default(), 0).is_err(),
            "{s:?}"
        );
    }
}

/// OpenSSL's `EVP_BytesToKey` by its rule: `D_i = H^count(D_{i-1} || pass || salt)`.
fn evp_by_hand(pass: &[u8], salt: &[u8], count: u32, len: usize) -> Vec<u8> {
    let md5 = |parts: &[&[u8]]| studio_crypt::hash::digest(HashId::Md5, parts);
    let (mut out, mut last) = (Vec::new(), Vec::new());
    while out.len() < len {
        last = md5(&[&last, pass, salt]);
        for _ in 1..count {
            last = md5(&[&last]);
        }
        out.extend_from_slice(&last);
    }
    out.truncate(len);
    out
}

/// EVP with more than one round takes a salt of any length (none, OpenSSL's 8 bytes, or other).
#[test]
fn evp_takes_any_count_with_any_salt() {
    let pass = b"a password";
    let roles = role(pass);
    for salt in [
        "",
        "0102030405",
        "0102030405060708",
        "00112233445566778899aabbccddeeff",
    ] {
        for count in [1, 2, 7] {
            let step = KeyStep::Evp {
                hash: HashId::Md5,
                salt: (!salt.is_empty()).then(|| Bytes::Hex { hex: salt.into() }),
                count,
                len: 40,
            };
            let want = evp_by_hand(pass, &hex::decode(salt).unwrap(), count, 40);
            assert_eq!(of(&[key(), step], &roles), want, "{salt} {count}");
        }
    }
}

/// A cancelled open stops at its next key step, a KDF's rounds included, and says so.
#[test]
fn a_cancelled_open_stops_its_key_steps() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let roles = role(b"a password");
    let ctx = Context::new(&roles, "data.sah");
    let flag = Arc::new(AtomicBool::new(false));
    let steps = [
        key(),
        KeyStep::Evp {
            hash: HashId::Md5,
            salt: Some(salt()),
            count: 3,
            len: 32,
        },
    ];
    let file = b"0123456789abcdef";
    let _scope = super::super::budget::cancel_scope(&flag);
    assert!(run_steps(&steps, &run_with(&ctx), file, false).is_ok());
    flag.store(true, Ordering::Relaxed);
    let err = run_steps(&steps, &run_with(&ctx), file, false).unwrap_err();
    assert!(err.contains(super::super::budget::CANCELLED), "{err}");
    // The KDF itself is handed the flag: a PBKDF2 of many rounds refuses at once.
    let lim = super::super::budget::with_limits(|l| {
        dkdf::pbkdf2(HashId::Sha256, b"p", b"salt", 1_000_000, 32, l).is_err()
    });
    assert!(lim);
}

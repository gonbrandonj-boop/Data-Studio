#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use super::*;
use crate::hash::test_rng::TestRng;

const L: Limits = Limits::DEFAULT;

fn is_param<T>(r: Result<T>) -> bool {
    matches!(r, Err(CryptError::Param(_)))
}

fn cancelled<T>(r: Result<T>) -> bool {
    matches!(r, Err(CryptError::Param(m)) if m == "cancelled")
}

/// The hand-written PBKDF2 loop equals the `pbkdf2` crate for every hash, random passwords, salts, rounds, lengths.
#[test]
fn pbkdf2_matches_crate() {
    let mut rng = TestRng::new(0x5042_4b44);
    let hashes = [
        HashId::Md5,
        HashId::Sha1,
        HashId::Sha224,
        HashId::Sha256,
        HashId::Sha384,
        HashId::Sha512,
        HashId::Sha512_224,
        HashId::Sha512_256,
        HashId::Sha3_256,
        HashId::Sha3_512,
        HashId::Keccak256,
        HashId::Blake2b512,
        HashId::Blake2s256,
    ];
    for i in 0..400 {
        let h = hashes[i % hashes.len()];
        let (pl, sl) = (rng.below(150), rng.below(40));
        let (pass, salt) = (rng.bytes(pl), rng.bytes(sl));
        let rounds = 1 + rng.below(if i % 50 == 0 { 5000 } else { 40 }) as u32;
        let len = 1 + rng.below(200);
        let ours = pbkdf2(h, &pass, &salt, rounds, len, &L).unwrap();
        let mut theirs = vec![0u8; len];
        with_digest!(h, D => {
            ::pbkdf2::pbkdf2::<SimpleHmac<D>>(&pass, &salt, rounds, &mut theirs).unwrap();
        }, crc32 => unreachable!());
        assert_eq!(ours.as_slice(), theirs, "{h:?} rounds {rounds} len {len}");
    }
}

/// A set flag stops every KDF before it works.
#[test]
fn cancel_flag_set_before() {
    let flag = AtomicBool::new(true);
    let l = L.with_cancel(&flag);
    let a = Argon2Params {
        variant: Argon2Type::Argon2id,
        version: Argon2Version::V0x13,
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };
    assert!(cancelled(pbkdf1(HashId::Sha1, b"p", b"s", 10, 16, &l)));
    assert!(cancelled(pbkdf2(HashId::Sha256, b"p", b"s", 10, 32, &l)));
    assert!(cancelled(evp_bytes_to_key(
        HashId::Md5,
        b"p",
        None,
        2,
        16,
        16,
        &l
    )));
    assert!(cancelled(scrypt(b"p", b"s", 16, 1, 1, 32, &l)));
    assert!(cancelled(bcrypt(b"p", 4, &[0; 16], &l)));
    assert!(cancelled(bcrypt_pbkdf(b"p", b"s", 1, 32, &l)));
    assert!(cancelled(argon2(
        &a,
        b"password",
        b"saltsalt",
        None,
        None,
        32,
        &l
    )));
    flag.store(false, std::sync::atomic::Ordering::Relaxed);
    assert!(pbkdf2(HashId::Sha256, b"p", b"s", 10, 32, &l).is_ok());
}

/// A flag set from another thread stops a long derivation within milliseconds.
#[test]
fn cancel_flag_set_while_running() {
    type Run = fn(&Limits) -> bool;
    let runs: [(&str, Run); 4] = [
        ("pbkdf2", |l| {
            cancelled(pbkdf2(HashId::Sha256, b"p", b"s", 15_000_000, 32, l))
        }),
        ("pbkdf1", |l| {
            cancelled(pbkdf1(
                HashId::Sha1,
                b"p",
                b"s",
                u32::MAX,
                20,
                &Limits {
                    max_iterations: u64::MAX,
                    ..*l
                },
            ))
        }),
        ("evp", |l| {
            cancelled(evp_bytes_to_key(
                HashId::Sha1,
                b"p",
                None,
                15_000_000,
                16,
                0,
                l,
            ))
        }),
        ("bcrypt", |l| cancelled(bcrypt(b"p", 15, &[0; 16], l))),
    ];
    for (name, run) in runs {
        let flag = AtomicBool::new(false);
        let l = L.with_cancel(&flag);
        let start = Instant::now();
        let stopped = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(30));
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            run(&l)
        });
        assert!(stopped, "{name}");
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{name}: {:?}",
            start.elapsed()
        );
    }
}

/// The default limits refuse the first cost past about 1.3 s of work, per KDF weights.
#[test]
fn default_weights_refuse() {
    assert!(is_param(pbkdf2(
        HashId::Sha256,
        b"p",
        b"s",
        15_000_001,
        32,
        &L
    )));
    assert!(is_param(pbkdf2(
        HashId::Sha512,
        b"p",
        b"s",
        3_000_001,
        64,
        &L
    )));
    assert!(is_param(pbkdf2(
        HashId::Sha3_256,
        b"p",
        b"s",
        2_142_858,
        32,
        &L
    )));
    assert!(is_param(pbkdf1(HashId::Md5, b"p", b"s", 7_500_001, 16, &L)));
    assert!(is_param(evp_bytes_to_key(
        HashId::Sha512,
        b"p",
        None,
        5_000_001,
        16,
        0,
        &L
    )));
    assert!(is_param(scrypt(b"p", b"s", 1 << 14, 8, 58, 32, &L)));
    assert!(is_param(bcrypt(b"p", 16, &[0; 16], &L)));
    assert!(is_param(bcrypt_pbkdf(b"p", b"s", 507, 32, &L)));
    assert!(is_param(bcrypt_pbkdf(b"p", b"s", 254, 64, &L)));
    let a = Argon2Params {
        variant: Argon2Type::Argon2id,
        version: Argon2Version::V0x13,
        memory_kib: 65536,
        iterations: 46,
        parallelism: 1,
    };
    assert!(is_param(argon2(
        &a,
        b"password",
        b"saltsalt",
        None,
        None,
        32,
        &L
    )));
    // The weights only refuse; the old unit cost of bcrypt (1 per step) is gone.
    assert_eq!(weights::BCRYPT * (1 << 15), 14_745_600);
}

/// Every KDF at its largest default-accepted cost finishes in under 3 s. Timing only means something in a release
/// build: `cargo test --release -- --ignored kdf_max_cost`. Measured 2026-12-14 (release, x86-64, 24 cores, one
/// thread): pbkdf2-sha256 1.65 s, pbkdf2-sha512 1.39 s, pbkdf2-sha3 1.33 s, evp-md5 0.95 s, scrypt 1.22 s,
/// bcrypt 1.61 s, bcrypt_pbkdf 1.60 s, argon2 1.52 s.
#[test]
#[ignore = "release-build timing"]
fn kdf_max_cost() {
    let a = Argon2Params {
        variant: Argon2Type::Argon2id,
        version: Argon2Version::V0x13,
        memory_kib: 65536,
        iterations: 45,
        parallelism: 1,
    };
    type Run = Box<dyn Fn() -> bool>;
    let runs: Vec<(&str, Run)> = vec![
        (
            "pbkdf2-sha256",
            Box::new(|| pbkdf2(HashId::Sha256, b"p", b"s", 15_000_000, 32, &L).is_ok()),
        ),
        (
            "pbkdf2-sha512",
            Box::new(|| pbkdf2(HashId::Sha512, b"p", b"s", 3_000_000, 64, &L).is_ok()),
        ),
        (
            "pbkdf2-sha3",
            Box::new(|| pbkdf2(HashId::Sha3_256, b"p", b"s", 2_142_857, 32, &L).is_ok()),
        ),
        (
            "evp-md5",
            Box::new(|| evp_bytes_to_key(HashId::Md5, b"p", None, 7_500_000, 16, 0, &L).is_ok()),
        ),
        (
            "scrypt",
            Box::new(|| scrypt(b"p", b"s", 1 << 14, 8, 57, 32, &L).is_ok()),
        ),
        (
            "bcrypt",
            Box::new(|| bcrypt(b"p", 15, &[0; 16], &L).is_ok()),
        ),
        (
            "bcrypt_pbkdf",
            Box::new(|| bcrypt_pbkdf(b"p", b"s", 506, 32, &L).is_ok()),
        ),
        (
            "argon2",
            Box::new(move || argon2(&a, b"password", b"saltsalt", None, None, 32, &L).is_ok()),
        ),
    ];
    for (name, run) in runs {
        let t = Instant::now();
        assert!(run(), "{name} refused at its max");
        let e = t.elapsed();
        println!("{name}: {e:?}");
        assert!(e < Duration::from_secs(3), "{name}: {e:?}");
    }
}

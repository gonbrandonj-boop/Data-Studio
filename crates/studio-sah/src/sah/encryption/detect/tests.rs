//! The search's tests: archives it makes itself (with `studio_crypt`, never the engine it checks), with keys it makes
//! itself.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use studio_crypt::block::{BlockSpec, CipherId, new_block};
use studio_crypt::hash::{HashId, digest};
use studio_crypt::mode;
use studio_crypt::pad::{Padding, pad};
use studio_crypt::stream::{self, Rounds, StreamCipher};
use zeroize::Zeroizing;

use super::*;
use crate::sah::Sah;
use crate::sah::read::index_noise;

/// Bytes that look random, from `seed` (keys, nonces, fillers: made here, never read from anywhere).
fn bytes(n: usize, seed: u64) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

fn hex(b: &[u8]) -> Vec<u8> {
    b.iter()
        .flat_map(|x| format!("{x:02x}").into_bytes())
        .collect()
}

/// A plain version-0 index of `files` files in its root, and an empty free list.
fn index(files: u32) -> Vec<u8> {
    let mut out = b"SAH".to_vec();
    out.extend(0u32.to_le_bytes());
    out.extend(files.to_le_bytes());
    out.extend([0u8; 40]);
    let name = |out: &mut Vec<u8>, text: &[u8]| {
        out.extend(u32::try_from(text.len() + 1).unwrap().to_le_bytes());
        out.extend(text);
        out.push(0);
    };
    name(&mut out, b"");
    out.extend(files.to_le_bytes());
    for i in 0..files {
        name(&mut out, format!("file{i:04}.dat").as_bytes());
        out.extend(u64::from(i * 100).to_le_bytes());
        out.extend(100u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out
}

fn reads(plain: &[u8]) -> Option<usize> {
    index_noise(plain, None)
}

fn key_file(text: Vec<u8>) -> Vec<Zeroizing<Vec<u8>>> {
    vec![Zeroizing::new(text)]
}

/// `found`'s recipe run on `file`, its role bound to key file `key` read in the role's form.
fn open_with(found: &Found, file: &[u8], key: &[u8]) -> super::super::doc::Opened {
    let form = &found.recipe.roles[0].form;
    let roles = [(
        found.role.clone(),
        studio_crypt::keytext::read(form, key, 4096).unwrap(),
    )];
    found
        .recipe
        .decrypt(file, &super::super::doc::Context::new(&roles, "data.sah"))
        .unwrap()
}

/// The built-in space with only AES and GCM: a whole search of it takes seconds.
fn small_space() -> Arc<Space> {
    let mut s = Space::built_in();
    s.ciphers.retain(|c| c.id == "aes");
    s.modes.retain(|m| m.id == "gcm");
    Arc::new(s)
}

fn quick() -> Options {
    Options {
        threads: 4,
        ..Options::default()
    }
}

/// AES-256-GCM, its key the SHA-256 of a passphrase file, a header with the plain size, the nonce right before the
/// data and the tag at the end.
fn gcm_case() -> (Vec<u8>, Vec<Zeroizing<Vec<u8>>>, Vec<u8>) {
    gcm_case_with(CipherId::Aes)
}

fn gcm_case_with(cipher: CipherId) -> (Vec<u8>, Vec<Zeroizing<Vec<u8>>>, Vec<u8>) {
    let plain = index(40);
    let pass = b"correct horse battery 7".to_vec();
    let key = digest(HashId::Sha256, &[&pass]);
    let b = new_block(&BlockSpec::new(cipher), &key).unwrap();
    let nonce = bytes(12, 3);
    let (ct, tag) = mode::gcm_seal(b.as_ref(), &nonce, &[], &plain, 16).unwrap();
    let mut file = b"PK\x07\x01".to_vec();
    file.extend(u32::try_from(plain.len()).unwrap().to_le_bytes());
    file.extend(bytes(8, 4));
    file.extend(&nonce);
    file.extend(ct);
    file.extend(tag);
    (file, key_file(pass), plain)
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn a_gcm_archive_is_found_with_its_tag_checked() {
    let (file, keys, plain) = gcm_case();
    let out = detect(&file, &keys, &reads, &quick()).unwrap();
    let found = out.found.expect("found");
    assert_eq!(found.label, super::super::doc::Verification::VerifiedTag);
    assert_eq!(found.rung, "search");
    let opened = open_with(&found, &file, b"correct horse battery 7");
    assert_eq!(opened.plain.as_slice(), plain.as_slice());
    // No key bytes in what it reports.
    let json = serde_json::to_string(&found).unwrap();
    assert!(!json.contains("correct horse"));
    assert!(!json.contains(
        &String::from_utf8(hex(&digest(HashId::Sha256, &[b"correct horse battery 7"]))).unwrap()
    ));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn a_cbc_archive_with_its_iv_in_the_key_file_is_found_by_its_structure() {
    let plain = index(30);
    let key = bytes(16, 7);
    let iv = bytes(16, 8);
    let b = new_block(&BlockSpec::new(CipherId::Aes), &key).unwrap();
    let mut data = pad(&plain, 16, Padding::Pkcs7, &mut |_| {}).unwrap();
    mode::cbc_encrypt(b.as_ref(), &iv, &mut data).unwrap();
    let mut file = bytes(24, 9);
    file.extend(data);
    let keys = key_file(hex(&[key, iv].concat()));
    let found = detect(&file, &keys, &reads, &quick())
        .unwrap()
        .found
        .expect("found");
    assert_eq!(
        found.label,
        super::super::doc::Verification::VerifiedStructure
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn a_chacha_stream_of_deflated_plain_bytes_with_a_trailer_is_found() {
    let plain = index(50);
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&plain).unwrap();
    let mut data = z.finish().unwrap();
    let key = bytes(32, 11);
    let cipher = StreamCipher::ChaCha {
        rounds: Rounds::R20,
        counter: 0,
    };
    stream::apply(&key, &[0; 12], &cipher, 0, &mut data).unwrap();
    let mut file = bytes(16, 12);
    file.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    file.extend(data);
    file.extend(bytes(7, 13));
    let found = detect(&file, &key_file(hex(&key)), &reads, &quick())
        .unwrap()
        .found
        .expect("found");
    let opened = open_with(&found, &file, &hex(&key));
    assert_eq!(opened.plain.as_slice(), plain.as_slice());
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn an_archive_opens_through_the_index_reader_with_a_key_read_from_its_file() {
    // Camellia: the old AES rung, before the search, cannot open it.
    let (file, _, plain) = gcm_case_with(CipherId::Camellia);
    let key = crate::sah::SahKey::from_bytes(b"correct horse battery 7".to_vec())
        .unwrap()
        .with_file(b"correct horse battery 7");
    let index = Sah::parse_with_keys(&file, &[key]).unwrap();
    assert!(matches!(
        index.protection,
        Some(crate::sah::Protection::Layered(_))
    ));
    let mut again = index.clone();
    again.protection = None;
    assert_eq!(again, Sah::parse(&plain).unwrap());
}

#[test]
fn plain_and_scrambled_indexes_open_as_before_and_fast_with_a_key() {
    let plain = index(200);
    let key = crate::sah::SahKey::from_bytes(bytes(16, 1))
        .unwrap()
        .with_file(b"00112233445566778899aabbccddeeff");
    let started = Instant::now();
    let index = Sah::parse_with_keys(&plain, &[key]).unwrap();
    assert!(index.protection.is_none());
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn a_hinted_xor_over_the_encrypted_bytes_is_undone_and_stated_in_the_recipe() {
    let (mut file, keys, plain) = gcm_case();
    let pattern = bytes(7, 21);
    let start = 16;
    file[start..]
        .iter_mut()
        .zip(pattern.iter().cycle())
        .for_each(|(b, k)| *b ^= k);
    let hint = Hints {
        bytewise: vec![hints::Weighted::new(
            hints::BytewiseLayer {
                op: space::Op::Xor,
                pre: None,
                key: Zeroizing::new(pattern),
                start: super::super::recipe::Pos::start(start),
                after_cipher: true,
            },
            1.0,
            "test",
        )],
        ..Hints::default()
    };
    let options = Options {
        space: Some(small_space()),
        evidence: vec![Arc::new(hints::Given(hint))],
        ..quick()
    };
    let found = detect(&file, &keys, &reads, &options)
        .unwrap()
        .found
        .expect("found with the hint");
    assert!(found.words.contains("xor"), "{}", found.words);
    let opened = open_with(&found, &file, b"correct horse battery 7");
    assert_eq!(opened.plain.as_slice(), plain.as_slice());
    // Without the hint, the same file is not opened.
    let bare = Options {
        space: Some(small_space()),
        ..quick()
    };
    assert!(detect(&file, &keys, &reads, &bare).unwrap().found.is_none());
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn an_empty_index_is_not_taken_but_one_with_files_and_a_long_tail_is() {
    // An empty index with four times its length of noise after it: what a wrong key's lucky stream looks like.
    let mut plain = index(0);
    plain.extend(bytes(plain.len() * 4, 31));
    let pass = b"correct horse battery 7".to_vec();
    let key = digest(HashId::Sha256, &[&pass]);
    let b = new_block(&BlockSpec::new(CipherId::Aes), &key).unwrap();
    let nonce = bytes(12, 3);
    let (ct, tag) = mode::gcm_seal(b.as_ref(), &nonce, &[], &plain, 16).unwrap();
    let mut file = b"PK\x07\x01".to_vec();
    file.extend(bytes(12, 4));
    file.extend(&nonce);
    file.extend(ct);
    file.extend(tag);
    let options = Options {
        space: Some(small_space()),
        ..quick()
    };
    let out = detect(&file, &key_file(pass.clone()), &reads, &options).unwrap();
    assert!(out.found.is_none());
    // An empty index with no noise at all: refused too.
    let empty = index(0);
    let (ct, tag) = mode::gcm_seal(b.as_ref(), &nonce, &[], &empty, 16).unwrap();
    let mut file = b"PK\x07\x01".to_vec();
    file.extend(bytes(12, 4));
    file.extend(&nonce);
    file.extend(ct);
    file.extend(tag);
    let out = detect(&file, &key_file(pass.clone()), &reads, &options).unwrap();
    assert!(out.found.is_none());
    // An index with files and a tail four times its length (a format's own bytes after it): taken.
    let mut long = index(2);
    long.extend(bytes(long.len() * 4, 32));
    let (ct, tag) = mode::gcm_seal(b.as_ref(), &nonce, &[], &long, 16).unwrap();
    let mut file = b"PK\x07\x01".to_vec();
    file.extend(bytes(12, 4));
    file.extend(&nonce);
    file.extend(ct);
    file.extend(tag);
    let out = detect(&file, &key_file(pass), &reads, &options).unwrap();
    assert_eq!(
        &open_with(&out.found.unwrap(), &file, b"correct horse battery 7").plain[..],
        &long[..]
    );
}

#[test]
fn a_key_with_a_stated_layout_that_fails_is_not_searched() {
    let (file, _, _) = gcm_case();
    let key = crate::sah::SahKey::from_bytes(b"not the passphrase".to_vec())
        .unwrap()
        .with_file(b"not the passphrase")
        .with_layout(crate::sah::encryption::Recipe::default())
        .unwrap();
    let started = Instant::now();
    assert!(Sah::parse_with_keys(&file, &[key]).is_err());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_search_that_gives_up_says_why_in_plain_words() {
    let (file, _, _) = gcm_case();
    let key = crate::sah::SahKey::from_bytes(b"not the passphrase".to_vec())
        .unwrap()
        .with_file(b"not the passphrase");
    let cancel = Arc::new(AtomicBool::new(true));
    let err = Sah::parse_with_keys_cancellable(&file, &[key], None, &cancel).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("was stopped"), "{text}");
    assert!(!text.contains("not the passphrase"));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn a_wrong_key_finds_nothing_and_ranks_its_near_misses_without_key_bytes() {
    let (file, _, _) = gcm_case();
    let keys = key_file(b"not the passphrase".to_vec());
    let options = Options {
        space: Some(small_space()),
        ..quick()
    };
    let out = detect(&file, &keys, &reads, &options).unwrap();
    assert!(out.found.is_none());
    assert!(out.stats.complete);
    let json = serde_json::to_string(&out).unwrap();
    assert!(!json.contains("not the passphrase"));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn random_bytes_and_a_key_never_panic_and_end_within_the_budget() {
    for seed in 0..12u64 {
        let file = bytes(64 + (seed as usize) * 997, seed + 100);
        let keys = key_file(bytes(1 + (seed as usize % 40), seed + 200));
        let options = Options {
            budget: Duration::from_secs(20),
            ..quick()
        };
        let started = Instant::now();
        let out = detect(&file, &keys, &reads, &options).unwrap();
        assert!(out.found.is_none(), "seed {seed}");
        assert!(
            started.elapsed() < options.budget + Duration::from_secs(10),
            "seed {seed}"
        );
    }
}

/// A case found only by a costly derivation (PBKDF2, a salt in the header): many units before it.
fn pbkdf2_case() -> (Vec<u8>, Vec<Zeroizing<Vec<u8>>>) {
    let plain = index(20);
    let salt = bytes(16, 21);
    let pass = b"hunter2-but-longer".to_vec();
    let lim = studio_crypt::kdf::Limits::DEFAULT;
    let key = studio_crypt::kdf::pbkdf2(HashId::Sha256, &pass, &salt, 1000, 32, &lim).unwrap();
    let b = new_block(&BlockSpec::new(CipherId::Aes), &key[..16]).unwrap();
    let nonce = bytes(12, 22);
    let (ct, tag) = mode::gcm_seal(b.as_ref(), &nonce, &[], &plain, 16).unwrap();
    let mut file = salt.clone();
    file.extend(&nonce);
    file.extend(ct);
    file.extend(tag);
    (file, key_file(pass))
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "the search runs in an optimised build: cargo test --release"
)]
fn a_cancelled_deep_search_resumes_to_the_same_result_and_a_bad_place_starts_afresh() {
    let (file, keys) = pbkdf2_case();
    let dir = std::env::temp_dir().join(format!("sah-detect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let place = dir.join("place.json");
    let _ = std::fs::remove_file(&place);
    let deep = |cancel: Arc<AtomicBool>| Options {
        deep: true,
        checkpoint: Some(place.clone()),
        cancel,
        budget: DEEP_BUDGET,
        threads: 2,
        space: Some(small_space()),
        ..Options::default()
    };
    let whole = detect(
        &file,
        &keys,
        &reads,
        &Options {
            checkpoint: None,
            ..deep(Arc::default())
        },
    )
    .unwrap();
    let found = whole.found.clone().expect("found whole");
    // Cancelled at once: nothing tried, its place saved.
    let cancel = Arc::new(AtomicBool::new(true));
    let first = detect(&file, &keys, &reads, &deep(Arc::clone(&cancel))).unwrap();
    assert!(first.found.is_none() && first.stats.cancelled);
    assert!(place.exists());
    // Cancelled part way.
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::Relaxed);
    });
    let part = detect(&file, &keys, &reads, &deep(cancel)).unwrap();
    stopper.join().unwrap();
    let resumed = detect(&file, &keys, &reads, &deep(Arc::default())).unwrap();
    let again = part.found.or(resumed.found).expect("found after a resume");
    assert_eq!(again.recipe, found.recipe);
    // A place that does not read: a clean warning, then a fresh search with the same result.
    std::fs::write(&place, b"{ not json").unwrap();
    let fresh = detect(&file, &keys, &reads, &deep(Arc::default())).unwrap();
    assert!(fresh.stats.warning.is_some());
    assert!(!fresh.stats.resumed);
    assert_eq!(fresh.found.expect("found afresh").recipe, found.recipe);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The search's code names no format: what it may try is `space.json`'s data. (The old AES rung, `aes*.rs`, is
/// apart.)
#[test]
fn the_search_has_no_format_specific_path() {
    let sources = [
        include_str!("mod.rs"),
        include_str!("build.rs"),
        include_str!("deep.rs"),
        include_str!("keys.rs"),
        include_str!("modes.rs"),
        include_str!("probe.rs"),
        include_str!("profiles.rs"),
        include_str!("run.rs"),
        include_str!("scan.rs"),
        include_str!("solve.rs"),
        include_str!("space.rs"),
        include_str!("space.json"),
    ];
    let banned = [
        "shaiya", "ep4", "ep5", "ep6", "ep8", "seal_", "aeria", "gamigo", "server",
    ];
    for text in sources {
        // Only the code: a test may list the names it refuses.
        let code = text.split("#[cfg(test)]").next().unwrap_or(text);
        let lower = code.to_lowercase();
        for word in banned {
            assert!(!lower.contains(word), "{word}");
        }
    }
}

/// Every pass's hits.
fn scan_all(p: &scan::Plan, m: &scan::Material) -> Vec<scan::Hit> {
    (0..p.space.passes())
        .flat_map(|pass| p.scan(m, pass))
        .collect()
}

#[test]
#[ignore = "a measurement"]
fn zz_costs() {
    let (file, keys, _) = gcm_case();
    let space = Space::built_in();
    let readings = keys::readings(&space, &keys);
    let units = keys::units(&space, &readings, &file, &Hints::default());
    eprintln!("readings {} units {}", readings.len(), units.len());
    let options = quick();
    let plan = super::run::plan_for_test(&space, &file, &options);
    eprintln!(
        "starts {} ends {} modes {} steps {}",
        plan.starts.len(),
        plan.ends.len(),
        plan.modes.len(),
        plan.steps.len()
    );
    let (_, u) = units[1];
    let bytes = keys::derive(
        &space,
        &readings,
        &u,
        &file,
        &Hints::default(),
        &AtomicBool::new(false),
    )
    .unwrap();
    let m = scan::Material {
        unit: u,
        bytes: &bytes,
        tail: None,
        exact: false,
        iv_after: false,
    };
    let all = plan.modes.clone();
    for one in &all {
        let mut p = super::run::plan_for_test(&space, &file, &options);
        p.modes = vec![*one];
        let t = Instant::now();
        let hits = scan_all(&p, &m);
        eprintln!("{:?} {:?} hits {}", one.0, t.elapsed(), hits.len());
    }
    let mut p = super::run::plan_for_test(&space, &file, &options);
    p.modes = vec![all[0]];
    p.space = Box::leak(Box::new(Space {
        ciphers: space.ciphers[..1].to_vec(),
        ..space.clone()
    }));
    let t = Instant::now();
    scan_all(&p, &m);
    eprintln!("one cipher one mode {:?}", t.elapsed());
}

#[test]
#[ignore = "a measurement"]
fn zz_block_costs() {
    use studio_crypt::block::{BlockSpec, CipherId, new_block};
    for id in [
        CipherId::Aes,
        CipherId::Twofish,
        CipherId::Serpent,
        CipherId::Camellia,
    ] {
        let t = Instant::now();
        for i in 0..200u8 {
            let _ = new_block(&BlockSpec::new(id), &[i; 32]).unwrap();
        }
        let ks = t.elapsed() / 200;
        let b = new_block(&BlockSpec::new(id), &[7; 32]).unwrap();
        let mut blk = [0u8; 16];
        let t = Instant::now();
        for _ in 0..100_000 {
            b.encrypt_block(&mut blk);
        }
        let op = t.elapsed() / 100_000;
        let data = bytes(64, 1);
        let t = Instant::now();
        for _ in 0..1000 {
            let _ = super::modes::prefix(
                super::modes::ModeId::Ocb,
                b.as_ref(),
                &[1; 12],
                None,
                &data,
                16,
            );
        }
        let ocb = t.elapsed() / 1000;
        let t = Instant::now();
        for _ in 0..1000 {
            let _ = super::modes::prefix(
                super::modes::ModeId::Cfb8,
                b.as_ref(),
                &[1; 16],
                None,
                &data,
                16,
            );
        }
        let cfb8 = t.elapsed() / 1000;
        eprintln!(
            "{id:?}: key schedule {ks:?}, block {op:?}, ocb prefix {ocb:?}, cfb8 prefix {cfb8:?}"
        );
    }
}

#[test]
#[ignore = "a measurement"]
fn zz_unit_costs() {
    let space = Space::built_in();
    let file = bytes(1200, 99);
    let keys = key_file(b"correct horse battery staple".to_vec());
    let readings = keys::readings(&space, &keys);
    let units = keys::units(&space, &readings, &file, &Hints::default());
    let options = quick();
    // A SHA-512 digest: 64 bytes of material, so every key length and a KDF tail.
    let (_, u) = *units
        .iter()
        .find(|(_, u)| space.key_steps[u.step].hash == Some(HashId::Sha512))
        .unwrap();
    let bytes = keys::derive(
        &space,
        &readings,
        &u,
        &file,
        &Hints::default(),
        &AtomicBool::new(false),
    )
    .unwrap();
    let m = scan::Material {
        unit: u,
        bytes: &bytes,
        tail: None,
        exact: false,
        iv_after: false,
    };
    let plan = super::run::plan_for_test(&space, &file, &options);
    eprintln!("starts {} ends {}", plan.starts.len(), plan.ends.len());
    let t = Instant::now();
    let reps = 5;
    for _ in 0..reps {
        scan_all(&plan, &m);
    }
    eprintln!("whole unit {:?}", t.elapsed() / reps);
    for ci in 0..space.ciphers.len() {
        let mut p = super::run::plan_for_test(&space, &file, &options);
        p.ciphers = vec![ci];
        let t = Instant::now();
        scan_all(&p, &m);
        let all = t.elapsed();
        let mut line = format!("{} {:?}:", space.ciphers[ci].id, all);
        if space.ciphers[ci].block.is_some() && ci < 9 {
            for one in plan.modes.clone() {
                let mut p = super::run::plan_for_test(&space, &file, &options);
                p.ciphers = vec![ci];
                p.modes = vec![one];
                let t = Instant::now();
                scan_all(&p, &m);
                line.push_str(&format!(" {:?}={}", one.0, t.elapsed().as_micros()));
            }
        }
        eprintln!("{line}");
    }
}

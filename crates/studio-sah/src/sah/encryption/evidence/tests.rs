//! Unit tests for every detector, the secrets' handling, and random-input runs.

use std::time::Instant;

use zeroize::Zeroizing;

use super::client::ClientScan;
use super::tables;
use super::*;

/// A small xorshift generator: tests make their own bytes, keys and patterns.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

/// A text-like plain archive (structured, compressible).
fn plain(n: usize, seed: u64) -> Vec<u8> {
    let mut rng = Rng(seed);
    let words: [&[u8]; 8] = [
        b"item_",
        b"skill",
        b".tbl\0",
        b"Weapon",
        b"\0\0\0\0",
        b"data/",
        b"map01",
        b"npc",
    ];
    let mut out = b"SAH\x01\0\0\0".to_vec();
    while out.len() < n {
        out.extend_from_slice(words[(rng.next() % 8) as usize]);
        out.extend_from_slice(&(rng.next() as u16).to_le_bytes());
    }
    out.truncate(n);
    out
}

fn assert_secret(_: &Zeroizing<Vec<u8>>) {}

// ---- client ----

/// Writes `item` into `buf` at `at`, after four zero bytes (as compilers pad `.rdata`).
fn plant(buf: &mut [u8], at: usize, item: &[u8]) {
    buf[at - 4..at].fill(0);
    buf[at..at + item.len()].copy_from_slice(item);
}

#[test]
fn every_table_is_found_at_every_width_and_byte_order() {
    let mut rng = Rng(7);
    for t in tables::all() {
        for width in [1usize, 2, 4, 8]
            .into_iter()
            .filter(|&w| w >= usize::from(t.width))
        {
            for be in [false, true] {
                let bytes: Vec<u8> = t
                    .words
                    .iter()
                    .flat_map(|&w| {
                        if be {
                            w.to_be_bytes()[8 - width..].to_vec()
                        } else {
                            w.to_le_bytes()[..width].to_vec()
                        }
                    })
                    .collect();
                let mut client = rng.bytes(bytes.len() + 4096);
                plant(&mut client, 1032, &bytes);
                let found = ClientScan { client: &client }.found(b"");
                assert!(
                    found
                        .notes
                        .iter()
                        .any(|n| n.contains(t.name) && n.contains("0x408")),
                    "{} width {width} be {be}: {:?}",
                    t.name,
                    found.notes
                );
            }
        }
    }
}

#[test]
fn split_u64_tables_are_found() {
    let words: Vec<u8> = tables::CAMELLIA_SIGMA
        .iter()
        .flat_map(|w| [((w >> 32) as u32), *w as u32])
        .flat_map(u32::to_le_bytes)
        .collect();
    let mut client = Rng(3).bytes(4096);
    plant(&mut client, 512, &words);
    let found = ClientScan { client: &client }.found(b"");
    assert_eq!(found.ciphers[0].value, "camellia");
}

#[test]
fn client_labels_blobs_integers_and_magic_are_ranked() {
    let mut rng = Rng(11);
    let mut client = rng.bytes(16384);
    let te0: Vec<u8> = tables::all()
        .iter()
        .find(|t| t.name == "AES Te0")
        .unwrap()
        .words
        .iter()
        .flat_map(|&w| (w as u32).to_be_bytes())
        .collect();
    plant(&mut client, 1024, &te0);
    plant(&mut client, 4096, b"Loader_Salt_9F2\0");
    let wide: Vec<u8> = "pkg-key_77A1"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .chain([0, 0])
        .collect();
    plant(&mut client, 4160, &wide);
    plant(&mut client, 4200, b"GetProcAddress\0");
    let blob: Vec<u8> = (0..16u8)
        .map(|i| i.wrapping_mul(37).wrapping_add(101))
        .collect();
    plant(&mut client, 5000, &blob);
    plant(&mut client, 6000, &20000u32.to_le_bytes());
    plant(&mut client, 6100, b"SHYXV9\0");
    let found = ClientScan { client: &client }.found(b"SHYXV9\x01\x02\x03rest of the header");
    assert_eq!(found.ciphers[0].value, "aes");
    let label_at: Vec<usize> = found
        .labels
        .iter()
        .take(3)
        .map(|l| l.value.offset)
        .collect();
    assert!(
        label_at.contains(&4096) && label_at.contains(&4160),
        "{label_at:?}"
    );
    assert!(
        found
            .labels
            .iter()
            .find(|l| l.value.offset == 4160)
            .unwrap()
            .value
            .utf16
    );
    assert!(!label_at.contains(&4200));
    assert!(
        found.blobs.iter().take(3).any(|b| b.value.offset == 5000),
        "{:?}",
        found.blobs
    );
    assert_eq!(found.iterations[0].value, 20000);
    assert!(
        found
            .fixed_fields
            .iter()
            .any(|f| f.value == Span { offset: 0, len: 6 })
    );
    // Labels are secrets: kept zeroized, never in Debug.
    assert_secret(&found.labels[0].value.text);
    let debug = format!("{found:?}");
    assert!(
        !debug.contains("Loader") && !debug.contains("76, 111"),
        "{debug}"
    );
}

// ---- reference ----

#[test]
fn reference_finds_a_pure_repeating_xor_and_its_start() {
    let reference = plain(8192, 1);
    let pattern = Rng(5).bytes(13);
    let mut target = Rng(6).bytes(37);
    target.extend(
        reference
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ pattern[i % 13]),
    );
    let found = Reference {
        plain: &reference,
        path: None,
    }
    .found(&target);
    let ks = found.keystream.as_ref().unwrap();
    assert_secret(&ks.bytes);
    assert_eq!((ks.offset, ks.period), (37, Some(13)));
    assert_eq!(&ks.bytes[..], &pattern[..]);
    assert_eq!(found.header_len[0].value, 37);
    assert!(!format!("{found:?}").contains(&format!("{:?}", &pattern[..4])));
}

#[test]
fn reference_detects_ecb_from_repeated_blocks() {
    use aes::cipher::{BlockCipherEncrypt, KeyInit};
    let reference = vec![0u8; 4096];
    let key = Rng(9).bytes(16);
    let aes = aes::Aes128::new_from_slice(&key).unwrap();
    let mut target = Rng(10).bytes(21);
    for block in reference.chunks(16) {
        let mut b = aes::Block::try_from(block).unwrap();
        aes.encrypt_block(&mut b);
        target.extend_from_slice(&b);
    }
    let found = Reference {
        plain: &reference,
        path: None,
    }
    .found(&target);
    assert_eq!(found.modes[0].value, "ecb");
    assert!(
        found.notes.iter().any(|n| n.contains("5 modulo 16")),
        "{:?}",
        found.notes
    );
}

#[test]
fn reference_ranks_compression_by_length() {
    let reference = plain(200_000, 2);
    let packed = studio_crypt::codec::encode(
        &studio_crypt::codec::Codec::Zstd { level: None },
        &reference,
    )
    .unwrap();
    let target = Rng(3).bytes(packed.len());
    let found = Reference {
        plain: &reference,
        path: None,
    }
    .found(&target);
    assert_eq!(
        found.compression[0].value, "zstd",
        "{:?}",
        found.compression
    );
    let target = Rng(3).bytes(reference.len() + 300);
    let found = Reference {
        plain: &reference,
        path: None,
    }
    .found(&target);
    assert_eq!(found.compression[0].value, "none");
}

#[test]
fn align_finds_xor_left_after_a_stream_cipher_cbc_iv_and_structure_end() {
    let reference = plain(8192, 4);
    // Same plain text with a 7-byte pattern xored over it, after an 11-byte header.
    let pattern = Rng(12).bytes(7);
    let mut cand = vec![0xEEu8; 11];
    cand.extend(
        reference
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ pattern[i % 7]),
    );
    let a = align(&cand, &reference);
    let xor = a.xor.unwrap();
    assert_secret(&xor.bytes);
    assert_eq!(
        (xor.offset, xor.period, &xor.bytes[..]),
        (11, Some(7), &pattern[..])
    );
    // CBC run with a zero IV: only the first block differs; it xors to the IV.
    let iv = Rng(13).bytes(16);
    let mut cand = reference.clone();
    cand[..16].iter_mut().zip(&iv).for_each(|(b, v)| *b ^= v);
    let a = align(&cand, &reference);
    assert_eq!((a.offset, a.match_fraction > 0.9), (0, true));
    assert_eq!(&a.iv_guess.unwrap().bytes[..], &iv[..]);
    // Structure stops where the chunk ends.
    let mut cand = reference[..4096].to_vec();
    cand.extend(Rng(14).bytes(4096));
    assert_eq!(align(&cand, &reference).structured_len, 4096);
    assert!(align(&reference, &reference).xor.is_none());
}

// ---- siblings ----

/// A group sharing a 40-byte header (salt at 8..16 per file, u32le size at 20 = length - 60), a 12-byte nonce after the
/// header, a body and an 8-byte trailer.
fn group(rng: &mut Rng, lens: &[usize]) -> Vec<Vec<u8>> {
    let header = rng.bytes(40);
    lens.iter()
        .map(|&body| {
            let mut f = header.clone();
            f[8..16].copy_from_slice(&rng.bytes(8));
            f.extend(rng.bytes(12 + body + 8));
            let v = (f.len() - 60) as u32;
            f[20..24].copy_from_slice(&v.to_le_bytes());
            f
        })
        .collect()
}

#[test]
fn siblings_find_header_salt_and_size_field() {
    let files = group(&mut Rng(21), &[3000, 4100, 2500, 5000]);
    let others: Vec<&[u8]> = files[1..].iter().map(Vec::as_slice).collect();
    let found = Siblings {
        others: &others,
        plains: &[],
    }
    .found(&files[0]);
    assert_eq!(found.header_len[0].value, 40);
    assert_eq!(found.salt_offsets[0].value, Span { offset: 8, len: 8 });
    let size = found.size_fields[0].value;
    assert_eq!(
        (size.offset, size.width, size.big_endian, size.overhead),
        (20, 4, false, 60)
    );
    assert!(found.nonce_offsets.iter().any(|n| n.value
        == Span {
            offset: 40,
            len: 12
        }));
    assert!(found.keystream.is_none());
}

#[test]
fn siblings_flag_a_reused_nonce_and_give_keystream_from_a_known_plain() {
    let mut rng = Rng(22);
    let mut files = group(&mut rng, &[3000, 3200, 2900]);
    let nonce = files[0][40..52].to_vec();
    files[2][40..52].copy_from_slice(&nonce);
    let ks = rng.bytes(2000);
    let plain2 = plain(2000, 9);
    for (i, b) in files[2][52..2052].iter_mut().enumerate() {
        *b = ks[i] ^ plain2[i];
    }
    let others: Vec<&[u8]> = files[1..].iter().map(Vec::as_slice).collect();
    let plains = [None, Some(&plain2[..])];
    let found = Siblings {
        others: &others,
        plains: &plains,
    }
    .found(&files[0]);
    assert_eq!(
        found.nonce_offsets[0].value,
        Span {
            offset: 40,
            len: 12
        }
    );
    assert!(found.notes.iter().any(|n| n.contains("reused nonce")));
    let got = found.keystream.unwrap();
    assert_secret(&got.bytes);
    assert_eq!(got.offset, 52);
    assert_eq!(&got.bytes[..2000], &ks[..]);
}

#[test]
fn siblings_solve_the_chunk_size_from_overheads() {
    // Size field counts plain; each 4096-byte chunk adds a 16-byte tag and a 12-byte nonce.
    let mut rng = Rng(23);
    let header = rng.bytes(32);
    let files: Vec<Vec<u8>> = [3000usize, 9000, 17000, 30000]
        .iter()
        .map(|&v| {
            let mut f = header.clone();
            f.extend(rng.bytes(v + v.div_ceil(4096) * 28 + 5));
            f[4..12].copy_from_slice(&(v as u64).to_le_bytes());
            f
        })
        .collect();
    let others: Vec<&[u8]> = files[1..].iter().map(Vec::as_slice).collect();
    let found = Siblings {
        others: &others,
        plains: &[],
    }
    .found(&files[0]);
    assert!(
        found.chunk_size.iter().any(|c| c.value == 4096),
        "{:?}",
        found.chunk_size
    );
}

#[test]
fn a_recipe_is_proposed_for_every_sibling() {
    let files: [&[u8]; 3] = [b"aaaa", b"bbbb", b"cccc"];
    let props = propose_for_siblings(&"recipe", &files, |_, i, _| i != 1);
    assert_eq!(props.len(), 3);
    assert_eq!(
        props.iter().map(|p| p.opened).collect::<Vec<_>>(),
        [true, false, true]
    );
    assert!(props.iter().all(|p| p.recipe == "recipe"));
}

// ---- hostile input ----

#[test]
fn random_and_tiny_inputs_never_panic_and_stay_in_time() {
    let mut rng = Rng(99);
    let limit = SOURCE_BUDGET * 2;
    for round in 0..40 {
        let len = |rng: &mut Rng| {
            if round % 4 == 0 {
                (rng.next() % 24) as usize
            } else {
                (rng.next() % 40_000) as usize
            }
        };
        let target = {
            let n = len(&mut rng);
            rng.bytes(n)
        };
        let other = {
            let n = len(&mut rng);
            rng.bytes(n)
        };
        let start = Instant::now();
        let _ = Reference {
            plain: &other,
            path: None,
        }
        .found(&target);
        let _ = align(&target, &other);
        let _ = ClientScan { client: &other }.found(&target);
        let others: [&[u8]; 2] = [&other, &target];
        let _ = Siblings {
            others: &others,
            plains: &[Some(&target[..]), None, Some(&[])],
        }
        .found(&target);
        assert!(
            start.elapsed() < limit,
            "round {round} took {:?}",
            start.elapsed()
        );
    }
    for empty in [&[][..], &[0u8][..]] {
        let _ = Reference {
            plain: empty,
            path: None,
        }
        .found(empty);
        let _ = align(empty, empty);
        let _ = ClientScan { client: empty }.found(empty);
        let _ = Siblings {
            others: &[empty],
            plains: &[],
        }
        .found(empty);
    }
}

#[test]
fn zero_filled_client_is_fast_and_finds_nothing_cipher_like() {
    let client = vec![0u8; 8 << 20];
    let start = Instant::now();
    let found = ClientScan { client: &client }.found(b"");
    assert!(start.elapsed() < SOURCE_BUDGET);
    assert!(found.ciphers.is_empty());
}

#[test]
fn found_becomes_hints_with_space_ids_and_no_secret_in_debug() {
    use super::super::detect::hints::EvidenceSource;
    let reference = plain(8192, 1);
    let pattern = Rng(5).bytes(13);
    let mut target = Rng(6).bytes(37);
    target.extend(
        reference
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ pattern[i % 13]),
    );
    let hints = Reference {
        plain: &reference,
        path: None,
    }
    .hints(&target);
    let ks = hints.known_keystream.as_ref().unwrap();
    assert_secret(&ks.bytes);
    assert_eq!((ks.offset, &ks.source[..]), (37, "reference"));
    assert!(hints.modes.iter().all(|m| m.value != "xor"));
    // The repeat is a typed bytewise xor of its period, after the cipher, from where it was found.
    let xor = &hints.bytewise[0].value;
    assert_eq!(
        (xor.key.len(), xor.start.at, xor.after_cipher),
        (13, 37, true)
    );
    assert!(!format!("{hints:?}").contains(&format!("{:?}", &pattern[..4])));

    let mut client = Rng(11).bytes(8192);
    let p: Vec<u8> = tables::BLOWFISH_P
        .iter()
        .flat_map(|w| w.to_be_bytes())
        .collect();
    plant(&mut client, 2048, &p);
    let hints = ClientScan { client: &client }.hints(b"");
    assert_eq!(hints.cipher_ids[0].value, "blowfish");
    assert_eq!(hints.sources(), ["client"]);
}

#[test]
fn pe_header_fields_are_not_taken_for_iteration_counts() {
    let mut client = Rng(31).bytes(4096);
    client[..2].copy_from_slice(b"MZ");
    client[0x3c..0x40].copy_from_slice(&64u32.to_le_bytes());
    client[64..68].copy_from_slice(b"PE\0\0");
    client[64 + 84..64 + 88].copy_from_slice(&512u32.to_le_bytes());
    plant(&mut client, 200, &4096u32.to_le_bytes());
    plant(&mut client, 1600, &65536u32.to_le_bytes());
    let found = ClientScan { client: &client }.found(b"");
    assert_eq!(
        found.iterations.iter().map(|r| r.value).collect::<Vec<_>>(),
        [65536]
    );
}

#[test]
fn bytewise_keys_are_found_by_statistics_without_alignment() {
    // A similar (not equal) reference, and the candidate's own plain text from another seed.
    let reference = plain(30_000, 41);
    let text = plain(30_000, 42);
    let key = Rng(43).bytes(23);
    let logp = prior(&reference);
    let encode = |scheme: &str, pre: &str| -> Vec<u8> {
        let mut prev = 0u8;
        text.iter()
            .enumerate()
            .map(|(i, &p)| {
                let p = match pre {
                    "position-xor" => p ^ i as u8,
                    "chain" => p ^ prev,
                    _ => p,
                };
                let k = key[i % key.len()];
                let c = match scheme {
                    "add" => p.wrapping_add(k),
                    "sub" => p.wrapping_sub(k),
                    _ => p ^ k,
                };
                prev = c;
                c
            })
            .collect()
    };
    for (scheme, pre) in [
        ("xor", "none"),
        ("add", "none"),
        ("sub", "none"),
        ("xor", "position-xor"),
        ("xor", "chain"),
    ] {
        {
            let got = solve_bytewise(&encode(scheme, pre), &logp)
                .unwrap_or_else(|| panic!("{scheme} {pre}"));
            assert_secret(&got.key);
            // A sub by k is reported as an add by -k.
            let (want_scheme, want_key): (&str, Vec<u8>) = if scheme == "sub" {
                ("add", key.iter().map(|k| k.wrapping_neg()).collect())
            } else {
                (scheme, key.clone())
            };
            assert_eq!(
                (got.scheme, got.pre, &got.key[..]),
                (want_scheme, pre, &want_key[..]),
                "{scheme} {pre}"
            );
        }
    }
    assert!(solve_bytewise(&text, &logp).is_none());
    assert!(solve_bytewise(&Rng(44).bytes(30_000), &logp).is_none());
    // Without any reference the built-in distribution still finds it.
    let got = solve_bytewise(&encode("xor", "none"), &prior(&[])).unwrap();
    assert_eq!(&got.key[..], &key[..]);
}

#[test]
fn known_entry_path_and_codec_header_are_found_by_align() {
    let mut index = plain(20_000, 50);
    index[9000..9020].copy_from_slice(b"Monster_02\0CONFIG_08");
    let key = Rng(51).bytes(11);
    let cand: Vec<u8> = index
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % 11])
        .collect();
    let entry = Rng(52).bytes(500);
    let r = Reference {
        plain: &entry,
        path: Some(b"Monster_02/CONFIG_08/x.tbl"),
    };
    let a = r.align(&cand);
    assert_eq!(&a.xor.unwrap().bytes[..], &key[..]);
    assert_eq!(a.path_at, Some(9000));
    use studio_crypt::codec::{Codec, encode};
    // A similar archive's start, and each codec's stream with block padding after it.
    let mut similar = plain(20_000, 53);
    similar[..16].copy_from_slice(&index[..16]);
    for (name, c) in [
        ("zlib", Codec::Zlib { level: Some(9) }),
        ("deflate", Codec::Deflate { level: Some(1) }),
        ("gzip", Codec::Gzip { level: None }),
        ("zstd", Codec::Zstd { level: Some(3) }),
        ("lz4Frame", Codec::Lz4Frame),
    ] {
        let mut z = encode(&c, &index).unwrap();
        z.extend([7u8; 11]);
        assert_eq!(align(&z, &similar).codec, Some(name));
    }
    assert_eq!(align(&index, &index).codec, None);
    assert_eq!(align(&Rng(54).bytes(4096), &index).codec, None);
}

#[test]
fn chacha_family_is_tied_on_constants_and_separated_by_rotations() {
    let sigma = b"expand 32-byte k";
    let base = |code: &[u8]| {
        let mut c = Rng(70).bytes(1 << 16);
        plant(&mut c, 0x4000, sigma);
        plant(&mut c, 0x8000, code);
        c
    };
    let top_group = |f: &Found| -> Vec<&str> {
        let best = f.ciphers.first().map_or(0.0, |r| r.weight);
        let mut v: Vec<&str> = f
            .ciphers
            .iter()
            .filter(|r| r.weight >= best)
            .map(|r| r.value)
            .collect();
        v.sort_unstable();
        v
    };
    let f = ClientScan { client: &base(&[]) }.found(&[]);
    assert_eq!(top_group(&f), ["chacha20", "salsa20", "xchacha20"]);
    // rol eax,16; rol ebx,12; rol ecx,8; rol edx,7
    let chacha = [
        0xC1, 0xC0, 16, 0x01, 0xD8, 0xC1, 0xC3, 12, 0x01, 0xD8, 0xC1, 0xC1, 8, 0xC1, 0xC2, 7,
    ];
    let f = ClientScan {
        client: &base(&chacha),
    }
    .found(&[]);
    assert_eq!(top_group(&f), ["chacha20", "xchacha20"]);
    // rol eax,7; ror ebx,23 (= rol 9); rol ecx,13; rol edx,18
    let salsa = [
        0xC1, 0xC0, 7, 0x01, 0xD8, 0xC1, 0xCB, 23, 0xC1, 0xC1, 13, 0xC1, 0xC2, 18,
    ];
    let f = ClientScan {
        client: &base(&salsa),
    }
    .found(&[]);
    assert_eq!(top_group(&f), ["salsa20"]);
}

#[test]
fn iteration_counts_are_read_big_endian_and_as_u64() {
    for (bytes, want) in [
        (50_000u32.to_be_bytes().to_vec(), 50_000u32),
        (200_000u64.to_be_bytes().to_vec(), 200_000),
        (4096u64.to_le_bytes().to_vec(), 4096),
    ] {
        let mut client = vec![0u8; 1 << 14];
        let mut rng = Rng(80);
        client[..4096].copy_from_slice(&rng.bytes(4096));
        client[8192..].copy_from_slice(&rng.bytes(8192));
        plant(&mut client, 6000, &bytes);
        let f = ClientScan { client: &client }.found(&[]);
        assert!(
            f.iterations.iter().any(|r| r.value == want),
            "{want}: {:?}",
            f.iterations
        );
    }
}

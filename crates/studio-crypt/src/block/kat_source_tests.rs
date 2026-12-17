//! Known answers read from the published documents (fetched 2026-12-14); each source is cited next to its vectors.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::kat_tests::{h, kats, run};
use super::*;

/// Every (key, plaintext, ciphertext) in an AES-submission KAT file (`KEY=`, `PT=`, `CT=` lines; a `PT=` stays in
/// force until the next one, as in ECB_VK.TXT).
fn kat_file(text: &str) -> Vec<(String, String, String)> {
    let (mut key, mut pt, mut out) = (String::new(), String::new(), Vec::new());
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("KEY=") {
            key = v.to_string();
        } else if let Some(v) = line.strip_prefix("PT=") {
            pt = v.to_string();
        } else if let Some(v) = line.strip_prefix("CT=") {
            out.push((key.clone(), pt.clone(), v.to_string()));
        }
    }
    out
}

/// Twofish AES-submission KAT diskette, https://www.schneier.com/wp-content/uploads/2015/12/twofish-kat.zip:
/// ECB_TBL.TXT (tables test, 49 entries per key size) and ECB_VK.TXT (variable key), stored under tests/vectors/
/// with CRLF turned into LF.
#[test]
fn twofish_kat_files() {
    for (file, count) in [
        (include_str!("../../tests/vectors/twofish_ecb_tbl.txt"), 147),
        (include_str!("../../tests/vectors/twofish_ecb_vk.txt"), 576),
    ] {
        let v = kat_file(file);
        assert_eq!(v.len(), count);
        for (k, p, c) in v {
            run(&BlockSpec::new(CipherId::Twofish), &k, &p, &c);
            // The search's own Twofish passes the same vectors.
            let fast = new_search_block(&BlockSpec::new(CipherId::Twofish), &h(&k)).unwrap();
            let mut block = h(&p);
            fast.encrypt_block(&mut block);
            assert_eq!(block, h(&c));
            fast.decrypt_block(&mut block);
            assert_eq!(block, h(&p));
        }
    }
}

/// Eric Young's Blowfish vectors, https://www.schneier.com/wp-content/uploads/2015/12/vectors-2.txt (stored as
/// tests/vectors/blowfish_eay_vectors.txt): all 34 "ecb test data" rows, and the "set_key test data" rows for keys of
/// 4..=24 bytes (data FEDCBA9876543210). Keys of 1..=3 bytes are below Blowfish's 32-bit minimum the crate enforces.
#[test]
fn blowfish_eay_file() {
    let text = include_str!("../../tests/vectors/blowfish_eay_vectors.txt");
    let spec = BlockSpec::new(CipherId::Blowfish);
    let mut ecb = 0;
    for line in text.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.len() == 3 && t.iter().all(|x| x.len() == 16 && hex::decode(x).is_ok()) {
            run(&spec, t[0], t[1], t[2]);
            ecb += 1;
        }
    }
    assert_eq!(ecb, 34);
    let mut set_key = 0;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("c=") else {
            continue;
        };
        let (c, k) = (&rest[..16], rest.rsplit('=').next().unwrap());
        if k.len() >= 8 {
            run(&spec, k, "FEDCBA9876543210", c);
            set_key += 1;
        }
    }
    // k[4]..k[24].
    assert_eq!(set_key, 21);
}

/// NIST SP 800-17 appendix B, tables 1 and 2 (stored as tests/vectors/des_sp800_17.txt; see its header for how
/// the scanned PDF was read), and the single-DES "DEA1" steps of NIST SP 800-67 Rev. 1 appendix B.1
/// (https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-67r1.pdf, pages 19–20).
#[test]
fn des_nist() {
    let spec = BlockSpec::new(CipherId::Des);
    let mut n = 0;
    for line in include_str!("../../tests/vectors/des_sp800_17.txt").lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split_whitespace().collect();
        run(&spec, t[2], t[3], t[4]);
        n += 1;
    }
    assert_eq!(n, 103);
    kats(
        CipherId::Des,
        &[
            ("0123456789ABCDEF", "5468652071756663", "A28E91724C4BBA31"),
            ("0123456789ABCDEF", "6B2062726F776E20", "167E47EC24F71D63"),
            ("0123456789ABCDEF", "666F78206A756D70", "2C1A917234425365"),
        ],
    );
}

/// 3DES: NIST SP 800-67 Rev. 1 appendix B.1 (keying option 1, EDE3),
/// https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-67r1.pdf pages 19–20.
/// EDE2 (16-byte key): no NIST example; value from Python `cryptography` 50.0.2 `TripleDES` (independent check only).
#[test]
fn tdes_nist() {
    let p = "5468652071756663 6B2062726F776E20 666F78206A756D70";
    kats(
        CipherId::TripleDes,
        &[
            (
                "0123456789ABCDEF 23456789ABCDEF01 456789ABCDEF0123",
                p,
                "A826FD8CE53B855F CCE21C8112256FE6 68D5C05DD9B6B900",
            ),
            (
                "0123456789ABCDEF23456789ABCDEF01",
                p,
                "c44862f70cf2fbdc 9077d0909fa91b88 4cabd61fc58e0cbb",
            ),
        ],
    );
}

/// SM4: draft-ribose-cfrg-sm4-10 appendix A.1.1 (GB/T 32907-2016 example 1) and A.1.4,
/// https://www.ietf.org/archive/id/draft-ribose-cfrg-sm4-10.txt. (RFC 8998's appendix A only has GCM/CCM vectors.)
#[test]
fn sm4_gbt() {
    let k = "0123456789ABCDEFFEDCBA9876543210";
    kats(
        CipherId::Sm4,
        &[
            (k, k, "681EDF34D206965E86B3E94F536E4246"),
            (
                "FEDCBA98765432100123456789ABCDEF",
                "000102030405060708090A0B0C0D0E0F",
                "F766678F13F01ADEAC1B3EA955ADB594",
            ),
        ],
    );
}

/// The same draft, appendix A.1.3 (GB/T 32907-2016 example 2): one million encryptions.
#[test]
#[ignore = "one million SM4 blocks"]
fn sm4_gbt_million() {
    let k = h("0123456789ABCDEFFEDCBA9876543210");
    let c = new_block(&BlockSpec::new(CipherId::Sm4), &k).unwrap();
    let mut b = k.clone();
    (0..1_000_000).for_each(|_| c.encrypt_block(&mut b));
    assert_eq!(hex::encode_upper(&b), "595298C7C6FD271F0402F804C33D3F66");
}

/// RC5-32/12/16: R. Rivest, "The RC5 Encryption Algorithm" (FSE 1994), appendix, the five examples,
/// https://people.csail.mit.edu/rivest/pubs/Riv94.pdf page 96. The paper prints each block as two 32-bit words
/// (`printf %.8lX`) of the little-endian loading, so the bytes are each word reversed.
#[test]
fn rc5_paper() {
    let words = |s: &str| -> String {
        s.split(' ')
            .map(|w| hex::encode(h(w).into_iter().rev().collect::<Vec<u8>>()))
            .collect()
    };
    for (k, p, c) in [
        (
            "00000000000000000000000000000000",
            "00000000 00000000",
            "EEDBA521 6D8F4B15",
        ),
        (
            "915F4619BE41B2516355A50110A9CE91",
            "EEDBA521 6D8F4B15",
            "AC13C0F7 52892B5B",
        ),
        (
            "783348E75AEB0F2FD7B169BB8DC16787",
            "AC13C0F7 52892B5B",
            "B7B3422F 92FC6903",
        ),
        (
            "DC49DB1375A5584F6485B413B5F12BAF",
            "B7B3422F 92FC6903",
            "B278C165 CC97D184",
        ),
        (
            "5269F149D41BA0152497574D7F153125",
            "B278C165 CC97D184",
            "15E444EB 249831DA",
        ),
    ] {
        run(&BlockSpec::new(CipherId::Rc5), k, &words(p), &words(c));
    }
}

/// RC5-32/r/b, RFC 2040 section 9.3 (https://www.rfc-editor.org/rfc/rfc2040.txt): the single-block RC5_CBC rows with
/// R >= 1, read as ECB of P xor IV. (R = 0 rows are left out: a spec refuses 0 rounds.)
#[test]
fn rc5_rfc2040() {
    let rows = [
        (
            1,
            "11",
            "0000000000000000",
            "0000000000000000",
            "2f759fe7ad86a378",
        ),
        (
            2,
            "00",
            "0000000000000000",
            "0000000000000000",
            "dca2694bf40e0788",
        ),
        (
            2,
            "00000000",
            "0000000000000000",
            "0000000000000000",
            "dca2694bf40e0788",
        ),
        (
            8,
            "00",
            "0000000000000000",
            "0000000000000000",
            "dcfe098577eca5ff",
        ),
        (
            8,
            "00",
            "0102030405060708",
            "1020304050607080",
            "9646fb77638f9ca8",
        ),
        (
            12,
            "00",
            "0102030405060708",
            "1020304050607080",
            "b2b3209db6594da4",
        ),
        (
            16,
            "00",
            "0102030405060708",
            "1020304050607080",
            "545f7f32a5fc3836",
        ),
        (
            8,
            "01020304",
            "0000000000000000",
            "ffffffffffffffff",
            "8285e7c1b5bc7402",
        ),
        (
            12,
            "01020304",
            "0000000000000000",
            "ffffffffffffffff",
            "fc586f92f7080934",
        ),
        (
            16,
            "01020304",
            "0000000000000000",
            "ffffffffffffffff",
            "cf270ef9717ff7c4",
        ),
        (
            12,
            "0102030405060708",
            "0000000000000000",
            "ffffffffffffffff",
            "e493f1c1bb4d6e8c",
        ),
        (
            8,
            "0102030405060708",
            "0102030405060708",
            "1020304050607080",
            "5c4c041e0f217ac3",
        ),
        (
            12,
            "0102030405060708",
            "0102030405060708",
            "1020304050607080",
            "921f12485373b4f7",
        ),
        (
            16,
            "0102030405060708",
            "0102030405060708",
            "1020304050607080",
            "5ba0ca6bbe7f5fad",
        ),
        (
            8,
            "01020304050607081020304050607080",
            "0102030405060708",
            "1020304050607080",
            "c533771cd0110e63",
        ),
        (
            12,
            "01020304050607081020304050607080",
            "0102030405060708",
            "1020304050607080",
            "294ddb46b3278d60",
        ),
        (
            16,
            "01020304050607081020304050607080",
            "0102030405060708",
            "1020304050607080",
            "dad6bda9dfe8f7e8",
        ),
        (
            12,
            "0102030405",
            "0000000000000000",
            "ffffffffffffffff",
            "97e0787837ed317f",
        ),
        (
            8,
            "0102030405",
            "0000000000000000",
            "ffffffffffffffff",
            "7875dbf6738c6478",
        ),
        (
            8,
            "0102030405",
            "7875dbf6738c6478",
            "0808080808080808",
            "8f34c3c681c99695",
        ),
        (
            8,
            "0102030405",
            "0000000000000000",
            "0000000000000000",
            "7cb3f1df34f94811",
        ),
        (
            8,
            "0102030405",
            "7cb3f1df34f94811",
            "1122334455667701",
            "7fd1a023a5bba217",
        ),
    ];
    for (r, k, iv, p, c) in rows {
        let x: Vec<u8> = h(iv).iter().zip(h(p)).map(|(a, b)| a ^ b).collect();
        let spec = BlockSpec {
            rounds: Some(r),
            ..BlockSpec::new(CipherId::Rc5)
        };
        run(&spec, k, &hex::encode(x), c);
    }
}

/// RC6-32/20/b: Rivest, Robshaw, Sidney, Yin, "The RC6 Block Cipher" v1.1 (AES submission, August 1998), appendix
/// "Test vectors", https://people.csail.mit.edu/rivest/pubs/RRSY98.pdf page 20.
#[test]
fn rc6_paper() {
    let z = "00000000000000000000000000000000";
    let p = "02132435465768798a9bacbdcedfe0f1";
    kats(
        CipherId::Rc6,
        &[
            (z, z, "8fc3a53656b1f778c129df4e9848a41e"),
            (
                "0123456789abcdef0112233445566778",
                p,
                "524e192f4715c6231f51f6367ea43f18",
            ),
            (
                "000000000000000000000000000000000000000000000000",
                z,
                "6cd61bcb190b30384e8a3f168690ae82",
            ),
            (
                "0123456789abcdef0112233445566778899aabbccddeeff0",
                p,
                "688329d019e505041e52e92af95291d4",
            ),
            (
                "0000000000000000000000000000000000000000000000000000000000000000",
                z,
                "8f5fbd0510d15fa893fa3fda6e857ec2",
            ),
            (
                "0123456789abcdef0112233445566778899aabbccddeeff01032547698badcfe",
                p,
                "c8241816f0d7e48920ad16a1674e5d48",
            ),
        ],
    );
}

/// IDEA: the example of X. Lai's thesis, "On the Design and Security of Block Ciphers" (1992), and the next row, as
/// published in Botan's https://raw.githubusercontent.com/randombit/botan/master/src/tests/data/block/idea.vec
/// (the NESSIE IDEA vector server did not answer); cross-checked with Python `cryptography` 50.0.2 `IDEA`.
#[test]
fn idea() {
    kats(
        CipherId::Idea,
        &[
            (
                "00010002000300040005000600070008",
                "0000000100020003",
                "11FBED2B01986DE5",
            ),
            (
                "00010002000300040005000600070008",
                "0102030405060708",
                "540E5FEA18C2F8B1",
            ),
            (
                "ED1BCC9E9267925F3132BA3A8CF9B764",
                "7409000000000000",
                "E18315C171B83765",
            ),
        ],
    );
}

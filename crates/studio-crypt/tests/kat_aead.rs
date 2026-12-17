//! Known-answer tests of the AEAD modes. Each vector is sealed and opened; vectors marked as failures must give
//! `CryptError::Auth` (or `Param` for a tag length the mode does not allow).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::HashMap;

use common::{aes, field, fields, hex, must_fail, runs, stanzas};
use studio_crypt::CryptError;
use studio_crypt::block::{Aes, Block};
use studio_crypt::mode::*;

type Seal<'a> = dyn Fn(&[u8], &[u8], &[u8], usize) -> studio_crypt::Result<(Vec<u8>, Vec<u8>)> + 'a;
type Open<'a> = dyn Fn(&[u8], &[u8], &[u8], &[u8]) -> studio_crypt::Result<Vec<u8>> + 'a;

/// Runs one stanza through `seal` / `open` (arguments: nonce, aad, data, tag length / tag).
fn run(s: &HashMap<String, String>, seal: &Seal<'_>, open: &Open<'_>) {
    let (iv, aad, pt, ct, tag) = (
        field(s, "IV"),
        field(s, "AAD"),
        field(s, "Plaintext"),
        field(s, "Ciphertext"),
        field(s, "Tag"),
    );
    if must_fail(s) {
        assert_eq!(open(&iv, &aad, &ct, &tag), Err(CryptError::Auth), "{s:?}");
        return;
    }
    if runs(s, true) {
        let (c, t) = seal(&iv, &aad, &pt, tag.len()).unwrap();
        assert_eq!((c, t), (ct.clone(), tag.clone()), "{s:?}");
    }
    if runs(s, false) {
        assert_eq!(open(&iv, &aad, &ct, &tag).unwrap(), pt, "{s:?}");
        let mut bad = tag.clone();
        bad[0] ^= 1;
        assert_eq!(open(&iv, &aad, &ct, &bad), Err(CryptError::Auth));
    }
}

/// McGrew–Viega GCM spec test cases 1–18, NIST CAVP GCMVS 1-byte IVs, BoringSSL vectors (60/64-byte IVs) and
/// truncated tags, via OpenSSL's evpciph_aes_common.txt.
#[test]
fn gcm() {
    let mut tag_lens = std::collections::BTreeSet::new();
    for s in stanzas("gcm.txt") {
        let b = aes(&field(&s, "Key"));
        let tag_len = field(&s, "Tag").len();
        if tag_len < 4 {
            // Tags under 32 bits are outside SP 800-38D; the mode refuses them.
            assert!(matches!(
                gcm_open(&b, &field(&s, "IV"), &[], &[], &field(&s, "Tag"), tag_len),
                Err(CryptError::Param(_))
            ));
            continue;
        }
        tag_lens.insert(tag_len);
        run(&s, &|n, a, p, t| gcm_seal(&b, n, a, p, t), &|n, a, c, t| {
            gcm_open(&b, n, a, c, t, t.len())
        });
    }
    assert!(
        tag_lens.len() >= 11 && tag_lens.contains(&5),
        "{tag_lens:?}"
    );
}

/// NIST CAVP CCM vectors (SP 800-38C), one per length combination.
#[test]
fn ccm_cavp() {
    let all = stanzas("ccm.txt");
    for s in &all {
        let b = aes(&field(s, "Key"));
        run(s, &|n, a, p, t| ccm_seal(&b, n, a, p, t), &|n, a, c, t| {
            ccm_open(&b, n, a, c, t, t.len())
        });
    }
    assert_eq!(all.len(), 240);
}

/// RFC 3610 §8 packet vectors #1–#24.
#[test]
fn ccm_rfc3610() {
    let all = stanzas("ccm_rfc3610.txt");
    for s in &all {
        let b = aes(&field(s, "Key"));
        run(s, &|n, a, p, t| ccm_seal(&b, n, a, p, t), &|n, a, c, t| {
            ccm_open(&b, n, a, c, t, t.len())
        });
    }
    assert_eq!(all.len(), 24);
}

/// NIST SP 800-38C appendix C examples 1–4 (example 4: 524288-bit associated data).
#[test]
fn ccm_sp800_38c() {
    let b = aes(&hex("404142434445464748494a4b4c4d4e4f"));
    let r = |a: u8, z: u8| (a..z).collect::<Vec<u8>>();
    let big: Vec<u8> = (0..65536).map(|i| i as u8).collect();
    for (nonce, aad, pt, tag_len, out) in [
        (r(0x10, 0x17), r(0, 8), r(0x20, 0x24), 4, "7162015b4dac255d"),
        (
            r(0x10, 0x18),
            r(0, 16),
            r(0x20, 0x30),
            6,
            "d2a1f0e051ea5f62081a7792073d593d1fc64fbfaccd",
        ),
        (
            r(0x10, 0x1c),
            r(0, 20),
            r(0x20, 0x38),
            8,
            "e3b201a9f5b71a7a9b1ceaeccd97e70b6176aad9a4428aa5484392fbc1b09951",
        ),
        (
            r(0x10, 0x1d),
            big,
            r(0x20, 0x40),
            14,
            "69915dad1e84c6376a68c2967e4dab615ae0fd1faec44cc484828529463ccf72b4ac6bec93e8598e7f0dadbcea5b",
        ),
    ] {
        let (c, t) = ccm_seal(&b, &nonce, &aad, &pt, tag_len).unwrap();
        assert_eq!([c.clone(), t.clone()].concat(), hex(out));
        assert_eq!(ccm_open(&b, &nonce, &aad, &c, &t, tag_len).unwrap(), pt);
    }
}

/// The EAX paper's appendix vectors.
#[test]
fn eax_paper() {
    let all = stanzas("eax.txt");
    for s in &all {
        let b = aes(&field(s, "Key"));
        run(s, &|n, a, p, t| eax_seal(&b, n, a, p, t), &|n, a, c, t| {
            eax_open(&b, n, a, c, t, t.len())
        });
    }
    assert_eq!(all.len(), 10);
}

/// RFC 7253 appendix A sample results, then OpenSSL vectors from the OCB reference implementation.
#[test]
fn ocb3_rfc7253() {
    let all = stanzas("ocb.txt");
    for s in &all {
        let b = aes(&field(s, "Key"));
        run(s, &|n, a, p, t| ocb3_seal(&b, n, a, p, t), &|n, a, c, t| {
            ocb3_open(&b, n, a, c, t, t.len())
        });
    }
    assert_eq!(all.len(), 31);
}

/// RFC 7253 appendix A, the last example: TAGLEN 96, the iterated 128 × (seal) construction, output
/// 479AD363AC366B95A98CA5F3.
#[test]
fn ocb3_rfc7253_iterated() {
    for (klen, taglen, want) in [
        (16, 16, "67E944D23256C5E0B6C61FA22FDF1EA2"),
        (24, 16, "F673F2C3E7174AAE7BAE986CA9F29E17"),
        (32, 16, "D90EB8E9C977C88B79DD793D7FFA161C"),
        (16, 12, "77A3D8E73589158D25D01209"),
        (24, 12, "05D56EAD2752C86BE6932C5E"),
        (32, 12, "5458359AC23B0CBA9E6330DD"),
        (16, 8, "192C9B7BD90BA06A"),
        (24, 8, "0066BC6E0EF34E24"),
        (32, 8, "7D4EA5D445501CBE"),
    ] {
        let mut key = vec![0u8; klen];
        key[klen - 1] = (taglen * 8) as u8;
        let b = aes(&key);
        let mut c = Vec::new();
        for i in 0u32..128 {
            let s = vec![0u8; i as usize];
            let n = |x: u32| {
                let mut v = vec![0u8; 12];
                v[8..].copy_from_slice(&x.to_be_bytes());
                v
            };
            let (ct, t) = ocb3_seal(&b, &n(3 * i + 1), &s, &s, taglen).unwrap();
            c.extend([ct, t].concat());
            let (ct, t) = ocb3_seal(&b, &n(3 * i + 2), &[], &s, taglen).unwrap();
            c.extend([ct, t].concat());
            let (ct, t) = ocb3_seal(&b, &n(3 * i + 3), &s, &[], taglen).unwrap();
            c.extend([ct, t].concat());
        }
        let (ct, t) = ocb3_seal(&b, &n385(), &c, &[], taglen).unwrap();
        assert!(ct.is_empty());
        assert_eq!(t, hex(want), "key {klen} tag {taglen}");
    }
}

fn n385() -> Vec<u8> {
    let mut v = vec![0u8; 12];
    v[8..].copy_from_slice(&385u32.to_be_bytes());
    v
}

/// RFC 5297 A.1 and Wycheproof aes_siv_cmac vectors (one AAD component), via OpenSSL's evpciph_aes_siv.txt.
#[test]
fn siv_vectors() {
    let all = stanzas("siv.txt");
    for s in &all {
        let key = field(s, "Key");
        let (k1, k2) = key.split_at(key.len() / 2);
        let (mac, ctr) = (aes(k1), aes(k2));
        // Every AAD line is one S2V component; `run` passes the first, the closures use them all.
        let comps = fields(s, "AAD");
        let comps: Vec<&[u8]> = comps.iter().map(Vec::as_slice).collect();
        let mut one = s.clone();
        one.remove("AAD");
        run(
            &one,
            &|_, _, p, _| siv_seal(&mac, &ctr, &comps, p),
            &|_, _, c, t| siv_open(&mac, &ctr, &comps, c, t),
        );
    }
    assert!(all.len() > 100);
}

/// RFC 5297 A.2: two AAD components and a nonce as the third.
#[test]
fn siv_rfc5297_a2() {
    let key = hex("7f7e7d7c7b7a79787776757473727170 404142434445464748494a4b4c4d4e4f");
    let (mac, ctr) = (aes(&key[..16]), aes(&key[16..]));
    let ad1 =
        hex("00112233445566778899aabbccddeeffdeaddadadeaddadaffeeddccbbaa99887766554433221100");
    let ad2 = hex("102030405060708090a0");
    let nonce = hex("09f911029d74e35bd84156c5635688c0");
    let pt = hex(
        "7468697320697320736f6d6520706c61696e7465787420746f20656e6372797074207573696e67205349562d414553",
    );
    let (c, v) = siv_seal(&mac, &ctr, &[&ad1, &ad2, &nonce], &pt).unwrap();
    assert_eq!(v, hex("7bdb6e3b432667eb06f4d14bff2fbd0f"));
    assert_eq!(
        c,
        hex(
            "cb900f2fddbe404326601965c889bf17dba77ceb094fa663b7a3f748ba8af829ea64ad544a272e9c485b62a3fd5c0d"
        )
    );
    assert_eq!(
        siv_open(&mac, &ctr, &[&ad1, &ad2, &nonce], &c, &v).unwrap(),
        pt
    );
    assert_eq!(
        siv_open(&mac, &ctr, &[&ad2, &ad1, &nonce], &c, &v),
        Err(CryptError::Auth)
    );
}

fn aes_box(k: &[u8]) -> studio_crypt::Result<Box<dyn Block>> {
    Ok(Box::new(Aes::new(k)?))
}

/// RFC 8452 appendix C (C.1 AES-128, C.2 AES-256, C.3 counter wrap) and Wycheproof aes_gcm_siv vectors.
#[test]
fn gcm_siv_rfc8452() {
    let all = stanzas("gcm_siv.txt");
    for s in &all {
        let key = field(s, "Key");
        let kg = aes(&key);
        let kl = key.len();
        run(
            s,
            &|n, a, p, _| gcm_siv_seal(&kg, &aes_box, kl, n, a, p),
            &|n, a, c, t| gcm_siv_open(&kg, &aes_box, kl, n, a, c, t),
        );
    }
    assert!(all.len() > 200);
}

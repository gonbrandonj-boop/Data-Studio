//! Fuzz-style tests: random keys, IVs, nonces, parameters and lengths (valid and not) through every mode, over AES
//! and the toy 64-bit block. No panic; round trips hold; wrong lengths give Param/Data; any tampering gives Auth.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Rng, Toy, aes};
use studio_crypt::CryptError;
use studio_crypt::block::{Aes, Block};
use studio_crypt::mode::*;
use studio_crypt::pad::{Padding, pad, unpad_len};

fn is_param<T: std::fmt::Debug>(r: studio_crypt::Result<T>) -> bool {
    matches!(r, Err(CryptError::Param(_)))
}

/// A length near a block multiple, sometimes off by one.
fn len(r: &mut Rng, bs: usize) -> usize {
    bs * r.below(6) + if r.below(4) == 0 { r.below(bs) } else { 0 }
}

/// An IV of the right length most of the time.
fn iv(r: &mut Rng, want: usize) -> Vec<u8> {
    let n = if r.below(8) == 0 {
        r.below(2 * want + 2)
    } else {
        want
    };
    r.bytes(n)
}

fn confidentiality(r: &mut Rng, b: &dyn Block) {
    let bs = b.block_size();
    let n = len(r, bs);
    let pt = r.bytes(n);
    let v = iv(r, bs);
    let whole = n.is_multiple_of(bs);
    let iv_ok = v.len() == bs;
    type F = fn(&dyn Block, &[u8], &mut [u8]) -> studio_crypt::Result<()>;
    let pairs: [(F, F); 3] = [
        (cbc_encrypt, cbc_decrypt),
        (pcbc_encrypt, pcbc_decrypt),
        (ofb_apply, ofb_apply),
    ];
    for (i, (e, d)) in pairs.into_iter().enumerate() {
        let mut buf = pt.clone();
        let res = e(b, &v, &mut buf);
        let stream = i == 2;
        if !iv_ok {
            assert!(is_param(res));
            continue;
        }
        if !whole && !stream {
            assert!(matches!(res, Err(CryptError::Data(_))));
            continue;
        }
        res.unwrap();
        d(b, &v, &mut buf).unwrap();
        assert_eq!(buf, pt);
    }
    let mut buf = pt.clone();
    match ecb_encrypt(b, &mut buf) {
        Ok(()) => {
            ecb_decrypt(b, &mut buf).unwrap();
            assert_eq!(buf, pt);
        }
        Err(e) => assert!(!whole && matches!(e, CryptError::Data(_))),
    }
    // CTS: at least one block, any length.
    let variant = [CtsVariant::Cs1, CtsVariant::Cs2, CtsVariant::Cs3][r.below(3)];
    let mut buf = pt.clone();
    match cts_encrypt(b, &v, &mut buf, variant) {
        Ok(()) => {
            cts_decrypt(b, &v, &mut buf, variant).unwrap();
            assert_eq!(buf, pt);
        }
        Err(e) => assert!(!iv_ok || (n < bs && matches!(e, CryptError::Data(_)))),
    }
    // CFB with a random segment (sometimes out of range).
    let seg = r.below(bs + 2);
    let mut buf = pt.clone();
    match cfb_encrypt(b, &v, seg, &mut buf) {
        Ok(()) => {
            cfb_decrypt(b, &v, seg, &mut buf).unwrap();
            assert_eq!(buf, pt);
        }
        Err(e) => assert!(matches!(e, CryptError::Param(_)) && (!iv_ok || seg == 0 || seg > bs)),
    }
    // CTR with a random counter field and start; a split run equals one run.
    let c = Counter {
        offset: r.below(bs + 1),
        width: r.below(bs + 2),
        big_endian: r.below(2) == 0,
    };
    let start = r.next() >> r.below(64);
    let mut one = pt.clone();
    match ctr_apply(b, &v, c, start, &mut one) {
        Ok(()) => {
            let mut two = pt.clone();
            let cut = r.below(n + 1);
            let (x, y) = two.split_at_mut(cut);
            ctr_apply(b, &v, c, start, x).unwrap();
            ctr_apply(b, &v, c, start.wrapping_add(cut as u64), y).unwrap();
            if start.checked_add(cut as u64).is_some() {
                assert_eq!(one, two);
            }
            ctr_apply(b, &v, c, start, &mut one).unwrap();
            assert_eq!(one, pt);
        }
        Err(e) => assert!(matches!(e, CryptError::Param(_))),
    }
    // IGE with a two-block IV.
    let v2 = iv(r, 2 * bs);
    let mut buf = pt.clone();
    match ige_encrypt(b, &v2, &mut buf) {
        Ok(()) => {
            ige_decrypt(b, &v2, &mut buf).unwrap();
            assert_eq!(buf, pt);
        }
        Err(_) => assert!(v2.len() != 2 * bs || !whole),
    }
    assert_eq!(cmac(b, &pt).unwrap().len(), bs);
}

fn tamper(r: &mut Rng, v: &[u8]) -> Vec<u8> {
    let mut t = v.to_vec();
    if !t.is_empty() {
        let i = r.below(t.len());
        t[i] ^= 1 << r.below(8);
    }
    t
}

/// Seal, open, then one-bit tampering of tag, ciphertext and AAD, and truncation, must all fail with Auth.
type SealFn<'a> = dyn Fn(&[u8], &[u8]) -> studio_crypt::Result<(Vec<u8>, Vec<u8>)> + 'a;
type OpenFn<'a> = dyn Fn(&[u8], &[u8], &[u8]) -> studio_crypt::Result<Vec<u8>> + 'a;

fn aead_case(r: &mut Rng, seal: &SealFn<'_>, open: &OpenFn<'_>) {
    let (aad, pt) = (r.upto(40), r.upto(80));
    let Ok((ct, tag)) = seal(&aad, &pt) else {
        return;
    };
    assert_eq!(ct.len(), pt.len());
    assert_eq!(open(&aad, &ct, &tag).unwrap(), pt);
    assert_eq!(open(&aad, &ct, &tamper(r, &tag)), Err(CryptError::Auth));
    // Every open fixes the tag length, so a prefix of the right tag (valid in GCM and EAX) is refused outright.
    let short = &tag[..tag.len() - 1];
    assert!(
        matches!(
            open(&aad, &ct, short),
            Err(CryptError::Data(_) | CryptError::Param(_))
        ),
        "a {}-byte prefix of the tag",
        short.len()
    );
    let mut long = tag.clone();
    long.push(0);
    assert!(matches!(
        open(&aad, &ct, &long),
        Err(CryptError::Data(_) | CryptError::Param(_))
    ));
    if tag.len() < 8 {
        // A short tag collides by chance (1 in 256 for one byte); forgeries are only asserted for long tags.
        return;
    }
    if !ct.is_empty() {
        assert_eq!(open(&aad, &tamper(r, &ct), &tag), Err(CryptError::Auth));
        assert_eq!(open(&aad, &ct[..ct.len() - 1], &tag), Err(CryptError::Auth));
    }
    if !aad.is_empty() {
        assert_eq!(open(&tamper(r, &aad), &ct, &tag), Err(CryptError::Auth));
    }
}

fn factory(k: &[u8]) -> studio_crypt::Result<Box<dyn Block>> {
    Ok(Box::new(Aes::new(k)?))
}

fn aeads(r: &mut Rng, b: &dyn Block, b2: &dyn Block) {
    let nonce_len = r.below(18);
    let n = r.bytes(nonce_len);
    let tag_len = r.below(18);
    let gcm_ok = nonce_len >= 1 && (4..=16).contains(&tag_len) && b.block_size() == 16;
    let res = gcm_seal(b, &n, &[], &[], tag_len);
    assert_eq!(res.is_ok(), gcm_ok);
    aead_case(r, &|a, p| gcm_seal(b, &n, a, p, tag_len), &|a, c, t| {
        gcm_open(b, &n, a, c, t, tag_len)
    });
    let ccm_ok = (7..=13).contains(&nonce_len)
        && (4..=16).contains(&tag_len)
        && tag_len.is_multiple_of(2)
        && b.block_size() == 16;
    assert_eq!(ccm_seal(b, &n, &[], &[], tag_len).is_ok(), ccm_ok);
    aead_case(r, &|a, p| ccm_seal(b, &n, a, p, tag_len), &|a, c, t| {
        ccm_open(b, &n, a, c, t, tag_len)
    });
    aead_case(r, &|a, p| eax_seal(b, &n, a, p, tag_len), &|a, c, t| {
        eax_open(b, &n, a, c, t, tag_len)
    });
    let ocb_ok =
        (1..=15).contains(&nonce_len) && (1..=16).contains(&tag_len) && b.block_size() == 16;
    assert_eq!(ocb3_seal(b, &n, &[], &[], tag_len).is_ok(), ocb_ok);
    aead_case(r, &|a, p| ocb3_seal(b, &n, a, p, tag_len), &|a, c, t| {
        ocb3_open(b, &n, a, c, t, tag_len)
    });
    aead_case(r, &|a, p| siv_seal(b, b2, &[a, &n], p), &|a, c, t| {
        siv_open(b, b2, &[a, &n], c, t)
    });
    let kl = [16, 32, 24][r.below(3)];
    let siv_ok = nonce_len == 12 && kl != 24 && b.block_size() == 16;
    assert_eq!(gcm_siv_seal(b, &factory, kl, &n, &[], &[]).is_ok(), siv_ok);
    aead_case(
        r,
        &|a, p| gcm_siv_seal(b, &factory, kl, &n, a, p),
        &|a, c, t| gcm_siv_open(b, &factory, kl, &n, a, c, t),
    );
}

fn xts_case(r: &mut Rng, b: &dyn Block, b2: &dyn Block) {
    let n = r.below(100);
    let pt = r.bytes(n);
    let t = sector_tweak(r.next());
    let mut buf = pt.clone();
    match xts_encrypt(b, b2, &t, &mut buf) {
        Ok(()) => {
            xts_decrypt(b, b2, &t, &mut buf).unwrap();
            assert_eq!(buf, pt);
        }
        Err(CryptError::Data(_)) => assert!(n < 16),
        Err(e) => assert!(matches!(e, CryptError::Param(_)) && b.block_size() != 16),
    }
}

fn pad_case(r: &mut Rng) {
    let block = r.below(40);
    let p = [
        Padding::Pkcs7,
        Padding::Zero,
        Padding::AnsiX923,
        Padding::Iso10126,
        Padding::Iso7816,
        Padding::None,
    ][r.below(6)];
    let data = r.upto(100);
    let mut fill = |b: &mut [u8]| b.fill(0x5a);
    match pad(&data, block, p, &mut fill) {
        Ok(padded) => {
            if p != Padding::None {
                assert_eq!(padded.len() % block, 0);
            }
            let n = unpad_len(&padded, block, p).unwrap();
            if p == Padding::Zero {
                assert!(n <= data.len() && data[n..].iter().all(|&b| b == 0));
            } else {
                assert_eq!(n, data.len());
            }
        }
        Err(e) => assert!(matches!(e, CryptError::Param(_)) && block == 0),
    }
    // Random bytes never panic the unpadder.
    let _ = unpad_len(&r.upto(64), r.below(40), p);
}

fn fuzz(iters: usize, seed: u64) {
    let mut r = Rng(seed);
    for i in 0..iters {
        let kl = [16, 24, 32][r.below(3)];
        let k = r.bytes(kl);
        let a = aes(&k);
        let a2 = aes(&r.bytes(16));
        let toy = Toy::new(r.next());
        confidentiality(&mut r, &a);
        confidentiality(&mut r, &toy);
        aeads(&mut r, &a, &a2);
        if i % 8 == 0 {
            // AEAD and XTS refuse a 64-bit block.
            aeads(&mut r, &toy, &toy);
            xts_case(&mut r, &toy, &a);
        }
        xts_case(&mut r, &a, &a2);
        pad_case(&mut r);
    }
}

#[test]
fn fuzz_short() {
    fuzz(1500, 0x5eed);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_long() {
    fuzz(200_000, 0xdead_beef);
}

/// A block size of zero or beyond any real cipher is refused, never looped on.
#[test]
fn absurd_block_sizes_refused() {
    struct Odd(usize);
    impl Block for Odd {
        fn block_size(&self) -> usize {
            self.0
        }
        fn encrypt_block(&self, _: &mut [u8]) {}
        fn decrypt_block(&self, _: &mut [u8]) {}
    }
    for bs in [0, 257, usize::MAX] {
        let b = Odd(bs);
        let mut d = [0u8; 4];
        assert!(is_param(ecb_encrypt(&b, &mut d)));
        assert!(is_param(ctr_apply(
            &b,
            &[],
            Counter::full_be(16),
            0,
            &mut d
        )));
        assert!(is_param(cfb_encrypt(&b, &[], 1, &mut d)));
        assert!(is_param(cmac(&b, &d)));
        assert!(is_param(gcm_seal(&b, &[1], &[], &[], 16)));
    }
}

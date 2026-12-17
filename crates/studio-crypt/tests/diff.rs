//! Differential tests against the vetted RustCrypto crates (AES only), on random keys, IVs and lengths.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use aes::cipher::block_padding::NoPadding;
use aes::cipher::{
    BlockModeDecrypt, BlockModeEncrypt, KeyInit, KeyIvInit, StreamCipher, StreamCipherSeek,
};
use aes::{Aes128, Aes256};
use aes_gcm::aead::consts::{U8, U10, U12, U13, U16};
use aes_gcm::aead::{Aead, Payload};
use common::{Rng, aes};
use studio_crypt::block::{Aes, Block};
use studio_crypt::mode::*;

const ROUNDS: usize = 200;

fn ours(data: &[u8], f: impl Fn(&mut [u8])) -> Vec<u8> {
    let mut b = data.to_vec();
    f(&mut b);
    b
}

#[test]
fn cbc_pcbc_ige_vs_rustcrypto() {
    let mut r = Rng(1);
    for _ in 0..ROUNDS {
        let (k, iv, iv2) = (r.bytes(16), r.bytes(16), r.bytes(32));
        let n = 16 * r.below(8);
        let pt = r.bytes(n);
        let a = aes(&k);
        let mut buf = pt.clone();
        let theirs = cbc::Encryptor::<Aes128>::new_from_slices(&k, &iv)
            .unwrap()
            .encrypt_padded::<NoPadding>(&mut buf, pt.len())
            .unwrap()
            .to_vec();
        assert_eq!(ours(&pt, |d| cbc_encrypt(&a, &iv, d).unwrap()), theirs);
        assert_eq!(ours(&theirs, |d| cbc_decrypt(&a, &iv, d).unwrap()), pt);
        let mut buf = pt.clone();
        let theirs = pcbc::Encryptor::<Aes128>::new_from_slices(&k, &iv)
            .unwrap()
            .encrypt_padded::<NoPadding>(&mut buf, pt.len())
            .unwrap()
            .to_vec();
        assert_eq!(ours(&pt, |d| pcbc_encrypt(&a, &iv, d).unwrap()), theirs);
        let mut buf = theirs.clone();
        let back = pcbc::Decryptor::<Aes128>::new_from_slices(&k, &iv)
            .unwrap()
            .decrypt_padded::<NoPadding>(&mut buf)
            .unwrap()
            .to_vec();
        assert_eq!(ours(&theirs, |d| pcbc_decrypt(&a, &iv, d).unwrap()), back);
        let mut buf = pt.clone();
        let theirs = ige::Encryptor::<Aes128>::new_from_slices(&k, &iv2)
            .unwrap()
            .encrypt_padded::<NoPadding>(&mut buf, pt.len())
            .unwrap()
            .to_vec();
        assert_eq!(ours(&pt, |d| ige_encrypt(&a, &iv2, d).unwrap()), theirs);
        assert_eq!(ours(&theirs, |d| ige_decrypt(&a, &iv2, d).unwrap()), pt);
    }
}

#[test]
fn stream_modes_vs_rustcrypto() {
    let mut r = Rng(2);
    for _ in 0..ROUNDS {
        let (k, iv) = (r.bytes(32), r.bytes(16));
        let pt = r.upto(100);
        let a = aes(&k);
        let mut t = pt.clone();
        cfb_mode::Encryptor::<Aes256>::new_from_slices(&k, &iv)
            .unwrap()
            .encrypt(&mut t);
        assert_eq!(ours(&pt, |d| cfb_encrypt(&a, &iv, 16, d).unwrap()), t);
        assert_eq!(ours(&t, |d| cfb_decrypt(&a, &iv, 16, d).unwrap()), pt);
        let mut t = pt.clone();
        cfb8::Encryptor::<Aes256>::new_from_slices(&k, &iv)
            .unwrap()
            .encrypt(&mut t);
        assert_eq!(ours(&pt, |d| cfb_encrypt(&a, &iv, 1, d).unwrap()), t);
        assert_eq!(ours(&t, |d| cfb_decrypt(&a, &iv, 1, d).unwrap()), pt);
        let mut t = pt.clone();
        ofb::Ofb::<Aes256>::new_from_slices(&k, &iv)
            .unwrap()
            .apply_keystream(&mut t);
        assert_eq!(ours(&pt, |d| ofb_apply(&a, &iv, d).unwrap()), t);
    }
}

#[test]
fn ctr_flavours_and_seek_vs_rustcrypto() {
    let mut r = Rng(3);
    for _ in 0..ROUNDS {
        let (k, mut iv) = (r.bytes(16), r.bytes(16));
        // Push the counters near their wrap point half of the time.
        if r.below(2) == 0 {
            iv[8..].fill(0xff);
            iv[..4].fill(0xff);
        }
        let pt = r.upto(200);
        let start = r.below(1000) as u64;
        let a = aes(&k);
        let ctr = |c: Counter| ours(&pt, |d| ctr_apply(&a, &iv, c, start, d).unwrap());
        let mut t = pt.clone();
        let mut c = ctr::Ctr128BE::<Aes128>::new_from_slices(&k, &iv).unwrap();
        c.seek(start);
        c.apply_keystream(&mut t);
        assert_eq!(ctr(Counter::full_be(16)), t);
        let mut t = pt.clone();
        let mut c = ctr::Ctr32BE::<Aes128>::new_from_slices(&k, &iv).unwrap();
        c.seek(start);
        c.apply_keystream(&mut t);
        assert_eq!(
            ctr(Counter {
                offset: 12,
                width: 4,
                big_endian: true
            }),
            t
        );
        let mut t = pt.clone();
        let mut c = ctr::Ctr64LE::<Aes128>::new_from_slices(&k, &iv).unwrap();
        c.seek(start);
        c.apply_keystream(&mut t);
        assert_eq!(
            ctr(Counter {
                offset: 0,
                width: 8,
                big_endian: false
            }),
            t
        );
    }
}

#[test]
fn cts_and_xts_vs_rustcrypto() {
    use cts::{Decrypt, Encrypt};
    let mut r = Rng(4);
    for _ in 0..ROUNDS {
        let (k, k2, iv) = (r.bytes(16), r.bytes(16), r.bytes(16));
        let n = 16 + r.below(80);
        let pt = r.bytes(n);
        let a = aes(&k);
        let mut t = vec![0u8; pt.len()];
        // A single block is plain CBC in SP 800-38A and OpenSSL ("16 bytes with CS3 should return the same as plain
        // CBC mode", evpciph_aes_cts.txt, covered by the KATs); the cts 0.7 crate steals an empty tail instead.
        let variants: &[CtsVariant] = if pt.len() == 16 {
            &[CtsVariant::Cs1, CtsVariant::Cs2]
        } else {
            &[CtsVariant::Cs1, CtsVariant::Cs2, CtsVariant::Cs3]
        };
        for &v in variants {
            match v {
                CtsVariant::Cs1 => cts::CbcCs1::<Aes128>::new_from_slices(&k, &iv)
                    .unwrap()
                    .encrypt_b2b(&pt, &mut t)
                    .unwrap(),
                CtsVariant::Cs2 => cts::CbcCs2::<Aes128>::new_from_slices(&k, &iv)
                    .unwrap()
                    .encrypt_b2b(&pt, &mut t)
                    .unwrap(),
                CtsVariant::Cs3 => cts::CbcCs3::<Aes128>::new_from_slices(&k, &iv)
                    .unwrap()
                    .encrypt_b2b(&pt, &mut t)
                    .unwrap(),
            }
            assert_eq!(
                ours(&pt, |d| cts_encrypt(&a, &iv, d, v).unwrap()),
                t,
                "{v:?} {}",
                pt.len()
            );
            assert_eq!(ours(&t, |d| cts_decrypt(&a, &iv, d, v).unwrap()), pt);
            let mut back = t.clone();
            if v == CtsVariant::Cs3 {
                cts::CbcCs3::<Aes128>::new_from_slices(&k, &iv)
                    .unwrap()
                    .decrypt(&mut back)
                    .unwrap();
                assert_eq!(back, pt);
            }
        }
        let sector = r.next();
        let x = xts_mode::Xts128::new(
            Aes128::new_from_slice(&k).unwrap(),
            Aes128::new_from_slice(&k2).unwrap(),
        );
        let mut t = pt.clone();
        x.encrypt_sector(&mut t, xts_mode::get_tweak_default(u128::from(sector)));
        let b2 = aes(&k2);
        assert_eq!(
            ours(&pt, |d| xts_encrypt(&a, &b2, &sector_tweak(sector), d)
                .unwrap()),
            t
        );
        assert_eq!(
            ours(&t, |d| xts_decrypt(&a, &b2, &sector_tweak(sector), d)
                .unwrap()),
            pt
        );
    }
}

#[test]
fn cmac_vs_rustcrypto() {
    use cmac::Mac;
    let mut r = Rng(5);
    for _ in 0..ROUNDS {
        let (k, m) = (r.bytes(16), r.upto(70));
        let mut mac = cmac::Cmac::<Aes128>::new_from_slice(&k).unwrap();
        mac.update(&m);
        assert_eq!(
            cmac(&aes(&k), &m).unwrap(),
            mac.finalize().into_bytes().to_vec()
        );
    }
}

fn split(v: Vec<u8>, tag: usize) -> (Vec<u8>, Vec<u8>) {
    let at = v.len() - tag;
    (v[..at].to_vec(), v[at..].to_vec())
}

#[test]
fn aeads_vs_rustcrypto() {
    let mut r = Rng(6);
    for _ in 0..ROUNDS {
        let k = r.bytes(16);
        let (pt, aad) = (r.upto(90), r.upto(40));
        let a = aes(&k);
        let p = || Payload {
            msg: &pt,
            aad: &aad,
        };
        // GCM, 12- and 16-byte nonces.
        let n = r.bytes(12);
        let t = aes_gcm::Aes128Gcm::new_from_slice(&k)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(gcm_seal(&a, &n, &aad, &pt, 16).unwrap(), split(t, 16));
        let n = r.bytes(16);
        let t = aes_gcm::AesGcm::<Aes128, U16>::new_from_slice(&k)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(gcm_seal(&a, &n, &aad, &pt, 16).unwrap(), split(t, 16));
        // CCM: 8-byte tag, 13-byte nonce; 10-byte tag, 12-byte nonce.
        let n = r.bytes(13);
        let t = ccm::Ccm::<Aes128, U8, U13>::new_from_slice(&k)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(ccm_seal(&a, &n, &aad, &pt, 8).unwrap(), split(t, 8));
        let n = r.bytes(12);
        let t = ccm::Ccm::<Aes128, U10, U12>::new_from_slice(&k)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(ccm_seal(&a, &n, &aad, &pt, 10).unwrap(), split(t, 10));
        // EAX (16-byte nonce and tag), OCB3 (12-byte nonce, 16-byte tag).
        let n = r.bytes(16);
        let t = eax::Eax::<Aes128>::new_from_slice(&k)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(eax_seal(&a, &n, &aad, &pt, 16).unwrap(), split(t, 16));
        let n = r.bytes(12);
        let t = ocb3::Ocb3::<Aes128, U12, U16>::new_from_slice(&k)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(ocb3_seal(&a, &n, &aad, &pt, 16).unwrap(), split(t, 16));
        // SIV with three header components; output V || C.
        let k2 = r.bytes(32);
        let heads = [aad.clone(), r.upto(20), r.bytes(16)];
        let t = aes_siv::siv::Aes128Siv::new_from_slice(&k2)
            .unwrap()
            .encrypt(&heads, &pt)
            .unwrap();
        let hs: Vec<&[u8]> = heads.iter().map(Vec::as_slice).collect();
        let (c, v) = siv_seal(&aes(&k2[..16]), &aes(&k2[16..]), &hs, &pt).unwrap();
        assert_eq!([v, c].concat(), t);
        // GCM-SIV, AES-128 and AES-256.
        let n = r.bytes(12);
        let factory =
            |k: &[u8]| -> studio_crypt::Result<Box<dyn Block>> { Ok(Box::new(Aes::new(k)?)) };
        let t = aes_gcm_siv::Aes128GcmSiv::new_from_slice(&k)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(
            gcm_siv_seal(&a, &factory, 16, &n, &aad, &pt).unwrap(),
            split(t, 16)
        );
        let k3 = r.bytes(32);
        let t = aes_gcm_siv::Aes256GcmSiv::new_from_slice(&k3)
            .unwrap()
            .encrypt(n.as_slice().try_into().unwrap(), p())
            .unwrap();
        assert_eq!(
            gcm_siv_seal(&aes(&k3), &factory, 32, &n, &aad, &pt).unwrap(),
            split(t, 16)
        );
    }
}

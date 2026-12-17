//! Known-answer tests of the confidentiality modes and CMAC.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{aes, field, hex, runs, stanzas};
use studio_crypt::block::Block;
use studio_crypt::mode::*;

type InPlace<'a> = dyn Fn(&dyn Block, &[u8], &mut [u8]) -> studio_crypt::Result<()> + 'a;

fn check_both(
    b: &dyn Block,
    iv: &[u8],
    pt: &[u8],
    ct: &[u8],
    enc: &InPlace<'_>,
    dec: &InPlace<'_>,
    s: &std::collections::HashMap<String, String>,
) {
    if runs(s, true) {
        let mut buf = pt.to_vec();
        enc(b, iv, &mut buf).unwrap();
        assert_eq!(buf, ct, "{s:?}");
    }
    if runs(s, false) {
        let mut buf = ct.to_vec();
        dec(b, iv, &mut buf).unwrap();
        assert_eq!(buf, pt, "{s:?}");
    }
}

/// NIST SP 800-38A appendix F (F.1 ECB, F.2 CBC, F.3 CFB-8 / CFB-128, F.4 OFB, F.5 CTR) and NIST AESAVS vectors.
#[test]
fn sp800_38a() {
    let mut seen = std::collections::BTreeMap::new();
    for s in stanzas("sp800_38a.txt") {
        let cipher = s["Cipher"].to_lowercase();
        let mode = cipher.rsplit('-').next().unwrap().to_string();
        let b = aes(&field(&s, "Key"));
        let (iv, pt, ct) = (
            field(&s, "IV"),
            field(&s, "Plaintext"),
            field(&s, "Ciphertext"),
        );
        let (enc, dec): (Box<InPlace<'static>>, Box<InPlace<'static>>) = match mode.as_str() {
            "ecb" => (
                Box::new(|b, _, d| ecb_encrypt(b, d)),
                Box::new(|b, _, d| ecb_decrypt(b, d)),
            ),
            "cbc" => (Box::new(cbc_encrypt), Box::new(cbc_decrypt)),
            "cfb" => (
                Box::new(|b, iv, d| cfb_encrypt(b, iv, 16, d)),
                Box::new(|b, iv, d| cfb_decrypt(b, iv, 16, d)),
            ),
            "cfb8" => (
                Box::new(|b, iv, d| cfb_encrypt(b, iv, 1, d)),
                Box::new(|b, iv, d| cfb_decrypt(b, iv, 1, d)),
            ),
            "ofb" => (Box::new(ofb_apply), Box::new(ofb_apply)),
            "ctr" => {
                let f = |b: &dyn Block, iv: &[u8], d: &mut [u8]| {
                    ctr_apply(b, iv, Counter::full_be(16), 0, d)
                };
                (Box::new(f), Box::new(f))
            }
            other => panic!("unexpected mode {other}"),
        };
        check_both(&b, &iv, &pt, &ct, &*enc, &*dec, &s);
        *seen.entry(mode).or_insert(0) += 1;
    }
    assert_eq!(seen.len(), 6, "{seen:?}");
}

/// The CTR test with a block split at every byte offset: random access gives the same keystream.
#[test]
fn ctr_random_access() {
    let b = aes(&hex("2b7e151628aed2a6abf7158809cf4f3c"));
    let iv = hex("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff");
    let pt = hex(
        "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710",
    );
    // SP 800-38A F.5.1.
    let ct = hex(
        "874d6191b620e3261bef6864990db6ce9806f66b7970fdff8617187bb9fffdff5ae4df3edbd5d35e5b4f09020db03eab1e031dda2fbe03d1792170a0f3009cee",
    );
    for cut in 0..pt.len() {
        let mut buf = pt.clone();
        let (a, z) = buf.split_at_mut(cut);
        ctr_apply(&b, &iv, Counter::full_be(16), 0, a).unwrap();
        ctr_apply(&b, &iv, Counter::full_be(16), cut as u64, z).unwrap();
        assert_eq!(buf, ct);
    }
}

/// A 32-bit counter field wraps inside its bytes only (the GCM convention) and a little-endian one counts from
/// its first byte: checked against a hand-built counter block sequence.
#[test]
fn ctr_counter_field_wraps() {
    let b = aes(&[7; 16]);
    let mut iv = [0xaa; 16];
    iv[12..].copy_from_slice(&[0xff; 4]);
    let mut got = vec![0u8; 32];
    ctr_apply(
        &b,
        &iv,
        Counter {
            offset: 12,
            width: 4,
            big_endian: true,
        },
        0,
        &mut got,
    )
    .unwrap();
    let mut want = Vec::new();
    for ctr in [[0xff; 4], [0; 4]] {
        let mut blk = iv;
        blk[12..].copy_from_slice(&ctr);
        b.encrypt_block(&mut blk);
        want.extend_from_slice(&blk);
    }
    assert_eq!(got, want);
    let mut got = vec![0u8; 16];
    let mut iv = [0u8; 16];
    iv[0] = 0xff;
    ctr_apply(
        &b,
        &iv,
        Counter {
            offset: 0,
            width: 2,
            big_endian: false,
        },
        16,
        &mut got,
    )
    .unwrap();
    let mut blk = [0u8; 16];
    blk[1] = 1;
    b.encrypt_block(&mut blk);
    assert_eq!(got, blk);
}

/// SP 800-38A addendum CBC-CS1/CS2/CS3 over the RFC 3962 inputs, as published in OpenSSL's evpciph_aes_cts.txt.
#[test]
fn cbc_cts() {
    let mut n = 0;
    for s in stanzas("cts.txt") {
        let b = aes(&field(&s, "Key"));
        let (iv, pt, ct) = (
            field(&s, "IV"),
            field(&s, "Plaintext"),
            field(&s, "Ciphertext"),
        );
        if !s["Cipher"].to_lowercase().ends_with("-cts") {
            check_both(&b, &iv, &pt, &ct, &cbc_encrypt, &cbc_decrypt, &s);
            continue;
        }
        let v = match s.get("CTSMode").map(String::as_str) {
            None | Some("CS1") => CtsVariant::Cs1,
            Some("CS2") => CtsVariant::Cs2,
            Some("CS3") => CtsVariant::Cs3,
            Some(other) => panic!("{other}"),
        };
        let enc = move |b: &dyn Block, iv: &[u8], d: &mut [u8]| cts_encrypt(b, iv, d, v);
        let dec = move |b: &dyn Block, iv: &[u8], d: &mut [u8]| cts_decrypt(b, iv, d, v);
        check_both(&b, &iv, &pt, &ct, &enc, &dec, &s);
        n += 1;
    }
    assert!(n >= 30);
}

/// IEEE 1619-2007 XTS-AES vectors (and OpenSSL length coverage), tweak given as 16 bytes.
#[test]
fn xts_ieee1619() {
    let stz = stanzas("xts.txt");
    for s in &stz {
        let key = field(s, "Key");
        let (k1, k2) = key.split_at(key.len() / 2);
        let (k1, k2) = (aes(k1), aes(k2));
        let tweak: [u8; 16] = field(s, "IV").try_into().unwrap();
        let enc = |b: &dyn Block, _: &[u8], d: &mut [u8]| xts_encrypt(b, &k2, &tweak, d);
        let dec = |b: &dyn Block, _: &[u8], d: &mut [u8]| xts_decrypt(b, &k2, &tweak, d);
        check_both(
            &k1,
            &[],
            &field(s, "Plaintext"),
            &field(s, "Ciphertext"),
            &enc,
            &dec,
            s,
        );
    }
    assert!(stz.len() >= 40);
    // IEEE 1619 vector 4 uses data-unit sequence number 0 written as a sector: the same tweak bytes.
    assert_eq!(
        sector_tweak(0x01_2345_6789),
        hex("8967452301000000 0000000000000000").as_slice()
    );
}

/// OpenSSL test/igetest.c `ige_test_vectors` (AES-128, the reference IGE convention).
#[test]
fn ige_openssl() {
    let b = aes(&hex("000102030405060708090a0b0c0d0e0f"));
    let iv = hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
    let mut buf = vec![0u8; 32];
    ige_encrypt(&b, &iv, &mut buf).unwrap();
    assert_eq!(
        buf,
        hex("1a8519a6557be652e9da8e43da4ef4453cf456b4ca488aa383c79c98b34797cb")
    );
    ige_decrypt(&b, &iv, &mut buf).unwrap();
    assert_eq!(buf, vec![0u8; 32]);

    let b = aes(b"This is an imple");
    let iv = b"mentation of IGE mode for OpenSS";
    let ct = hex("4c2e204c6574277320686f70652042656e20676f74206974207269676874210a");
    let mut buf = ct.clone();
    ige_decrypt(&b, iv, &mut buf).unwrap();
    assert_eq!(
        buf,
        hex("99706487a1cde613bc6de0b6f24b1c7aa448c8b9c3403e3467a8cad89340f53b")
    );
    ige_encrypt(&b, iv, &mut buf).unwrap();
    assert_eq!(buf, ct);
}

/// RFC 4493 §4 examples 1–4 (SP 800-38B D.1) and OpenSSL's evpmac_common.txt AES CMAC vectors.
#[test]
fn cmac_rfc4493() {
    let b = aes(&hex("2b7e151628aed2a6abf7158809cf4f3c"));
    let m = hex(
        "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710",
    );
    for (len, tag) in [
        (0, "bb1d6929e95937287fa37d129b756746"),
        (16, "070a16b46b4d4144f79bdd9dd04a287c"),
        (40, "dfa66747de9ae63030ca32611497c827"),
        (64, "51f0bebf7e3b9d92fc49741779363cfe"),
    ] {
        assert_eq!(cmac(&b, &m[..len]).unwrap(), hex(tag));
    }
    for (key, msg, tag) in [
        (
            "77A77FAF290C1FA30C683DF16BA7A77B",
            "020683E1F0392F4CAC54318B6029259E9C553DBC4B6AD998E64D58E4E7DC2E13",
            "FBFEA41BF9740CB501F1292C21CEBB40",
        ),
        (
            "7B32391369AA4CA97558095BE3C3EC862BD057CEF1E32D62",
            "",
            "E4D9340B03E67DEFD4969CC1ED3735E6",
        ),
        (
            "0B122AC8F34ED1FE082A3625D157561454167AC145A10BBF77C6A70596D574F1",
            "498B53FDEC87EDCBF07097DCCDE93A084BAD7501A224E388DF349CE18959FE8485F8AD1537F0D896EA73BEDC7214713F",
            "F62C46329B41085625669BAF51DEA66A",
        ),
    ] {
        assert_eq!(cmac(&aes(&hex(key)), &hex(msg)).unwrap(), hex(tag));
    }
}

/// CMAC over the 64-bit TDEA block: NIST CSRC "Cryptographic Standards and Guidelines" examples, CMAC-TDES
/// (Generation), three-key and two-key (Key3 = Key1) samples #1-#4,
/// https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Standards-and-Guidelines/documents/examples/TDES_CMAC.pdf
/// (the SP 800-38B appendix D TDEA examples).
#[test]
fn cmac_tdea_sp800_38b() {
    let m = hex("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51");
    let three = hex("0123456789abcdef23456789abcdef01456789abcdef0123");
    let two = hex("0123456789abcdef23456789abcdef01");
    for (key, tags) in [
        (
            three,
            [
                "7db0d37df936c550",
                "30239cf1f52e6609",
                "6c9f3ee4923f6be2",
                "99429bd0bf7904e5",
            ],
        ),
        (
            two,
            [
                "79ce52a7f786a960",
                "cc18a0b79af2413b",
                "c06d377ecd101969",
                "9cd33580f9b64dfb",
            ],
        ),
    ] {
        let spec = studio_crypt::block::BlockSpec::new(studio_crypt::block::CipherId::TripleDes);
        let b = studio_crypt::block::new_block(&spec, &key).unwrap();
        for (len, tag) in [0, 16, 20, 32].into_iter().zip(tags) {
            assert_eq!(cmac(b.as_ref(), &m[..len]).unwrap(), hex(tag), "{len}");
        }
    }
}

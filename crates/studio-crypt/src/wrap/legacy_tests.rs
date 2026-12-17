#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::hash::test_rng::TestRng;
use crate::kdf::{Pkcs12Purpose, pkcs12_kdf, pkcs12_password};

const PASSWORD: &[u8] = b"studio-test";

macro_rules! vectors {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../../tests/vectors/", $name)).as_slice())),*]
    };
}

/// The throwaway test key (`rsa2048_test_pkcs8.pem`) re-encrypted under "studio-test" by OpenSSL 3.5.9:
/// `openssl pkcs8 -topk8 -v1 <PBE-...> -iter 2048 -provider legacy -provider default`,
/// `openssl pkcs8 -topk8 -v2 des3 -v2prf hmacWithSHA1 -iter 2048` (and `-v2 des-cbc`, `-v2 aes-256-cbc -v2prf
/// hmacWithSHA1`), and `openssl rsa -traditional -<des|des3|aes128|aes192|aes256>`. Every file was checked to decrypt
/// to the same key with Python `cryptography` 50.0.2 or pycryptodome 4.8 `RSA.import_key`; the four neither reads
/// (PBE-SHA1-2DES, PBE-SHA1-RC2-128, PBE-SHA1-RC4-40, PBES2 DES-CBC) by `tests/vectors/xcheck_legacy_keys.py`, an
/// independent hashlib + pycryptodome decryption.
const LEGACY: [(&str, &[u8]); 18] = vectors![
    "legacy_pbe_md5_des.pem",
    "legacy_pbe_sha1_des.pem",
    "legacy_pbe_md5_rc2_64.pem",
    "legacy_pbe_sha1_rc2_64.pem",
    "legacy_pbe_sha1_3des.pem",
    "legacy_pbe_sha1_2des.pem",
    "legacy_pbe_sha1_rc2_128.pem",
    "legacy_pbe_sha1_rc2_40.pem",
    "legacy_pbe_sha1_rc4_128.pem",
    "legacy_pbe_sha1_rc4_40.pem",
    "legacy_pbes2_des3_sha1.pem",
    "legacy_pbes2_des_sha256.pem",
    "legacy_pbes2_aes256_sha1.pem",
    "legacy_trad_des.pem",
    "legacy_trad_des3.pem",
    "legacy_trad_aes128.pem",
    "legacy_trad_aes192.pem",
    "legacy_trad_aes256.pem",
];

fn test_key() -> RsaKey {
    RsaKey::from_pem(include_bytes!("../../tests/vectors/rsa2048_test_pkcs8.pem")).unwrap()
}

#[test]
fn legacy_encrypted_keys_open() {
    let plain = test_key();
    for (name, pem) in LEGACY {
        let key =
            RsaKey::from_pem_encrypted(pem, PASSWORD).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(key.0 == plain.0, "{name}");
        assert_eq!(
            RsaKey::from_pem_encrypted(pem, b"studio-tesT").unwrap_err(),
            CryptError::Auth,
            "{name}"
        );
        if !name.starts_with("legacy_trad") {
            let der = read(&KeyForm::Pem, pem, MAX_WRAPPED_KEY).unwrap();
            assert!(RsaKey::from_der_encrypted(&der, PASSWORD).unwrap().0 == plain.0);
        }
    }
}

/// PKCS#12 KDF (RFC 7292 B.2) known answers from OpenSSL 3.5.9 `openssl kdf -keylen <n> -kdfopt digest:<d> -kdfopt
/// hexpass:<BMP password> -kdfopt hexsalt:<salt> -kdfopt iter:<i> -kdfopt id:<1|2|3> PKCS12KDF`. The SHA-256 row is
/// also the `pkcs12` crate's published vector (tests/kdf.rs, "ge@äheim").
#[test]
fn pkcs12_kdf_openssl() {
    let l = Limits::DEFAULT;
    let pw = pkcs12_password(PASSWORD).unwrap();
    assert_eq!(
        hex::encode(&*pw),
        "00730074007500640069006f002d00740065007300740000"
    );
    let salt = hex::decode("0102030405060708").unwrap();
    for (purpose, want) in [
        (
            Pkcs12Purpose::Key,
            "a5586a6c3ce7a22d38efff95570ebf65e479ad21d6f32a24",
        ),
        (
            Pkcs12Purpose::Iv,
            "9e0e9d73b4e79fc24e44771ccfeacecae972906357566cf8",
        ),
        (
            Pkcs12Purpose::Mac,
            "0a472ab0046cbb5113211ba3e00cda6bd13cc70e0d7fd69b",
        ),
    ] {
        let k = pkcs12_kdf(HashId::Sha1, &pw, &salt, purpose, 2048, 24, &l).unwrap();
        assert_eq!(hex::encode(&*k), want);
    }
    // Empty password (BMP "0000"), 10-byte salt, 70 bytes: four SHA-1 blocks, so the I_j update runs three times.
    let k = pkcs12_kdf(
        HashId::Sha1,
        &pkcs12_password(b"").unwrap(),
        &hex::decode("aabbccddeeff00112233").unwrap(),
        Pkcs12Purpose::Key,
        1,
        70,
        &l,
    )
    .unwrap();
    assert_eq!(
        hex::encode(&*k),
        "15d91cb18e0ad77e8f5ae944e339e49ee7fdbec0774084ecbf2aa36a9905b5ea39e6a81ad879abeab1abca3365de56b26af4d3c1b7abc0ba8f6dee20ea25ac3c9104c53cf1bc"
    );
    let k = pkcs12_kdf(
        HashId::Sha256,
        &pkcs12_password("ge@äheim".as_bytes()).unwrap(),
        &salt,
        Pkcs12Purpose::Key,
        1,
        32,
        &l,
    )
    .unwrap();
    assert_eq!(
        hex::encode(&*k),
        "637bbe1fe81bfc5abb031f335548d5dced0f0051c69cc2b9c28b2c66935085e5"
    );
    assert!(matches!(
        pkcs12_kdf(HashId::Md5, &pw, &salt, Pkcs12Purpose::Key, 1, 8, &l),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pkcs12_kdf(HashId::Sha1, &pw, &salt, Pkcs12Purpose::Key, 0, 8, &l),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pkcs12_kdf(
            HashId::Sha1,
            &pw,
            &salt,
            Pkcs12Purpose::Key,
            u32::MAX,
            8,
            &l
        ),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pkcs12_password(&[0xff, 0xfe]),
        Err(CryptError::Param(_))
    ));
}

#[test]
fn legacy_refusals() {
    // A traditional header with a cipher we do not know, and with a broken IV.
    let des = LEGACY[13].1;
    let text = std::str::from_utf8(des).unwrap();
    let odd = text.replace("DES-CBC,", "BF-CBC,");
    assert!(matches!(
        RsaKey::from_pem_encrypted(odd.as_bytes(), PASSWORD),
        Err(CryptError::Param(_))
    ));
    let line = text.lines().find(|l| l.starts_with("DEK-Info")).unwrap();
    let short = text.replace(line, "DEK-Info: DES-CBC,0011");
    assert!(matches!(
        RsaKey::from_pem_encrypted(short.as_bytes(), PASSWORD),
        Err(CryptError::Data(_))
    ));
    // A plain PEM is not encrypted: the PKCS#8 reader refuses it.
    assert!(matches!(
        RsaKey::from_pem_encrypted(
            include_bytes!("../../tests/vectors/rsa2048_test_pkcs8.pem"),
            PASSWORD
        ),
        Err(CryptError::Data(_))
    ));
    assert!(matches!(
        RsaKey::from_pem_encrypted(&vec![b'a'; MAX_WRAPPED_KEY + 1], PASSWORD),
        Err(CryptError::TooLarge(_))
    ));
    // A PKCS#12 scheme needs a UTF-8 password.
    assert!(matches!(
        RsaKey::from_pem_encrypted(LEGACY[4].1, &[0xff]),
        Err(CryptError::Param(_))
    ));
}

fn fuzz(rounds: usize) {
    let mut rng = TestRng::new(0x4c45_4741);
    for i in 0..rounds {
        let (_, pem) = LEGACY[i % LEGACY.len()];
        let mut bytes = pem.to_vec();
        let at = rng.below(bytes.len());
        bytes[at] ^= 1 << rng.below(8);
        let _ = RsaKey::from_pem_encrypted(&bytes, PASSWORD);
        bytes.truncate(rng.below(bytes.len()));
        let _ = RsaKey::from_pem_encrypted(&bytes, PASSWORD);
        if let Ok(der) = read(&KeyForm::Pem, pem, MAX_WRAPPED_KEY) {
            let mut der = der.to_vec();
            let at = rng.below(der.len());
            der[at] ^= 1 << rng.below(8);
            let _ = RsaKey::from_der_encrypted(&der, PASSWORD);
            der.truncate(rng.below(der.len()));
            let _ = RsaKey::from_der_encrypted(&der, PASSWORD);
        }
        let n = rng.below(200);
        let junk = rng.bytes(n);
        let _ = RsaKey::from_der_encrypted(&junk, PASSWORD);
        let _ = RsaKey::from_pem_encrypted(&junk, PASSWORD);
    }
}

#[test]
fn fuzz_legacy_short() {
    fuzz(120);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_legacy_long() {
    fuzz(20_000);
}

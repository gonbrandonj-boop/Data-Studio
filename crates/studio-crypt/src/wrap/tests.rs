#![allow(clippy::unwrap_used, clippy::expect_used, clippy::type_complexity)]

use super::*;
use crate::hash::test_rng::TestRng;

fn hx(s: &str) -> Vec<u8> {
    hex::decode(s).unwrap()
}

/// RFC 3394 sections 4.1 (128-bit KEK), 4.2 (192-bit KEK) and 4.6 (256-bit KEK, 256-bit key).
#[test]
fn aes_kw_rfc3394() {
    let cases = [
        (
            "000102030405060708090A0B0C0D0E0F",
            "00112233445566778899AABBCCDDEEFF",
            "1FA68B0A8112B447AEF34BD8FB5A7B829D3E862371D2CFE5",
        ),
        (
            "000102030405060708090A0B0C0D0E0F1011121314151617",
            "00112233445566778899AABBCCDDEEFF",
            "96778B25AE6CA435F92B5B97C050AED2468AB8A17AD84E5D",
        ),
        (
            "000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F",
            "00112233445566778899AABBCCDDEEFF000102030405060708090A0B0C0D0E0F",
            "28C9F404C4B810F4CBCCB35CFB87F8263F5786E2D80ED326CBC7F0E71A99F43BFB988B9B7A02DD21",
        ),
    ];
    for (kek, key, wrapped) in cases {
        let (kek, key, wrapped) = (hx(kek), hx(key), hx(wrapped));
        assert_eq!(aes_kw_wrap(&kek, &key).unwrap(), wrapped);
        assert_eq!(aes_kw_unwrap(&kek, &wrapped).unwrap().as_slice(), key);
        let mut bad = wrapped.clone();
        bad[3] ^= 1;
        assert_eq!(aes_kw_unwrap(&kek, &bad), Err(CryptError::Auth));
    }
    assert!(matches!(
        aes_kw_wrap(&[0; 16], &[0; 8]),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        aes_kw_wrap(&[0; 16], &[0; 20]),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        aes_kw_wrap(&[0; 15], &[0; 16]),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        aes_kw_unwrap(&[0; 16], &[0; 16]),
        Err(CryptError::Data(_))
    ));
    assert!(matches!(
        aes_kw_unwrap(&[0; 16], &[0; 25]),
        Err(CryptError::Data(_))
    ));
}

/// RFC 5649 section 6, both examples (192-bit KEK; 20-byte and 7-byte keys).
#[test]
fn aes_kwp_rfc5649() {
    let kek = hx("5840df6e29b02af1ab493b705bf16ea1ae8338f4dcc176a8");
    let cases = [
        (
            "c37b7e6492584340bed12207808941155068f738",
            "138bdeaa9b8fa7fc61f97742e72248ee5ae6ae5360d1ae6a5f54f373fa543b6a",
        ),
        ("466f7250617369", "afbeb0f07dfbf5419200f2ccb50bb24f"),
    ];
    for (key, wrapped) in cases {
        let (key, wrapped) = (hx(key), hx(wrapped));
        assert_eq!(aes_kwp_wrap(&kek, &key).unwrap(), wrapped);
        assert_eq!(aes_kwp_unwrap(&kek, &wrapped).unwrap().as_slice(), key);
        let mut bad = wrapped.clone();
        *bad.last_mut().unwrap() ^= 0x80;
        assert_eq!(aes_kwp_unwrap(&kek, &bad), Err(CryptError::Auth));
    }
    assert!(matches!(aes_kwp_wrap(&kek, &[]), Err(CryptError::Param(_))));
    assert!(matches!(
        aes_kwp_unwrap(&kek, &[0; 8]),
        Err(CryptError::Data(_))
    ));
}

fn test_key() -> RsaKey {
    RsaKey::from_pem(include_bytes!("../../tests/vectors/rsa2048_test_pkcs8.pem")).unwrap()
}

fn padding_of(name: &str) -> RsaPadding {
    serde_json::from_str(&format!("\"{name}\"")).unwrap()
}

/// Ciphertexts made by Python `cryptography` (see `rsa_wrap_python.txt`), unwrapped with the PKCS#8 PEM and the same
/// key as PKCS#1 DER.
#[test]
fn rsa_unwrap_python_vectors() {
    let pem_key = test_key();
    let der_key =
        RsaKey::from_der(include_bytes!("../../tests/vectors/rsa2048_test_pkcs1.der")).unwrap();
    assert_eq!(format!("{pem_key:?}"), "RsaKey(2048 bits)");
    let want: Vec<u8> = (0..32).collect();
    let text = include_str!("../../tests/vectors/rsa_wrap_python.txt");
    let rows: Vec<Vec<&str>> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split(' ').collect())
        .collect();
    assert_eq!(rows.len(), 6);
    for row in rows {
        let padding = padding_of(row[0]);
        let label = (row[1] != "-").then(|| hx(row[1]));
        let wrapped = hx(row[2]);
        for key in [&pem_key, &der_key] {
            assert_eq!(
                rsa_unwrap(key, padding, label.as_deref(), &wrapped)
                    .unwrap()
                    .as_slice(),
                want,
                "{padding:?}"
            );
        }
        if padding != RsaPadding::Pkcs1v15 {
            assert_eq!(
                rsa_unwrap(&pem_key, padding, Some(b"wrong label"), &wrapped),
                Err(CryptError::Auth)
            );
            let mut bad = wrapped.clone();
            bad[100] ^= 1;
            assert_eq!(
                rsa_unwrap(&pem_key, padding, label.as_deref(), &bad),
                Err(CryptError::Auth)
            );
        }
    }
}

#[test]
fn rsa_round_trip_and_refusals() {
    let key = test_key();
    for padding in [
        RsaPadding::OaepSha1,
        RsaPadding::OaepSha256,
        RsaPadding::OaepSha256Mgf1Sha1,
        RsaPadding::OaepSha512,
        RsaPadding::Pkcs1v15,
    ] {
        let label: Option<&[u8]> = if padding == RsaPadding::Pkcs1v15 {
            None
        } else {
            Some(b"l")
        };
        let wrapped = rsa_wrap(&key, padding, label, b"a 16-byte AESkey").unwrap();
        assert_eq!(wrapped.len(), 256);
        assert_eq!(
            rsa_unwrap(&key, padding, label, &wrapped)
                .unwrap()
                .as_slice(),
            b"a 16-byte AESkey"
        );
    }
    assert!(matches!(
        rsa_wrap(&key, RsaPadding::Pkcs1v15, Some(b"x"), b"k"),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        rsa_wrap(&key, RsaPadding::OaepSha256, None, &[0; 200]),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        rsa_unwrap(&key, RsaPadding::OaepSha1, None, &[0; 255]),
        Err(CryptError::Data(_))
    ));
    assert!(matches!(
        RsaKey::from_der(b"not a key"),
        Err(CryptError::Data(_))
    ));
    assert!(matches!(
        RsaKey::from_pem(b"-----BEGIN X-----\nAAAA\n-----END X-----\n"),
        Err(CryptError::Data(_))
    ));
}

/// The test key above re-encrypted as PKCS#8 `EncryptedPrivateKeyInfo` under the password "studio-test" (all
/// throwaway test material): `rsa2048_test_pbes2_python.{pem,der}` by Python 3.14 `cryptography` 50.0.2
/// `BestAvailableEncryption` (PBES2, PBKDF2-HMAC-SHA256 2048 rounds, AES-256-CBC);
/// `rsa2048_test_pbes2_aes128_openssl.pem` by OpenSSL 3.5.9 `pkcs8 -topk8 -v2 aes-128-cbc -v2prf hmacWithSHA256
/// -iter 2048`; `rsa2048_test_scrypt_openssl.pem` by OpenSSL 3.5.9 `pkcs8 -topk8 -scrypt` (N=16384, r=8, p=1,
/// AES-256-CBC). Each file was checked to decrypt to the same key with Python `cryptography`.
const ENCRYPTED_PEMS: [&[u8]; 3] = [
    include_bytes!("../../tests/vectors/rsa2048_test_pbes2_python.pem"),
    include_bytes!("../../tests/vectors/rsa2048_test_pbes2_aes128_openssl.pem"),
    include_bytes!("../../tests/vectors/rsa2048_test_scrypt_openssl.pem"),
];
const ENCRYPTED_DER: &[u8] = include_bytes!("../../tests/vectors/rsa2048_test_pbes2_python.der");
const PASSWORD: &[u8] = b"studio-test";

#[test]
fn encrypted_pkcs8_python_and_openssl() {
    let plain = test_key();
    let mut keys: Vec<RsaKey> = ENCRYPTED_PEMS
        .iter()
        .map(|pem| RsaKey::from_pem_encrypted(pem, PASSWORD).unwrap())
        .collect();
    keys.push(RsaKey::from_der_encrypted(ENCRYPTED_DER, PASSWORD).unwrap());
    for key in &keys {
        assert!(key.0 == plain.0);
    }
    for pem in ENCRYPTED_PEMS {
        assert_eq!(
            RsaKey::from_pem_encrypted(pem, b"studio-tesT").unwrap_err(),
            CryptError::Auth
        );
        // An encrypted key is not readable as a plain one.
        assert!(matches!(RsaKey::from_pem(pem), Err(CryptError::Data(_))));
    }
    assert!(matches!(
        RsaKey::from_pem_encrypted(
            include_bytes!("../../tests/vectors/rsa2048_test_pkcs8.pem"),
            PASSWORD
        ),
        Err(CryptError::Data(_))
    ));
}

/// A KDF cost over [`Limits::DEFAULT`] is refused before deriving.
#[test]
fn encrypted_pkcs8_cost_caps() {
    use rsa::pkcs8::pkcs5::pbes2::Kdf;
    let scheme = |der: &[u8]| {
        EncryptedPrivateKeyInfoRef::try_from(der)
            .unwrap()
            .encryption_algorithm
            .clone()
    };
    let pbkdf2 = scheme(ENCRYPTED_DER);
    let scrypt_der = read(&KeyForm::Pem, ENCRYPTED_PEMS[2], MAX_WRAPPED_KEY).unwrap();
    let scrypt = scheme(&scrypt_der);
    assert!(check_pbes_cost(&pbkdf2, &Limits::DEFAULT).is_ok());
    assert!(check_pbes_cost(&scrypt, &Limits::DEFAULT).is_ok());
    let (EncryptionScheme::Pbes2(mut p), EncryptionScheme::Pbes2(mut s)) = (pbkdf2, scrypt) else {
        panic!("PBES2 expected");
    };
    let Kdf::Pbkdf2(k) = &mut p.kdf else {
        panic!("PBKDF2 expected")
    };
    k.iteration_count = 7_500_001;
    assert!(matches!(
        check_pbes_cost(&EncryptionScheme::Pbes2(p), &Limits::DEFAULT),
        Err(CryptError::Param(_))
    ));
    for (n, r, par) in [
        (1 << 30, 8, 1),
        (1 << 62, 1, 1),
        (u64::MAX, 1, 1),
        (1 << 14, 8, 1000),
    ] {
        let Kdf::Scrypt(k) = &mut s.kdf else {
            panic!("scrypt expected")
        };
        k.cost_parameter = n;
        k.block_size = r;
        k.parallelization = par;
        assert!(matches!(
            check_pbes_cost(&EncryptionScheme::Pbes2(s.clone()), &Limits::DEFAULT),
            Err(CryptError::Param(_))
        ));
    }
}

fn fuzz(rounds: usize) {
    let mut rng = TestRng::new(0x5752_4150);
    let rsa_key = test_key();
    for i in 0..rounds {
        let kek_len = [16, 24, 32, 15][rng.below(4)];
        let kek = rng.bytes(kek_len);
        let key_len = rng.below(100);
        let key = rng.bytes(key_len);
        if let Ok(w) = aes_kw_wrap(&kek, &key) {
            assert_eq!(aes_kw_unwrap(&kek, &w).unwrap().as_slice(), key);
        }
        if let Ok(w) = aes_kwp_wrap(&kek, &key) {
            assert_eq!(aes_kwp_unwrap(&kek, &w).unwrap().as_slice(), key);
        }
        let junk_len = rng.below(120);
        let junk = rng.bytes(junk_len);
        assert!(aes_kw_unwrap(&kek, &junk).is_err());
        assert!(aes_kwp_unwrap(&kek, &junk).is_err());
        let _ = RsaKey::from_der(&junk);
        let _ = RsaKey::from_der_encrypted(&junk, &key);
        if i % 20 == 0 {
            let mut der = ENCRYPTED_DER.to_vec();
            let at = rng.below(der.len());
            der[at] ^= 1 << rng.below(8);
            let _ = RsaKey::from_der_encrypted(&der, PASSWORD);
            der.truncate(rng.below(der.len()));
            let _ = RsaKey::from_der_encrypted(&der, PASSWORD);
        }
        if i % 50 == 0 {
            let w = rng.bytes(256);
            let _ = rsa_unwrap(&rsa_key, RsaPadding::OaepSha256, None, &w);
        }
    }
}

#[test]
fn fuzz_short() {
    fuzz(2_000);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_long() {
    fuzz(200_000);
}

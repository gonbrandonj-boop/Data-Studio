//! Older password-encrypted private keys, decrypted on the crate's own KDF, block and mode code:
//! - PBES1 (RFC 8018 section 6.1): PBKDF1 with MD5 or SHA-1, then DES-CBC or RC2-CBC (64 effective bits);
//! - the PKCS#12 PBE schemes (RFC 7292 appendix C, OIDs 1.2.840.113549.1.12.1.1-6): the PKCS#12 KDF over SHA-1, then
//!   RC4-128/40, 3-key or 2-key 3DES-CBC, RC2-CBC-128/40;
//! - OpenSSL's traditional PEM ("Proc-Type: 4,ENCRYPTED" with "DEK-Info: <cipher>,<iv hex>"): key =
//!   `EVP_BytesToKey(MD5, password, salt = IV[..8], count 1)`, then DES, 3DES or AES-128/192/256 in CBC mode.
//!
//! PBES2 (with DES, 3DES and the HMAC-SHA-1 PRF too) goes through the `pkcs5` crate in the parent module.

use base64::Engine;
use rsa::pkcs8::der::asn1::{AnyRef, ObjectIdentifier, OctetStringRef};
use rsa::pkcs8::der::{self, Decode, Reader};
use rsa::pkcs8::pkcs5::pbes1;
use rsa::pkcs8::spki::AlgorithmIdentifierRef;
use zeroize::Zeroizing;

use crate::block::{BlockSpec, CipherId, new_block};
use crate::hash::HashId;
use crate::kdf::{Limits, Pkcs12Purpose, evp_bytes_to_key, pbkdf1, pkcs12_kdf, pkcs12_password};
use crate::mode::cbc_decrypt;
use crate::pad::{Padding, unpad_len};
use crate::{CryptError, Result};

/// CBC-decrypts and strips PKCS#7 padding; a bad padding (a wrong password, nearly always) is `Auth`.
fn cbc_unpad(spec: &BlockSpec, key: &[u8], iv: &[u8], data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let b = new_block(spec, key)?;
    let bs = b.block_size();
    if data.is_empty() || !data.len().is_multiple_of(bs) {
        return Err(CryptError::Data(
            "the encrypted key is not whole cipher blocks".into(),
        ));
    }
    let mut pt = Zeroizing::new(data.to_vec());
    cbc_decrypt(b.as_ref(), iv, &mut pt)?;
    let n = unpad_len(&pt, bs, Padding::Pkcs7).map_err(|_| CryptError::Auth)?;
    pt.truncate(n);
    Ok(pt)
}

fn rc2(bits: u16) -> BlockSpec {
    BlockSpec {
        effective_bits: Some(bits),
        ..BlockSpec::new(CipherId::Rc2)
    }
}

/// PBES1: DK = PBKDF1(password, salt, count, 16); key = DK[..8], IV = DK[8..].
pub(super) fn pbes1(
    alg: &pbes1::Algorithm,
    data: &[u8],
    password: &[u8],
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    use pbes1::EncryptionScheme as S;
    let (hash, spec) = match alg.encryption {
        S::PbeWithMd5AndDesCbc => (HashId::Md5, BlockSpec::new(CipherId::Des)),
        S::PbeWithSha1AndDesCbc => (HashId::Sha1, BlockSpec::new(CipherId::Des)),
        // RFC 8018 section 6.1.2 / appendix B.2.2: RC2 with 64 effective key bits.
        S::PbeWithMd5AndRc2Cbc => (HashId::Md5, rc2(64)),
        S::PbeWithSha1AndRc2Cbc => (HashId::Sha1, rc2(64)),
        _ => {
            return Err(CryptError::Param("PBES1 with MD2 is not supported".into()));
        }
    };
    let p = &alg.parameters;
    let dk = pbkdf1(
        hash,
        password,
        &p.salt,
        u32::from(p.iteration_count),
        16,
        limits,
    )?;
    let (key, iv) = dk.split_at(8);
    cbc_unpad(&spec, key, iv, data)
}

/// The PKCS#12 PBE schemes: `pkcs-12PbeIds` arc 1.2.840.113549.1.12.1.
const PKCS12_PBE_ARC: &str = "1.2.840.113549.1.12.1";

/// Decrypts a PKCS#8 `EncryptedPrivateKeyInfo` under a PKCS#12 PBE scheme. `Ok(None)` when `der` is not such a
/// structure (the caller then reports the input as unrecognised).
pub(super) fn pkcs12_pbe(
    der: &[u8],
    password: &[u8],
    limits: &Limits,
) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let Some((oid, params, data)) = parse_epki(der) else {
        return Ok(None);
    };
    let Some(arc) = pkcs12_arc(&oid) else {
        return Ok(None);
    };
    let (salt, iterations) = params.ok_or_else(|| {
        CryptError::Data("PKCS#12 PBE parameters are missing or malformed".into())
    })?;
    // (key bytes, cipher): RFC 7292 appendix C.
    let (key_len, spec) = match arc {
        1 => (16, None),
        2 => (5, None),
        3 => (24, Some(BlockSpec::new(CipherId::TripleDes))),
        4 => (16, Some(BlockSpec::new(CipherId::TripleDes))),
        5 => (16, Some(rc2(128))),
        6 => (5, Some(rc2(40))),
        _ => {
            return Err(CryptError::Param(format!(
                "PKCS#12 PBE scheme {PKCS12_PBE_ARC}.{arc} is not known"
            )));
        }
    };
    let pw = pkcs12_password(password)?;
    let derive =
        |purpose, len| pkcs12_kdf(HashId::Sha1, &pw, salt, purpose, iterations, len, limits);
    let key = derive(Pkcs12Purpose::Key, key_len)?;
    match spec {
        Some(spec) => {
            let iv = derive(Pkcs12Purpose::Iv, 8)?;
            cbc_unpad(&spec, &key, &iv, data).map(Some)
        }
        None => {
            let mut pt = Zeroizing::new(data.to_vec());
            crate::stream::apply(
                &key,
                &[],
                &crate::stream::StreamCipher::Rc4 { drop: 0 },
                0,
                &mut pt,
            )?;
            Ok(Some(pt))
        }
    }
}

type Epki<'a> = (ObjectIdentifier, Option<(&'a [u8], u32)>, &'a [u8]);

/// `SEQUENCE { AlgorithmIdentifier { oid, SEQUENCE { salt OCTET STRING, iterations INTEGER } }, OCTET STRING }`.
fn parse_epki(der: &[u8]) -> Option<Epki<'_>> {
    let (alg, data) = AnyRef::from_der(der)
        .and_then(|any| {
            any.sequence(|r| {
                let alg: AlgorithmIdentifierRef<'_> = r.decode()?;
                let data: &OctetStringRef = r.decode()?;
                Ok::<_, der::Error>((alg, data))
            })
        })
        .ok()?;
    let params = alg.parameters.and_then(|p| {
        p.sequence(|r| {
            let salt: &OctetStringRef = r.decode()?;
            let iterations: u32 = r.decode()?;
            Ok::<_, der::Error>((salt.as_bytes(), iterations))
        })
        .ok()
    });
    Some((alg.oid, params, data.as_bytes()))
}

/// The last arc of a `pkcs-12PbeIds` OID.
fn pkcs12_arc(oid: &ObjectIdentifier) -> Option<u32> {
    let mut arcs = oid.arcs();
    let prefix: [u32; 7] = [1, 2, 840, 113549, 1, 12, 1];
    for want in prefix {
        if arcs.next()? != want {
            return None;
        }
    }
    let last = arcs.next()?;
    arcs.next().is_none().then_some(last)
}

/// A traditional OpenSSL encrypted PEM: `Ok(None)` when the text has no "Proc-Type: 4,ENCRYPTED" header, else the
/// decrypted DER (PKCS#1 `RSAPrivateKey` for an "RSA PRIVATE KEY" block).
pub(super) fn traditional_pem(
    pem: &[u8],
    password: &[u8],
    limits: &Limits,
) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let Ok(text) = std::str::from_utf8(pem) else {
        return Ok(None);
    };
    let mut lines = text
        .lines()
        .map(str::trim)
        .skip_while(|l| !l.starts_with("-----BEGIN "));
    if lines.next().is_none() {
        return Ok(None);
    }
    let (mut encrypted, mut dek, mut body) = (false, None, Zeroizing::new(String::new()));
    for line in lines {
        if line.starts_with("-----END ") {
            break;
        }
        match line.split_once(':') {
            Some((name, value)) if body.is_empty() => match name.trim() {
                "Proc-Type" => encrypted = value.trim() == "4,ENCRYPTED",
                "DEK-Info" => dek = Some(value.trim()),
                _ => {}
            },
            _ => body.push_str(line),
        }
    }
    if !encrypted {
        return Ok(None);
    }
    let bad = || CryptError::Data("a malformed DEK-Info header".into());
    let (cipher, iv_hex) = dek.and_then(|d| d.split_once(',')).ok_or_else(bad)?;
    let (key_len, spec) = match cipher.trim() {
        "DES-CBC" => (8, BlockSpec::new(CipherId::Des)),
        "DES-EDE3-CBC" => (24, BlockSpec::new(CipherId::TripleDes)),
        "AES-128-CBC" => (16, BlockSpec::new(CipherId::Aes)),
        "AES-192-CBC" => (24, BlockSpec::new(CipherId::Aes)),
        "AES-256-CBC" => (32, BlockSpec::new(CipherId::Aes)),
        other => {
            return Err(CryptError::Param(format!(
                "the PEM cipher {other:?} is not supported"
            )));
        }
    };
    let iv = crate::keytext::read(&crate::keytext::KeyForm::Hex, iv_hex.as_bytes(), 32)
        .map_err(|_| bad())?;
    let salt: [u8; 8] = iv
        .get(..8)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(bad)?;
    let der = base64::engine::general_purpose::STANDARD
        .decode(body.as_bytes())
        .map(Zeroizing::new)
        .map_err(|_| CryptError::Data("the PEM body is not base64".into()))?;
    let (key, _) = evp_bytes_to_key(HashId::Md5, password, Some(salt), 1, key_len, 0, limits)?;
    cbc_unpad(&spec, &key, &iv, &der).map(Some)
}

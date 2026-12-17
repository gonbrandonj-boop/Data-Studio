//! The cipher primitives a studio-ABI script calls by name (`apply(b, name, key_index, p1, p2, p3)`), over
//! studio-crypt: the bytes are changed in place, so only length-keeping ones.
//!
//! Names:
//! - `<cipher>[-<bits>]-<mode>[-enc]`: a block cipher by its recipe name (`aes`, `camellia`, `tripleDes`, `sm4`, ...),
//!   `bits` checked against the key, in `ecb`, `cbc` (whole blocks), `cfb`, `cfb8`, `ofb` or `ctr` (the whole block a
//!   big-endian counter). It decrypts unless `-enc`.
//! - `chacha20` (RFC 8439), `chacha20-djb`, `xchacha20`, `salsa20`, `xsalsa20`, `rc4`.
//! - `xor`: the key repeated.
//! - Tagged modes, in place over the data and its tag after it (`body || tag`): `<cipher>[-<bits>]-<aead>[-enc]` with
//!   `aead` one of `gcm`, `eax`, `ccm`, `ocb`, `siv`, `gcmsiv`, and `chacha20-poly1305`, `xchacha20-poly1305`.
//!   Sealing writes the ciphertext and the tag over the body and the tag's room; opening checks the tag (refused when
//!   it does not check: a wrong key, or changed bytes), then writes the plain body and zeros the tag's room.
//!   Parameters: `p1` the nonce, `p2` the additional data (bytes or hex; none when absent), `p3` the tag's length
//!   (16 when absent; SIV, GCM-SIV and the Poly1305 modes take 16 only).
//! - Padding, in place: `pad-<padding>` writes the padding after the first `p1` bytes to the end of the data, which
//!   is that length padded to whole `p2`-byte blocks (16 when absent); `unpad-<padding>` checks the data's padding
//!   (blocks of `p1` bytes, 16 when absent) and is refused when it does not check. `padding` is `pkcs7`, `zero`,
//!   `ansiX923`, `iso10126` or `iso7816`.
//!
//! Parameters of the others: `p1` the IV or nonce (bytes, or a string of hex digits), `p2` the keystream byte to start
//! at (CTR and stream ciphers; 0 when absent).

use studio_crypt::block::{BlockSpec, CipherId, new_block_with_sbox};
use studio_crypt::mode::{self, Counter};
use studio_crypt::stream::{self, Rounds, StreamCipher};
use studio_script::{ParamValue, Primitives};

use super::recipe::Recipe;

/// studio-crypt's ciphers, by name.
pub(crate) struct Crypt;

impl Primitives for Crypt {
    fn apply(
        &self,
        name: &str,
        key: Option<&[u8]>,
        params: &[ParamValue],
        data: &mut [u8],
    ) -> Result<(), String> {
        if let Some(scheme) = name.strip_prefix("pad-") {
            return pad(scheme, params, data);
        }
        if let Some(scheme) = name.strip_prefix("unpad-") {
            return unpad(scheme, params, data);
        }
        let key = key.ok_or("a primitive takes a key")?;
        if let Some(done) = aead(name, key, params, data) {
            return done;
        }
        let iv = match params.first() {
            None => Vec::new(),
            Some(ParamValue::Bytes(b)) => b.clone(),
            Some(ParamValue::Str(s)) => hex::decode(s.trim()).map_err(|_| "its IV is not hex")?,
            Some(ParamValue::Int(_)) => return Err("its IV is bytes, not a number".into()),
        };
        let start = match params.get(1) {
            None => 0,
            Some(ParamValue::Int(n)) => u64::try_from(*n).map_err(|_| "its start is negative")?,
            Some(_) => return Err("its start is a number".into()),
        };
        if name == "xor" {
            if key.is_empty() {
                return Err("xor takes a key".into());
            }
            data.iter_mut()
                .zip(key.iter().cycle())
                .for_each(|(d, k)| *d ^= k);
            return Ok(());
        }
        if let Some(s) = stream_named(name) {
            return stream::apply(key, &iv, &s, start, data).map_err(|e| e.to_string());
        }
        block(name, key, &iv, start, data)
    }
}

/// A parameter's bytes: bytes as they are, a string as hex; none when absent.
fn bytes_param(p: Option<&ParamValue>, what: &str) -> Result<Vec<u8>, String> {
    match p {
        None => Ok(Vec::new()),
        Some(ParamValue::Bytes(b)) => Ok(b.clone()),
        Some(ParamValue::Str(s)) => {
            hex::decode(s.trim()).map_err(|_| format!("its {what} is not hex"))
        }
        Some(ParamValue::Int(_)) => Err(format!("its {what} is bytes, not a number")),
    }
}

/// A parameter's number; `default` when absent.
fn int_param(p: Option<&ParamValue>, what: &str, default: usize) -> Result<usize, String> {
    match p {
        None => Ok(default),
        Some(ParamValue::Int(n)) => {
            usize::try_from(*n).map_err(|_| format!("its {what} is negative"))
        }
        Some(_) => Err(format!("its {what} is a number")),
    }
}

fn padding_named(name: &str) -> Result<studio_crypt::pad::Padding, String> {
    serde_json::from_value(serde_json::Value::from(name))
        .map_err(|_| format!("no padding is called {name:?}"))
}

/// `pad-<padding>`: the padding of the first `p1` bytes written after them, to the end of `data`.
fn pad(scheme: &str, params: &[ParamValue], data: &mut [u8]) -> Result<(), String> {
    let p = padding_named(scheme)?;
    let len = int_param(params.first(), "plain length", usize::MAX)?;
    let block = int_param(params.get(1), "block size", 16)?;
    let plain = data.get(..len).ok_or("its plain length is past the data")?;
    let mut random_failed = false;
    let padded = studio_crypt::pad::pad(plain, block, p, &mut |b: &mut [u8]| {
        random_failed |= super::cipher::fill_random(b).is_err();
    })
    .map_err(|e| e.to_string())?;
    if random_failed {
        return Err("no random bytes could be had for its filler".into());
    }
    if padded.len() != data.len() {
        return Err(format!(
            "padded, {len} bytes are {} bytes, not the {} given",
            padded.len(),
            data.len()
        ));
    }
    data.copy_from_slice(&padded);
    Ok(())
}

/// `unpad-<padding>`: refused unless `data` ends in a whole padding of `p1`-byte blocks.
fn unpad(scheme: &str, params: &[ParamValue], data: &mut [u8]) -> Result<(), String> {
    let p = padding_named(scheme)?;
    let block = int_param(params.first(), "block size", 16)?;
    if !data.len().is_multiple_of(block.max(1)) {
        return Err("padded data is whole blocks".into());
    }
    studio_crypt::pad::unpad_len(data, block, p)
        .map(|_| ())
        .map_err(|_| "its padding does not check (a wrong key, or changed bytes)".into())
}

/// A tagged mode's primitive, when `name` is one: `body || tag` sealed or opened in place.
fn aead(
    name: &str,
    key: &[u8],
    params: &[ParamValue],
    data: &mut [u8],
) -> Option<Result<(), String>> {
    let (base, encrypt) = match name.strip_suffix("-enc") {
        Some(n) => (n, true),
        None => (name, false),
    };
    let recipe = aead_recipe(base)?;
    Some(aead_run(recipe, key, params, data, encrypt))
}

/// The cipher layer a tagged primitive's name makes (`aes-gcm`, `camellia-256-ocb`, `chacha20-poly1305`).
fn aead_recipe(name: &str) -> Option<Result<(Recipe, Option<usize>), String>> {
    use super::recipe::{Mode, StreamSpec};
    let stream = match name {
        "chacha20-poly1305" => Some(StreamSpec::ChaCha20Poly1305),
        "xchacha20-poly1305" => Some(StreamSpec::XChaCha20Poly1305),
        _ => None,
    };
    if let Some(spec) = stream {
        let r = Recipe {
            mode: Mode::Stream,
            stream: Some(spec),
            ..Recipe::default()
        };
        return Some(Ok((r, None)));
    }
    let (cipher, mode) = name.rsplit_once('-')?;
    let mode = match mode {
        "gcm" => Mode::Gcm,
        "eax" => Mode::Eax,
        "ccm" => Mode::Ccm,
        "ocb" => Mode::Ocb,
        "siv" => Mode::Siv,
        "gcmsiv" => Mode::GcmSiv,
        _ => return None,
    };
    let (cipher, bits) = match cipher.rsplit_once('-') {
        Some((c, b)) => match b.parse::<usize>() {
            Ok(b) => (c, Some(b)),
            Err(_) => return Some(Err(format!("no primitive is called {name:?}"))),
        },
        None => (cipher, None),
    };
    let id: CipherId = match serde_json::from_value(serde_json::Value::from(cipher)) {
        Ok(id) => id,
        Err(_) => return Some(Err(format!("no primitive is called {name:?}"))),
    };
    let r = Recipe {
        mode,
        cipher: BlockSpec::new(id),
        ..Recipe::default()
    };
    Some(Ok((r, bits)))
}

fn aead_run(
    made: Result<(Recipe, Option<usize>), String>,
    key: &[u8],
    params: &[ParamValue],
    data: &mut [u8],
    encrypt: bool,
) -> Result<(), String> {
    let (mut recipe, bits) = made?;
    if bits.is_some_and(|b| b != key.len() * 8) {
        return Err("it takes a key of another length".into());
    }
    let nonce = bytes_param(params.first(), "nonce")?;
    let aad = bytes_param(params.get(1), "additional data")?;
    let tag_len = int_param(params.get(2), "tag length", 16)?;
    recipe.tag_len = Some(tag_len);
    let engine = super::engine::Engine::new(&recipe, key)?;
    let body_len = data
        .len()
        .checked_sub(tag_len)
        .ok_or("the data is shorter than its tag")?;
    if encrypt {
        let (ct, tag) = engine
            .seal(&nonce, &aad, &data[..body_len])
            .ok_or("it does not seal (its nonce, tag length or data does not fit the mode)")?;
        if ct.len() != body_len || tag.len() != tag_len {
            return Err("its tag is not as long as said".into());
        }
        data[..body_len].copy_from_slice(&ct);
        data[body_len..].copy_from_slice(&tag);
        return Ok(());
    }
    let (ct, tag) = data.split_at(body_len);
    let plain = engine
        .open(&nonce, &aad, ct, tag)
        .ok_or("its tag does not check (a wrong key, or changed bytes)")?;
    if plain.len() != body_len {
        return Err("it opened to another length".into());
    }
    data[..body_len].copy_from_slice(&plain);
    data[body_len..].fill(0);
    Ok(())
}

fn stream_named(name: &str) -> Option<StreamCipher> {
    Some(match name {
        "chacha20" => StreamCipher::ChaCha {
            rounds: Rounds::R20,
            counter: 0,
        },
        "chacha20-djb" => StreamCipher::ChaChaDjb {
            rounds: Rounds::R20,
            counter: 0,
        },
        "xchacha20" => StreamCipher::XChaCha20 { counter: 0 },
        "salsa20" => StreamCipher::Salsa {
            rounds: Rounds::R20,
            counter: 0,
        },
        "xsalsa20" => StreamCipher::XSalsa20 { counter: 0 },
        "rc4" => StreamCipher::Rc4 { drop: 0 },
        _ => return None,
    })
}

fn block(name: &str, key: &[u8], iv: &[u8], start: u64, data: &mut [u8]) -> Result<(), String> {
    let unknown = || format!("no primitive is called {name:?}");
    let (name, encrypt) = match name.strip_suffix("-enc") {
        Some(n) => (n, true),
        None => (name, false),
    };
    let (cipher, mode) = name.rsplit_once('-').ok_or_else(unknown)?;
    let (cipher, bits) = match cipher.rsplit_once('-') {
        Some((c, b)) => (c, Some(b.parse::<usize>().map_err(|_| unknown())?)),
        None => (cipher, None),
    };
    if bits.is_some_and(|b| b != key.len() * 8) {
        return Err(format!("{name} takes a key of another length"));
    }
    let id: CipherId =
        serde_json::from_value(serde_json::Value::from(cipher)).map_err(|_| unknown())?;
    let b = new_block_with_sbox(&BlockSpec::new(id), key, None).map_err(|e| e.to_string())?;
    let b = &*b;
    match (mode, encrypt) {
        ("ecb", true) => mode::ecb_encrypt(b, data),
        ("ecb", false) => mode::ecb_decrypt(b, data),
        ("cbc", true) => mode::cbc_encrypt(b, iv, data),
        ("cbc", false) => mode::cbc_decrypt(b, iv, data),
        ("cfb", true) => mode::cfb_encrypt(b, iv, iv.len(), data),
        ("cfb", false) => mode::cfb_decrypt(b, iv, iv.len(), data),
        ("cfb8", true) => mode::cfb_encrypt(b, iv, 1, data),
        ("cfb8", false) => mode::cfb_decrypt(b, iv, 1, data),
        ("ofb", _) => mode::ofb_apply(b, iv, data),
        ("ctr", _) => mode::ctr_apply(b, iv, Counter::full_be(iv.len()), start, data),
        _ => return Err(unknown()),
    }
    .map_err(|e| e.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn apply(
        name: &str,
        key: &[u8],
        params: &[ParamValue],
        data: &[u8],
    ) -> Result<Vec<u8>, String> {
        let mut out = data.to_vec();
        Crypt.apply(name, Some(key), params, &mut out).map(|()| out)
    }

    #[test]
    fn primitives_are_studio_crypts_by_name() {
        let key = [5u8; 16];
        let iv = [9u8; 16];
        let data: Vec<u8> = (0..100u8).collect();
        let aes = new_block_with_sbox(&BlockSpec::new(CipherId::Aes), &key, None).unwrap();
        // CTR from a byte offset: the tail of the whole run.
        let mut whole = data.clone();
        mode::ctr_apply(&*aes, &iv, Counter::full_be(16), 0, &mut whole).unwrap();
        let tail = apply(
            "aes-128-ctr",
            &key,
            &[ParamValue::Bytes(iv.to_vec()), ParamValue::Int(40)],
            &data[40..],
        )
        .unwrap();
        assert_eq!(tail, whole[40..]);
        let hex = ParamValue::Str(hex::encode(iv));
        assert_eq!(
            apply("aes-ctr", &key, std::slice::from_ref(&hex), &data).unwrap(),
            whole
        );
        // Each mode undoes its encryption.
        for m in ["ecb", "cbc", "cfb", "cfb8", "ofb", "ctr"] {
            let sealed = apply(
                &format!("aes-{m}-enc"),
                &key,
                std::slice::from_ref(&hex),
                &data[..96],
            )
            .unwrap();
            assert_ne!(sealed, data[..96], "{m}");
            assert_eq!(
                apply(
                    &format!("aes-{m}"),
                    &key,
                    std::slice::from_ref(&hex),
                    &sealed
                )
                .unwrap(),
                data[..96],
                "{m}"
            );
        }
        let k32 = [1u8; 32];
        let mut chacha = data.clone();
        let s = StreamCipher::ChaCha {
            rounds: Rounds::R20,
            counter: 0,
        };
        stream::apply(&k32, &[2; 12], &s, 0, &mut chacha).unwrap();
        assert_eq!(
            apply("chacha20", &k32, &[ParamValue::Bytes(vec![2; 12])], &data).unwrap(),
            chacha
        );
        assert_eq!(apply("xor", &[1, 2], &[], &[0, 0, 0]).unwrap(), [1, 2, 1]);
        assert_eq!(
            apply(
                "camellia-cbc-enc",
                &key,
                std::slice::from_ref(&hex),
                &data[..32]
            )
            .map(|v| v.len()),
            Ok(32)
        );
        // Refused: unknown names, a key of another length, a bad IV, no key.
        for (name, k) in [
            ("aes-256-ctr", &key[..]),
            ("aes-gcm", &key),
            ("nope", &key),
            ("aes-cbc", &key[..3]),
        ] {
            assert!(
                apply(name, k, std::slice::from_ref(&hex), &data[..32]).is_err(),
                "{name}"
            );
        }
        assert!(
            apply(
                "aes-cbc",
                &key,
                &[ParamValue::Str("zz".into())],
                &data[..32]
            )
            .is_err()
        );
        assert!(Crypt.apply("aes-ctr", None, &[], &mut [0; 4]).is_err());
    }

    /// Tagged modes seal `body || tag` in place and open it back only when the tag checks; their result is
    /// studio-crypt's.
    #[test]
    fn tagged_primitives_seal_and_open_in_place() {
        let body: Vec<u8> = (0..45u8).collect();
        let nonce = ParamValue::Bytes(vec![7; 12]);
        let aad = ParamValue::Str("a1b2".into());
        let cases: [(&str, usize); 8] = [
            ("aes-256-gcm", 32),
            ("aes-gcm", 16),
            ("aes-eax", 16),
            ("aes-ccm", 16),
            ("aes-ocb", 16),
            ("aes-siv", 32),
            ("aes-gcmsiv", 16),
            ("chacha20-poly1305", 32),
        ];
        for (name, key_len) in cases {
            let key: Vec<u8> = (1..=key_len as u8).collect();
            let mut data = body.clone();
            data.extend([0u8; 16]);
            let params = [nonce.clone(), aad.clone()];
            let sealed = apply(&format!("{name}-enc"), &key, &params, &data).unwrap();
            assert_ne!(sealed[..45], body[..], "{name}");
            let opened = apply(name, &key, &params, &sealed).unwrap();
            assert_eq!(opened[..45], body[..], "{name}");
            assert_eq!(opened[45..], [0u8; 16], "{name}");
            let mut bad = sealed.clone();
            bad[3] ^= 1;
            assert!(apply(name, &key, &params, &bad).is_err(), "{name} tampered");
            let other = [nonce.clone(), ParamValue::Str("ff".into())];
            assert!(apply(name, &key, &other, &sealed).is_err(), "{name} aad");
        }
        // GCM's is studio-crypt's, a short tag too.
        let key = [3u8; 16];
        let aes = new_block_with_sbox(&BlockSpec::new(CipherId::Aes), &key, None).unwrap();
        let (ct, tag) = mode::gcm_seal(&*aes, &[7; 12], &[], &body, 12).unwrap();
        let mut data = body.clone();
        data.extend([0u8; 12]);
        let params = [
            nonce.clone(),
            ParamValue::Bytes(vec![]),
            ParamValue::Int(12),
        ];
        let sealed = apply("aes-gcm-enc", &key, &params, &data).unwrap();
        assert_eq!(sealed[..45], ct[..]);
        assert_eq!(sealed[45..], tag[..]);
        // Refused: no room for the tag, a key of another length than named.
        assert!(apply("aes-gcm-enc", &key, std::slice::from_ref(&nonce), &[0; 8]).is_err());
        assert!(apply("aes-256-gcm-enc", &key, &[nonce], &data).is_err());
    }

    /// Padding primitives pad the first bytes in place and check a padding, refused when it does not check.
    #[test]
    fn padding_primitives_pad_and_check() {
        let mut data = vec![1u8; 32];
        Crypt
            .apply("pad-pkcs7", None, &[ParamValue::Int(20)], &mut data)
            .unwrap();
        assert_eq!(data[20..], [12u8; 12]);
        assert!(
            Crypt
                .apply("unpad-pkcs7", None, &[ParamValue::Int(16)], &mut data)
                .is_ok()
        );
        data[31] = 3;
        assert!(Crypt.apply("unpad-pkcs7", None, &[], &mut data).is_err());
        let mut iso = vec![1u8; 16];
        Crypt
            .apply("pad-iso7816", None, &[ParamValue::Int(10)], &mut iso)
            .unwrap();
        assert_eq!(iso[10..], [0x80, 0, 0, 0, 0, 0]);
        assert!(Crypt.apply("unpad-iso7816", None, &[], &mut iso).is_ok());
        // Refused: a length that does not pad to the data's, an unknown padding.
        assert!(
            Crypt
                .apply("pad-pkcs7", None, &[ParamValue::Int(16)], &mut [0u8; 16])
                .is_err()
        );
        assert!(
            Crypt
                .apply("pad-nope", None, &[ParamValue::Int(1)], &mut [0u8; 16])
                .is_err()
        );
    }
}

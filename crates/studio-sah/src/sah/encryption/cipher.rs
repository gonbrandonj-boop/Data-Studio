//! AES for the layout search ([`super::detect`]) and the AES-only helpers it shares with a stated layout: every primitive
//! is `studio_crypt`'s (its AES block, its modes, its GCM and EAX), so nothing here is a cipher of its own, only the
//! fixed-size shapes the search works in.

use studio_crypt::block::{Aes, Block as _};
use studio_crypt::mode;

use super::Mode;
use crate::error::{FormatError, Result};

pub(super) const BLOCK: usize = 16;
pub(super) const NONCE: usize = 12;
pub(super) const TAG: usize = 16;

/// AES of a 16, 24 or 32-byte key.
pub(super) struct Cipher(Aes);

impl Cipher {
    pub(super) fn new(key: &[u8]) -> Option<Self> {
        Aes::new(key).ok().map(Self)
    }

    pub(super) fn encrypt(&self, block: [u8; BLOCK]) -> [u8; BLOCK] {
        let mut b = block;
        self.0.encrypt_block(&mut b);
        b
    }

    pub(super) fn decrypt(&self, block: [u8; BLOCK]) -> [u8; BLOCK] {
        let mut b = block;
        self.0.decrypt_block(&mut b);
        b
    }

    fn block(&self) -> &Aes {
        &self.0
    }
}

/// `a` xor `b`; past the end of a short `b`, `a`'s own bytes.
pub(super) fn xor(a: [u8; BLOCK], b: &[u8]) -> [u8; BLOCK] {
    let mut out = a;
    out.iter_mut().zip(b).for_each(|(x, y)| *x ^= y);
    out
}

/// Up to 16 bytes as a block, zero-filled.
pub(super) fn block_of(bytes: &[u8]) -> [u8; BLOCK] {
    let mut b = [0u8; BLOCK];
    let n = bytes.len().min(BLOCK);
    b[..n].copy_from_slice(&bytes[..n]);
    b
}

/// `data` encrypted (`encrypt`) or decrypted in one of AES's legacy modes with `iv`. ECB and CBC zero-fill a partial
/// last block; the stream modes take any length. CTR counts on the whole 128-bit block, big-endian.
pub(super) fn run(
    cipher: &Cipher,
    mode: Mode,
    iv: [u8; BLOCK],
    data: &[u8],
    encrypt: bool,
) -> Vec<u8> {
    let b = cipher.block();
    let mut out = data.to_vec();
    let done = match mode {
        Mode::Ecb | Mode::Cbc => {
            out.resize(data.len().div_ceil(BLOCK) * BLOCK, 0);
            match (mode, encrypt) {
                (Mode::Ecb, true) => mode::ecb_encrypt(b, &mut out),
                (Mode::Ecb, false) => mode::ecb_decrypt(b, &mut out),
                (_, true) => mode::cbc_encrypt(b, &iv, &mut out),
                (_, false) => mode::cbc_decrypt(b, &iv, &mut out),
            }
        }
        Mode::Ctr => mode::ctr_apply(b, &iv, mode::Counter::full_be(BLOCK), 0, &mut out),
        Mode::Cfb if encrypt => mode::cfb_encrypt(b, &iv, BLOCK, &mut out),
        Mode::Cfb => mode::cfb_decrypt(b, &iv, BLOCK, &mut out),
        _ => mode::ofb_apply(b, &iv, &mut out),
    };
    // Every length checked above is one these calls take, so an error cannot happen; none is hidden either way.
    if done.is_err() {
        out.clear();
    }
    out
}

/// The length of `plain` (whole blocks) without its PKCS#7 padding, when its last block ends with some.
pub(super) fn pkcs7_len(plain: &[u8]) -> Option<usize> {
    if plain.is_empty() {
        return None;
    }
    studio_crypt::pad::unpad_len(plain, BLOCK, studio_crypt::pad::Padding::Pkcs7).ok()
}

/// The counter block GCM's keystream starts from (inc32(J0, 1)), for a nonce of any length: the first keystream block
/// GCM gives, decrypted back to the counter it came from.
fn gcm_start(cipher: &Cipher, nonce: &[u8]) -> Option<[u8; BLOCK]> {
    let (first, _) = mode::gcm_seal(cipher.block(), nonce, &[], &[0; BLOCK], TAG).ok()?;
    Some(cipher.decrypt(block_of(&first)))
}

/// GCM's first keystream block for `nonce`.
pub(super) fn gcm_first(cipher: &Cipher, nonce: &[u8]) -> [u8; BLOCK] {
    mode::gcm_seal(cipher.block(), nonce, &[], &[0; BLOCK], TAG)
        .map_or([0; BLOCK], |(ks, _)| block_of(&ks))
}

/// EAX's first keystream block for `nonce`.
pub(super) fn eax_first(cipher: &Cipher, nonce: &[u8]) -> [u8; BLOCK] {
    mode::eax_seal(cipher.block(), nonce, &[], &[0; BLOCK], TAG)
        .map_or([0; BLOCK], |(ks, _)| block_of(&ks))
}

/// The AEAD modes' keystream (GCM, EAX) applied to `data`.
pub(super) fn aead_crypt(cipher: &Cipher, mode: Mode, nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let done = match mode {
        Mode::Eax => {
            let mut prefix = [0u8; BLOCK].to_vec();
            prefix.extend_from_slice(nonce);
            let Ok(start) = mode::cmac(cipher.block(), &prefix) else {
                return out;
            };
            mode::ctr_apply(
                cipher.block(),
                &start,
                mode::Counter::full_be(BLOCK),
                0,
                &mut out,
            )
        }
        _ => match gcm_start(cipher, nonce) {
            Some(start) => mode::ctr_apply(
                cipher.block(),
                &start,
                mode::Counter {
                    offset: 12,
                    width: 4,
                    big_endian: true,
                },
                0,
                &mut out,
            ),
            None => Err(studio_crypt::CryptError::Param(String::new())),
        },
    };
    if done.is_err() {
        out.clear();
    }
    out
}

/// The AEAD modes' 16-byte tag of ciphertext `ct`: its plain bytes sealed again.
pub(super) fn aead_tag(
    cipher: &Cipher,
    mode: Mode,
    nonce: &[u8],
    aad: &[u8],
    ct: &[u8],
) -> [u8; TAG] {
    let plain = aead_crypt(cipher, mode, nonce, ct);
    let sealed = match mode {
        Mode::Eax => mode::eax_seal(cipher.block(), nonce, aad, &plain, TAG),
        _ => mode::gcm_seal(cipher.block(), nonce, aad, &plain, TAG),
    };
    sealed.map_or([0; TAG], |(_, tag)| block_of(&tag))
}

/// GCM's tag of ciphertext `ct` with additional data `aad`.
pub(super) fn gcm_tag(cipher: &Cipher, nonce: &[u8], aad: &[u8], ct: &[u8]) -> [u8; TAG] {
    aead_tag(cipher, Mode::Gcm, nonce, aad, ct)
}

pub(super) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    fill_random(&mut out)?;
    Ok(out)
}

/// `out` filled with random bytes.
pub(super) fn fill_random(out: &mut [u8]) -> Result<()> {
    getrandom::fill(out)
        .map_err(|e| FormatError::invalid(format!("data.sah: no random nonce or IV: {e}")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    pub(crate) fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// NIST SP 800-38A, F.1.1, F.2.1, F.3.13, F.4.1 and F.5.1: AES-128's first block in each mode.
    #[test]
    fn each_mode_matches_nist_sp_800_38a() {
        let cipher = Cipher::new(&hex("2b7e151628aed2a6abf7158809cf4f3c")).unwrap();
        let plain = hex("6bc1bee22e409f96e93d7e117393172a");
        let iv: [u8; BLOCK] = hex("000102030405060708090a0b0c0d0e0f").try_into().unwrap();
        let counter: [u8; BLOCK] = hex("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff").try_into().unwrap();
        for (mode, iv, want) in [
            (Mode::Ecb, iv, "3ad77bb40d7a3660a89ecaf32466ef97"),
            (Mode::Cbc, iv, "7649abac8119b246cee98e9b12e9197d"),
            (Mode::Cfb, iv, "3b3fd92eb72dad20333449f8e83cfb4a"),
            (Mode::Ofb, iv, "3b3fd92eb72dad20333449f8e83cfb4a"),
            (Mode::Ctr, counter, "874d6191b620e3261bef6864990db6ce"),
        ] {
            let sealed = run(&cipher, mode, iv, &plain, true);
            assert_eq!(sealed, hex(want), "{mode:?}");
            assert_eq!(run(&cipher, mode, iv, &sealed, false), plain, "{mode:?}");
        }
    }

    /// GCM's keystream and tag against the `aes-gcm` crate, with additional data, 12- and 16-byte nonces.
    #[test]
    fn gcm_helpers_match_the_aes_gcm_crate() {
        use aes_gcm::aead::{AeadInOut as _, KeyInit as _};
        type Gcm16 = aes_gcm::AesGcm<aes::Aes256, aes_gcm::aead::consts::U16>;
        let plain: Vec<u8> = (0..100u8).collect();
        let key = [3u8; 32];
        let cipher = Cipher::new(&key).unwrap();
        let mut theirs = plain.clone();
        let nonce = [7u8; NONCE];
        let tag = aes_gcm::Aes256Gcm::new_from_slice(&key)
            .unwrap()
            .encrypt_inout_detached(&nonce.into(), b"a header", theirs.as_mut_slice().into())
            .unwrap();
        assert_eq!(aead_crypt(&cipher, Mode::Gcm, &nonce, &plain), theirs);
        assert_eq!(gcm_tag(&cipher, &nonce, b"a header", &theirs)[..], tag[..]);
        assert_eq!(
            gcm_first(&cipher, &nonce),
            block_of(&xor(block_of(&theirs), &plain))
        );
        let nonce = [9u8; 16];
        let mut theirs = plain.clone();
        let tag = Gcm16::new_from_slice(&key)
            .unwrap()
            .encrypt_inout_detached(&nonce.into(), b"h", theirs.as_mut_slice().into())
            .unwrap();
        assert_eq!(aead_crypt(&cipher, Mode::Gcm, &nonce, &plain), theirs);
        assert_eq!(gcm_tag(&cipher, &nonce, b"h", &theirs)[..], tag[..]);
    }

    /// EAX as its paper's test vectors give it (Bellare, Rogaway and Wagner).
    #[test]
    fn eax_helpers_match_its_test_vectors() {
        let (key, nonce, aad, msg, want) = (
            "91945D3F4DCBEE0BF45EF52255F095A4",
            "BECAF043B0A23D843194BA972C66DEBD",
            "FA3BFD4806EB53FA",
            "F7FB",
            "19DD5C4C9331049D0BDAB0277408F67967E5",
        );
        let [key, nonce, aad, msg, want] =
            [key, nonce, aad, msg, want].map(|h| hex::decode(h).unwrap());
        let cipher = Cipher::new(&key).unwrap();
        let ct = aead_crypt(&cipher, Mode::Eax, &nonce, &msg);
        let tag = aead_tag(&cipher, Mode::Eax, &nonce, &aad, &ct);
        assert_eq!([ct, tag.to_vec()].concat(), want);
        assert_eq!(
            eax_first(&cipher, &nonce)[..2],
            xor(block_of(&want[..2]), &msg)[..2]
        );
    }

    #[test]
    fn pkcs7_reads_only_a_whole_padded_block() {
        let mut p = vec![1u8; 20];
        p.extend([12u8; 12]);
        assert_eq!(pkcs7_len(&p), Some(20));
        assert_eq!(pkcs7_len(&p[..31]), None);
        assert_eq!(pkcs7_len(&[]), None);
        assert_eq!(pkcs7_len(&[0u8; 16]), None);
    }
}

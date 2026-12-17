#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::fuzz_tests::Rng;
use super::*;
use crate::error::CryptError;

fn h(s: &str) -> Vec<u8> {
    hex::decode(s).unwrap()
}

fn spec(bits: u16) -> BlockSpec {
    BlockSpec {
        block_bits: Some(bits),
        ..BlockSpec::new(CipherId::Rijndael)
    }
}

fn kat(c: &dyn Block, plain: &str, cipher: &str) {
    let mut b = h(plain);
    c.encrypt_block(&mut b);
    assert_eq!(hex::encode(&b), cipher.to_lowercase());
    c.decrypt_block(&mut b);
    assert_eq!(b, h(plain));
}

/// FIPS-197 appendix C.1–C.3 through the hand-written Rijndael.
#[test]
fn fips_197() {
    let plain = "00112233445566778899aabbccddeeff";
    for (key, out) in [
        (
            "000102030405060708090a0b0c0d0e0f",
            "69c4e0d86a7b0430d8cdb78070b4c55a",
        ),
        (
            "000102030405060708090a0b0c0d0e0f1011121314151617",
            "dda97ca4864cdfe06eaf70a0ec0d7191",
        ),
        (
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "8ea2b7ca516745bfeafc49904b496089",
        ),
    ] {
        kat(
            &Rijndael::new(&h(key), &RijndaelParams::default()).unwrap(),
            plain,
            out,
        );
        kat(new_block(&spec(128), &h(key)).unwrap().as_ref(), plain, out);
    }
}

/// Brian Gladman's Rijndael vectors for every block/key size, as carried in Bouncy Castle
/// core/src/test/java/org/bouncycastle/crypto/test/RijndaelTest.java (tests 8–21), plus its 128-bit KATs 0, 1, 4, 6
/// (NIST "ecb_vk"/"ecb_vt" tables).
#[test]
fn gladman_all_sizes() {
    let k = "2b7e151628aed2a6abf7158809cf4f3c762e7160f38b4da56a784d9045190cfe";
    let p = "3243f6a8885a308d313198a2e03707344a4093822299f31d0082efa98ec4e6c8";
    let cases: &[(u16, usize, &str)] = &[
        (160, 16, "16e73aec921314c29df905432bc8968ab64b1f51"),
        (160, 20, "0553eb691670dd8a5a5b5addf1aa7450f7a0e587"),
        (160, 24, "73cd6f3423036790463aa9e19cfcde894ea16623"),
        (160, 28, "601b5dcd1cf4ece954c740445340bf0afdc048df"),
        (160, 32, "579e930b36c1529aa3e86628bacfe146942882cf"),
        (192, 16, "b24d275489e82bb8f7375e0d5fcdb1f481757c538b65148a"),
        (192, 24, "725ae43b5f3161de806a7c93e0bca93c967ec1ae1b71e1cf"),
        (192, 28, "bbfc14180afbf6a36382a061843f0b63e769acdc98769130"),
        (192, 32, "0ebacf199e3315c2e34b24fcc7c46ef4388aa475d66c194c"),
        (
            224,
            16,
            "b0a8f78f6b3c66213f792ffd2a61631f79331407a5e5c8d3793aceb1",
        ),
        (
            224,
            20,
            "08b99944edfce33a2acb131183ab0168446b2d15e958480010f545e3",
        ),
        (
            224,
            24,
            "be4c597d8f7efe22a2f7e5b1938e2564d452a5bfe72399c7af1101e2",
        ),
        (
            224,
            28,
            "ef529598ecbce297811b49bbed2c33bbe1241d6e1a833dbe119569e8",
        ),
        (
            224,
            32,
            "02fafc200176ed05deb8edb82a3555b0b10d47a388dfd59cab2f6c11",
        ),
        (
            256,
            16,
            "7d15479076b69a46ffb3b3beae97ad8313f622f67fedb487de9f06b9ed9c8f19",
        ),
        (
            256,
            20,
            "514f93fb296b5ad16aa7df8b577abcbd484decacccc7fb1f18dc567309ceeffd",
        ),
        (
            256,
            24,
            "5d7101727bb25781bf6715b0e6955282b9610e23a43c2eb062699f0ebf5887b2",
        ),
        (
            256,
            28,
            "d56c5a63627432579e1dd308b2c8f157b40a4bfb56fea1377b25d3ed3d6dbf80",
        ),
        (
            256,
            32,
            "a49406115dfb30a40418aafa4869b7c6a886ff31602a7dd19c889dc64f7e4e7a",
        ),
    ];
    for &(bits, klen, out) in cases {
        let c = new_block(&spec(bits), &h(&k[..klen * 2])).unwrap();
        assert_eq!(c.block_size(), usize::from(bits / 8));
        kat(c.as_ref(), &p[..usize::from(bits / 4)], out);
    }
    for (key, plain, out) in [
        (
            "80000000000000000000000000000000",
            "00000000000000000000000000000000",
            "0EDD33D3C621E546455BD8BA1418BEC8",
        ),
        (
            "00000000000000000000000000000080",
            "00000000000000000000000000000000",
            "172AEAB3D507678ECAF455C12587ADB7",
        ),
        (
            "000000000000000000000000000000000000000000000000",
            "80000000000000000000000000000000",
            "6CD02513E8D4DC986B4AFE087A60BD0C",
        ),
        (
            "0000000000000000000000000000000000000000000000000000000000000000",
            "80000000000000000000000000000000",
            "DDC6BF790C15760D8D9AEB6F9A75FD4E",
        ),
    ] {
        kat(new_block(&spec(128), &h(key)).unwrap().as_ref(), plain, out);
    }
}

/// The hand-written Rijndael equals the `aes` crate on random keys and blocks.
#[test]
fn differential_against_aes_crate() {
    let mut rng = Rng(0x5eed_0197);
    for i in 0..3000 {
        let key = rng.bytes([16, 24, 32][i % 3]);
        let (a, r) = (
            Aes::new(&key).unwrap(),
            Rijndael::new(&key, &RijndaelParams::default()).unwrap(),
        );
        let mut x = rng.bytes(16);
        let mut y = x.clone();
        a.encrypt_block(&mut x);
        r.encrypt_block(&mut y);
        assert_eq!(x, y);
        a.decrypt_block(&mut x);
        r.decrypt_block(&mut y);
        assert_eq!(x, y);
    }
}

/// Stating the standard S-box and round constants explicitly changes nothing; another permutation changes the output
/// and still round-trips; a non-permutation and a short rcon are refused.
#[test]
fn variants() {
    let key = h("000102030405060708090a0b0c0d0e0f");
    let plain = "00112233445566778899aabbccddeeff";
    let mut s = BlockSpec::new(CipherId::Aes);
    s.variant.sbox = Some(hex::encode(AES_SBOX));
    s.variant.rcon = Some("01020408102040801b36".into());
    kat(
        new_block(&s, &key).unwrap().as_ref(),
        plain,
        "69c4e0d86a7b0430d8cdb78070b4c55a",
    );

    s.variant.rcon = Some("010204081020408036".into());
    assert!(matches!(new_block(&s, &key), Err(CryptError::Param(_))));

    let mut other = AES_SBOX;
    other.swap(0, 1);
    s.variant = Variant {
        sbox: Some(hex::encode(other)),
        ..Variant::default()
    };
    let c = new_block(&s, &key).unwrap();
    let mut b = h(plain);
    c.encrypt_block(&mut b);
    assert_ne!(hex::encode(&b), "69c4e0d86a7b0430d8cdb78070b4c55a");
    c.decrypt_block(&mut b);
    assert_eq!(b, h(plain));

    other[1] = other[0];
    s.variant.sbox = Some(hex::encode(other));
    assert!(matches!(s.check(), Err(CryptError::Param(_))));
    s.variant.sbox = Some("zz".repeat(256));
    assert!(matches!(s.check(), Err(CryptError::Param(_))));

    // AES-128 with 10 rounds stated is AES-128; with fewer it differs and round-trips.
    let mut s = BlockSpec::new(CipherId::Aes);
    s.rounds = Some(10);
    kat(
        new_block(&s, &key).unwrap().as_ref(),
        plain,
        "69c4e0d86a7b0430d8cdb78070b4c55a",
    );
    for r in [1, 2, 9, 11, 14, 64] {
        s.rounds = Some(r);
        let c = new_block(&s, &key).unwrap();
        let mut b = h(plain);
        c.encrypt_block(&mut b);
        assert_ne!(hex::encode(&b), "69c4e0d86a7b0430d8cdb78070b4c55a");
        c.decrypt_block(&mut b);
        assert_eq!(b, h(plain));
    }
    s.rounds = Some(65);
    assert!(s.check().is_err());
    s.rounds = Some(0);
    assert!(s.check().is_err());
}

/// Word swaps on AES: swapping both key and block words of the FIPS-197 example by hand gives the same answer.
#[test]
fn aes_word_swaps() {
    let mut s = BlockSpec::new(CipherId::Aes);
    s.variant.swap_key_words = true;
    s.variant.swap_block_words = true;
    // FIPS-197 C.1 with every 32-bit word of key, plaintext and ciphertext byte-reversed.
    let c = new_block(&s, &h("03020100070605040b0a09080f0e0d0c")).unwrap();
    kat(
        c.as_ref(),
        "3322110077665544bbaa9988ffeeddcc",
        "d8e0c46930047b6a80b7cdd85ac5b470",
    );
    // A key that is not whole words cannot be word-swapped.
    s.cipher = CipherId::Blowfish;
    assert!(matches!(
        new_block(&s, &[1, 2, 3, 4, 5]),
        Err(CryptError::Param(_))
    ));
}

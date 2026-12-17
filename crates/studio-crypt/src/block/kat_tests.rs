#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::fuzz_tests::Rng;
use super::*;
use crate::error::CryptError;

pub(super) fn h(s: &str) -> Vec<u8> {
    hex::decode(s.replace(' ', "")).unwrap()
}

pub(super) fn run(spec: &BlockSpec, key: &str, plain: &str, cipher: &str) {
    let c = new_block(spec, &h(key)).unwrap_or_else(|e| panic!("{spec:?}: {e}"));
    let (plain, cipher) = (h(plain), h(cipher));
    // A vector may span several blocks (ECB).
    let mut b = plain.clone();
    let bs = c.block_size();
    b.chunks_exact_mut(bs).for_each(|x| c.encrypt_block(x));
    assert_eq!(hex::encode(&b), hex::encode(&cipher), "{spec:?}");
    b.chunks_exact_mut(bs).for_each(|x| c.decrypt_block(x));
    assert_eq!(b, plain);
}

pub(super) fn kats(id: CipherId, cases: &[(&str, &str, &str)]) {
    for &(k, p, c) in cases {
        run(&BlockSpec::new(id), k, p, c);
    }
}

/// RFC 3713 appendix A, https://www.rfc-editor.org/rfc/rfc3713.txt.
#[test]
fn camellia() {
    let p = "0123456789abcdeffedcba9876543210";
    kats(
        CipherId::Camellia,
        &[
            (p, p, "67673138549669730857065648eabe43"),
            (
                "0123456789abcdeffedcba98765432100011223344556677",
                p,
                "b4993401b3e996f84ee5cee7d79b09b9",
            ),
            (
                "0123456789abcdeffedcba987654321000112233445566778899aabbccddeeff",
                p,
                "9acc237dff16d76c20ef7c919e3a7509",
            ),
        ],
    );
}

/// RFC 5794 appendix A.1–A.3, https://www.rfc-editor.org/rfc/rfc5794.txt.
#[test]
fn aria() {
    let p = "00112233445566778899aabbccddeeff";
    kats(
        CipherId::Aria,
        &[
            (
                "000102030405060708090a0b0c0d0e0f",
                p,
                "d718fbd6ab644c739da95f3be6451778",
            ),
            (
                "000102030405060708090a0b0c0d0e0f1011121314151617",
                p,
                "26449c1805dbe7aa25a468ce263a9e79",
            ),
            (
                "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
                p,
                "f92bd7c79fb72e2f2b8f80c1972d24fc",
            ),
        ],
    );
}

/// NESSIE Serpent vectors (https://www.cs.technion.ac.il/~biham/Reports/Serpent/Serpent-{128,192,256}-128.verified.test-vectors),
/// set 1 vector 0 and set 4 vector 0.
#[test]
fn serpent() {
    let z = "00000000000000000000000000000000";
    let p = "00112233445566778899AABBCCDDEEFF";
    kats(
        CipherId::Serpent,
        &[
            (
                "80000000000000000000000000000000",
                z,
                "264E5481EFF42A4606ABDA06C0BFDA3D",
            ),
            (
                "000102030405060708090A0B0C0D0E0F",
                p,
                "563E2CF8740A27C164804560391E9B27",
            ),
            (
                "800000000000000000000000000000000000000000000000",
                z,
                "9E274EAD9B737BB21EFCFCA548602689",
            ),
            (
                "000102030405060708090A0B0C0D0E0F1011121314151617",
                p,
                "6AB816C82DE53B93005008AFA2246A02",
            ),
            (
                "000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F",
                p,
                "2868B7A2D28ECD5E4FDEFAC3C4330074",
            ),
        ],
    );
}

/// RFC 4269 appendix B (https://www.rfc-editor.org/rfc/rfc4269.txt), then random vectors from Python `cryptography` 50.0.2 (`decrepit...algorithms.SEED`, ECB).
#[test]
fn seed() {
    kats(
        CipherId::Seed,
        &[
            (
                "00000000000000000000000000000000",
                "000102030405060708090A0B0C0D0E0F",
                "5EBAC6E0054E166819AFF1CC6D346CDB",
            ),
            (
                "000102030405060708090A0B0C0D0E0F",
                "00000000000000000000000000000000",
                "C11F22F20140505084483597E4370F43",
            ),
            (
                "4706480851E61BE85D74BFB3FD956185",
                "83A2F8A288641FB9A4E9A5CC2F131C7D",
                "EE54D13EBCAE706D226BC3142CD40D4A",
            ),
            (
                "28DBC3BC49FFD87DCFA509B11D422BE7",
                "B41E6BE2EBA84A148E2EED84593C5EC7",
                "9B9B7BFCD1813CB95D0B3618F40F5122",
            ),
            (
                "90b9f134370dc10cc4a017a304b020b9",
                "cb5feb922875260ac447f3654402e57b",
                "16d6c5687f5b6fc112822808e719285a",
            ),
            (
                "96a536b38b359b98e0481411c18a7b4b",
                "897f48179f20be59976a7df4e496f596",
                "6507b97df9130f85022b80f609fbd1de",
            ),
            (
                "9359fafa141df6f71dbd57d0fdd27682",
                "b1e61e88f588fb4d30a68f9866eec157",
                "a1d004791c8b47c67b0ef383a749d2eb",
            ),
            (
                "e3cd922d811c3145c3fc03b2145776cd",
                "93ebe600aa462a74cc044e9bc1de574a",
                "89696a99fb34d31d0c9f27c0c2df603a",
            ),
            (
                "b32504655b67bb23b95f737fc58d09ab",
                "fc7572ce480be2f052891d34dcc67242",
                "e3978b6f1767d77892794e781a580dde",
            ),
            (
                "4abb5325558556f43c5cf1f586fd821a",
                "aa5825289d75e4501e7f36871f5c37f9",
                "e9012d69fc96dfb9854dda7e301b62fd",
            ),
        ],
    );
}

/// RFC 2144 appendix B.1 (128-, 80- and 40-bit keys), https://www.rfc-editor.org/rfc/rfc2144.txt.
#[test]
fn cast5() {
    let p = "0123456789ABCDEF";
    kats(
        CipherId::Cast5,
        &[
            ("0123456712345678234567893456789A", p, "238B4FE5847E44B2"),
            ("01234567123456782345", p, "EB6A711A2C02271B"),
            ("0123456712", p, "7AC816D16E9B302E"),
        ],
    );
}

/// TEA and XTEA. Little-endian words: Linux crypto/testmgr.h `tea_tv_template` / `xtea_tv_template`.
/// Big-endian words (via the word swaps): Crypto++ TestVectors/tea.txt, from Klockstone's
/// http://www.cix.co.uk/~klockstone/teavect.htm (XTEA rows give the cycle count as "Rounds").
#[test]
fn tea_xtea() {
    let z = "00000000000000000000000000000000";
    let k2 = "2b02056806144976775d0e266c287843";
    let k3 = "0965431166443925513a16100a08126e";
    let k4 = "4d763217053f752c5d0416361572632f";
    kats(
        CipherId::Tea,
        &[
            (z, "0000000000000000", "0a3aea4140a9ba94"),
            (k2, "74657374206d652e", "775d2a6af6ce9209"),
            (
                k3,
                "6c6f6e6765725f746573745f76656374",
                "be7abb81952d1f1edd89a1250421df95",
            ),
            (
                k4,
                "5465612069732067 6f6f6420666f7220 796f752121212072 65616c6c79212121",
                "e04d5d3cb78c3647 94189591a9fc49f8 44d12dc299b8082a 078973c24592c690",
            ),
        ],
    );
    kats(
        CipherId::Xtea,
        &[
            (z, "0000000000000000", "d8d4e9ded91e13f7"),
            (k2, "74657374206d652e", "94ebc896846a49a8"),
            (
                k3,
                "6c6f6e6765725f746573745f76656374",
                "3eceae226056a89d774dd4b48724e39a",
            ),
            (
                k4,
                "5465612069732067 6f6f6420666f7220 796f752121212072 65616c6c79212121",
                "99819f5d6f4b313a 86ff6fd0e3877007 4db8cff39950b3d4 73a2fac916595d81",
            ),
        ],
    );
    let be = |id: CipherId, rounds: Option<u8>| BlockSpec {
        rounds,
        variant: Variant {
            swap_key_words: true,
            swap_block_words: true,
            ..Variant::default()
        },
        ..BlockSpec::new(id)
    };
    run(
        &be(CipherId::Tea, None),
        z,
        "0000000000000000",
        "41ea3a0a94baa940",
    );
    run(
        &be(CipherId::Tea, None),
        "00000000000000000000000041ea3a0a",
        "94baa94000000000",
        "4e8e78297d8236d8",
    );
    run(
        &be(CipherId::Xtea, Some(1)),
        z,
        "0000000000000000",
        "000000009e3779b9",
    );
    run(
        &be(CipherId::Xtea, Some(2)),
        z,
        "9e3779b900000000",
        "ec01a1deaaa0256d",
    );
}

/// The hand-written RC5/RC6/XTEA equal the RustCrypto crates for the shapes those instantiate.
#[test]
fn differential_against_crates() {
    use aes::cipher::consts::{U12, U16, U20};
    use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
    let mut rng = Rng(0xd1ff);
    for _ in 0..500 {
        let key = rng.bytes(16);
        let mut a = rng.bytes(8);
        let mut b = a.clone();
        rc5::RC5::<u32, U12, U16>::new_from_slice(&key)
            .unwrap()
            .encrypt_block((&mut a[..]).try_into().unwrap());
        Rc5::new(&key, 12).unwrap().encrypt_block(&mut b);
        assert_eq!(a, b);

        let mut a = rng.bytes(16);
        let mut b = a.clone();
        let c = rc6::RC6::<u32, U20, U16>::new_from_slice(&key).unwrap();
        c.encrypt_block((&mut a[..]).try_into().unwrap());
        Rc6::new(&key, 20).unwrap().encrypt_block(&mut b);
        assert_eq!(a, b);
        c.decrypt_block((&mut a[..]).try_into().unwrap());
        Rc6::new(&key, 20).unwrap().decrypt_block(&mut b);
        assert_eq!(a, b);

        let mut a = rng.bytes(8);
        let mut b = a.clone();
        xtea::Xtea::new_from_slice(&key)
            .unwrap()
            .encrypt_block((&mut a[..]).try_into().unwrap());
        Tea::new(&key, 32, true).unwrap().encrypt_block(&mut b);
        assert_eq!(a, b);
    }
}

/// XXTEA: vectors from Wheeler & Needham's `btea` ("Correction to xtea", 1998) compiled verbatim with clang
/// (uint32_t words, little-endian byte image), and the PyPI `xxtea` 3.3.0 test vector ("How do you do?" with its
/// PKCS#7 padding `0202`).
#[test]
fn xxtea_vectors() {
    let cases = [
        (
            "5dc8cb4dd2d5becba336d397a01da6a4",
            "598d81411e7d1049",
            "ec3fb33384f75d0b",
        ),
        (
            "ca16928f3b70618e58f35018b19cac92",
            "96d5222d17d5ec1c04ed8d20",
            "fae745d32d9ddc009c37e8ed",
        ),
        (
            "376558d1a40a04510db0ce98c21bb380",
            "d31dc418102dc9f00940c3bb0e329b3f",
            "7d9c3246429cd934cdef5c6d8cfb8a8e",
        ),
        (
            "a4b31e130da5a613c26c4c19d39ab96e",
            "106665040985a5c40e93f8562f11790f3cd322b3",
            "22d3ff9d79de993f57e55caa9490c3f39f982317",
        ),
        (
            "1102e554763f49d67729ca99e419c05c",
            "4dae06f002dd819813e62df250f056df49e21cc34ec7b46d6fd006bf",
            "7604aeca716980d72d5c97a1f5341675069e84285836fe4835dee221",
        ),
        (
            "7e50ab96dfd9eb982ce6471af598c64a",
            "8af6a7dbfb345e6c1839638d71cf34af56f116d3d725d15cc4cede19adf17596e2cca8d87348188730135c27a9fb2cd72ed58ae0",
            "dc501e281ffabec5b77ff8681044df2e9afb3bcbc5f13c4984732b0119e485a90c7dfaeb03ba4ddb66761246fa935bec14ee3846",
        ),
        (
            &hex::encode("Fine. And you?  "),
            &format!("{}0202", hex::encode("How do you do?")),
            "78f465eb1b4985887d11842ede853621",
        ),
    ];
    for (k, p, c) in cases {
        let key: [u8; 16] = h(k).try_into().unwrap();
        let mut b = h(p);
        xxtea_encrypt(&mut b, &key).unwrap();
        assert_eq!(hex::encode(&b), c);
        xxtea_decrypt(&mut b, &key).unwrap();
        assert_eq!(b, h(p));
    }
    for n in [0, 4, 7, 9, 13] {
        assert!(matches!(
            xxtea_encrypt(&mut vec![0; n], &[0; 16]),
            Err(CryptError::Param(_))
        ));
        assert!(matches!(
            xxtea_decrypt(&mut vec![0; n], &[0; 16]),
            Err(CryptError::Param(_))
        ));
    }
}

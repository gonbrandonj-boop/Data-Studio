#![allow(clippy::unwrap_used, clippy::expect_used, clippy::type_complexity)]

use super::*;
use crate::hash::test_rng::TestRng;

fn key(bytes: &[u8]) -> SecretBytes {
    SecretBytes::new(bytes).unwrap()
}

fn enc(scheme: &ByteScheme, plain: &[u8]) -> Vec<u8> {
    let mut data = plain.to_vec();
    encrypt(scheme, &mut data).unwrap();
    data
}

/// C++ [rand.predef]: the 10000th output of a default-constructed `std::mt19937` (seed 5489) is 4123659995.
/// The first five outputs (3499211612, 581869302, 3890346734, 3586334585, 545404204) were checked against numpy's
/// legacy `RandomState(5489)`, which seeds with `init_genrand`.
#[test]
fn mt19937_reference() {
    let mut mt = Mt19937::new(5489);
    let first: Vec<u32> = (0..5).map(|_| mt.next_u32()).collect();
    assert_eq!(
        first,
        [
            3_499_211_612,
            581_869_302,
            3_890_346_734,
            3_586_334_585,
            545_404_204
        ]
    );
    let mut mt = Mt19937::new(5489);
    let tenth_thousand = (0..10_000).map(|_| mt.next_u32()).last();
    assert_eq!(tenth_thousand, Some(4_123_659_995));
    // The scheme XORs the low byte of each output: 3499211612 = 0xD091BB5C, 581869302 = 0x22AE9EF6.
    assert_eq!(
        enc(&ByteScheme::Mt19937 { seed: 5489 }, &[0, 0]),
        [0x5C, 0xF6]
    );
}

/// Marsaglia (2003), section 3: `xor32` starting from y = 2463534242. The outputs 723471715, 2497366906,
/// 2064144800 were also reproduced with a Python transcription of the paper's three lines.
#[test]
fn xorshift32_reference() {
    let mut x = Xorshift32::new(2_463_534_242).unwrap();
    let out: Vec<u32> = (0..3).map(|_| x.next_u32()).collect();
    assert_eq!(out, [723_471_715, 2_497_366_906, 2_064_144_800]);
    assert!(Xorshift32::new(0).is_err());
    // 723471715 = 0x2B1F_4D63 → low byte 0x63.
    assert_eq!(
        enc(
            &ByteScheme::Xorshift32 {
                seed: 2_463_534_242
            },
            &[0]
        ),
        [0x63]
    );
}

/// MSVC `rand()` after `srand(1)`: 41, 18467, 6334, 26500, 19169 (`(state >> 16) & 0x7FFF`, mul 214013,
/// inc 2531011). The C standard's (ISO C 7.22.2.2) portable example after `srand(1)`: 16838, 5758, 10113, 17515,
/// 31051 (`(next / 65536) % 32768`, mul 1103515245, inc 12345). With `shift: 2` the keystream is their low bytes.
#[test]
fn lcg_reference() {
    let msvc = ByteScheme::Lcg {
        mul: 214_013,
        inc: 2_531_011,
        seed: 1,
        shift: 2,
    };
    let want: Vec<u8> = [41u32, 18467, 6334, 26500, 19169]
        .iter()
        .map(|v| *v as u8)
        .collect();
    assert_eq!(enc(&msvc, &[0; 5]), want);
    let c_std = ByteScheme::Lcg {
        mul: 1_103_515_245,
        inc: 12_345,
        seed: 1,
        shift: 2,
    };
    let want: Vec<u8> = [16838u32, 5758, 10113, 17515, 31051]
        .iter()
        .map(|v| *v as u8)
        .collect();
    assert_eq!(enc(&c_std, &[0; 5]), want);
    let mut lcg = Lcg::new(214_013, 2_531_011, 1, 0).unwrap();
    assert_eq!((lcg.next_u32() >> 16) & 0x7FFF, 41);
    assert!(Lcg::new(1, 1, 1, 4).is_err());
}

/// Worked by hand from the definitions in the scheme's doc comments.
#[test]
fn keyed_schemes_by_hand() {
    let k = key(&[0x01, 0x80]);
    let p = [0x10, 0x20, 0x30];
    assert_eq!(
        enc(&ByteScheme::Xor { key: k.clone() }, &p),
        [0x11, 0xA0, 0x31]
    );
    assert_eq!(
        enc(&ByteScheme::Add { key: k.clone() }, &[0xFF, 0x90, 0x00]),
        [0x00, 0x10, 0x01]
    );
    assert_eq!(
        enc(&ByteScheme::Sub { key: k.clone() }, &[0x00, 0x90, 0x05]),
        [0xFF, 0x10, 0x04]
    );
    assert_eq!(
        enc(&ByteScheme::RotateLeft { bits: 1 }, &[0x81, 0x40]),
        [0x03, 0x80]
    );
    assert_eq!(
        enc(
            &ByteScheme::RotateByKey { key: key(&[1, 9]) },
            &[0x81, 0x81]
        ),
        [0x03, 0x03]
    );
    // c0 = 0x10 ^ 0x01 ^ 0xAA = 0xBB; c1 = 0x20 ^ 0x80 ^ 0xBB = 0x1B; c2 = 0x30 ^ 0x01 ^ 0x1B = 0x2A.
    assert_eq!(
        enc(
            &ByteScheme::XorChain {
                key: k.clone(),
                seed: 0xAA
            },
            &p
        ),
        [0xBB, 0x1B, 0x2A]
    );
    // c0 = 0x10 + 0x01 + 0xF0 = 0x01; c1 = 0x20 + 0x80 + 0x01 = 0xA1; c2 = 0x30 + 0x01 + 0xA1 = 0xD2.
    assert_eq!(
        enc(
            &ByteScheme::AddChain {
                key: k.clone(),
                seed: 0xF0
            },
            &p
        ),
        [0x01, 0xA1, 0xD2]
    );
    // c_i = p_i ^ k_i ^ i.
    assert_eq!(
        enc(&ByteScheme::PositionXor { key: k }, &p),
        [0x11, 0xA1, 0x33]
    );
    assert!(encrypt(&ByteScheme::RotateLeft { bits: 8 }, &mut [0]).is_err());
}

#[test]
fn serde_shape() {
    let s = ByteScheme::XorChain {
        key: key(&[0xAB]),
        seed: 7,
    };
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(json, r#"{"kind":"xorChain","key":"ab","seed":7}"#);
    assert_eq!(serde_json::from_str::<ByteScheme>(&json).unwrap(), s);
    assert!(serde_json::from_str::<ByteScheme>(r#"{"kind":"xor","key":"ab","x":1}"#).is_err());
    assert!(!format!("{s:?}").contains("ab"));
}

fn random_scheme(rng: &mut TestRng) -> ByteScheme {
    let len = 1 + rng.below(40);
    let k = key(&rng.bytes(len));
    let word = rng.next_u64() as u32;
    let byte = rng.next_u64() as u8;
    match rng.below(11) {
        0 => ByteScheme::Xor { key: k },
        1 => ByteScheme::Add { key: k },
        2 => ByteScheme::Sub { key: k },
        3 => ByteScheme::RotateLeft { bits: byte % 9 },
        4 => ByteScheme::RotateByKey { key: k },
        5 => ByteScheme::XorChain { key: k, seed: byte },
        6 => ByteScheme::AddChain { key: k, seed: byte },
        7 => ByteScheme::Lcg {
            mul: word,
            inc: word.rotate_left(7),
            seed: word ^ 0x55,
            shift: byte % 5,
        },
        8 => ByteScheme::Xorshift32 { seed: word % 3 },
        9 => ByteScheme::Mt19937 { seed: word },
        _ => ByteScheme::PositionXor { key: k },
    }
}

fn fuzz(rounds: usize) {
    let mut rng = TestRng::new(0x4259_5445);
    for _ in 0..rounds {
        let scheme = random_scheme(&mut rng);
        let len = rng.below(700);
        let plain = rng.bytes(len);
        let mut data = plain.clone();
        if encrypt(&scheme, &mut data).is_ok() {
            decrypt(&scheme, &mut data).unwrap();
            assert_eq!(data, plain, "{scheme:?}");
        } else {
            assert_eq!(data, plain, "a refused scheme leaves the data unchanged");
        }
    }
}

#[test]
fn fuzz_short() {
    fuzz(3_000);
}

#[test]
#[ignore = "long fuzz run"]
fn fuzz_long() {
    fuzz(300_000);
}

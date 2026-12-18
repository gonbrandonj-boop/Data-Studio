//! Constant tables crypto and codec code carries, for the client scan. Each is a list of words of its natural width;
//! the scan renders it at that width and wider, in both byte orders. Most are computed from their definition (the
//! AES S-box from GF(2^8), SHA-2 constants from integer roots of primes, CRC32 from its polynomial ...); the rest are
//! short literals from the published specifications. `tables_tests.rs` checks them against the RustCrypto crates the
//! workspace depends on and against independent derivations.

use std::sync::OnceLock;

/// What finding a table says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Block or stream cipher ids (`space.json`), likeliest first.
    Cipher(&'static [&'static str]),
    /// Cipher ids the table cannot tell apart: raised together with equal weight.
    Shared(&'static [&'static str]),
    /// A hash, KDF or checksum.
    Primitive(&'static str),
    /// A codec (a compression name of the declared common space).
    Codec(&'static str),
}

pub(super) struct Table {
    pub name: &'static str,
    pub kind: Kind,
    /// How specific the table is to `kind` (0..=1).
    pub weight: f32,
    /// Natural word width in bytes: 1, 2, 4 or 8.
    pub width: u8,
    pub words: Vec<u64>,
}

pub(super) fn all() -> &'static [Table] {
    static TABLES: OnceLock<Vec<Table>> = OnceLock::new();
    TABLES.get_or_init(build)
}

fn t(name: &'static str, kind: Kind, weight: f32, width: u8, words: Vec<u64>) -> Table {
    Table {
        name,
        kind,
        weight,
        width,
        words,
    }
}

fn bytes(values: &[u8]) -> Vec<u64> {
    values.iter().map(|&b| u64::from(b)).collect()
}

fn words32(values: &[u32]) -> Vec<u64> {
    values.iter().map(|&w| u64::from(w)).collect()
}

fn build() -> Vec<Table> {
    use Kind::{Cipher, Codec, Primitive, Shared};
    const AES: &[&str] = &["aes"];
    const DES: &[&str] = &["tripleDes"];
    const CHACHA: &[&str] = &["chacha20", "xchacha20", "salsa20"];
    use super::tables_lit::{
        ARIA_SB2, CAMELLIA_SBOX1, DES_SBOXES, SEED_S0, SEED_S1, SHA512_K, SM4_SBOX,
    };
    let sbox = aes_sbox();
    let inv = aes_inv_sbox(&sbox);
    let mut out = vec![
        t("AES S-box", Cipher(&["aes", "aria"]), 0.7, 1, bytes(&sbox)),
        t(
            "AES inverse S-box",
            Cipher(&["aes", "aria"]),
            0.7,
            1,
            bytes(&inv),
        ),
        t("AES rcon", Cipher(AES), 0.35, 1, bytes(&aes_rcon())),
        t(
            "AES rcon words",
            Cipher(AES),
            0.45,
            4,
            aes_rcon().iter().map(|&r| u64::from(r) << 24).collect(),
        ),
    ];
    for (i, rot) in [0u32, 8, 16, 24].into_iter().enumerate() {
        let te = ["AES Te0", "AES Te1", "AES Te2", "AES Te3"][i];
        let td = ["AES Td0", "AES Td1", "AES Td2", "AES Td3"][i];
        out.push(t(
            te,
            Cipher(AES),
            0.9,
            4,
            sbox.iter()
                .map(|&s| u64::from(te0(s).rotate_right(rot)))
                .collect(),
        ));
        out.push(t(
            td,
            Cipher(AES),
            0.9,
            4,
            inv.iter()
                .map(|&s| u64::from(td0(s).rotate_right(rot)))
                .collect(),
        ));
    }
    out.extend([
        t(
            "Camellia Sigma1..6",
            Cipher(&["camellia"]),
            0.95,
            8,
            CAMELLIA_SIGMA.to_vec(),
        ),
        t("ARIA C1..C3", Cipher(&["aria"]), 0.95, 4, words32(&ARIA_C)),
        t(
            "SEED KC0..15",
            Cipher(&["seed"]),
            0.95,
            4,
            words32(&seed_kc()),
        ),
        t("SM4 FK", Cipher(&["sm4"]), 0.9, 4, words32(&SM4_FK)),
        t("SM4 CK", Cipher(&["sm4"]), 0.95, 4, words32(&sm4_ck())),
        t(
            "Twofish q0",
            Cipher(&["twofish"]),
            0.95,
            1,
            bytes(&twofish_q(0)),
        ),
        t(
            "Twofish q1",
            Cipher(&["twofish"]),
            0.95,
            1,
            bytes(&twofish_q(1)),
        ),
        t(
            "Serpent S-boxes",
            Cipher(&["serpent"]),
            0.9,
            1,
            bytes(SERPENT_SBOX.as_flattened()),
        ),
        t(
            "Blowfish P-array",
            Cipher(&["blowfish"]),
            0.95,
            4,
            words32(&BLOWFISH_P),
        ),
        t(
            "DES initial permutation",
            Cipher(DES),
            0.85,
            1,
            bytes(&des_ip(1)),
        ),
        t(
            "DES initial permutation (0-based)",
            Cipher(DES),
            0.85,
            1,
            bytes(&des_ip(0)),
        ),
        t("DES S1", Cipher(DES), 0.85, 1, bytes(&DES_S1)),
        t("ARIA SB2", Cipher(&["aria"]), 0.95, 1, bytes(&ARIA_SB2)),
        t(
            "Camellia SBOX1",
            Cipher(&["camellia"]),
            0.95,
            1,
            bytes(&CAMELLIA_SBOX1),
        ),
        t("SM4 S-box", Cipher(&["sm4"]), 0.95, 1, bytes(&SM4_SBOX)),
        t("SEED S0", Cipher(&["seed"]), 0.95, 1, bytes(&SEED_S0)),
        t("SEED S1", Cipher(&["seed"]), 0.95, 1, bytes(&SEED_S1)),
        t(
            "SEED SS0..SS3",
            Cipher(&["seed"]),
            0.95,
            4,
            words32(&seed_ss()),
        ),
        t("SHA-512 K", Primitive("SHA-512"), 0.9, 8, SHA512_K.to_vec()),
        // The golden ratio word: Serpent's key schedule, TEA/XTEA's delta and SEED's KC0 all use it.
        t(
            "golden ratio 0x9e3779b9",
            Shared(&["serpent", "seed"]),
            0.3,
            4,
            vec![0x9e37_79b9],
        ),
        t(
            "ChaCha/Salsa sigma",
            Shared(CHACHA),
            0.6,
            4,
            le_words(b"expand 32-byte k"),
        ),
        t(
            "ChaCha/Salsa tau",
            Shared(CHACHA),
            0.5,
            4,
            le_words(b"expand 16-byte k"),
        ),
        t(
            "RC4 identity state",
            Cipher(&["rc4"]),
            0.3,
            1,
            (0..=255u64).collect(),
        ),
        t("MD5 T", Primitive("MD5"), 0.9, 4, words32(&md5_t())),
        t(
            "SHA-1/MD5 IV",
            Primitive("SHA-1"),
            0.6,
            4,
            words32(&SHA1_IV),
        ),
        t("SHA-1 K", Primitive("SHA-1"), 0.5, 4, words32(&sha1_k())),
        t(
            "SHA-256 K",
            Primitive("SHA-256"),
            0.9,
            4,
            words32(&sha256_k()),
        ),
        t(
            "SHA-256/BLAKE2s IV",
            Primitive("SHA-256"),
            0.7,
            4,
            words32(&sha256_iv()),
        ),
        t(
            "SHA-512/BLAKE2b IV",
            Primitive("SHA-512"),
            0.7,
            8,
            SHA512_IV.to_vec(),
        ),
        t(
            "SHA-3 round constants",
            Primitive("SHA3-256"),
            0.9,
            8,
            keccak_rc().to_vec(),
        ),
        t(
            "BLAKE2 sigma",
            Primitive("BLAKE2b-512"),
            0.6,
            1,
            bytes(&BLAKE2_SIGMA1),
        ),
        t(
            "CRC32 table",
            Primitive("CRC32"),
            0.8,
            4,
            words32(&crc32_table()),
        ),
        t(
            "deflate length base",
            Codec("deflate"),
            0.7,
            2,
            ZLIB_LENGTH_BASE.iter().map(|&v| u64::from(v)).collect(),
        ),
        t("zstd magic", Codec("zstd"), 0.4, 4, vec![0xFD2F_B528]),
        t(
            "LZ4 frame magic",
            Codec("lz4Frame"),
            0.4,
            4,
            vec![0x184D_2204],
        ),
    ]);
    const DES_NAMES: [&str; 7] = [
        "DES S2", "DES S3", "DES S4", "DES S5", "DES S6", "DES S7", "DES S8",
    ];
    for (name, sbox) in DES_NAMES.into_iter().zip(&DES_SBOXES[1..]) {
        out.push(t(name, Cipher(DES), 0.85, 1, bytes(sbox)));
    }
    out
}

/// SEED's 32-bit tables (RFC 4269): each S-box byte masked four ways, one byte per mask.
pub(super) fn seed_ss() -> Vec<u32> {
    use super::tables_lit::{SEED_S0, SEED_S1};
    const MASKS: [[u8; 4]; 4] = [
        [0x3f, 0xcf, 0xf3, 0xfc],
        [0xfc, 0x3f, 0xcf, 0xf3],
        [0xf3, 0xfc, 0x3f, 0xcf],
        [0xcf, 0xf3, 0xfc, 0x3f],
    ];
    let mut out = Vec::with_capacity(1024);
    for (i, masks) in MASKS.iter().enumerate() {
        let sbox = if i % 2 == 0 { &SEED_S0 } else { &SEED_S1 };
        out.extend(
            sbox.iter()
                .map(|&b| u32::from_be_bytes(masks.map(|m| b & m))),
        );
    }
    out
}

/// Bytes as little-endian u32 words (a string the code loads as words).
fn le_words(text: &[u8]) -> Vec<u64> {
    text.as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u64::from(u32::from_le_bytes(c)))
        .collect()
}

pub(super) fn gmul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    p
}

/// FIPS-197 §5.1.1: the multiplicative inverse in GF(2^8), then the affine map.
pub(super) fn aes_sbox() -> [u8; 256] {
    let mut out = [0u8; 256];
    for (x, s) in out.iter_mut().enumerate() {
        let x = x as u8;
        // x^254 is the inverse (0 maps to 0).
        let mut inv = 1u8;
        for _ in 0..254 {
            inv = gmul(inv, x);
        }
        if x == 0 {
            inv = 0;
        }
        *s = inv
            ^ inv.rotate_left(1)
            ^ inv.rotate_left(2)
            ^ inv.rotate_left(3)
            ^ inv.rotate_left(4)
            ^ 0x63;
    }
    out
}

fn aes_inv_sbox(sbox: &[u8; 256]) -> [u8; 256] {
    let mut out = [0u8; 256];
    for (x, &s) in sbox.iter().enumerate() {
        out[s as usize] = x as u8;
    }
    out
}

fn aes_rcon() -> [u8; 10] {
    let mut out = [1u8; 10];
    for i in 1..10 {
        out[i] = gmul(out[i - 1], 2);
    }
    out
}

/// The classic T-table word: (2s, s, s, 3s), most significant byte first.
fn te0(s: u8) -> u32 {
    u32::from_be_bytes([gmul(s, 2), s, s, gmul(s, 3)])
}

fn td0(s: u8) -> u32 {
    u32::from_be_bytes([gmul(s, 14), gmul(s, 9), gmul(s, 13), gmul(s, 11)])
}

/// RFC 3713 §2.4.
pub(super) const CAMELLIA_SIGMA: [u64; 6] = [
    0xA09E_667F_3BCC_908B,
    0xB67A_E858_4CAA_73B2,
    0xC6EF_372F_E94F_82BE,
    0x54FF_53A5_F1D3_6F1C,
    0x10E5_27FA_DE68_2D1D,
    0xB056_88C2_B3E6_C1FD,
];

/// RFC 5794 §2.2: C1, C2, C3 (the fraction of 1/π), as 32-bit words.
pub(super) const ARIA_C: [u32; 12] = [
    0x517c_c1b7,
    0x2722_0a94,
    0xfe13_abe8,
    0xfa9a_6ee0,
    0x6db1_4acc,
    0x9e21_c820,
    0xff28_b1d5,
    0xef5d_e2b0,
    0xdb92_371d,
    0x2126_e970,
    0x0324_9775,
    0x04e8_c90e,
];

/// RFC 4269 §2.2: KC_i is the golden-ratio word rotated left by i.
pub(super) fn seed_kc() -> [u32; 16] {
    std::array::from_fn(|i| 0x9e37_79b9u32.rotate_left(i as u32))
}

/// GB/T 32907 (draft-ribose-cfrg-sm4 §7.3).
pub(super) const SM4_FK: [u32; 4] = [0xa3b1_bac6, 0x56aa_3350, 0x677d_9197, 0xb270_22dc];

/// CK_i byte j = (4i + j) * 7 mod 256.
pub(super) fn sm4_ck() -> [u32; 32] {
    std::array::from_fn(|i| {
        u32::from_be_bytes(std::array::from_fn(|j| ((4 * i + j) * 7 % 256) as u8))
    })
}

/// Twofish's q0 / q1 permutations built from their 4-bit t-tables (Twofish paper §4.3.5).
pub(super) fn twofish_q(which: usize) -> [u8; 256] {
    const T: [[[u8; 16]; 4]; 2] = [
        [
            [
                0x8, 0x1, 0x7, 0xD, 0x6, 0xF, 0x3, 0x2, 0x0, 0xB, 0x5, 0x9, 0xE, 0xC, 0xA, 0x4,
            ],
            [
                0xE, 0xC, 0xB, 0x8, 0x1, 0x2, 0x3, 0x5, 0xF, 0x4, 0xA, 0x6, 0x7, 0x0, 0x9, 0xD,
            ],
            [
                0xB, 0xA, 0x5, 0xE, 0x6, 0xD, 0x9, 0x0, 0xC, 0x8, 0xF, 0x3, 0x2, 0x4, 0x7, 0x1,
            ],
            [
                0xD, 0x7, 0xF, 0x4, 0x1, 0x2, 0x6, 0xE, 0x9, 0xB, 0x3, 0x0, 0x8, 0x5, 0xC, 0xA,
            ],
        ],
        [
            [
                0x2, 0x8, 0xB, 0xD, 0xF, 0x7, 0x6, 0xE, 0x3, 0x1, 0x9, 0x4, 0x0, 0xA, 0xC, 0x5,
            ],
            [
                0x1, 0xE, 0x2, 0xB, 0x4, 0xC, 0x3, 0x7, 0x6, 0xD, 0xA, 0x5, 0xF, 0x9, 0x0, 0x8,
            ],
            [
                0x4, 0xC, 0x7, 0x5, 0x1, 0x6, 0x9, 0xA, 0x0, 0xE, 0xD, 0x8, 0x2, 0xB, 0x3, 0xF,
            ],
            [
                0xB, 0x9, 0x5, 0x1, 0xC, 0x3, 0xD, 0xE, 0x6, 0x4, 0x7, 0xF, 0x2, 0x0, 0x8, 0xA,
            ],
        ],
    ];
    let t = &T[which & 1];
    let ror4 = |v: u8| ((v >> 1) | (v << 3)) & 0xF;
    std::array::from_fn(|x| {
        let (a0, b0) = ((x >> 4) as u8, (x & 0xF) as u8);
        let (a1, b1) = (a0 ^ b0, a0 ^ ror4(b0) ^ ((a0 << 3) & 0xF));
        let (a2, b2) = (t[0][a1 as usize], t[1][b1 as usize]);
        let (a3, b3) = (a2 ^ b2, a2 ^ ror4(b2) ^ ((a2 << 3) & 0xF));
        let (a4, b4) = (t[2][a3 as usize], t[3][b3 as usize]);
        (b4 << 4) | a4
    })
}

/// The Serpent submission's S0..S7.
pub(super) const SERPENT_SBOX: [[u8; 16]; 8] = [
    [3, 8, 15, 1, 10, 6, 5, 11, 14, 13, 4, 2, 7, 0, 9, 12],
    [15, 12, 2, 7, 9, 0, 5, 10, 1, 11, 14, 8, 6, 13, 3, 4],
    [8, 6, 7, 9, 3, 12, 10, 15, 13, 1, 14, 4, 0, 11, 5, 2],
    [0, 15, 11, 8, 12, 9, 6, 3, 13, 1, 2, 4, 10, 7, 5, 14],
    [1, 15, 8, 3, 12, 0, 11, 6, 2, 5, 4, 10, 9, 14, 7, 13],
    [15, 5, 2, 11, 4, 10, 9, 12, 0, 3, 14, 8, 13, 6, 7, 1],
    [7, 2, 12, 5, 8, 4, 6, 11, 14, 9, 1, 15, 13, 3, 10, 0],
    [1, 13, 15, 0, 14, 8, 2, 11, 7, 4, 12, 10, 9, 3, 5, 6],
];

/// Blowfish's P-array: the first 18 words of π's fraction.
pub(super) const BLOWFISH_P: [u32; 18] = [
    0x243F_6A88,
    0x85A3_08D3,
    0x1319_8A2E,
    0x0370_7344,
    0xA409_3822,
    0x299F_31D0,
    0x082E_FA98,
    0xEC4E_6C89,
    0x4528_21E6,
    0x38D0_1377,
    0xBE54_66CF,
    0x34E9_0C6C,
    0xC0AC_29B7,
    0xC97C_50DD,
    0x3F84_D5B5,
    0xB547_0917,
    0x9216_D5D9,
    0x8979_FB1B,
];

/// FIPS 46-3's IP: row r reads bit columns down from 58, 60, 62, 64, 57, 59, 61, 63 in steps of 8.
pub(super) fn des_ip(base: u8) -> [u8; 64] {
    const START: [u8; 8] = [58, 60, 62, 64, 57, 59, 61, 63];
    std::array::from_fn(|i| START[i / 8] - 8 * (i % 8) as u8 - (1 - base))
}

/// FIPS 46-3's S1, row by row.
pub(super) const DES_S1: [u8; 64] = [
    14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, 0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11,
    9, 5, 3, 8, 4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, 15, 12, 8, 2, 4, 9, 1, 7, 5,
    11, 3, 14, 10, 0, 6, 13,
];

/// RFC 1321 §3.4: T[i] = floor(2^32 * |sin(i)|).
pub(super) fn md5_t() -> [u32; 64] {
    std::array::from_fn(|i| (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32)
}

pub(super) const SHA1_IV: [u32; 5] = [
    0x6745_2301,
    0xEFCD_AB89,
    0x98BA_DCFE,
    0x1032_5476,
    0xC3D2_E1F0,
];

/// FIPS 180-4: floor(2^30 * sqrt(n)) for n = 2, 3, 5, 10.
pub(super) fn sha1_k() -> [u32; 4] {
    [2u128, 3, 5, 10].map(|n| isqrt(n << 60) as u32)
}

pub(super) fn primes(n: usize) -> Vec<u128> {
    let mut out = Vec::with_capacity(n);
    let mut c = 2u128;
    while out.len() < n {
        if out
            .iter()
            .take_while(|&&p| p * p <= c)
            .all(|&p| !c.is_multiple_of(p))
        {
            out.push(c);
        }
        c += 1;
    }
    out
}

pub(super) fn isqrt(n: u128) -> u128 {
    let (mut lo, mut hi) = (0u128, 1u128 << 64);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if mid.checked_mul(mid).is_some_and(|m| m <= n) {
            lo = mid
        } else {
            hi = mid
        }
    }
    lo
}

fn icbrt(n: u128) -> u128 {
    let (mut lo, mut hi) = (0u128, 1u128 << 42);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if mid
            .checked_mul(mid)
            .and_then(|m| m.checked_mul(mid))
            .is_some_and(|m| m <= n)
        {
            lo = mid
        } else {
            hi = mid
        }
    }
    lo
}

/// FIPS 180-4 §4.2.2: the fractions of the cube roots of the first 64 primes.
pub(super) fn sha256_k() -> [u32; 64] {
    let p = primes(64);
    std::array::from_fn(|i| icbrt(p[i] << 96) as u32)
}

/// FIPS 180-4 §5.3.3: the fractions of the square roots of the first 8 primes.
pub(super) fn sha256_iv() -> [u32; 8] {
    let p = primes(8);
    std::array::from_fn(|i| isqrt(p[i] << 64) as u32)
}

/// FIPS 180-4 §5.3.5.
pub(super) const SHA512_IV: [u64; 8] = [
    0x6a09_e667_f3bc_c908,
    0xbb67_ae85_84ca_a73b,
    0x3c6e_f372_fe94_f82b,
    0xa54f_f53a_5f1d_36f1,
    0x510e_527f_ade6_82d1,
    0x9b05_688c_2b3e_6c1f,
    0x1f83_d9ab_fb41_bd6b,
    0x5be0_cd19_137e_2179,
];

/// FIPS 202 §3.2.5: the round constants from the rc(t) LFSR.
pub(super) fn keccak_rc() -> [u64; 24] {
    let mut lfsr = 1u8;
    std::array::from_fn(|_| {
        let mut rc = 0u64;
        for j in 0..7 {
            if lfsr & 1 != 0 {
                rc |= 1u64 << ((1u32 << j) - 1);
            }
            lfsr = if lfsr & 0x80 != 0 {
                (lfsr << 1) ^ 0x71
            } else {
                lfsr << 1
            };
        }
        rc
    })
}

/// RFC 7693 §2.7: the second row of SIGMA (the first is the identity).
pub(super) const BLAKE2_SIGMA1: [u8; 16] = [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3];

/// The reflected CRC-32 table (polynomial 0xEDB88320).
pub(super) fn crc32_table() -> [u32; 256] {
    std::array::from_fn(|i| {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        c
    })
}

/// RFC 1951 §3.2.5: the base lengths of codes 257..285.
pub(super) const ZLIB_LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

//! The client scan's constant tables checked against independent sources: the RustCrypto crates the workspace depends
//! on (run as hash functions with our IVs and round constants), studio-crypt's AES S-box literal, π and 1/π computed
//! here with big fixed-point integers (Blowfish, ARIA), integer roots (Camellia), and published first values.

use sha2::Digest;

use super::tables::*;

/// One padded block of a message shorter than 56 bytes, length written in `be` or little-endian bits.
fn pad64(msg: &[u8], be: bool) -> [u8; 64] {
    let mut b = [0u8; 64];
    b[..msg.len()].copy_from_slice(msg);
    b[msg.len()] = 0x80;
    let bits = (msg.len() as u64) * 8;
    b[56..].copy_from_slice(&if be {
        bits.to_be_bytes()
    } else {
        bits.to_le_bytes()
    });
    b
}

#[test]
fn aes_tables_match_the_published_sbox() {
    let s = aes_sbox();
    assert_eq!(s, studio_crypt::block::AES_SBOX);
    let all = all();
    let te0 = all.iter().find(|t| t.name == "AES Te0").unwrap();
    let td0 = all.iter().find(|t| t.name == "AES Td0").unwrap();
    // FIPS-197 implementations' first entries (OpenSSL aes_core.c).
    assert_eq!(&te0.words[..2], &[0xc663_63a5, 0xf87c_7c84]);
    assert_eq!(&td0.words[..2], &[0x51f4_a750, 0x7e41_6553]);
    let rcon = all.iter().find(|t| t.name == "AES rcon").unwrap();
    assert_eq!(
        rcon.words,
        vec![1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36]
    );
}

#[test]
fn sha256_constants_drive_the_crate_digest() {
    // The crate's compression from our IV gives the crate's digest of "".
    let mut state = sha256_iv();
    sha2::block_api::compress256(&mut state, &[pad64(b"", true)]);
    let ours: Vec<u8> = state.iter().flat_map(|w| w.to_be_bytes()).collect();
    assert_eq!(ours, sha2::Sha256::digest(b"").to_vec());
    // A hand-written compression with our K gives the crate's digest of "abc".
    let k = sha256_k();
    let block = pad64(b"abc", true);
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes(block[4 * i..4 * i + 4].try_into().unwrap());
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let iv = sha256_iv();
    let mut h = iv;
    for i in 0..64 {
        let [a, b, c, d, e, f, g, hh] = h;
        let t1 = hh
            .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
            .wrapping_add((e & f) ^ (!e & g))
            .wrapping_add(k[i])
            .wrapping_add(w[i]);
        let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
            .wrapping_add((a & b) ^ (a & c) ^ (b & c));
        h = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
    }
    let out: Vec<u8> = h
        .iter()
        .zip(iv)
        .flat_map(|(x, y)| x.wrapping_add(y).to_be_bytes())
        .collect();
    assert_eq!(out, sha2::Sha256::digest(b"abc").to_vec());
}

#[test]
fn sha512_and_sha1_ivs_drive_the_crate_digests() {
    let mut state = SHA512_IV;
    let mut block = [0u8; 128];
    block[0] = 0x80;
    sha2::block_api::compress512(&mut state, &[block]);
    let ours: Vec<u8> = state.iter().flat_map(|w| w.to_be_bytes()).collect();
    assert_eq!(ours, sha2::Sha512::digest(b"").to_vec());

    let mut state = SHA1_IV;
    sha1::block_api::compress(&mut state, &[pad64(b"", true)]);
    let ours: Vec<u8> = state.iter().flat_map(|w| w.to_be_bytes()).collect();
    assert_eq!(ours, sha1::Sha1::digest(b"").to_vec());
    assert_eq!(
        sha1_k(),
        [0x5A82_7999, 0x6ED9_EBA1, 0x8F1B_BCDC, 0xCA62_C1D6]
    );
}

#[test]
fn md5_t_drives_a_digest_equal_to_the_crate() {
    let t = md5_t();
    const S: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    let block = pad64(b"abc", false);
    let m: Vec<u32> = block
        .chunks(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    let iv = [SHA1_IV[0], SHA1_IV[1], SHA1_IV[2], SHA1_IV[3]];
    let [mut a, mut b, mut c, mut d] = iv;
    for i in 0..64 {
        let (f, g) = match i / 16 {
            0 => ((b & c) | (!b & d), i),
            1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            2 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), (7 * i) % 16),
        };
        let x = a.wrapping_add(f).wrapping_add(t[i]).wrapping_add(m[g]);
        (a, d, c) = (d, c, b);
        b = b.wrapping_add(x.rotate_left(S[(i / 16) * 4 + i % 4]));
    }
    let out: Vec<u8> = [a, b, c, d]
        .iter()
        .zip(iv)
        .flat_map(|(x, y)| x.wrapping_add(y).to_le_bytes())
        .collect();
    assert_eq!(out, md5::Md5::digest(b"abc").to_vec());
}

#[test]
fn crc32_keccak_seed_sm4_twofish_published_values() {
    let table = crc32_table();
    let crc = !b"123456789".iter().fold(!0u32, |c, &b| {
        table[((c ^ u32::from(b)) & 0xff) as usize] ^ (c >> 8)
    });
    assert_eq!(crc, 0xCBF4_3926);
    let rc = keccak_rc();
    assert_eq!(
        (rc[0], rc[1], rc[2], rc[23]),
        (1, 0x8082, 0x8000_0000_0000_808A, 0x8000_0000_8000_8008)
    );
    let kc = seed_kc();
    assert_eq!(
        (kc[0], kc[1], kc[2]),
        (0x9e37_79b9, 0x3c6e_f373, 0x78dd_e6e6)
    );
    let ck = sm4_ck();
    assert_eq!(
        (ck[0], ck[1], ck[31]),
        (0x0007_0e15, 0x1c23_2a31, 0x646b_7279)
    );
    let (q0, q1) = (twofish_q(0), twofish_q(1));
    assert_eq!(q0[..8], [0xA9, 0x67, 0xB3, 0xE8, 0x04, 0xFD, 0xA3, 0x76]);
    assert_eq!(q1[..8], [0x75, 0xF3, 0xC6, 0xF4, 0xDB, 0x7B, 0xFB, 0xC8]);
    for q in [q0, q1] {
        let mut sorted = q;
        sorted.sort_unstable();
        assert!(sorted.iter().enumerate().all(|(i, &v)| usize::from(v) == i));
    }
}

#[test]
fn des_serpent_blake2_tables_are_well_formed() {
    let ip = des_ip(1);
    assert_eq!((ip[0], ip[1], ip[7], ip[8], ip[63]), (58, 50, 2, 60, 7));
    let mut sorted = ip;
    sorted.sort_unstable();
    assert!(
        sorted
            .iter()
            .enumerate()
            .all(|(i, &v)| usize::from(v) == i + 1)
    );
    assert_eq!(des_ip(0)[0], 57);
    let rows = DES_S1
        .chunks(16)
        .chain(SERPENT_SBOX.iter().map(|r| &r[..]))
        .chain([&BLAKE2_SIGMA1[..]]);
    for row in rows {
        let mut r = row.to_vec();
        r.sort_unstable();
        assert_eq!(r, (0..16).collect::<Vec<u8>>());
    }
}

/// Fixed-point numbers: limb 0 is the integer part, the rest the fraction, most significant first.
const LIMBS: usize = 16;
type Big = [u64; LIMBS];

fn div_small(a: &Big, d: u64) -> Big {
    let mut out = [0u64; LIMBS];
    let mut rem = 0u128;
    for i in 0..LIMBS {
        let cur = (rem << 64) | u128::from(a[i]);
        out[i] = (cur / u128::from(d)) as u64;
        rem = cur % u128::from(d);
    }
    out
}

fn add(a: &Big, b: &Big) -> Big {
    let mut out = [0u64; LIMBS];
    let mut carry = 0u128;
    for i in (0..LIMBS).rev() {
        let s = u128::from(a[i]) + u128::from(b[i]) + carry;
        out[i] = s as u64;
        carry = s >> 64;
    }
    out
}

fn sub(a: &Big, b: &Big) -> Big {
    let mut out = [0u64; LIMBS];
    let mut borrow = 0i128;
    for i in (0..LIMBS).rev() {
        let mut s = i128::from(a[i]) - i128::from(b[i]) - borrow;
        borrow = 0;
        if s < 0 {
            s += 1 << 64;
            borrow = 1;
        }
        out[i] = s as u64;
    }
    out
}

/// atan(1/x) by its series.
fn atan_inv(x: u64) -> Big {
    let mut one = [0u64; LIMBS];
    one[0] = 1;
    let mut power = div_small(&one, x);
    let mut sum = power;
    let mut k = 1u64;
    loop {
        power = div_small(&power, x * x);
        if power.iter().all(|&l| l == 0) {
            return sum;
        }
        let term = div_small(&power, 2 * k + 1);
        sum = if k % 2 == 1 {
            sub(&sum, &term)
        } else {
            add(&sum, &term)
        };
        k += 1;
    }
}

/// π by Machin's formula.
fn pi() -> Big {
    let a = atan_inv(5);
    let b = atan_inv(239);
    let mut a16 = [0u64; LIMBS];
    let mut b4 = [0u64; LIMBS];
    for _ in 0..16 {
        a16 = add(&a16, &a);
    }
    for _ in 0..4 {
        b4 = add(&b4, &b);
    }
    sub(&a16, &b4)
}

#[test]
fn blowfish_p_array_is_pi() {
    let p = pi();
    assert_eq!(p[0], 3);
    let words: Vec<u32> = p[1..]
        .iter()
        .flat_map(|l| [(l >> 32) as u32, *l as u32])
        .take(18)
        .collect();
    assert_eq!(words, BLOWFISH_P);
}

#[test]
fn aria_constants_are_one_over_pi() {
    // Long division of 1 by π, bit by bit: the fraction of 1/π.
    let p = pi();
    let mut rem = [0u64; LIMBS];
    rem[0] = 1;
    let mut bits = Vec::new();
    for _ in 0..384 {
        rem = add(&rem, &rem);
        if rem >= p {
            rem = sub(&rem, &p);
            bits.push(1u32);
        } else {
            bits.push(0);
        }
    }
    let words: Vec<u32> = bits
        .chunks(32)
        .map(|c| c.iter().fold(0, |w, &b| (w << 1) | b))
        .collect();
    assert_eq!(words, ARIA_C);
}

#[test]
fn camellia_sigma_is_square_roots_of_primes() {
    // Sigma_i holds hex digits 2..17 of sqrt(p)'s fraction; integer roots give its first 58 bits.
    for (sigma, p) in CAMELLIA_SIGMA.iter().zip(primes(6)) {
        let root = isqrt(p << 124);
        assert_eq!(sigma >> 6, (root as u64) & ((1 << 58) - 1), "prime {p}");
    }
}

/// SHA-512 of the empty message, compressed by hand with our K and IV.
#[test]
fn sha512_k_drives_a_digest_equal_to_the_crate() {
    use super::tables_lit::SHA512_K;
    let mut w = [0u64; 80];
    w[0] = 0x80 << 56;
    for i in 16..80 {
        let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
        let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let mut v = SHA512_IV;
    for i in 0..80 {
        let [a, b, c, d, e, f, g, h] = v;
        let t1 = h
            .wrapping_add(e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41))
            .wrapping_add((e & f) ^ (!e & g))
            .wrapping_add(SHA512_K[i])
            .wrapping_add(w[i]);
        let t2 = (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39))
            .wrapping_add((a & b) ^ (a & c) ^ (b & c));
        v = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
    }
    let ours: Vec<u8> = v
        .iter()
        .zip(SHA512_IV)
        .flat_map(|(x, iv)| x.wrapping_add(iv).to_be_bytes())
        .collect();
    assert_eq!(ours, sha2::Sha512::digest(b"").to_vec());
}

/// SM4 run with our S-box, FK and CK gives the draft-ribose-cfrg-sm4 example 1 cipher text.
#[test]
fn sm4_sbox_fk_ck_give_the_published_cipher_text() {
    use super::tables_lit::SM4_SBOX;
    let tau = |x: u32| u32::from_be_bytes(x.to_be_bytes().map(|b| SM4_SBOX[b as usize]));
    let words = |b: [u8; 16]| -> [u32; 4] {
        std::array::from_fn(|i| {
            u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]])
        })
    };
    let kv: [u8; 16] = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32,
        0x10,
    ];
    let mut k: Vec<u32> = words(kv).iter().zip(SM4_FK).map(|(w, f)| w ^ f).collect();
    for (i, ck) in sm4_ck().into_iter().enumerate() {
        let t = tau(k[i + 1] ^ k[i + 2] ^ k[i + 3] ^ ck);
        k.push(k[i] ^ t ^ t.rotate_left(13) ^ t.rotate_left(23));
    }
    let mut x = words(kv).to_vec();
    for i in 0..32 {
        let t = tau(x[i + 1] ^ x[i + 2] ^ x[i + 3] ^ k[i + 4]);
        x.push(
            x[i] ^ t ^ t.rotate_left(2) ^ t.rotate_left(10) ^ t.rotate_left(18) ^ t.rotate_left(24),
        );
    }
    let out: Vec<u8> = [x[35], x[34], x[33], x[32]]
        .iter()
        .flat_map(|w| w.to_be_bytes())
        .collect();
    assert_eq!(hex::encode(out), "681edf34d206965e86b3e94f536e4246");
}

#[test]
fn aria_camellia_seed_des_tables_match_published_values() {
    use super::tables_lit::{ARIA_SB2, CAMELLIA_SBOX1, DES_SBOXES, SEED_S0, SEED_S1};
    let bijective = |t: &[u8; 256]| {
        let mut seen = [false; 256];
        t.iter().for_each(|&b| seen[b as usize] = true);
        seen.iter().all(|&s| s)
    };
    // RFC 5794 SB2 first row; SB4 (its inverse) starts 0x30, so SB2[0x30] = 0.
    assert_eq!(
        hex::encode(&ARIA_SB2[..16]),
        "e24e54fc94c24acc620d6a463c4d8bd1"
    );
    assert_eq!(ARIA_SB2[0x30], 0);
    // RFC 3713 SBOX1 first row.
    assert_eq!(
        CAMELLIA_SBOX1[..16],
        [
            112, 130, 44, 236, 179, 39, 192, 229, 228, 133, 87, 53, 234, 12, 174, 65
        ]
    );
    // RFC 4269: S1[0] = 0xa9, S2[0] = 0x38, and the first word of SS0..SS3.
    assert_eq!((SEED_S0[0], SEED_S1[0]), (0xa9, 0x38));
    let ss = seed_ss();
    assert_eq!(
        [ss[0], ss[256], ss[512], ss[768]],
        [0x2989_a1a8, 0x3838_0830, 0xa1a8_2989, 0x0830_3838]
    );
    for t in [
        &ARIA_SB2,
        &CAMELLIA_SBOX1,
        &SEED_S0,
        &SEED_S1,
        &super::tables_lit::SM4_SBOX,
    ] {
        assert!(bijective(t));
    }
    // FIPS 46-3: S1 as already published here, S2's first row, and every row a permutation of 0..15.
    assert_eq!(DES_SBOXES[0], DES_S1);
    assert_eq!(
        DES_SBOXES[1][..16],
        [15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10]
    );
    assert_eq!(
        DES_SBOXES[7][..16],
        [13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7]
    );
    for row in DES_SBOXES.as_flattened().chunks(16) {
        let mut r = row.to_vec();
        r.sort_unstable();
        assert_eq!(r, (0..16).collect::<Vec<u8>>());
    }
}

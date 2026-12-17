//! Shared test helpers: hex, the vector-file reader, a toy 64-bit block cipher and a small PRNG.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use studio_crypt::block::{Aes, Block};

pub fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    hex::decode(s).expect("hex")
}

pub fn aes(key: &[u8]) -> Aes {
    Aes::new(key).expect("AES key")
}

/// Reads an OpenSSL-style vector file under tests/vectors: `Name = value` lines, stanzas split by blank lines.
pub fn stanzas(name: &str) -> Vec<HashMap<String, String>> {
    let path = format!("{}/tests/vectors/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("vector file");
    let mut out = Vec::new();
    for chunk in text.replace("\r\n", "\n").split("\n\n") {
        // A repeated name (several SIV AAD components) keeps every value, comma-separated.
        let mut map: HashMap<String, String> = HashMap::new();
        for (k, v) in chunk
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once('='))
        {
            map.entry(k.trim().to_string())
                .and_modify(|e| *e = format!("{e},{}", v.trim()))
                .or_insert(v.trim().to_string());
        }
        if !map.is_empty() {
            out.push(map);
        }
    }
    out
}

/// A field as bytes (missing = empty).
pub fn field(s: &HashMap<String, String>, k: &str) -> Vec<u8> {
    s.get(k).map(|v| hex(v)).unwrap_or_default()
}

/// Every value of a repeated field.
pub fn fields(s: &HashMap<String, String>, k: &str) -> Vec<Vec<u8>> {
    s.get(k)
        .map(|v| v.split(',').map(hex).collect())
        .unwrap_or_default()
}

/// Whether the stanza is run in this direction.
pub fn runs(s: &HashMap<String, String>, encrypt: bool) -> bool {
    match s.get("Operation").map(String::as_str) {
        Some("ENCRYPT") => encrypt,
        Some("DECRYPT") => !encrypt,
        _ => true,
    }
}

pub fn must_fail(s: &HashMap<String, String>) -> bool {
    s.contains_key("Result")
}

/// A toy keyed permutation of 8-byte blocks (not a cipher; it only proves the 64-bit paths of the modes run and
/// invert). Rounds of key XOR, a key-derived S-box, a byte rotation and a forward XOR chain.
pub struct Toy {
    key: [u8; 8],
    sbox: [u8; 256],
    inv: [u8; 256],
}

impl Toy {
    pub fn new(seed: u64) -> Self {
        let mut sbox: [u8; 256] = std::array::from_fn(|i| i as u8);
        let mut r = Rng(seed | 1);
        for i in (1..256).rev() {
            sbox.swap(i, (r.next() % (i as u64 + 1)) as usize);
        }
        let mut inv = [0u8; 256];
        for (i, s) in sbox.iter().enumerate() {
            inv[*s as usize] = i as u8;
        }
        Self {
            key: r.next().to_le_bytes(),
            sbox,
            inv,
        }
    }
}

impl Block for Toy {
    fn block_size(&self) -> usize {
        8
    }

    fn encrypt_block(&self, b: &mut [u8]) {
        if b.len() != 8 {
            return;
        }
        for _ in 0..4 {
            for (x, k) in b.iter_mut().zip(self.key) {
                *x = self.sbox[(*x ^ k) as usize];
            }
            b.rotate_left(1);
            for i in 1..8 {
                b[i] ^= b[i - 1];
            }
        }
    }

    fn decrypt_block(&self, b: &mut [u8]) {
        if b.len() != 8 {
            return;
        }
        for _ in 0..4 {
            for i in (1..8).rev() {
                b[i] ^= b[i - 1];
            }
            b.rotate_right(1);
            for (x, k) in b.iter_mut().zip(self.key) {
                *x = self.inv[*x as usize] ^ k;
            }
        }
    }
}

/// xorshift64*, deterministic.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// Random bytes of a random length in 0..max.
    pub fn upto(&mut self, max: usize) -> Vec<u8> {
        let n = self.below(max);
        self.bytes(n)
    }

    pub fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

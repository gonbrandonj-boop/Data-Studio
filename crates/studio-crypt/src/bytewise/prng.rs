//! The small generators behind the keystream schemes.

use crate::{CryptError, Result};

/// A 32-bit linear congruential generator: `state = state * mul + inc` (mod 2^32) before each output.
#[derive(Clone)]
pub struct Lcg {
    state: u32,
    mul: u32,
    inc: u32,
    shift: u32,
}

impl Lcg {
    /// `shift` (0..=3) picks the byte of the state that is the keystream byte.
    pub fn new(mul: u32, inc: u32, seed: u32, shift: u8) -> Result<Self> {
        if shift > 3 {
            return Err(CryptError::Param(
                "an LCG keystream byte is byte 0..=3 of the state".into(),
            ));
        }
        Ok(Self {
            state: seed,
            mul,
            inc,
            shift: u32::from(shift) * 8,
        })
    }

    pub fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(self.mul).wrapping_add(self.inc);
        self.state
    }

    pub fn next_byte(&mut self) -> u8 {
        (self.next_u32() >> self.shift) as u8
    }
}

/// Marsaglia's xorshift32 with shifts (13, 17, 5): G. Marsaglia, "Xorshift RNGs", Journal of Statistical Software
/// 8(14), 2003, section 3.
#[derive(Clone)]
pub struct Xorshift32(u32);

impl Xorshift32 {
    /// A zero seed would give zeros forever: refused.
    pub fn new(seed: u32) -> Result<Self> {
        if seed == 0 {
            return Err(CryptError::Param("xorshift32 needs a non-zero seed".into()));
        }
        Ok(Self(seed))
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut y = self.0;
        y ^= y << 13;
        y ^= y >> 17;
        y ^= y << 5;
        self.0 = y;
        y
    }
}

const N: usize = 624;
const M: usize = 397;

/// MT19937 (M. Matsumoto and T. Nishimura, ACM TOMACS 8(1), 1998), seeded by the 2002 `init_genrand` of the
/// authors' `mt19937ar.c`, which is also C++ `std::mt19937`'s seeding.
#[derive(Clone)]
pub struct Mt19937 {
    mt: [u32; N],
    index: usize,
}

impl Mt19937 {
    pub fn new(seed: u32) -> Self {
        let mut mt = [0u32; N];
        let mut prev = seed;
        for (i, slot) in mt.iter_mut().enumerate() {
            if i > 0 {
                prev = 1_812_433_253u32
                    .wrapping_mul(prev ^ (prev >> 30))
                    .wrapping_add(i as u32);
            }
            *slot = prev;
        }
        Self { mt, index: N }
    }

    fn twist(&mut self) {
        for i in 0..N {
            let y = (self.mt[i] & 0x8000_0000) | (self.mt[(i + 1) % N] & 0x7FFF_FFFF);
            let mag = if y & 1 == 0 { 0 } else { 0x9908_B0DF };
            self.mt[i] = self.mt[(i + M) % N] ^ (y >> 1) ^ mag;
        }
        self.index = 0;
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.index >= N {
            self.twist();
        }
        let mut y = self.mt.get(self.index).copied().unwrap_or_default();
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9D2C_5680;
        y ^= (y << 15) & 0xEFC6_0000;
        y ^ (y >> 18)
    }
}

//! Carryless 32-bit closed-interval `[x1, x2]` binary arithmetic coder.
//!
//! Uses 12-bit probability `p in 1..=4095` representing `P(bit == 1) = p / 4096`.
//! Guarantee:
//! `xmid = x1 + ((((x2 - x1) as u64) * (p as u64)) >> 12) as u32`
//! Since `p <= 4095` and `x2 - x1 >= 0x00FF_FFFF` after renormalization,
//! `x1 <= xmid < x2` always holds with zero carry propagation.

/// Binary Arithmetic Encoder over closed interval `[x1, x2]`.
pub struct ArithEncoder {
    x1: u32,
    x2: u32,
    out: Vec<u8>,
}

impl ArithEncoder {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            x1: 0,
            x2: 0xFFFF_FFFF,
            out: Vec::with_capacity(cap),
        }
    }

    /// Encodes a single `bit` (0 or 1) given `p` (`P(bit == 1)` in `1..=4095`).
    #[inline(always)]
    pub fn encode(&mut self, bit: u8, p: u16) {
        debug_assert!(bit <= 1);
        let p = p.clamp(1, 4095) as u64;
        let range = (self.x2 - self.x1) as u64;
        let xmid = self.x1 + ((range * p) >> 12) as u32;
        debug_assert!(xmid >= self.x1 && xmid < self.x2);

        if bit != 0 {
            self.x2 = xmid;
        } else {
            self.x1 = xmid + 1;
        }

        while ((self.x1 ^ self.x2) & 0xFF00_0000) == 0 {
            self.out.push((self.x2 >> 24) as u8);
            self.x1 <<= 8;
            self.x2 = (self.x2 << 8) | 0xFF;
        }
    }

    /// Flushes remaining 4 state bytes and returns the encoded byte buffer.
    pub fn finish(mut self) -> Vec<u8> {
        self.out.extend_from_slice(&self.x1.to_be_bytes());
        self.out
    }
}

/// Binary Arithmetic Decoder matching `ArithEncoder` bit-for-bit.
pub struct ArithDecoder<'a> {
    x1: u32,
    x2: u32,
    x: u32,
    data: &'a [u8],
    pos: usize,
}

impl<'a> ArithDecoder<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let mut dec = Self {
            x1: 0,
            x2: 0xFFFF_FFFF,
            x: 0,
            data,
            pos: 0,
        };
        for _ in 0..4 {
            dec.x = (dec.x << 8) | (dec.next_byte() as u32);
        }
        dec
    }

    #[inline(always)]
    fn next_byte(&mut self) -> u8 {
        if self.pos < self.data.len() {
            let b = self.data[self.pos];
            self.pos += 1;
            b
        } else {
            0
        }
    }

    /// Decodes a single bit (0 or 1) given `p` (`P(bit == 1)` in `1..=4095`).
    #[inline(always)]
    pub fn decode(&mut self, p: u16) -> u8 {
        let p = p.clamp(1, 4095) as u64;
        let range = (self.x2 - self.x1) as u64;
        let xmid = self.x1 + ((range * p) >> 12) as u32;
        debug_assert!(xmid >= self.x1 && xmid < self.x2);

        let bit = if self.x <= xmid {
            self.x2 = xmid;
            1u8
        } else {
            self.x1 = xmid + 1;
            0u8
        };

        while ((self.x1 ^ self.x2) & 0xFF00_0000) == 0 {
            self.x1 <<= 8;
            self.x2 = (self.x2 << 8) | 0xFF;
            self.x = (self.x << 8) | (self.next_byte() as u32);
        }
        bit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arith_500k_random_and_extreme_skew() {
        let n = 520_000;
        let mut bits = Vec::with_capacity(n);
        let mut probs = Vec::with_capacity(n);

        // Deterministic xorshift64* PRNG
        let mut state: u64 = 0x1234_5678_9ABC_DEF0;
        let mut next_u64 = || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };

        for i in 0..n {
            let r = next_u64();
            let p = match i % 20 {
                0 => 1u16,
                1 => 4095u16,
                2 => 2u16,
                3 => 4094u16,
                4 => 2048u16,
                _ => ((r & 4095) as u16).clamp(1, 4095),
            };
            let bit = if (r >> 16) % 4096 < (p as u64) { 1u8 } else { 0u8 };
            bits.push(bit);
            probs.push(p);
        }

        let mut enc = ArithEncoder::with_capacity(n / 8);
        for (&b, &p) in bits.iter().zip(probs.iter()) {
            enc.encode(b, p);
        }
        let encoded = enc.finish();

        let mut dec = ArithDecoder::new(&encoded);
        for (&expected_b, &p) in bits.iter().zip(probs.iter()) {
            let got = dec.decode(p);
            assert_eq!(got, expected_b);
        }
    }
}

//! 64-bit rANS (range Asymmetric Numeral Systems) entropy coder.
//!
//! Parameters:
//! - `SCALE_BITS = 14`, `TOT = 16384`
//! - `RANS_L = 1u64 << 31`
//! - 32-bit word renormalization (reverse encoding, O(1) lookup-table forward decoding).
//! - Compact header supporting 3 modes:
//!   - Mode 0: Raw uncompressed bytes (fallback when incompressible or very small)
//!   - Mode 1: Single-symbol RLE (1 byte symbol, 0 bitstream bytes)
//!   - Mode 2: 64-bit rANS with compact bitmask + varint frequency table

use crate::checksum::{read_varint, write_varint, PrismError, Result};

const SCALE_BITS: u32 = 14;
const TOT: u32 = 1 << SCALE_BITS; // 16384
const TOT_MASK: u64 = (TOT as u64) - 1;
const RANS_L: u64 = 1u64 << 31;

/// Normalizes raw symbol counts `counts[256]` into `freqs[256]` such that:
/// - Every symbol with `counts[s] > 0` gets `freqs[s] >= 1`
/// - Every symbol with `counts[s] == 0` gets `freqs[s] == 0`
/// - `sum(freqs) == TOT (16384)`
fn normalize_counts(counts: &[u32; 256], total: u64) -> [u16; 256] {
    let mut freqs = [0u16; 256];
    let mut sum: u32 = 0;

    for s in 0..256 {
        let c = counts[s];
        if c > 0 {
            let scaled = ((c as u64) * (TOT as u64) / total) as u32;
            let f = scaled.max(1).min(TOT);
            freqs[s] = f as u16;
            sum += f;
        }
    }

    // Adjust sum to exactly TOT by adding/subtracting on symbols with largest discrepancy / highest freq.
    if sum < TOT {
        let mut diff = TOT - sum;
        // Collect active symbols sorted by descending fractional remainder / raw count
        let mut order: Vec<usize> = (0..256).filter(|&s| counts[s] > 0).collect();
        order.sort_by(|&a, &b| {
            let ra = ((counts[a] as u64) * (TOT as u64)) % total;
            let rb = ((counts[b] as u64) * (TOT as u64)) % total;
            rb.cmp(&ra).then_with(|| counts[b].cmp(&counts[a]))
        });
        let mut idx = 0;
        while diff > 0 {
            let s = order[idx % order.len()];
            freqs[s] += 1;
            diff -= 1;
            idx += 1;
        }
    } else if sum > TOT {
        let mut diff = sum - TOT;
        let mut order: Vec<usize> = (0..256).filter(|&s| freqs[s] > 1).collect();
        order.sort_by(|&a, &b| {
            // Prefer trimming symbols whose scaled value overshot or have large freqs
            freqs[b].cmp(&freqs[a])
        });
        let mut idx = 0;
        while diff > 0 {
            let s = order[idx % order.len()];
            if freqs[s] > 1 {
                freqs[s] -= 1;
                diff -= 1;
            }
            idx += 1;
        }
    }

    debug_assert_eq!(freqs.iter().map(|&f| f as u32).sum::<u32>(), TOT);
    freqs
}

/// Encodes `input` into `out` (appending a self-delimited frame with its original length).
pub fn rans_encode(input: &[u8], out: &mut Vec<u8>) {
    write_varint(input.len() as u64, out);
    if input.is_empty() {
        return;
    }

    let mut counts = [0u32; 256];
    for &b in input {
        counts[b as usize] += 1;
    }

    let mut active_count = 0usize;
    let mut single_sym = 0u8;
    for s in 0..256 {
        if counts[s] > 0 {
            active_count += 1;
            single_sym = s as u8;
        }
    }

    // Mode 1: Single symbol RLE
    if active_count == 1 {
        out.push(1);
        out.push(single_sym);
        return;
    }

    // Very short inputs won't beat header overhead
    if input.len() < 32 {
        out.push(0);
        out.extend_from_slice(input);
        return;
    }

    let freqs = normalize_counts(&counts, input.len() as u64);
    let mut starts = [0u16; 256];
    let mut cum = 0u16;
    for s in 0..256 {
        starts[s] = cum;
        cum = cum.wrapping_add(freqs[s]);
    }

    // Encode in reverse order
    let mut x: u64 = RANS_L;
    let mut words: Vec<u32> = Vec::with_capacity(input.len() / 4 + 4);

    for &b in input.iter().rev() {
        let s = b as usize;
        let freq = freqs[s] as u64;
        let start = starts[s] as u64;
        let x_max = ((RANS_L >> SCALE_BITS) << 32) * freq;
        if x >= x_max {
            words.push(x as u32);
            x >>= 32;
        }
        x = ((x / freq) << SCALE_BITS) + (x % freq) + start;
    }

    // Serialize into temporary buffer to verify it actually beats raw passthrough
    let mut payload = Vec::with_capacity(32 + active_count * 2 + 8 + words.len() * 4);
    // Serialize frequency table using 32-byte active-symbol bitmask + varint(freq - 1)
    let mut mask = [0u8; 32];
    for s in 0..256 {
        if freqs[s] > 0 {
            mask[s >> 3] |= 1u8 << (s & 7);
        }
    }
    payload.extend_from_slice(&mask);
    for s in 0..256 {
        if freqs[s] > 0 {
            write_varint((freqs[s] - 1) as u64, &mut payload);
        }
    }
    write_varint(words.len() as u64, &mut payload);
    payload.extend_from_slice(&x.to_le_bytes());
    for &w in words.iter().rev() {
        payload.extend_from_slice(&w.to_le_bytes());
    }

    if payload.len() >= input.len() {
        // Mode 0: Raw passthrough is strictly smaller or equal
        out.push(0);
        out.extend_from_slice(input);
    } else {
        // Mode 2: rANS coded
        out.push(2);
        out.extend_from_slice(&payload);
    }
}

/// Decodes a self-delimited rANS stream from `data[*pos..]`, advancing `*pos`.
pub fn rans_decode(data: &[u8], pos: &mut usize) -> Result<Vec<u8>> {
    let orig_len = read_varint(data, pos)? as usize;
    if orig_len == 0 {
        return Ok(Vec::new());
    }
    if *pos >= data.len() {
        return Err(PrismError::TruncatedInput("rANS mode byte"));
    }
    let mode = data[*pos];
    *pos += 1;

    match mode {
        0 => {
            if *pos + orig_len > data.len() {
                return Err(PrismError::TruncatedInput("rANS raw payload"));
            }
            let out = data[*pos..*pos + orig_len].to_vec();
            *pos += orig_len;
            Ok(out)
        }
        1 => {
            if *pos >= data.len() {
                return Err(PrismError::TruncatedInput("rANS RLE symbol"));
            }
            let sym = data[*pos];
            *pos += 1;
            Ok(vec![sym; orig_len])
        }
        2 => {
            if *pos + 32 > data.len() {
                return Err(PrismError::TruncatedInput("rANS symbol bitmask"));
            }
            let mask = &data[*pos..*pos + 32];
            *pos += 32;

            let mut freqs = [0u16; 256];
            let mut starts = [0u16; 256];
            let mut cum: u32 = 0;

            for s in 0..256 {
                if (mask[s >> 3] & (1u8 << (s & 7))) != 0 {
                    let f = read_varint(data, pos)? + 1;
                    if f > TOT as u64 {
                        return Err(PrismError::CorruptStream("rANS symbol freq > TOT"));
                    }
                    freqs[s] = f as u16;
                    starts[s] = cum as u16;
                    cum += f as u32;
                    if cum > TOT {
                        return Err(PrismError::CorruptStream("rANS cumulative freq > TOT"));
                    }
                }
            }
            if cum != TOT {
                return Err(PrismError::CorruptStream("rANS total freq != TOT"));
            }

            // Build O(1) slot -> symbol lookup table (16 KB, fits in L1 cache)
            let mut slot_to_sym = [0u8; TOT as usize];
            for s in 0..256 {
                let f = freqs[s] as usize;
                if f > 0 {
                    let st = starts[s] as usize;
                    slot_to_sym[st..st + f].fill(s as u8);
                }
            }

            let word_count = read_varint(data, pos)? as usize;
            let bytes_needed = 8usize
                .checked_add(
                    word_count
                        .checked_mul(4)
                        .ok_or(PrismError::CorruptStream("rANS word_count overflow"))?,
                )
                .ok_or(PrismError::CorruptStream("rANS stream size overflow"))?;
            if *pos + bytes_needed > data.len() {
                return Err(PrismError::TruncatedInput("rANS state/words"));
            }

            let mut x = u64::from_le_bytes(data[*pos..*pos + 8].try_into().unwrap());
            *pos += 8;

            let word_bytes = &data[*pos..*pos + word_count * 4];
            *pos += word_count * 4;
            let mut w_idx = 0usize;

            let mut out = Vec::with_capacity(orig_len);
            for _ in 0..orig_len {
                let slot = (x & TOT_MASK) as usize;
                let sym = slot_to_sym[slot];
                out.push(sym);

                let freq = freqs[sym as usize] as u64;
                let start = starts[sym as usize] as u64;
                x = freq * (x >> SCALE_BITS) + (slot as u64) - start;

                if x < RANS_L {
                    if w_idx >= word_count {
                        return Err(PrismError::CorruptStream("rANS ran out of renorm words"));
                    }
                    let off = w_idx * 4;
                    let w = u32::from_le_bytes([
                        word_bytes[off],
                        word_bytes[off + 1],
                        word_bytes[off + 2],
                        word_bytes[off + 3],
                    ]);
                    w_idx += 1;
                    x = (x << 32) | (w as u64);
                }
            }
            if x != RANS_L || w_idx != word_count {
                return Err(PrismError::CorruptStream("rANS final state mismatch"));
            }
            Ok(out)
        }
        _ => Err(PrismError::CorruptStream("invalid rANS mode")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(data: &[u8]) {
        let mut enc = Vec::new();
        rans_encode(data, &mut enc);
        let mut pos = 0;
        let dec = rans_decode(&enc, &mut pos).unwrap();
        assert_eq!(pos, enc.len());
        assert_eq!(dec, data);
    }

    #[test]
    fn test_rans_edge_cases() {
        roundtrip(b"");
        roundtrip(b"A");
        roundtrip(&vec![0x5Au8; 10_000]);
        roundtrip(&(0u8..=255u8).cycle().take(50_000).collect::<Vec<u8>>());

        // Zipfian skewed data
        let mut zipf = Vec::with_capacity(60_000);
        let mut st = 0xDEAD_BEEF_CAFE_BABEu64;
        for _ in 0..60_000 {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            let r = (st & 0xFFFF) as u32;
            let sym = if r < 32768 {
                b' '
            } else if r < 49152 {
                b'e'
            } else if r < 57344 {
                b't'
            } else {
                (st & 0xFF) as u8
            };
            zipf.push(sym);
        }
        let mut enc = Vec::new();
        rans_encode(&zipf, &mut enc);
        assert!(enc.len() < zipf.len() / 2);
        let mut pos = 0;
        assert_eq!(rans_decode(&enc, &mut pos).unwrap(), zipf);

        // Random incompressible data must fallback cleanly without expanding > 10 bytes
        let mut rnd = Vec::with_capacity(16_384);
        for _ in 0..16_384 {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            rnd.push((st >> 24) as u8);
        }
        let mut enc_rnd = Vec::new();
        rans_encode(&rnd, &mut enc_rnd);
        assert!(enc_rnd.len() <= rnd.len() + 6);
        let mut pos2 = 0;
        assert_eq!(rans_decode(&enc_rnd, &mut pos2).unwrap(), rnd);
    }
}

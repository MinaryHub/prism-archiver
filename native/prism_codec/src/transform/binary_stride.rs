//! `BinaryStride`, `Float32Pred`, & Extended `X86Bcj`: Bijective transforms for structured
//! numeric binary arrays (IEEE-754 float32/float64, PCM audio, struct tables) and x86-64 ELF code.
//!
//! - `ByteShuffle(S)` (`S in {2, 4, 8, 16}`): Transposes bytes into `S` byte-significance lanes.
//! - `StrideDelta(S)` (`S in {2, 4, 8, 16}`): Wrapping byte delta at distance `S`, then `S` lanes.
//! - `Float32Pred(C)` (`C in {1, 4}`): IEEE-754 total-order `u32` bijection + 1st/2nd-order
//!   per-channel integer delta + 32-bit ZigZag + 4 byte-significance lanes (100% bit-exact for NaN/-0.0!).
//! - `X86Bcj`: Unconditional bijective conversion of `0xE8` (CALL), `0xE9` (JMP), and `0x0F 0x80..=0x8F` (Jcc).

use crate::checksum::{PrismError, Result};

/// Forward `ByteShuffle(stride)`: splits `input` into `stride` independent lane sub-streams.
pub fn byte_shuffle_forward(input: &[u8], stride: usize) -> Vec<Vec<u8>> {
    debug_assert!(stride >= 2);
    let n = input.len();
    let mut streams: Vec<Vec<u8>> = (0..stride)
        .map(|r| Vec::with_capacity((n + stride - 1 - r) / stride))
        .collect();
    for (i, &b) in input.iter().enumerate() {
        streams[i % stride].push(b);
    }
    streams
}

/// Exact inverse of `ByteShuffle(stride)`.
pub fn byte_shuffle_inverse(streams: &[Vec<u8>], stride: usize) -> Result<Vec<u8>> {
    if streams.len() != stride {
        return Err(PrismError::CorruptStream("byte_shuffle: wrong lane count"));
    }
    let total_len: usize = streams.iter().map(|s| s.len()).sum();
    for (r, lane) in streams.iter().enumerate() {
        let expected = if total_len > r {
            (total_len - 1 - r) / stride + 1
        } else {
            0
        };
        if lane.len() != expected {
            return Err(PrismError::CorruptStream("byte_shuffle: lane length mismatch"));
        }
    }
    let mut out = vec![0u8; total_len];
    for (r, lane) in streams.iter().enumerate() {
        for (j, &b) in lane.iter().enumerate() {
            out[j * stride + r] = b;
        }
    }
    Ok(out)
}

/// Forward `StrideDelta(stride)`: wrapping delta at distance `stride`, then lane transposition.
pub fn stride_delta_forward(input: &[u8], stride: usize) -> Vec<Vec<u8>> {
    debug_assert!(stride >= 2);
    let n = input.len();
    let mut streams: Vec<Vec<u8>> = (0..stride)
        .map(|r| Vec::with_capacity((n + stride - 1 - r) / stride))
        .collect();
    for i in 0..n {
        let d = if i < stride {
            input[i]
        } else {
            input[i].wrapping_sub(input[i - stride])
        };
        streams[i % stride].push(d);
    }
    streams
}

/// Exact inverse of `StrideDelta(stride)`.
pub fn stride_delta_inverse(streams: &[Vec<u8>], stride: usize) -> Result<Vec<u8>> {
    let mut out = byte_shuffle_inverse(streams, stride)?;
    for i in stride..out.len() {
        out[i] = out[i].wrapping_add(out[i - stride]);
    }
    Ok(out)
}

/// Total-order bijection on IEEE-754 `f32` bit patterns (`u32`):
/// Maps negative floats monotonically below positive floats without losing a single bit (incl. NaN / -0.0).
#[inline(always)]
fn encode_f32_ord(u: u32) -> u32 {
    if (u & 0x8000_0000) != 0 {
        !u
    } else {
        u | 0x8000_0000
    }
}

#[inline(always)]
fn decode_f32_ord(v: u32) -> u32 {
    if (v & 0x8000_0000) == 0 {
        !v
    } else {
        v & 0x7FFF_FFFF
    }
}

#[inline(always)]
fn zz_enc32(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

#[inline(always)]
fn zz_dec32(u: u32) -> i32 {
    ((u >> 1) as i32) ^ -((u & 1) as i32)
}

/// Forward `Float32Pred(channels)`: maps 4-byte LE words via total-order bijection,
/// picks best 1st-order vs 2nd-order per-channel wrapping delta + 32-bit ZigZag,
/// and splits into 4 byte-significance lanes `[mode_hdr, lane0, lane1, lane2, lane3_plus_tail]`.
pub fn float32_pred_forward(input: &[u8], channels: usize) -> Vec<Vec<u8>> {
    debug_assert!(channels >= 1);
    let n_words = input.len() / 4;
    let tail = &input[n_words * 4..];

    let mut mapped = Vec::with_capacity(n_words);
    for i in 0..n_words {
        let off = i * 4;
        let u = u32::from_le_bytes([input[off], input[off + 1], input[off + 2], input[off + 3]]);
        mapped.push(encode_f32_ord(u));
    }

    // Compare order 1 vs order 2 by counting total leading-zero bytes (higher = tighter lanes)
    let mut best_order = 1u8;
    let mut best_zeros = 0usize;
    let mut best_zz: Vec<u32> = Vec::new();

    for order in [1u8, 2u8] {
        let mut zz = Vec::with_capacity(n_words);
        let mut zero_bytes = 0usize;
        for i in 0..n_words {
            let pred = if i < channels {
                0u32
            } else if order == 1 || i < 2 * channels {
                mapped[i - channels]
            } else {
                mapped[i - channels]
                    .wrapping_mul(2)
                    .wrapping_sub(mapped[i - 2 * channels])
            };
            let diff = mapped[i].wrapping_sub(pred) as i32;
            let z = zz_enc32(diff);
            // Count zero bytes in upper 3 byte lanes (proxy for compressibility)
            if (z & 0xFF00_0000) == 0 {
                zero_bytes += 1;
            }
            if (z & 0x00FF_0000) == 0 {
                zero_bytes += 1;
            }
            if (z & 0x0000_FF00) == 0 {
                zero_bytes += 1;
            }
            zz.push(z);
        }
        if order == 1 || zero_bytes > best_zeros {
            best_order = order;
            best_zeros = zero_bytes;
            best_zz = zz;
        }
    }

    let mut lane0 = Vec::with_capacity(n_words);
    let mut lane1 = Vec::with_capacity(n_words);
    let mut lane2 = Vec::with_capacity(n_words);
    let mut lane3 = Vec::with_capacity(n_words + tail.len());

    for &z in &best_zz {
        let b = z.to_le_bytes();
        lane0.push(b[0]);
        lane1.push(b[1]);
        lane2.push(b[2]);
        lane3.push(b[3]);
    }
    lane3.extend_from_slice(tail);

    vec![vec![best_order], lane0, lane1, lane2, lane3]
}

/// Exact inverse of `Float32Pred(channels)`.
pub fn float32_pred_inverse(streams: &[Vec<u8>], channels: usize) -> Result<Vec<u8>> {
    if streams.len() != 5 {
        return Err(PrismError::CorruptStream("float32_pred: expected 5 streams"));
    }
    if streams[0].len() != 1 {
        return Err(PrismError::CorruptStream("float32_pred: invalid mode header"));
    }
    let order = streams[0][0];
    if order != 1 && order != 2 {
        return Err(PrismError::CorruptStream("float32_pred: invalid order"));
    }
    let n_words = streams[1].len();
    if streams[2].len() != n_words || streams[3].len() != n_words {
        return Err(PrismError::CorruptStream("float32_pred: lane length mismatch"));
    }
    if streams[4].len() < n_words || streams[4].len() > n_words + 3 {
        return Err(PrismError::CorruptStream("float32_pred: lane3/tail length invalid"));
    }
    let tail = &streams[4][n_words..];

    let mut mapped: Vec<u32> = Vec::with_capacity(n_words);
    let mut out = Vec::with_capacity(n_words * 4 + tail.len());

    for i in 0..n_words {
        let z = u32::from_le_bytes([streams[1][i], streams[2][i], streams[3][i], streams[4][i]]);
        let diff = zz_dec32(z) as u32;
        let pred = if i < channels {
            0u32
        } else if order == 1 || i < 2 * channels {
            mapped[i - channels]
        } else {
            mapped[i - channels]
                .wrapping_mul(2)
                .wrapping_sub(mapped[i - 2 * channels])
        };
        let m = pred.wrapping_add(diff);
        mapped.push(m);
        let raw = decode_f32_ord(m);
        out.extend_from_slice(&raw.to_le_bytes());
    }
    out.extend_from_slice(tail);
    Ok(out)
}

/// Forward Extended `X86Bcj`: unconditional left-to-right relative->absolute conversion of
/// `0xE8` (CALL rel32), `0xE9` (JMP rel32), and `0x0F 0x80..=0x8F` (Jcc rel32).
pub fn x86_bcj_forward(input: &[u8]) -> Vec<Vec<u8>> {
    let mut out = input.to_vec();
    let n = out.len();
    let mut i = 0usize;
    while i < n {
        let b = out[i];
        if (b == 0xE8 || b == 0xE9) && i + 5 <= n {
            let rel = u32::from_le_bytes([out[i + 1], out[i + 2], out[i + 3], out[i + 4]]);
            let abs = rel.wrapping_add(i as u32);
            out[i + 1..i + 5].copy_from_slice(&abs.to_le_bytes());
            i += 5;
        } else if b == 0x0F && i + 6 <= n && (0x80..=0x8F).contains(&out[i + 1]) {
            let rel = u32::from_le_bytes([out[i + 2], out[i + 3], out[i + 4], out[i + 5]]);
            let abs = rel.wrapping_add(i as u32);
            out[i + 2..i + 6].copy_from_slice(&abs.to_le_bytes());
            i += 6;
        } else {
            i += 1;
        }
    }
    vec![out]
}

/// Exact inverse of Extended `X86Bcj`.
pub fn x86_bcj_inverse(streams: &[Vec<u8>]) -> Result<Vec<u8>> {
    if streams.len() != 1 {
        return Err(PrismError::CorruptStream("x86_bcj: expected 1 stream"));
    }
    let mut out = streams[0].clone();
    let n = out.len();
    let mut i = 0usize;
    while i < n {
        let b = out[i];
        if (b == 0xE8 || b == 0xE9) && i + 5 <= n {
            let abs = u32::from_le_bytes([out[i + 1], out[i + 2], out[i + 3], out[i + 4]]);
            let rel = abs.wrapping_sub(i as u32);
            out[i + 1..i + 5].copy_from_slice(&rel.to_le_bytes());
            i += 5;
        } else if b == 0x0F && i + 6 <= n && (0x80..=0x8F).contains(&out[i + 1]) {
            let abs = u32::from_le_bytes([out[i + 2], out[i + 3], out[i + 4], out[i + 5]]);
            let rel = abs.wrapping_sub(i as u32);
            out[i + 2..i + 6].copy_from_slice(&rel.to_le_bytes());
            i += 6;
        } else {
            i += 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_binary_stride_float32_and_bcj_roundtrip() {
        for &len in &[0usize, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 1023, 4096] {
            let data: Vec<u8> = (0..len).map(|i| ((i * 73 + 19) & 0xFF) as u8).collect();
            for &s in &[2usize, 4, 8, 16] {
                let shuf = byte_shuffle_forward(&data, s);
                assert_eq!(byte_shuffle_inverse(&shuf, s).unwrap(), data);

                let sd = stride_delta_forward(&data, s);
                assert_eq!(stride_delta_inverse(&sd, s).unwrap(), data);
            }
            for &ch in &[1usize, 4] {
                let fp = float32_pred_forward(&data, ch);
                assert_eq!(float32_pred_inverse(&fp, ch).unwrap(), data);
            }
            let bcj = x86_bcj_forward(&data);
            assert_eq!(x86_bcj_inverse(&bcj).unwrap(), data);
        }

        // Special IEEE-754 floats: -0.0, +0.0, NaN, -inf, +inf, subnormals, + 3 tail bytes
        let specials: [f32; 8] = [
            -0.0,
            0.0,
            f32::NAN,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::MIN_POSITIVE,
            -123.456,
            123.456,
        ];
        let mut fbuf = Vec::new();
        for &f in &specials {
            fbuf.extend_from_slice(&f.to_le_bytes());
        }
        fbuf.extend_from_slice(&[0xDE, 0xAD, 0xBE]);
        for &ch in &[1usize, 4] {
            let enc = float32_pred_forward(&fbuf, ch);
            assert_eq!(float32_pred_inverse(&enc, ch).unwrap(), fbuf);
        }

        // Dense E8 / E9 / 0F 8x overlapping adversarial sequence
        let adversarial = vec![
            0xE8, 0xE9, 0x0F, 0x84, 0xE8, 0xE9, 0x0F, 0x8F, 0x01, 0x02, 0x03, 0x04, 0x0F, 0x80,
            0xFF, 0xFF, 0xFF, 0xFF, 0xE9, 0x00, 0x00, 0x00, 0x00,
        ];
        let bcj = x86_bcj_forward(&adversarial);
        assert_eq!(x86_bcj_inverse(&bcj).unwrap(), adversarial);
    }
}

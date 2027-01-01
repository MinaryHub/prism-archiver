//! `LZ-rANS` v2: High-speed multi-stream Repeat-Offset LZ77 + Lazy Matching +
//! Close-Range 3-Byte Matching + Log2 Bit-Packed Offsets + Context-Clustered Literals + 64-bit rANS.

use crate::checksum::{read_varint, write_varint, PrismError, Result};
use crate::rans::{rans_decode, rans_encode};

const HASH4_BITS: usize = 16;
const HASH4_SIZE: usize = 1 << HASH4_BITS;
const HASH3_BITS: usize = 15;
const HASH3_SIZE: usize = 1 << HASH3_BITS;
const WINDOW_SIZE: usize = 1 << 18; // 256 KiB sliding window
const WINDOW_MASK: usize = WINDOW_SIZE - 1;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 4096;
const MAX_LEN3_OFF: usize = 2048;

struct BitWriter {
    buf: Vec<u8>,
    acc: u64,
    nbits: u32,
}

impl BitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
            acc: 0,
            nbits: 0,
        }
    }

    #[inline(always)]
    fn write_bits(&mut self, val: u32, count: u32) {
        self.acc |= (val as u64) << self.nbits;
        self.nbits += count;
        while self.nbits >= 8 {
            self.buf.push((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.nbits -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.nbits > 0 {
            self.buf.push((self.acc & 0xFF) as u8);
        }
        self.buf
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    acc: u64,
    nbits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            acc: 0,
            nbits: 0,
        }
    }

    #[inline(always)]
    fn read_bits(&mut self, count: u32) -> Result<u32> {
        while self.nbits < count {
            if self.pos >= self.data.len() {
                return Err(PrismError::TruncatedInput("lz_rans offset extra bits"));
            }
            self.acc |= (self.data[self.pos] as u64) << self.nbits;
            self.pos += 1;
            self.nbits += 8;
        }
        let mask = (1u64 << count) - 1;
        let out = (self.acc & mask) as u32;
        self.acc >>= count;
        self.nbits -= count;
        Ok(out)
    }
}

#[inline(always)]
fn lit_class(prev_byte: u8) -> usize {
    if prev_byte.is_ascii_lowercase() {
        0
    } else if prev_byte.is_ascii_uppercase() || prev_byte.is_ascii_digit() {
        1
    } else if matches!(prev_byte, b' ' | b'\n' | b'\t' | b'\r') {
        2
    } else {
        3
    }
}

#[inline(always)]
fn hash4(data: &[u8], pos: usize) -> usize {
    let v = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
    ((v.wrapping_mul(0x1E35_A7BD)) >> (32 - HASH4_BITS)) as usize
}

#[inline(always)]
fn hash3(data: &[u8], pos: usize) -> usize {
    let v = (data[pos] as u32) | ((data[pos + 1] as u32) << 8) | ((data[pos + 2] as u32) << 16);
    ((v.wrapping_mul(0x2654_4357)) >> (32 - HASH3_BITS)) as usize
}

#[inline(always)]
fn match_len_at(data: &[u8], a: usize, b: usize, max_len: usize) -> usize {
    let mut len = 0usize;
    while len + 8 <= max_len {
        let va = u64::from_le_bytes(data[a + len..a + len + 8].try_into().unwrap());
        let vb = u64::from_le_bytes(data[b + len..b + len + 8].try_into().unwrap());
        if va != vb {
            let diff = va ^ vb;
            return len + (diff.trailing_zeros() as usize >> 3);
        }
        len += 8;
    }
    while len < max_len && data[a + len] == data[b + len] {
        len += 1;
    }
    len
}

#[inline(always)]
fn encode_offset_slot(off: usize, bw: &mut BitWriter) -> u8 {
    let v = (off - 1) as u32;
    if v < 4 {
        (v as u8) + 1 // 1..=4 (0 reserved for rep[3])
    } else {
        let msb = 31 - v.leading_zeros();
        let ebits = msb - 1;
        let sub = (v >> ebits) & 1;
        let slot = (4 + ((ebits - 1) << 1) + sub) as u8;
        let extra = v & ((1u32 << ebits) - 1);
        bw.write_bits(extra, ebits);
        slot + 1
    }
}

#[inline(always)]
fn decode_offset_slot(hi: u8, br: &mut BitReader<'_>) -> Result<usize> {
    let slot = (hi - 1) as u32;
    if slot < 4 {
        Ok((slot as usize) + 1)
    } else {
        let s = slot - 4;
        let ebits = (s >> 1) + 1;
        if ebits > 24 {
            return Err(PrismError::CorruptStream("lz_rans: offset slot overflow"));
        }
        let sub = s & 1;
        let base = (2 + sub) << ebits;
        let extra = br.read_bits(ebits)?;
        Ok((base + extra) as usize + 1)
    }
}

struct LzMatch {
    len: usize,
    off: usize,
    rep_slot: Option<usize>,
}

/// Finds the best match at `pos`, checking repeat offsets (3+ bytes), close 3-byte hash, and 4-byte hash chain.
fn find_best_match(
    data: &[u8],
    pos: usize,
    head4: &[i32],
    prev4: &[i32],
    head3: &[i32],
    rep: &[usize; 4],
    max_chain: usize,
) -> Option<LzMatch> {
    let remaining = data.len() - pos;
    if remaining < MIN_MATCH {
        return None;
    }
    let max_len = remaining.min(MAX_MATCH);

    let mut best_len = MIN_MATCH - 1; // 2
    let mut best_off = 0usize;
    let mut best_rep: Option<usize> = None;

    // 1. Check repeat offsets (3+ bytes; super cheap to encode!)
    for (slot, &r_off) in rep.iter().enumerate() {
        if r_off > 0 && r_off <= pos {
            let cand = pos - r_off;
            if data[cand] == data[pos]
                && data[cand + 1] == data[pos + 1]
                && data[cand + 2] == data[pos + 2]
            {
                let l = match_len_at(data, cand, pos, max_len);
                if l > best_len {
                    best_len = l;
                    best_off = r_off;
                    best_rep = Some(slot);
                    if best_len >= 128 || best_len >= max_len {
                        return Some(LzMatch {
                            len: best_len,
                            off: best_off,
                            rep_slot: best_rep,
                        });
                    }
                }
            }
        }
    }

    // 2. Check close-range 3-byte match (off <= MAX_LEN3_OFF) if we don't already have >= 4 bytes
    if best_len < 4 {
        let c3 = head3[hash3(data, pos)];
        if c3 >= 0 {
            let c = c3 as usize;
            if c < pos && pos - c <= MAX_LEN3_OFF {
                if data[c] == data[pos] && data[c + 1] == data[pos + 1] && data[c + 2] == data[pos + 2] {
                    let l = match_len_at(data, c, pos, max_len);
                    if l > best_len && (best_rep.is_none() || l >= best_len + 2) {
                        best_len = l;
                        best_off = pos - c;
                        best_rep = None;
                    }
                }
            }
        }
    }

    // 3. 4-byte hash chain search
    if remaining >= 4 && best_len < max_len {
        let min_pos = pos.saturating_sub(WINDOW_SIZE - 1);
        let h = hash4(data, pos);
        let mut cur = head4[h];
        let mut steps = 0usize;
        while cur >= 0 && (cur as usize) >= min_pos && steps < max_chain {
            if best_len >= max_len {
                break;
            }
            let c = cur as usize;
            if c < pos {
                let off = pos - c;
                if data[c + best_len] == data[pos + best_len] && data[c] == data[pos] {
                    let l = match_len_at(data, c, pos, max_len);
                    let better = if l < 4 {
                        false
                    } else if best_rep.is_some() {
                        l >= best_len + 2
                    } else {
                        l > best_len || (l == best_len && off < best_off)
                    };
                    if better {
                        best_len = l;
                        best_off = off;
                        best_rep = None;
                        if best_len >= 192 {
                            break;
                        }
                    }
                }
            }
            cur = prev4[c & WINDOW_MASK];
            steps += 1;
        }
    }

    if best_len >= MIN_MATCH {
        if best_rep.is_none() {
            for (slot, &r_off) in rep.iter().enumerate() {
                if r_off == best_off {
                    best_rep = Some(slot);
                    break;
                }
            }
        }
        Some(LzMatch {
            len: best_len,
            off: best_off,
            rep_slot: best_rep,
        })
    } else {
        None
    }
}

#[inline(always)]
fn insert_hashes(
    data: &[u8],
    pos: usize,
    head4: &mut [i32],
    prev4: &mut [i32],
    head3: &mut [i32],
) {
    if pos + 3 <= data.len() {
        head3[hash3(data, pos)] = pos as i32;
    }
    if pos + 4 <= data.len() {
        let h = hash4(data, pos);
        prev4[pos & WINDOW_MASK] = head4[h];
        head4[h] = pos as i32;
    }
}

#[inline(always)]
fn update_rep(rep: &mut [usize; 4], off: usize, rep_slot: Option<usize>) {
    match rep_slot {
        Some(0) => {}
        Some(1) => rep.swap(0, 1),
        Some(2) => {
            let v = rep[2];
            rep[2] = rep[1];
            rep[1] = rep[0];
            rep[0] = v;
        }
        Some(3) => {
            let v = rep[3];
            rep[3] = rep[2];
            rep[2] = rep[1];
            rep[1] = rep[0];
            rep[0] = v;
        }
        _ => {
            rep[3] = rep[2];
            rep[2] = rep[1];
            rep[1] = rep[0];
            rep[0] = off;
        }
    }
}

/// Encodes a single byte stream using `LZ-rANS` v2.
fn encode_stream_lz(data: &[u8], max_chain: usize) -> Vec<u8> {
    let n = data.len();
    let mut head4 = vec![-1i32; HASH4_SIZE];
    let mut prev4 = vec![-1i32; WINDOW_SIZE];
    let mut head3 = vec![-1i32; HASH3_SIZE];

    let mut tokens: Vec<u8> = Vec::with_capacity(n / 6 + 16);
    let mut literals: Vec<u8> = Vec::with_capacity(n / 2 + 16);
    let mut lit_classes: [Vec<u8>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut lit_extra: Vec<u8> = Vec::new();
    let mut len_extra: Vec<u8> = Vec::new();
    let mut off_slots: Vec<u8> = Vec::with_capacity(n / 8 + 16);
    let mut off_bits = BitWriter::with_capacity(n / 8 + 16);

    let mut rep = [1usize, 4, 8, 16];
    let mut pos = 0usize;
    let mut lit_start = 0usize;
    let mut after_match = false;
    let mut last_off = 0usize;

    let push_lits = |start: usize,
                     end: usize,
                     after_m: bool,
                     l_off: usize,
                     lits: &mut Vec<u8>,
                     lcls: &mut [Vec<u8>; 4]| {
        for idx in start..end {
            let prev_b = if idx > 0 { data[idx - 1] } else { 0 };
            let c = lit_class(prev_b);
            let coded = if idx == start && after_m && idx >= l_off {
                data[idx] ^ data[idx - l_off]
            } else {
                data[idx]
            };
            lits.push(coded);
            lcls[c].push(coded);
        }
    };

    while pos < n {
        let mut best = find_best_match(data, pos, &head4, &prev4, &head3, &rep, max_chain);
        insert_hashes(data, pos, &mut head4, &mut prev4, &mut head3);

        // 1-step lazy match
        if let Some(ref m) = best {
            if m.len < 64 && pos + 1 + MIN_MATCH <= n {
                if let Some(next_m) = find_best_match(
                    data,
                    pos + 1,
                    &head4,
                    &prev4,
                    &head3,
                    &rep,
                    max_chain / 2 + 4,
                ) {
                    let threshold = if m.rep_slot.is_some() && next_m.rep_slot.is_none() {
                        m.len + 2
                    } else {
                        m.len + 1
                    };
                    if next_m.len >= threshold {
                        best = None;
                    }
                }
            }
        }

        if let Some(m) = best {
            let lit_len = pos - lit_start;
            if lit_len > 0 {
                push_lits(lit_start, pos, after_match, last_off, &mut literals, &mut lit_classes);
            }

            let lit_code: u8 = if lit_len < 7 {
                lit_len as u8
            } else {
                write_varint((lit_len - 7) as u64, &mut lit_extra);
                7
            };

            let len_code: u8 = if m.len <= 8 {
                (m.len - 2) as u8 // 3..=8 -> 1..=6
            } else {
                write_varint((m.len - 9) as u64, &mut len_extra);
                7
            };

            let rep_code: u8 = match m.rep_slot {
                Some(0) => 0,
                Some(1) => 1,
                Some(2) => 2,
                Some(3) => {
                    off_slots.push(0);
                    3
                }
                _ => {
                    let slot = encode_offset_slot(m.off, &mut off_bits);
                    off_slots.push(slot);
                    3
                }
            };

            tokens.push((lit_code << 5) | (len_code << 2) | rep_code);
            update_rep(&mut rep, m.off, m.rep_slot);
            after_match = true;
            last_off = m.off;

            let advance = m.len;
            let ins_limit = advance.min(28);
            for k in 1..ins_limit {
                insert_hashes(data, pos + k, &mut head4, &mut prev4, &mut head3);
            }
            pos += advance;
            lit_start = pos;
        } else {
            pos += 1;
        }
    }

    // Trailing literals
    let tail_len = n - lit_start;
    if tail_len > 0 {
        push_lits(lit_start, n, after_match, last_off, &mut literals, &mut lit_classes);
        let lit_code: u8 = if tail_len < 7 {
            tail_len as u8
        } else {
            write_varint((tail_len - 7) as u64, &mut lit_extra);
            7
        };
        tokens.push(lit_code << 5);
    }

    let extra_bits_bytes = off_bits.finish();

    // Choose between single literal rANS stream (mode 0) vs 4-class clustered literal rANS streams (mode 1)
    let mut single_lit_buf = Vec::new();
    rans_encode(&literals, &mut single_lit_buf);

    let mut use_clustered = false;
    let mut clustered_lit_buf = Vec::new();
    if literals.len() >= 512 {
        for c in 0..4 {
            rans_encode(&lit_classes[c], &mut clustered_lit_buf);
        }
        if clustered_lit_buf.len() < single_lit_buf.len() {
            use_clustered = true;
        }
    }

    let mut out = Vec::with_capacity(n / 2 + 64);
    write_varint(n as u64, &mut out);
    rans_encode(&tokens, &mut out);
    if use_clustered {
        out.push(1);
        out.extend_from_slice(&clustered_lit_buf);
    } else {
        out.push(0);
        out.extend_from_slice(&single_lit_buf);
    }
    rans_encode(&lit_extra, &mut out);
    rans_encode(&len_extra, &mut out);
    rans_encode(&off_slots, &mut out);
    write_varint(extra_bits_bytes.len() as u64, &mut out);
    out.extend_from_slice(&extra_bits_bytes);
    out
}

/// Decodes a single `LZ-rANS` v2 stream back to exact original bytes.
fn decode_stream_lz(data: &[u8], pos: &mut usize) -> Result<Vec<u8>> {
    let orig_len = read_varint(data, pos)? as usize;
    let tokens = rans_decode(data, pos)?;

    if *pos >= data.len() {
        return Err(PrismError::TruncatedInput("lz_rans lit_mode"));
    }
    let lit_mode = data[*pos];
    *pos += 1;

    let (single_lits, class_lits) = match lit_mode {
        0 => (rans_decode(data, pos)?, [Vec::new(), Vec::new(), Vec::new(), Vec::new()]),
        1 => {
            let c0 = rans_decode(data, pos)?;
            let c1 = rans_decode(data, pos)?;
            let c2 = rans_decode(data, pos)?;
            let c3 = rans_decode(data, pos)?;
            (Vec::new(), [c0, c1, c2, c3])
        }
        _ => return Err(PrismError::CorruptStream("lz_rans: invalid lit_mode")),
    };

    let lit_extra = rans_decode(data, pos)?;
    let len_extra = rans_decode(data, pos)?;
    let off_slots = rans_decode(data, pos)?;

    let extra_bits_len = read_varint(data, pos)? as usize;
    if *pos + extra_bits_len > data.len() {
        return Err(PrismError::TruncatedInput("lz_rans extra_bits"));
    }
    let extra_bits_slice = &data[*pos..*pos + extra_bits_len];
    *pos += extra_bits_len;
    let mut br = BitReader::new(extra_bits_slice);

    let mut out = Vec::with_capacity(orig_len);
    let mut rep = [1usize, 4, 8, 16];
    let mut lit_i = 0usize;
    let mut cls_i = [0usize; 4];
    let mut lit_ex_i = 0usize;
    let mut len_ex_i = 0usize;
    let mut off_i = 0usize;
    let mut after_match = false;
    let mut last_off = 0usize;

    for &tok in &tokens {
        let lit_code = (tok >> 5) & 7;
        let len_code = (tok >> 2) & 7;
        let rep_code = tok & 3;

        let lit_len = if lit_code < 7 {
            lit_code as usize
        } else {
            7 + read_varint(&lit_extra, &mut lit_ex_i)? as usize
        };

        if lit_len > 0 {
            for k in 0..lit_len {
                let coded = if lit_mode == 0 {
                    if lit_i >= single_lits.len() {
                        return Err(PrismError::CorruptStream("lz_rans: literal underflow"));
                    }
                    let b = single_lits[lit_i];
                    lit_i += 1;
                    b
                } else {
                    let prev_b = if out.is_empty() { 0 } else { out[out.len() - 1] };
                    let c = lit_class(prev_b);
                    if cls_i[c] >= class_lits[c].len() {
                        return Err(PrismError::CorruptStream("lz_rans: clustered literal underflow"));
                    }
                    let b = class_lits[c][cls_i[c]];
                    cls_i[c] += 1;
                    b
                };

                let plain = if k == 0 && after_match && out.len() >= last_off {
                    coded ^ out[out.len() - last_off]
                } else {
                    coded
                };
                out.push(plain);
            }
        }

        if len_code == 0 {
            break;
        }

        let m_len = if len_code < 7 {
            (len_code as usize) + 2 // 1..=6 -> 3..=8
        } else {
            9 + read_varint(&len_extra, &mut len_ex_i)? as usize
        };

        let (off, rep_slot) = match rep_code {
            0 => (rep[0], Some(0)),
            1 => (rep[1], Some(1)),
            2 => (rep[2], Some(2)),
            3 => {
                if off_i >= off_slots.len() {
                    return Err(PrismError::CorruptStream("lz_rans: off_slots underflow"));
                }
                let hi = off_slots[off_i];
                off_i += 1;
                if hi == 0 {
                    (rep[3], Some(3))
                } else {
                    (decode_offset_slot(hi, &mut br)?, None)
                }
            }
            _ => unreachable!(),
        };

        if off == 0 || off > out.len() {
            return Err(PrismError::CorruptStream("lz_rans: invalid match offset"));
        }
        if out.len() + m_len > orig_len {
            return Err(PrismError::CorruptStream("lz_rans: match exceeds orig_len"));
        }

        let start = out.len() - off;
        for k in 0..m_len {
            let b = out[start + k];
            out.push(b);
        }

        update_rep(&mut rep, off, rep_slot);
        after_match = true;
        last_off = off;
    }

    if out.len() != orig_len {
        return Err(PrismError::CorruptStream("lz_rans: decoded length mismatch"));
    }
    Ok(out)
}

/// Compresses multiple homogeneous sub-streams with `LZ-rANS` v2.
pub fn compress_streams(streams: &[Vec<u8>], max_chain: usize) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(streams.len() as u64, &mut out);

    for s in streams {
        let mut direct = Vec::with_capacity(s.len() + 16);
        rans_encode(s, &mut direct);

        if s.len() >= 64 {
            let lz = encode_stream_lz(s, max_chain);
            if lz.len() < direct.len() {
                out.push(1);
                out.extend_from_slice(&lz);
                continue;
            }
        }
        out.push(0);
        out.extend_from_slice(&direct);
    }

    out
}

/// Decompresses multiple sub-streams encoded by `compress_streams`.
pub fn decompress_streams(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut pos = 0usize;
    let count = read_varint(data, &mut pos)? as usize;
    let mut streams = Vec::with_capacity(count);

    for _ in 0..count {
        if pos >= data.len() {
            return Err(PrismError::TruncatedInput("lz_rans stream mode"));
        }
        let mode = data[pos];
        pos += 1;
        match mode {
            0 => streams.push(rans_decode(data, &mut pos)?),
            1 => streams.push(decode_stream_lz(data, &mut pos)?),
            _ => return Err(PrismError::CorruptStream("lz_rans: invalid stream mode")),
        }
    }

    if pos != data.len() {
        return Err(PrismError::CorruptStream("lz_rans: trailing bytes"));
    }
    Ok(streams)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lz_rans_v2_offsets_3byte_and_clustered_lits() {
        // Test exact log2 offset slot round-trip across full 256 KiB window
        let mut bw = BitWriter::with_capacity(1024);
        let mut slots = Vec::new();
        let test_offs: Vec<usize> = (1..=64)
            .chain([100, 200, 201, 511, 512, 1024, 4095, 4096, 65535, 65536, 131072, 262143])
            .collect();
        for &o in &test_offs {
            slots.push(encode_offset_slot(o, &mut bw));
        }
        let bits = bw.finish();
        let mut br = BitReader::new(&bits);
        for (&expected_off, &slot) in test_offs.iter().zip(slots.iter()) {
            assert_eq!(decode_offset_slot(slot, &mut br).unwrap(), expected_off);
        }

        // Full multi-stream round-trip with clustered literals + 3-byte close matches
        let s0 = b"fn compress_v2(data: &[u8]) -> Vec<u8> { let mut out = Vec::new(); /* abc def ghi abc def */ out }\n"
            .repeat(80);
        let s1 = vec![0xAAu8; 4096];
        let s2 = b"short".to_vec();
        let s3 = Vec::new();
        let streams = vec![s0, s1, s2, s3];

        let enc = compress_streams(&streams, 32);
        let dec = decompress_streams(&enc).unwrap();
        assert_eq!(dec, streams);
    }
}

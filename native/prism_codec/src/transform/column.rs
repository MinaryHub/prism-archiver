//! Shared 100% bijective column encoder/decoder used by `SkeletonColumnar` and `RecordColumnar`.
//!
//! Supported column encodings (v0.2.0):
//! - `0`:  `ColRawLengths` — varint lengths followed by concatenated cell bytes
//! - `1`:  `ColIntDelta1` — canonical `i64` first-order delta + ZigZag + varint (round-trip verified)
//! - `2`:  `ColIntDelta2` — canonical `i64` second-order delta + ZigZag + varint (round-trip verified)
//! - `3`:  `ColDecDelta1` — fixed-decimal scaled `i64` (`scale 1..=8`) 1st-order delta
//! - `4`:  `ColDecDelta2` — fixed-decimal scaled `i64` (`scale 1..=8`) 2nd-order delta
//! - `5`:  `ColCategoricalDict` — low-cardinality dictionary + 1-byte indices
//! - `6`:  `ColFrontCodedLCP` — Longest Common Prefix (`0..=255`) delta coding
//! - `7`:  `ColRawFixedLen` — fixed cell byte width `L` + concatenated bytes
//! - `8`:  `ColIntKeyDelta` — relational per-group-key `i64` delta (`order 1 or 2`)
//! - `9`:  `ColDecKeyDelta` — relational per-group-key fixed-decimal delta (`order 1 or 2`)
//! - `10`: `ColIntPeriodDelta` — periodic stride-`p` `i64` delta (`p in {2..16}`)
//! - `11`: `ColDecPeriodDelta` — periodic stride-`p` fixed-decimal delta (`p in {2..16}`)
//! - `12`: `ColFrontBack` — simultaneous Longest Common Prefix + Suffix coding
//! - `13`: `ColSubSplit` — recursive 1-level sub-delimiter split (e.g. IPv4, timestamps, URLs)

use std::collections::HashMap;
use std::io::Write;

use crate::checksum::{read_varint, write_varint, zigzag_decode, zigzag_encode, PrismError, Result};

const COL_RAW_LENGTHS: u8 = 0;
const COL_INT_DELTA1: u8 = 1;
const COL_INT_DELTA2: u8 = 2;
const COL_DEC_DELTA1: u8 = 3;
const COL_DEC_DELTA2: u8 = 4;
const COL_CATEGORICAL: u8 = 5;
const COL_FRONT_CODED: u8 = 6;
const COL_RAW_FIXED: u8 = 7;
const COL_INT_KEY_DELTA: u8 = 8;
const COL_DEC_KEY_DELTA: u8 = 9;
const COL_INT_PERIOD_DELTA: u8 = 10;
const COL_DEC_PERIOD_DELTA: u8 = 11;
const COL_FRONT_BACK: u8 = 12;
const COL_SUB_SPLIT: u8 = 13;

const POW10: [i64; 9] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
];

const CANDIDATE_PERIODS: [usize; 9] = [2, 3, 4, 5, 6, 8, 10, 12, 16];
const SUB_DELIMS: [u8; 5] = [b'.', b' ', b':', b'/', b'-'];

/// Extracts deterministic group keys (`0..U`) when `cells` has `>= 16` rows and `2 <= U <= 64`
/// distinct values, in exact order of first appearance.
pub fn extract_group_keys<T: AsRef<[u8]>>(cells: &[T]) -> Option<Vec<u8>> {
    if cells.len() < 16 {
        return None;
    }
    let mut map: HashMap<&[u8], u8> = HashMap::new();
    let mut keys = Vec::with_capacity(cells.len());
    for c in cells {
        let slice = c.as_ref();
        if let Some(&id) = map.get(slice) {
            keys.push(id);
        } else {
            let next_id = map.len();
            if next_id >= 64 {
                return None;
            }
            map.insert(slice, next_id as u8);
            keys.push(next_id as u8);
        }
    }
    if map.len() < 2 {
        return None;
    }
    Some(keys)
}

/// Picks the best relational grouping column from `cols` (preferring moderate cardinality `3..=32`).
pub fn select_group_key_column(cols: &[Vec<&[u8]>]) -> Option<(usize, Vec<u8>)> {
    if cols.len() < 2 {
        return None;
    }
    let mut fallback: Option<(usize, Vec<u8>)> = None;
    for (c_idx, col) in cols.iter().enumerate() {
        if let Some(keys) = extract_group_keys(col) {
            let card = keys.iter().copied().max().unwrap_or(0) as usize + 1;
            if (3..=32).contains(&card) {
                return Some((c_idx, keys));
            }
            if fallback.is_none() {
                fallback = Some((c_idx, keys));
            }
        }
    }
    fallback
}

/// Formats a canonical `i64` to ASCII bytes into `buf` (clearing it first).
#[inline]
fn format_i64(val: i64, buf: &mut Vec<u8>) {
    buf.clear();
    let _ = write!(buf, "{}", val);
}

/// Formats a fixed-decimal scaled `i64` with `scale` fractional digits (`1..=8`) into `buf`.
#[inline]
fn format_fixed_dec(val: i64, scale: usize, buf: &mut Vec<u8>) {
    buf.clear();
    let div = POW10[scale] as u64;
    let abs = val.unsigned_abs();
    let int_part = abs / div;
    let frac_part = abs % div;
    if val < 0 {
        buf.push(b'-');
    }
    let _ = write!(buf, "{}.{:0width$}", int_part, frac_part, width = scale);
}

/// Tries to parse all cells as canonical `i64` with explicit exact byte round-trip verification.
fn try_parse_canonical_i64(cells: &[&[u8]]) -> Option<Vec<i64>> {
    if cells.len() < 4 {
        return None;
    }
    let mut vals = Vec::with_capacity(cells.len());
    let mut scratch = Vec::with_capacity(32);
    for &cell in cells {
        if cell.is_empty() || cell.len() > 20 {
            return None;
        }
        let s = std::str::from_utf8(cell).ok()?;
        let v: i64 = s.parse().ok()?;
        format_i64(v, &mut scratch);
        if scratch.as_slice() != cell {
            return None;
        }
        vals.push(v);
    }
    Some(vals)
}

/// Tries to parse all cells as fixed-decimal numbers with identical fractional precision `1..=8`,
/// verifying exact byte-for-byte round-trip formatting on every single cell.
fn try_parse_fixed_decimal(cells: &[&[u8]]) -> Option<(u8, Vec<i64>)> {
    if cells.len() < 4 {
        return None;
    }
    let first = cells[0];
    let dot_pos = first.iter().position(|&b| b == b'.')?;
    let scale = first.len().checked_sub(dot_pos + 1)?;
    if scale == 0 || scale > 8 {
        return None;
    }
    let mult = POW10[scale] as i128;

    let mut vals = Vec::with_capacity(cells.len());
    let mut scratch = Vec::with_capacity(32);

    for &cell in cells {
        if cell.len() <= scale + 1 || cell.len() > 24 {
            return None;
        }
        let dp = cell.len() - scale - 1;
        if cell[dp] != b'.' {
            return None;
        }
        let neg = cell[0] == b'-';
        let int_slice = if neg { &cell[1..dp] } else { &cell[..dp] };
        let frac_slice = &cell[dp + 1..];
        if int_slice.is_empty() || frac_slice.len() != scale {
            return None;
        }
        let mut int_v: i128 = 0;
        for &b in int_slice {
            if !b.is_ascii_digit() {
                return None;
            }
            int_v = int_v * 10 + (b - b'0') as i128;
            if int_v > 9_000_000_000_000_000_000i128 {
                return None;
            }
        }
        let mut frac_v: i128 = 0;
        for &b in frac_slice {
            if !b.is_ascii_digit() {
                return None;
            }
            frac_v = frac_v * 10 + (b - b'0') as i128;
        }
        let combined = int_v.checked_mul(mult)?.checked_add(frac_v)?;
        let signed = if neg { -combined } else { combined };
        let v = i64::try_from(signed).ok()?;

        // Explicit bit-exact round-trip verification (rejects "-0.00", "00.12", etc.)
        format_fixed_dec(v, scale, &mut scratch);
        if scratch.as_slice() != cell {
            return None;
        }
        vals.push(v);
    }
    Some((scale as u8, vals))
}

fn encode_delta_values(
    vals: &[i64],
    tag_d1: u8,
    tag_d2: u8,
    tag_key: u8,
    tag_period: u8,
    scale_opt: Option<u8>,
    group_keys: Option<&[u8]>,
) -> Vec<u8> {
    // 1. Standard 1st-order delta
    let mut best = Vec::with_capacity(vals.len() * 2 + 4);
    best.push(tag_d1);
    if let Some(sc) = scale_opt {
        best.push(sc);
    }
    let mut prev = 0i64;
    for &v in vals {
        write_varint(zigzag_encode(v.wrapping_sub(prev)), &mut best);
        prev = v;
    }

    // 2. Standard 2nd-order delta
    let mut d2_buf = Vec::with_capacity(vals.len() * 2 + 4);
    d2_buf.push(tag_d2);
    if let Some(sc) = scale_opt {
        d2_buf.push(sc);
    }
    let mut prev1 = 0i64;
    let mut prev_d1 = 0i64;
    for (idx, &v) in vals.iter().enumerate() {
        let d1 = v.wrapping_sub(prev1);
        let d2 = if idx == 0 { d1 } else { d1.wrapping_sub(prev_d1) };
        write_varint(zigzag_encode(d2), &mut d2_buf);
        prev1 = v;
        prev_d1 = d1;
    }
    if d2_buf.len() < best.len() {
        best = d2_buf;
    }

    // 3. Relational Per-Group-Key Delta (1st and 2nd order)
    if let Some(gkeys) = group_keys {
        if gkeys.len() == vals.len() {
            for order in [1u8, 2u8] {
                let mut kbuf = Vec::with_capacity(vals.len() * 2 + 6);
                kbuf.push(tag_key);
                if let Some(sc) = scale_opt {
                    kbuf.push(sc);
                }
                kbuf.push(order);
                let mut last_val = [0i64; 64];
                let mut last_d1 = [0i64; 64];
                let mut counts = [0u8; 64];
                let mut prev_global = 0i64;

                for (&v, &gk) in vals.iter().zip(gkeys.iter()) {
                    let g = (gk as usize) & 63;
                    let cnt = counts[g];
                    let out_d = if cnt == 0 {
                        counts[g] = 1;
                        last_d1[g] = 0;
                        v.wrapping_sub(prev_global)
                    } else if order == 1 || cnt == 1 {
                        let d1 = v.wrapping_sub(last_val[g]);
                        last_d1[g] = d1;
                        if cnt == 1 {
                            counts[g] = 2;
                        }
                        d1
                    } else {
                        let d1 = v.wrapping_sub(last_val[g]);
                        let d2 = d1.wrapping_sub(last_d1[g]);
                        last_d1[g] = d1;
                        d2
                    };
                    last_val[g] = v;
                    prev_global = v;
                    write_varint(zigzag_encode(out_d), &mut kbuf);
                }
                if kbuf.len() < best.len() {
                    best = kbuf;
                }
            }
        }
    }

    // 4. Periodic Stride-p Delta (for interleaved multi-channel tables without an explicit key col)
    for &p in &CANDIDATE_PERIODS {
        if vals.len() < p * 3 {
            continue;
        }
        let mut pbuf = Vec::with_capacity(vals.len() * 2 + 6);
        pbuf.push(tag_period);
        if let Some(sc) = scale_opt {
            pbuf.push(sc);
        }
        pbuf.push(p as u8);
        for (idx, &v) in vals.iter().enumerate() {
            let base = if idx == 0 {
                0i64
            } else if idx < p {
                vals[idx - 1]
            } else {
                vals[idx - p]
            };
            write_varint(zigzag_encode(v.wrapping_sub(base)), &mut pbuf);
        }
        if pbuf.len() < best.len() {
            best = pbuf;
        }
    }

    best
}

fn encode_raw(cells: &[&[u8]]) -> Vec<u8> {
    if cells.is_empty() {
        return vec![COL_RAW_LENGTHS];
    }
    let first_len = cells[0].len();
    let all_same_len = cells.iter().all(|c| c.len() == first_len);
    if all_same_len {
        let mut out = Vec::with_capacity(1 + 4 + first_len * cells.len());
        out.push(COL_RAW_FIXED);
        write_varint(first_len as u64, &mut out);
        for &c in cells {
            out.extend_from_slice(c);
        }
        return out;
    }

    let total_bytes: usize = cells.iter().map(|c| c.len()).sum();
    let mut out = Vec::with_capacity(1 + cells.len() * 2 + total_bytes);
    out.push(COL_RAW_LENGTHS);
    for &c in cells {
        write_varint(c.len() as u64, &mut out);
    }
    for &c in cells {
        out.extend_from_slice(c);
    }
    out
}

/// Encodes a homogeneous column of byte slices using the most compact bijective representation.
pub fn encode_column(cells: &[&[u8]], group_keys: Option<&[u8]>) -> Vec<u8> {
    encode_column_inner(cells, group_keys, 0)
}

fn encode_column_inner(cells: &[&[u8]], group_keys: Option<&[u8]>, depth: u8) -> Vec<u8> {
    let mut best = encode_raw(cells);
    if cells.len() < 4 {
        return best;
    }

    let mut is_pure_numeric = false;

    // 1. Try canonical integer delta (1st, 2nd, key-grouped, periodic)
    if let Some(vals) = try_parse_canonical_i64(cells) {
        is_pure_numeric = true;
        let cand = encode_delta_values(
            &vals,
            COL_INT_DELTA1,
            COL_INT_DELTA2,
            COL_INT_KEY_DELTA,
            COL_INT_PERIOD_DELTA,
            None,
            group_keys,
        );
        if cand.len() < best.len() {
            best = cand;
        }
    } else if let Some((scale, vals)) = try_parse_fixed_decimal(cells) {
        // 2. Try fixed-decimal scaled integer delta (1st, 2nd, key-grouped, periodic)
        is_pure_numeric = true;
        let cand = encode_delta_values(
            &vals,
            COL_DEC_DELTA1,
            COL_DEC_DELTA2,
            COL_DEC_KEY_DELTA,
            COL_DEC_PERIOD_DELTA,
            Some(scale),
            group_keys,
        );
        if cand.len() < best.len() {
            best = cand;
        }
    }

    // 3. Try categorical dictionary (when rows >= 16 and unique values <= 64)
    if cells.len() >= 16 {
        let mut dict: Vec<&[u8]> = Vec::new();
        let mut map: HashMap<&[u8], u8> = HashMap::new();
        let mut ok = true;
        for &c in cells {
            if !map.contains_key(c) {
                if dict.len() >= 64 {
                    ok = false;
                    break;
                }
                let idx = dict.len() as u8;
                dict.push(c);
                map.insert(c, idx);
            }
        }
        if ok && !dict.is_empty() {
            let dict_bytes: usize = dict.iter().map(|c| c.len() + 2).sum();
            let est_len = 2 + dict_bytes + cells.len();
            if est_len < best.len() {
                let mut cand = Vec::with_capacity(est_len);
                cand.push(COL_CATEGORICAL);
                cand.push(dict.len() as u8);
                for &d in &dict {
                    write_varint(d.len() as u64, &mut cand);
                }
                for &d in &dict {
                    cand.extend_from_slice(d);
                }
                for &c in cells {
                    cand.push(map[c]);
                }
                if cand.len() < best.len() {
                    best = cand;
                }
            }
        }
    }

    // 4. Try Front-Coded LCP and Simultaneous Front-Back (LCP + LCS)
    if cells.len() >= 8 {
        let mut total_lcp: usize = 0;
        let mut prev: &[u8] = &[];
        let mut lcps = Vec::with_capacity(cells.len());
        let mut suf_lens = Vec::with_capacity(cells.len());
        let mut total_suf_bytes: usize = 0;

        for &c in cells {
            let max_cmp = prev.len().min(c.len()).min(255);
            let mut lcp = 0usize;
            while lcp < max_cmp && prev[lcp] == c[lcp] {
                lcp += 1;
            }
            lcps.push(lcp as u8);
            let suf_len = c.len() - lcp;
            suf_lens.push(suf_len);
            total_lcp += lcp;
            total_suf_bytes += suf_len;
            prev = c;
        }

        if total_lcp >= cells.len() * 3 {
            let mut cand = Vec::with_capacity(1 + cells.len() * 2 + total_suf_bytes);
            cand.push(COL_FRONT_CODED);
            cand.extend_from_slice(&lcps);
            for &sl in &suf_lens {
                write_varint(sl as u64, &mut cand);
            }
            for (&c, &lcp) in cells.iter().zip(lcps.iter()) {
                cand.extend_from_slice(&c[lcp as usize..]);
            }
            if cand.len() < best.len() {
                best = cand;
            }
        }

        // Front-Back (LCP + LCS) — great for bracketed timestamps `[31/Dec/2026:12:00:01 +0900]`, quoted HTTP requests, etc.
        let mut total_saved: usize = 0;
        let mut prev_fb: &[u8] = &[];
        let mut fb_lcps = Vec::with_capacity(cells.len());
        let mut fb_lcss = Vec::with_capacity(cells.len());
        let mut mid_lens = Vec::with_capacity(cells.len());
        let mut total_mid_bytes: usize = 0;

        for &c in cells {
            let max_p = prev_fb.len().min(c.len()).min(255);
            let mut lcp = 0usize;
            while lcp < max_p && prev_fb[lcp] == c[lcp] {
                lcp += 1;
            }
            let max_s = (prev_fb.len() - lcp).min(c.len() - lcp).min(255);
            let mut lcs = 0usize;
            while lcs < max_s
                && prev_fb[prev_fb.len() - 1 - lcs] == c[c.len() - 1 - lcs]
            {
                lcs += 1;
            }
            fb_lcps.push(lcp as u8);
            fb_lcss.push(lcs as u8);
            let ml = c.len() - lcp - lcs;
            mid_lens.push(ml);
            total_saved += lcp + lcs;
            total_mid_bytes += ml;
            prev_fb = c;
        }

        if total_saved >= cells.len() * 4 {
            let mut cand = Vec::with_capacity(1 + cells.len() * 3 + total_mid_bytes);
            cand.push(COL_FRONT_BACK);
            cand.extend_from_slice(&fb_lcps);
            cand.extend_from_slice(&fb_lcss);
            for &ml in &mid_lens {
                write_varint(ml as u64, &mut cand);
            }
            for ((&c, &lcp), &lcs) in cells.iter().zip(fb_lcps.iter()).zip(fb_lcss.iter()) {
                cand.extend_from_slice(&c[lcp as usize..c.len() - lcs as usize]);
            }
            if cand.len() < best.len() {
                best = cand;
            }
        }
    }

    // 5. Recursive 1-level Sub-Column Splitting (`COL_SUB_SPLIT`) for IPv4, timestamps, URLs, quoted requests
    if depth == 0 && !is_pure_numeric && cells.len() >= 12 {
        for &d in &SUB_DELIMS {
            let cnt = cells[0].iter().filter(|&&b| b == d).count();
            if cnt == 0 || cnt > 5 {
                continue;
            }
            if !cells[1..]
                .iter()
                .all(|c| c.iter().filter(|&&b| b == d).count() == cnt)
            {
                continue;
            }
            let m = cnt + 1;
            let mut sub_cols: Vec<Vec<&[u8]>> = (0..m)
                .map(|_| Vec::with_capacity(cells.len()))
                .collect();
            for &c in cells {
                for (si, part) in c.split(|&b| b == d).enumerate() {
                    sub_cols[si].push(part);
                }
            }
            let mut cand = Vec::with_capacity(best.len());
            cand.push(COL_SUB_SPLIT);
            cand.push(d);
            cand.push(m as u8);
            for sc in &sub_cols {
                let enc = encode_column_inner(sc, group_keys, 1);
                write_varint(enc.len() as u64, &mut cand);
                cand.extend_from_slice(&enc);
            }
            if cand.len() + 12 < best.len() {
                best = cand;
            }
        }
    }

    best
}

/// Decodes a column encoded by `encode_column` back into `expected_rows` exact byte vectors.
pub fn decode_column(
    data: &[u8],
    expected_rows: usize,
    group_keys: Option<&[u8]>,
) -> Result<Vec<Vec<u8>>> {
    decode_column_inner(data, expected_rows, group_keys, 0)
}

fn format_values(vals: &[i64], scale_opt: Option<usize>) -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(vals.len());
    let mut buf = Vec::with_capacity(32);
    if let Some(scale) = scale_opt {
        for &v in vals {
            format_fixed_dec(v, scale, &mut buf);
            out.push(buf.clone());
        }
    } else {
        for &v in vals {
            format_i64(v, &mut buf);
            out.push(buf.clone());
        }
    }
    out
}

fn decode_column_inner(
    data: &[u8],
    expected_rows: usize,
    group_keys: Option<&[u8]>,
    depth: u8,
) -> Result<Vec<Vec<u8>>> {
    if data.is_empty() {
        return Err(PrismError::TruncatedInput("column tag"));
    }
    let tag = data[0];
    let mut pos = 1usize;

    match tag {
        COL_RAW_LENGTHS => {
            let mut lens = Vec::with_capacity(expected_rows);
            let mut total_bytes: usize = 0;
            for _ in 0..expected_rows {
                let l = read_varint(data, &mut pos)? as usize;
                total_bytes = total_bytes
                    .checked_add(l)
                    .ok_or(PrismError::CorruptStream("column length overflow"))?;
                lens.push(l);
            }
            if pos + total_bytes != data.len() {
                return Err(PrismError::CorruptStream("column raw payload length mismatch"));
            }
            let mut out = Vec::with_capacity(expected_rows);
            for l in lens {
                out.push(data[pos..pos + l].to_vec());
                pos += l;
            }
            Ok(out)
        }
        COL_RAW_FIXED => {
            let width = read_varint(data, &mut pos)? as usize;
            let total_bytes = width
                .checked_mul(expected_rows)
                .ok_or(PrismError::CorruptStream("column fixed width overflow"))?;
            if pos + total_bytes != data.len() {
                return Err(PrismError::CorruptStream("column fixed payload mismatch"));
            }
            let mut out = Vec::with_capacity(expected_rows);
            for _ in 0..expected_rows {
                out.push(data[pos..pos + width].to_vec());
                pos += width;
            }
            Ok(out)
        }
        COL_INT_DELTA1 | COL_INT_DELTA2 | COL_DEC_DELTA1 | COL_DEC_DELTA2 => {
            let order2 = tag == COL_INT_DELTA2 || tag == COL_DEC_DELTA2;
            let scale_opt = if tag == COL_DEC_DELTA1 || tag == COL_DEC_DELTA2 {
                if pos >= data.len() {
                    return Err(PrismError::TruncatedInput("fixed decimal scale"));
                }
                let sc = data[pos] as usize;
                pos += 1;
                if sc == 0 || sc > 8 {
                    return Err(PrismError::CorruptStream("invalid fixed decimal scale"));
                }
                Some(sc)
            } else {
                None
            };
            let mut vals = Vec::with_capacity(expected_rows);
            let mut prev = 0i64;
            let mut prev_d1 = 0i64;
            for idx in 0..expected_rows {
                let d = zigzag_decode(read_varint(data, &mut pos)?);
                let d1 = if order2 && idx > 0 {
                    prev_d1.wrapping_add(d)
                } else {
                    d
                };
                let val = prev.wrapping_add(d1);
                vals.push(val);
                prev = val;
                prev_d1 = d1;
            }
            if pos != data.len() {
                return Err(PrismError::CorruptStream("trailing bytes in delta column"));
            }
            Ok(format_values(&vals, scale_opt))
        }
        COL_INT_KEY_DELTA | COL_DEC_KEY_DELTA => {
            let gkeys = group_keys.ok_or(PrismError::CorruptStream(
                "key-delta column missing group keys",
            ))?;
            if gkeys.len() != expected_rows {
                return Err(PrismError::CorruptStream("group keys row count mismatch"));
            }
            let scale_opt = if tag == COL_DEC_KEY_DELTA {
                if pos >= data.len() {
                    return Err(PrismError::TruncatedInput("key-delta decimal scale"));
                }
                let sc = data[pos] as usize;
                pos += 1;
                if sc == 0 || sc > 8 {
                    return Err(PrismError::CorruptStream("invalid key-delta decimal scale"));
                }
                Some(sc)
            } else {
                None
            };
            if pos >= data.len() {
                return Err(PrismError::TruncatedInput("key-delta order"));
            }
            let order = data[pos];
            pos += 1;
            if order != 1 && order != 2 {
                return Err(PrismError::CorruptStream("invalid key-delta order"));
            }

            let mut last_val = [0i64; 64];
            let mut last_d1 = [0i64; 64];
            let mut counts = [0u8; 64];
            let mut prev_global = 0i64;
            let mut vals = Vec::with_capacity(expected_rows);

            for &gk in gkeys {
                let d = zigzag_decode(read_varint(data, &mut pos)?);
                let g = (gk as usize) & 63;
                let cnt = counts[g];
                let v = if cnt == 0 {
                    counts[g] = 1;
                    last_d1[g] = 0;
                    prev_global.wrapping_add(d)
                } else if order == 1 || cnt == 1 {
                    let val = last_val[g].wrapping_add(d);
                    last_d1[g] = d;
                    if cnt == 1 {
                        counts[g] = 2;
                    }
                    val
                } else {
                    let d1 = last_d1[g].wrapping_add(d);
                    let val = last_val[g].wrapping_add(d1);
                    last_d1[g] = d1;
                    val
                };
                last_val[g] = v;
                prev_global = v;
                vals.push(v);
            }
            if pos != data.len() {
                return Err(PrismError::CorruptStream("trailing bytes in key-delta column"));
            }
            Ok(format_values(&vals, scale_opt))
        }
        COL_INT_PERIOD_DELTA | COL_DEC_PERIOD_DELTA => {
            let scale_opt = if tag == COL_DEC_PERIOD_DELTA {
                if pos >= data.len() {
                    return Err(PrismError::TruncatedInput("period-delta decimal scale"));
                }
                let sc = data[pos] as usize;
                pos += 1;
                if sc == 0 || sc > 8 {
                    return Err(PrismError::CorruptStream("invalid period-delta decimal scale"));
                }
                Some(sc)
            } else {
                None
            };
            if pos >= data.len() {
                return Err(PrismError::TruncatedInput("period-delta period"));
            }
            let p = data[pos] as usize;
            pos += 1;
            if p == 0 {
                return Err(PrismError::CorruptStream("zero period in period-delta column"));
            }
            let mut vals = Vec::with_capacity(expected_rows);
            for idx in 0..expected_rows {
                let d = zigzag_decode(read_varint(data, &mut pos)?);
                let base = if idx == 0 {
                    0i64
                } else if idx < p {
                    vals[idx - 1]
                } else {
                    vals[idx - p]
                };
                vals.push(base.wrapping_add(d));
            }
            if pos != data.len() {
                return Err(PrismError::CorruptStream("trailing bytes in period-delta column"));
            }
            Ok(format_values(&vals, scale_opt))
        }
        COL_CATEGORICAL => {
            if pos >= data.len() {
                return Err(PrismError::TruncatedInput("categorical dict size"));
            }
            let dict_len = data[pos] as usize;
            pos += 1;
            if dict_len == 0 {
                return Err(PrismError::CorruptStream("empty categorical dictionary"));
            }
            let mut dlens = Vec::with_capacity(dict_len);
            let mut total_dbytes: usize = 0;
            for _ in 0..dict_len {
                let l = read_varint(data, &mut pos)? as usize;
                total_dbytes = total_dbytes
                    .checked_add(l)
                    .ok_or(PrismError::CorruptStream("dict size overflow"))?;
                dlens.push(l);
            }
            if pos + total_dbytes + expected_rows != data.len() {
                return Err(PrismError::CorruptStream("categorical column length mismatch"));
            }
            let mut dict = Vec::with_capacity(dict_len);
            for l in dlens {
                dict.push(&data[pos..pos + l]);
                pos += l;
            }
            let mut out = Vec::with_capacity(expected_rows);
            for _ in 0..expected_rows {
                let idx = data[pos] as usize;
                pos += 1;
                if idx >= dict_len {
                    return Err(PrismError::CorruptStream("categorical index out of bounds"));
                }
                out.push(dict[idx].to_vec());
            }
            Ok(out)
        }
        COL_FRONT_CODED => {
            if pos + expected_rows > data.len() {
                return Err(PrismError::TruncatedInput("front-coded LCP array"));
            }
            let lcps = &data[pos..pos + expected_rows];
            pos += expected_rows;
            let mut suf_lens = Vec::with_capacity(expected_rows);
            let mut total_suf: usize = 0;
            for _ in 0..expected_rows {
                let sl = read_varint(data, &mut pos)? as usize;
                total_suf = total_suf
                    .checked_add(sl)
                    .ok_or(PrismError::CorruptStream("front-coded suffix overflow"))?;
                suf_lens.push(sl);
            }
            if pos + total_suf != data.len() {
                return Err(PrismError::CorruptStream("front-coded suffix length mismatch"));
            }
            let mut out: Vec<Vec<u8>> = Vec::with_capacity(expected_rows);
            let mut prev: Vec<u8> = Vec::new();
            for i in 0..expected_rows {
                let lcp = lcps[i] as usize;
                let sl = suf_lens[i];
                if lcp > prev.len() {
                    return Err(PrismError::CorruptStream("LCP exceeds previous cell length"));
                }
                let mut cell = Vec::with_capacity(lcp + sl);
                cell.extend_from_slice(&prev[..lcp]);
                cell.extend_from_slice(&data[pos..pos + sl]);
                pos += sl;
                prev = cell.clone();
                out.push(cell);
            }
            Ok(out)
        }
        COL_FRONT_BACK => {
            if pos + expected_rows * 2 > data.len() {
                return Err(PrismError::TruncatedInput("front-back LCP/LCS arrays"));
            }
            let lcps = &data[pos..pos + expected_rows];
            pos += expected_rows;
            let lcss = &data[pos..pos + expected_rows];
            pos += expected_rows;

            let mut mid_lens = Vec::with_capacity(expected_rows);
            let mut total_mid: usize = 0;
            for _ in 0..expected_rows {
                let ml = read_varint(data, &mut pos)? as usize;
                total_mid = total_mid
                    .checked_add(ml)
                    .ok_or(PrismError::CorruptStream("front-back mid overflow"))?;
                mid_lens.push(ml);
            }
            if pos + total_mid != data.len() {
                return Err(PrismError::CorruptStream("front-back mid length mismatch"));
            }

            let mut out: Vec<Vec<u8>> = Vec::with_capacity(expected_rows);
            let mut prev: Vec<u8> = Vec::new();
            for i in 0..expected_rows {
                let lcp = lcps[i] as usize;
                let lcs = lcss[i] as usize;
                let ml = mid_lens[i];
                if lcp + lcs > prev.len() {
                    return Err(PrismError::CorruptStream("front-back LCP+LCS exceeds prev"));
                }
                let mut cell = Vec::with_capacity(lcp + ml + lcs);
                cell.extend_from_slice(&prev[..lcp]);
                cell.extend_from_slice(&data[pos..pos + ml]);
                pos += ml;
                if lcs > 0 {
                    cell.extend_from_slice(&prev[prev.len() - lcs..]);
                }
                prev = cell.clone();
                out.push(cell);
            }
            Ok(out)
        }
        COL_SUB_SPLIT => {
            if depth >= 1 {
                return Err(PrismError::CorruptStream("nested sub-split exceeds depth limit"));
            }
            if pos + 2 > data.len() {
                return Err(PrismError::TruncatedInput("sub-split header"));
            }
            let delim = data[pos];
            let m = data[pos + 1] as usize;
            pos += 2;
            if m < 2 || m > 6 {
                return Err(PrismError::CorruptStream("invalid sub-split count"));
            }
            let mut sub_decoded: Vec<Vec<Vec<u8>>> = Vec::with_capacity(m);
            for _ in 0..m {
                let sub_len = read_varint(data, &mut pos)? as usize;
                if pos + sub_len > data.len() {
                    return Err(PrismError::TruncatedInput("sub-split payload"));
                }
                let sub_slice = &data[pos..pos + sub_len];
                pos += sub_len;
                sub_decoded.push(decode_column_inner(sub_slice, expected_rows, group_keys, 1)?);
            }
            if pos != data.len() {
                return Err(PrismError::CorruptStream("trailing bytes in sub-split column"));
            }
            let mut out = Vec::with_capacity(expected_rows);
            for r in 0..expected_rows {
                let mut row = Vec::new();
                for s in 0..m {
                    if s > 0 {
                        row.push(delim);
                    }
                    row.extend_from_slice(&sub_decoded[s][r]);
                }
                out.push(row);
            }
            Ok(out)
        }
        _ => Err(PrismError::CorruptStream("unknown column encoding tag")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_col(cells: &[&[u8]], gkeys: Option<&[u8]>) {
        let enc = encode_column(cells, gkeys);
        let dec = decode_column(&enc, cells.len(), gkeys).unwrap();
        let expected: Vec<Vec<u8>> = cells.iter().map(|c| c.to_vec()).collect();
        assert_eq!(dec, expected);
    }

    #[test]
    fn test_column_roundtrip_and_v2_modes() {
        verify_col(&[], None);
        verify_col(&[b"100", b"105", b"110", b"115", b"120", b"125"], None);
        verify_col(&[b"23.45", b"23.48", b"23.51", b"23.54", b"23.57", b"23.60"], None);
        // Adversarial non-canonical numeric strings MUST round-trip bit-exactly!
        verify_col(&[b"007", b"008", b"009", b"010", b"011"], None);
        verify_col(&[b"-0", b"+0", b"-0.00", b"0.00", b"1.50", b"1.5"], None);

        // Key-grouped interleaved multi-sensor series (8 devices -> COL_DEC_KEY_DELTA)
        let mut dev_strs = Vec::new();
        let mut temp_strs = Vec::new();
        for i in 0..64 {
            let d = i % 8;
            dev_strs.push(format!("DEV-{:03}", d));
            temp_strs.push(format!("{:.2}", 20.0 + (d as f64) * 5.0 + (i / 8) as f64 * 0.02));
        }
        let dev_refs: Vec<&[u8]> = dev_strs.iter().map(|s| s.as_bytes()).collect();
        let temp_refs: Vec<&[u8]> = temp_strs.iter().map(|s| s.as_bytes()).collect();
        let gkeys = extract_group_keys(&dev_refs).unwrap();
        let enc_keyed = encode_column(&temp_refs, Some(&gkeys));
        assert_eq!(enc_keyed[0], COL_DEC_KEY_DELTA);
        verify_col(&temp_refs, Some(&gkeys));
        // Without group keys, should discover COL_DEC_PERIOD_DELTA (p=8)!
        let enc_periodic = encode_column(&temp_refs, None);
        assert_eq!(enc_periodic[0], COL_DEC_PERIOD_DELTA);
        verify_col(&temp_refs, None);

        // Bracketed timestamps -> Front-Back or Sub-Split
        let ts: Vec<String> = (0..40)
            .map(|i| format!("[31/Dec/2026:12:{:02}:{:02} +0900]", i / 60, i % 60))
            .collect();
        let ts_refs: Vec<&[u8]> = ts.iter().map(|s| s.as_bytes()).collect();
        verify_col(&ts_refs, None);

        // IPv4 addresses -> Sub-Split ('.')
        let ips: Vec<String> = (0..40)
            .map(|i| format!("10.24.{}.{}", 1 + (i % 4), 10 + i))
            .collect();
        let ip_refs: Vec<&[u8]> = ips.iter().map(|s| s.as_bytes()).collect();
        let enc_ip = encode_column(&ip_refs, None);
        assert_eq!(enc_ip[0], COL_SUB_SPLIT);
        verify_col(&ip_refs, None);
    }
}

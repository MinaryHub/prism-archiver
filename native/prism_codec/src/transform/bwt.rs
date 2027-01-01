//! `BwtMtf`: Bijective Sentinel Burrows-Wheeler Transform + Move-To-Front coding.
//!
//! Uses 7-symbol initial `u64` packing (`9 bits/sym`, `0` = virtual sentinel `$`, `1..=256` = byte+1)
//! followed by bucket-only prefix doubling (only sorting unresolved buckets with `len > 1`),
//! achieving ~10–25 ms per 384 KiB block in `--release` mode.

use crate::checksum::{PrismError, Result};

const MAX_BWT_LEN: usize = 512 * 1024;

#[inline(always)]
fn pack7(input: &[u8], pos: usize) -> u64 {
    let n = input.len();
    let mut key = 0u64;
    let mut k = 0usize;
    while k < 7 {
        let p = pos + k;
        let sym = if p < n { (input[p] as u64) + 1 } else { 0u64 };
        key = (key << 9) | sym;
        k += 1;
    }
    key
}

/// Builds the Suffix Array `sa` of length `input.len() + 1` with virtual sentinel `$` at `input.len()`.
fn build_suffix_array(input: &[u8]) -> Vec<u32> {
    let n = input.len();
    let m = n + 1;

    // Step 0: Pack initial 7-symbol keys and sort once
    let mut pairs: Vec<(u64, u32)> = (0..m)
        .map(|i| (pack7(input, i), i as u32))
        .collect();
    pairs.sort_unstable();

    let mut sa: Vec<u32> = Vec::with_capacity(m);
    let mut rank: Vec<u32> = vec![0u32; m];
    let mut unresolved: Vec<(usize, usize)> = Vec::new();

    let mut b_start = 0usize;
    for r in 0..m {
        sa.push(pairs[r].1);
        if r > 0 && pairs[r].0 != pairs[r - 1].0 {
            if r - b_start > 1 {
                unresolved.push((b_start, r));
            }
            b_start = r;
        }
        rank[pairs[r].1 as usize] = b_start as u32;
    }
    if m - b_start > 1 {
        unresolved.push((b_start, m));
    }
    drop(pairs);

    // Step 1+: Bucket-only prefix doubling starting at k = 7
    let mut k = 7usize;
    let mut next_unresolved: Vec<(usize, usize)> = Vec::new();
    let mut deferred_splits: Vec<(usize, usize)> = Vec::new();
    let mut scratch: Vec<(u32, u32)> = Vec::new();

    while !unresolved.is_empty() && k <= n {
        next_unresolved.clear();
        deferred_splits.clear();

        for &(start, end) in &unresolved {
            scratch.clear();
            for &idx in &sa[start..end] {
                let p = (idx as usize) + k;
                let rk = if p <= n { rank[p] } else { 0u32 };
                scratch.push((rk, idx));
            }
            scratch.sort_unstable();

            let mut sub_s = start;
            for j in 0..scratch.len() {
                let pos = start + j;
                sa[pos] = scratch[j].1;
                if j > 0 && scratch[j].0 != scratch[j - 1].0 {
                    deferred_splits.push((sub_s, pos));
                    if pos - sub_s > 1 {
                        next_unresolved.push((sub_s, pos));
                    }
                    sub_s = pos;
                }
            }
            deferred_splits.push((sub_s, end));
            if end - sub_s > 1 {
                next_unresolved.push((sub_s, end));
            }
        }

        // Apply deferred rank updates after all buckets in this round are sorted
        for &(s, e) in &deferred_splits {
            let new_r = s as u32;
            for &idx in &sa[s..e] {
                rank[idx as usize] = new_r;
            }
        }

        std::mem::swap(&mut unresolved, &mut next_unresolved);
        k *= 2;
    }

    sa
}

/// Forward Sentinel BWT + Move-To-Front transform.
/// Returns `Some(vec![sentinel_row_le4, mtf_stream])` for blocks `64 <= N <= 512 KiB`.
pub fn forward(input: &[u8]) -> Option<Vec<Vec<u8>>> {
    let n = input.len();
    if n < 64 || n > MAX_BWT_LEN {
        return None;
    }

    let sa = build_suffix_array(input);
    let mut sentinel_row = 0u32;
    let mut mtf_list = [0u8; 256];
    for i in 0..256 {
        mtf_list[i] = i as u8;
    }

    let mut out = Vec::with_capacity(n);
    for (r, &idx) in sa.iter().enumerate() {
        if idx == 0 {
            sentinel_row = r as u32;
        } else {
            let b = input[(idx - 1) as usize];
            // Move-To-Front search & shift (short prefix hits in L1 cache!)
            let pos = if mtf_list[0] == b {
                0
            } else {
                let mut p = 1usize;
                while mtf_list[p] != b {
                    p += 1;
                }
                mtf_list.copy_within(0..p, 1);
                mtf_list[0] = b;
                p
            };
            out.push(pos as u8);
        }
    }

    Some(vec![sentinel_row.to_le_bytes().to_vec(), out])
}

/// Exact inverse of `BwtMtf` in `O(N)`.
pub fn inverse(streams: &[Vec<u8>]) -> Result<Vec<u8>> {
    if streams.len() != 2 {
        return Err(PrismError::CorruptStream("bwt_mtf: expected 2 streams"));
    }
    if streams[0].len() != 4 {
        return Err(PrismError::CorruptStream("bwt_mtf: invalid sentinel header"));
    }
    let sentinel_row = u32::from_le_bytes(streams[0][0..4].try_into().unwrap()) as usize;
    let mtf_data = &streams[1];
    let n = mtf_data.len();
    if sentinel_row > n {
        return Err(PrismError::CorruptStream("bwt_mtf: sentinel_row out of range"));
    }
    if n == 0 {
        return Ok(Vec::new());
    }

    // 1. Undo Move-To-Front to recover L (without virtual sentinel) + count symbol frequencies
    let mut mtf_list = [0u8; 256];
    for i in 0..256 {
        mtf_list[i] = i as u8;
    }
    let mut l_bytes = Vec::with_capacity(n);
    let mut counts = [0usize; 256];
    for &idx in mtf_data {
        let p = idx as usize;
        let b = mtf_list[p];
        if p > 0 {
            mtf_list.copy_within(0..p, 1);
            mtf_list[0] = b;
        }
        l_bytes.push(b);
        counts[b as usize] += 1;
    }

    // 2. Build cumulative F-column offsets (row 0 is virtual sentinel '$', real bytes start at 1)
    let mut c_start = [0usize; 256];
    let mut sum = 1usize;
    for b in 0..256 {
        c_start[b] = sum;
        sum += counts[b];
    }

    // 3. Build LF mapping of length n + 1
    let mut lf = vec![0usize; n + 1];
    for r in 0..=n {
        if r == sentinel_row {
            lf[r] = 0;
        } else {
            let li = if r < sentinel_row { r } else { r - 1 };
            let ch = l_bytes[li] as usize;
            lf[r] = c_start[ch];
            c_start[ch] += 1;
        }
    }

    // 4. Reconstruct original bytes backwards starting from row 0 (virtual sentinel)
    let mut out = vec![0u8; n];
    let mut r = 0usize;
    for pos in (0..n).rev() {
        if r == sentinel_row {
            return Err(PrismError::CorruptStream("bwt_mtf: premature sentinel cycle"));
        }
        let li = if r < sentinel_row { r } else { r - 1 };
        out[pos] = l_bytes[li];
        r = lf[r];
    }
    if r != sentinel_row {
        return Err(PrismError::CorruptStream("bwt_mtf: final LF cycle mismatch"));
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_bwt(data: &[u8]) {
        let streams = forward(data).expect("bwt forward should succeed");
        let rec = inverse(&streams).expect("bwt inverse should succeed");
        assert_eq!(rec, data);
    }

    #[test]
    fn test_bwt_mtf_periodic_binary_and_korean() {
        verify_bwt(&b"banana".repeat(20));
        verify_bwt(&b"abababab".repeat(30));
        verify_bwt(&vec![b'A'; 512]);
        verify_bwt(&vec![0u8, 255, 0, 255, 1, 254].repeat(40));
        verify_bwt(
            "혁신적인 무손실 압축 알고리즘 PRISM의 BWT+MTF 변환 테스트 문자열입니다.\n"
                .repeat(25)
                .as_bytes(),
        );
    }
}

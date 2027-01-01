//! `RecordColumnar`: Bijective delimiter-aware line/column transposition for
//! CSV, TSV, pipe-delimited tables, and space-delimited server logs.
//!
//! v0.2.0: Automatically discovers a relational grouping key column (e.g. `device_id`)
//! and passes its row-level group keys to every other column so interleaved multi-entity
//! time-series achieve near-zero per-entity delta entropy!

use std::collections::HashMap;

use crate::checksum::{read_varint, write_varint, PrismError, Result};
use crate::transform::column::{
    decode_column, encode_column, extract_group_keys, select_group_key_column,
};

const CANDIDATE_DELIMS: [u8; 5] = [b',', b'\t', b'|', b';', b' '];

/// Splits a single line at unquoted occurrences of `delim`.
/// For `delim == b' '`, also treats `[...]` brackets as atomic (ideal for Nginx/Apache log timestamps).
fn split_line_unquoted<'a>(line: &'a [u8], delim: u8) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut in_quote = false;
    let mut bracket_depth: u32 = 0;

    for (i, &b) in line.iter().enumerate() {
        if b == b'"' {
            in_quote = !in_quote;
        } else if !in_quote && delim == b' ' {
            if b == b'[' {
                bracket_depth += 1;
            } else if b == b']' && bracket_depth > 0 {
                bracket_depth -= 1;
            } else if b == delim && bracket_depth == 0 {
                parts.push(&line[start..i]);
                start = i + 1;
            }
        } else if !in_quote && b == delim {
            parts.push(&line[start..i]);
            start = i + 1;
        }
    }
    parts.push(&line[start..]);
    parts
}

/// Forward `RecordColumnar` transform.
pub fn forward(input: &[u8]) -> Option<Vec<Vec<u8>>> {
    if input.len() < 128 || !input.contains(&b'\n') {
        return None;
    }

    let lines: Vec<&[u8]> = input.split(|&b| b == b'\n').collect();
    if lines.len() < 10 {
        return None;
    }

    // Sample up to 256 lines to detect best (delimiter, dominant column count K)
    let sample_n = lines.len().min(256);
    let mut best_choice: Option<(u8, usize, usize)> = None;

    for &delim in &CANDIDATE_DELIMS {
        let max_k = if delim == b' ' { 24 } else { 64 };
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for &line in &lines[..sample_n] {
            if line.is_empty() {
                continue;
            }
            let parts = split_line_unquoted(line, delim);
            let k = parts.len();
            if k >= 3 && k <= max_k {
                *counts.entry(k).or_insert(0) += 1;
            }
        }
        if let Some((&dom_k, &dom_cnt)) = counts.iter().max_by_key(|&(_, &c)| c) {
            let min_pct = if delim == b' ' { 75 } else { 60 };
            if dom_cnt * 100 >= sample_n * min_pct && dom_cnt >= 8 {
                let better = match best_choice {
                    None => true,
                    Some((prev_d, _, prev_cnt)) => {
                        if delim == b' ' && prev_d != b' ' {
                            dom_cnt > prev_cnt + sample_n / 8
                        } else {
                            dom_cnt > prev_cnt
                        }
                    }
                };
                if better {
                    best_choice = Some((delim, dom_k, dom_cnt));
                }
            }
        }
    }

    let (delim, k, _) = best_choice?;

    // Detect standard CSV header row on line 0 (e.g. "ts,device_id,temp_c,..."):
    // If line 0 contains no ASCII digits while line 1 contains digits, route line 0 to exceptions
    // so numeric columns don't get disqualified by a single header label!
    let skip_header_line0 = lines.len() >= 2
        && !lines[0].iter().any(|b| b.is_ascii_digit())
        && lines[1].iter().any(|b| b.is_ascii_digit());

    // Full pass: separate matched lines into K columns and irregular lines into exceptions
    let mut tags = Vec::with_capacity(lines.len());
    let mut cols: Vec<Vec<&[u8]>> = vec![Vec::new(); k];
    let mut exceptions: Vec<&[u8]> = Vec::new();
    let mut matched_rows = 0usize;

    for (line_idx, &line) in lines.iter().enumerate() {
        if !(line_idx == 0 && skip_header_line0) && !line.is_empty() {
            let parts = split_line_unquoted(line, delim);
            if parts.len() == k {
                tags.push(1u8);
                matched_rows += 1;
                for (c_idx, part) in parts.into_iter().enumerate() {
                    cols[c_idx].push(part);
                }
                continue;
            }
        }
        tags.push(0u8);
        exceptions.push(line);
    }

    if matched_rows < 8 || matched_rows * 100 < lines.len() * 50 {
        return None;
    }

    // Discover relational group key column (e.g., sensor/device/region ID)
    let group_info = select_group_key_column(&cols);
    let key_col_byte: u8 = group_info.as_ref().map(|(c, _)| *c as u8).unwrap_or(0xFF);
    let gkeys_ref = group_info.as_ref().map(|(_, keys)| keys.as_slice());

    let mut header = Vec::with_capacity(32);
    header.push(delim);
    header.push(k as u8);
    header.push(key_col_byte);
    write_varint(lines.len() as u64, &mut header);
    write_varint(matched_rows as u64, &mut header);
    write_varint(exceptions.len() as u64, &mut header);

    let mut streams = Vec::with_capacity(3 + k);
    streams.push(header);
    streams.push(tags);
    streams.push(encode_column(&exceptions, None));
    for (c_idx, col) in cols.iter().enumerate() {
        let gk = if Some(c_idx) == group_info.as_ref().map(|(c, _)| *c) {
            None
        } else {
            gkeys_ref
        };
        streams.push(encode_column(col, gk));
    }

    Some(streams)
}

/// Exact inverse of `RecordColumnar`.
pub fn inverse(streams: &[Vec<u8>]) -> Result<Vec<u8>> {
    if streams.len() < 4 {
        return Err(PrismError::CorruptStream("record_columnar: too few streams"));
    }
    let header = &streams[0];
    if header.len() < 3 {
        return Err(PrismError::TruncatedInput("record_columnar header"));
    }
    let delim = header[0];
    let k = header[1] as usize;
    let key_col_byte = header[2];
    let mut pos = 3usize;
    let total_lines = read_varint(header, &mut pos)? as usize;
    let matched_rows = read_varint(header, &mut pos)? as usize;
    let exc_rows = read_varint(header, &mut pos)? as usize;
    if pos != header.len() {
        return Err(PrismError::CorruptStream("trailing bytes in tabular header"));
    }
    if streams.len() != 3 + k {
        return Err(PrismError::CorruptStream("tabular stream count mismatch"));
    }
    let tags = &streams[1];
    if tags.len() != total_lines {
        return Err(PrismError::CorruptStream("tabular tags length mismatch"));
    }

    let exceptions = decode_column(&streams[2], exc_rows, None)?;
    let mut decoded_cols: Vec<Option<Vec<Vec<u8>>>> = vec![None; k];

    // Decode relational key column first if present
    let gkeys_owned: Option<Vec<u8>> = if key_col_byte != 0xFF {
        let kc = key_col_byte as usize;
        if kc >= k {
            return Err(PrismError::CorruptStream("tabular key_col out of range"));
        }
        let key_vals = decode_column(&streams[3 + kc], matched_rows, None)?;
        let gkeys = extract_group_keys(&key_vals)
            .ok_or(PrismError::CorruptStream("tabular key_col failed key extraction"))?;
        decoded_cols[kc] = Some(key_vals);
        Some(gkeys)
    } else {
        None
    };

    for c in 0..k {
        if decoded_cols[c].is_none() {
            decoded_cols[c] = Some(decode_column(
                &streams[3 + c],
                matched_rows,
                gkeys_owned.as_deref(),
            )?);
        }
    }
    let decoded_cols: Vec<Vec<Vec<u8>>> = decoded_cols.into_iter().map(|c| c.unwrap()).collect();

    let mut out = Vec::new();
    let mut exc_i = 0usize;
    let mut row_i = 0usize;

    for (line_idx, &tag) in tags.iter().enumerate() {
        if line_idx > 0 {
            out.push(b'\n');
        }
        match tag {
            0 => {
                if exc_i >= exceptions.len() {
                    return Err(PrismError::CorruptStream("tabular exception overflow"));
                }
                out.extend_from_slice(&exceptions[exc_i]);
                exc_i += 1;
            }
            1 => {
                if row_i >= matched_rows {
                    return Err(PrismError::CorruptStream("tabular row overflow"));
                }
                for c in 0..k {
                    if c > 0 {
                        out.push(delim);
                    }
                    out.extend_from_slice(&decoded_cols[c][row_i]);
                }
                row_i += 1;
            }
            _ => return Err(PrismError::CorruptStream("invalid tabular tag")),
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_csv_with_quotes_and_nginx_log_roundtrip() {
        let mut csv = String::from("ts,sensor,val,note\n");
        for i in 0..40 {
            csv.push_str(&format!(
                "{},S-{:02},{:.2},\"ok, reading #{}\"\n",
                1700000000 + i * 10,
                i % 4,
                21.50 + (i as f64) * 0.03,
                i
            ));
        }
        let s = forward(csv.as_bytes()).expect("should match CSV");
        assert_eq!(inverse(&s).unwrap(), csv.as_bytes());

        let weird = format!("\n# comment header\n{}\n\n", csv);
        let s2 = forward(weird.as_bytes()).expect("should handle irregular lines");
        assert_eq!(inverse(&s2).unwrap(), weird.as_bytes());

        let mut log = String::new();
        for i in 0..40 {
            log.push_str(&format!(
                "10.0.1.{} - - [31/Dec/2026:12:00:{:02} +0000] \"GET /api/v1/item/{} HTTP/1.1\" 200 {}\n",
                10 + (i % 5),
                i % 60,
                i,
                1024 + i * 16
            ));
        }
        let s3 = forward(log.as_bytes()).expect("should match Nginx log");
        assert_eq!(inverse(&s3).unwrap(), log.as_bytes());
    }
}

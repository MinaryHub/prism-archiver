//! `SkeletonColumnar`: Bijective structural skeleton + columnar value decomposition
//! for JSON arrays, NDJSON streams, and `key=value` structured logs.
//!
//! v0.2.0: Per-template relational group-key discovery passes entity/service/region keys
//! into each template's sibling columns for tight key-grouped delta & sub-split encoding.

use std::collections::HashMap;

use crate::checksum::{read_varint, write_varint, PrismError, Result};
use crate::transform::column::{
    decode_column, encode_column, extract_group_keys, select_group_key_column,
};

const MAX_SLOTS: usize = 64;
const MAX_TEMPLATES: usize = 8;
const MODE_LINES: u8 = 0;
const MODE_JSON_OBJECTS: u8 = 1;

/// Deterministic value-slot extractor for a single JSON object or `key=value` record.
fn extract_value_spans(rec: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let n = rec.len();
    let mut i = 0usize;
    let mut in_str = false;

    while i < n && spans.len() < MAX_SLOTS {
        let b = rec[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if b == b':' || b == b'=' {
            let is_eq = b == b'=';
            let mut j = i + 1;
            while j < n && (rec[j] == b' ' || rec[j] == b'\t') {
                j += 1;
            }
            if j >= n {
                break;
            }
            let next = rec[j];
            if next == b'"' {
                let val_start = j + 1;
                let mut k = val_start;
                let mut closed = false;
                while k < n {
                    let c = rec[k];
                    if c == b'\\' {
                        k += 2;
                        continue;
                    }
                    if c == b'"' {
                        closed = true;
                        break;
                    }
                    k += 1;
                }
                if closed && k <= n {
                    spans.push((val_start, k));
                    i = k + 1;
                    continue;
                }
            } else if next == b'-' || next.is_ascii_digit() {
                let val_start = j;
                let mut k = j;
                if rec[k] == b'-' {
                    k += 1;
                }
                let mut has_digit = false;
                while k < n && rec[k].is_ascii_digit() {
                    has_digit = true;
                    k += 1;
                }
                if k < n && rec[k] == b'.' {
                    k += 1;
                    while k < n && rec[k].is_ascii_digit() {
                        k += 1;
                    }
                }
                if k < n && (rec[k] == b'e' || rec[k] == b'E') {
                    k += 1;
                    if k < n && (rec[k] == b'+' || rec[k] == b'-') {
                        k += 1;
                    }
                    while k < n && rec[k].is_ascii_digit() {
                        k += 1;
                    }
                }
                let valid_end = k == n
                    || matches!(
                        rec[k],
                        b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n' | b';'
                    );
                if has_digit && valid_end {
                    spans.push((val_start, k));
                    i = k;
                    continue;
                }
            } else if rec[j..].starts_with(b"true")
                && (j + 4 == n
                    || matches!(rec[j + 4], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'))
            {
                spans.push((j, j + 4));
                i = j + 4;
                continue;
            } else if rec[j..].starts_with(b"false")
                && (j + 5 == n
                    || matches!(rec[j + 5], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'))
            {
                spans.push((j, j + 5));
                i = j + 5;
                continue;
            } else if rec[j..].starts_with(b"null")
                && (j + 4 == n
                    || matches!(rec[j + 4], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'))
            {
                spans.push((j, j + 4));
                i = j + 4;
                continue;
            } else if is_eq && !matches!(next, b'{' | b'[' | b'}' | b']' | b',') {
                let val_start = j;
                let mut k = j;
                while k < n && !matches!(rec[k], b' ' | b'\t' | b'\r' | b'\n' | b',' | b';' | b'"')
                {
                    k += 1;
                }
                if k > val_start {
                    spans.push((val_start, k));
                    i = k;
                    continue;
                }
            }
        }
        i += 1;
    }
    spans
}

fn build_skeleton<'a>(rec: &'a [u8], spans: &[(usize, usize)]) -> Vec<&'a [u8]> {
    let mut skel = Vec::with_capacity(spans.len() + 1);
    let mut prev = 0usize;
    for &(s, e) in spans {
        skel.push(&rec[prev..s]);
        prev = e;
    }
    skel.push(&rec[prev..]);
    skel
}

fn partition_json_objects(input: &[u8]) -> Option<(&[u8], Vec<&[u8]>, Vec<&[u8]>, &[u8])> {
    let n = input.len();
    let mut i = 0usize;
    while i < n && matches!(input[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    if i >= n {
        return None;
    }

    let target_depth: u32 = if input[i] == b'[' {
        0
    } else if input[i] == b'{' {
        let scan_end = (i + 128).min(n);
        if input[i..scan_end].contains(&b'[') {
            1
        } else {
            0
        }
    } else {
        return None;
    };

    let mut obj_ranges: Vec<(usize, usize)> = Vec::new();
    let mut depth: u32 = 0;
    let mut in_str = false;
    let mut cur_start: Option<usize> = None;
    let mut idx = 0usize;

    while idx < n {
        let b = input[idx];
        if in_str {
            if b == b'\\' {
                idx += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            idx += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == target_depth && cur_start.is_none() {
                    cur_start = Some(idx);
                }
                depth += 1;
            }
            b'}' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                if depth == target_depth {
                    if let Some(st) = cur_start.take() {
                        obj_ranges.push((st, idx + 1));
                    }
                }
            }
            _ => {}
        }
        idx += 1;
    }

    if obj_ranges.len() < 6 {
        return None;
    }

    let prefix = &input[..obj_ranges[0].0];
    let suffix = &input[obj_ranges.last().unwrap().1..];
    let mut records = Vec::with_capacity(obj_ranges.len());
    let mut seps = Vec::with_capacity(obj_ranges.len() - 1);

    for k in 0..obj_ranges.len() {
        let (s, e) = obj_ranges[k];
        records.push(&input[s..e]);
        if k + 1 < obj_ranges.len() {
            seps.push(&input[e..obj_ranges[k + 1].0]);
        }
    }

    Some((prefix, records, seps, suffix))
}

fn try_encode_records(
    mode: u8,
    prefix: &[u8],
    records: &[&[u8]],
    seps: &[&[u8]],
    suffix: &[u8],
    orig_len: usize,
) -> Option<Vec<Vec<u8>>> {
    if records.len() < 6 {
        return None;
    }

    let mut parsed: Vec<(Vec<(usize, usize)>, Vec<&[u8]>)> = Vec::with_capacity(records.len());
    let mut skel_counts: HashMap<Vec<&[u8]>, (usize, usize)> = HashMap::new();

    for &rec in records {
        let spans = extract_value_spans(rec);
        if spans.is_empty() {
            parsed.push((spans, Vec::new()));
            continue;
        }
        let skel = build_skeleton(rec, &spans);
        let skel_bytes: usize = skel.iter().map(|s| s.len()).sum();
        let entry = skel_counts.entry(skel.clone()).or_insert((0, skel_bytes));
        entry.0 += 1;
        parsed.push((spans, skel));
    }

    let mut ranked: Vec<(Vec<&[u8]>, usize, usize)> = skel_counts
        .into_iter()
        .filter(|(sk, (cnt, sb))| *cnt >= 4 && sk.len() >= 2 && *sb >= 6)
        .map(|(sk, (cnt, sb))| (sk, cnt, (cnt - 1) * sb))
        .collect();
    ranked.sort_by(|a, b| b.2.cmp(&a.2));
    ranked.truncate(MAX_TEMPLATES);

    if ranked.is_empty() {
        return None;
    }

    let total_matched: usize = ranked.iter().map(|x| x.1).sum();
    if total_matched * 100 < records.len() * 35 {
        return None;
    }

    let templates: Vec<Vec<&[u8]>> = ranked.into_iter().map(|x| x.0).collect();
    let mut tmpl_lookup: HashMap<&[&[u8]], u8> = HashMap::new();
    for (idx, t) in templates.iter().enumerate() {
        tmpl_lookup.insert(t.as_slice(), (idx + 1) as u8);
    }

    let mut tags = Vec::with_capacity(records.len());
    let mut exceptions: Vec<&[u8]> = Vec::new();
    let mut tmpl_cols: Vec<Vec<Vec<&[u8]>>> = templates
        .iter()
        .map(|t| vec![Vec::new(); t.len() - 1])
        .collect();
    let mut tmpl_row_counts = vec![0usize; templates.len()];

    for (rec_idx, &rec) in records.iter().enumerate() {
        let (ref spans, ref skel) = parsed[rec_idx];
        if let Some(&tid) = tmpl_lookup.get(skel.as_slice()) {
            let ti = (tid - 1) as usize;
            debug_assert_eq!(templates[ti].len(), spans.len() + 1);
            tags.push(tid);
            tmpl_row_counts[ti] += 1;
            for (c_idx, &(s, e)) in spans.iter().enumerate() {
                tmpl_cols[ti][c_idx].push(&rec[s..e]);
            }
        } else {
            tags.push(0);
            exceptions.push(rec);
        }
    }

    // Discover per-template relational group key column
    let tmpl_group_infos: Vec<Option<(usize, Vec<u8>)>> = tmpl_cols
        .iter()
        .map(|cols| select_group_key_column(cols))
        .collect();

    // Build header stream (stream 0)
    let mut header = Vec::with_capacity(512);
    header.push(mode);
    write_varint(records.len() as u64, &mut header);
    write_varint(exceptions.len() as u64, &mut header);
    if mode == MODE_JSON_OBJECTS {
        write_varint(prefix.len() as u64, &mut header);
        header.extend_from_slice(prefix);
        write_varint(suffix.len() as u64, &mut header);
        header.extend_from_slice(suffix);
    }
    header.push(templates.len() as u8);
    for (ti, tmpl) in templates.iter().enumerate() {
        let k = tmpl.len() - 1;
        let kc_byte = tmpl_group_infos[ti]
            .as_ref()
            .map(|(c, _)| *c as u8)
            .unwrap_or(0xFF);
        header.push(k as u8);
        header.push(kc_byte);
        write_varint(tmpl_row_counts[ti] as u64, &mut header);
        for piece in tmpl {
            write_varint(piece.len() as u64, &mut header);
            header.extend_from_slice(piece);
        }
    }

    let mut streams: Vec<Vec<u8>> = Vec::new();
    streams.push(header);
    streams.push(tags);
    if mode == MODE_JSON_OBJECTS {
        streams.push(encode_column(seps, None));
    }
    streams.push(encode_column(&exceptions, None));

    for (ti, cols) in tmpl_cols.iter().enumerate() {
        let kc_opt = tmpl_group_infos[ti].as_ref().map(|(c, _)| *c);
        let gk_ref = tmpl_group_infos[ti].as_ref().map(|(_, keys)| keys.as_slice());
        for (c_idx, col) in cols.iter().enumerate() {
            let gk = if Some(c_idx) == kc_opt { None } else { gk_ref };
            streams.push(encode_column(col, gk));
        }
    }

    let total_stream_bytes: usize = streams.iter().map(|s| s.len()).sum();
    if total_stream_bytes >= orig_len + (orig_len / 16) {
        return None;
    }

    Some(streams)
}

/// Forward `SkeletonColumnar` transform.
pub fn forward(input: &[u8]) -> Option<Vec<Vec<u8>>> {
    if input.len() < 128 {
        return None;
    }

    let mut best: Option<Vec<Vec<u8>>> = None;
    let mut best_size = usize::MAX;

    if input.contains(&b'\n') {
        let lines: Vec<&[u8]> = input.split(|&b| b == b'\n').collect();
        if let Some(streams) = try_encode_records(MODE_LINES, &[], &lines, &[], &[], input.len()) {
            let sz: usize = streams.iter().map(|s| s.len()).sum();
            if sz < best_size {
                best_size = sz;
                best = Some(streams);
            }
        }
    }

    if input.contains(&b'{') && input.contains(&b'}') {
        if let Some((prefix, recs, seps, suffix)) = partition_json_objects(input) {
            if let Some(streams) =
                try_encode_records(MODE_JSON_OBJECTS, prefix, &recs, &seps, suffix, input.len())
            {
                let sz: usize = streams.iter().map(|s| s.len()).sum();
                if sz < best_size {
                    best = Some(streams);
                }
            }
        }
    }

    best
}

/// Exact inverse of `SkeletonColumnar`.
pub fn inverse(streams: &[Vec<u8>]) -> Result<Vec<u8>> {
    if streams.len() < 3 {
        return Err(PrismError::CorruptStream("skeleton_columnar: too few streams"));
    }
    let header = &streams[0];
    let mut pos = 0usize;
    if pos >= header.len() {
        return Err(PrismError::TruncatedInput("skeleton mode"));
    }
    let mode = header[pos];
    pos += 1;
    let total_records = read_varint(header, &mut pos)? as usize;
    let exc_count = read_varint(header, &mut pos)? as usize;

    let (prefix, suffix) = if mode == MODE_JSON_OBJECTS {
        let plen = read_varint(header, &mut pos)? as usize;
        if pos + plen > header.len() {
            return Err(PrismError::TruncatedInput("skeleton prefix"));
        }
        let p = &header[pos..pos + plen];
        pos += plen;
        let slen = read_varint(header, &mut pos)? as usize;
        if pos + slen > header.len() {
            return Err(PrismError::TruncatedInput("skeleton suffix"));
        }
        let s = &header[pos..pos + slen];
        pos += slen;
        (p, s)
    } else if mode == MODE_LINES {
        (&[][..], &[][..])
    } else {
        return Err(PrismError::CorruptStream("invalid skeleton mode"));
    };

    if pos >= header.len() {
        return Err(PrismError::TruncatedInput("skeleton template count"));
    }
    let num_templates = header[pos] as usize;
    pos += 1;

    struct Template<'a> {
        pieces: Vec<&'a [u8]>,
        row_count: usize,
        key_col_byte: u8,
    }

    let mut templates = Vec::with_capacity(num_templates);
    let mut total_cols = 0usize;
    for _ in 0..num_templates {
        if pos + 2 > header.len() {
            return Err(PrismError::TruncatedInput("skeleton slot/key header"));
        }
        let k = header[pos] as usize;
        let key_col_byte = header[pos + 1];
        pos += 2;
        let row_count = read_varint(header, &mut pos)? as usize;
        let mut pieces = Vec::with_capacity(k + 1);
        for _ in 0..=k {
            let plen = read_varint(header, &mut pos)? as usize;
            if pos + plen > header.len() {
                return Err(PrismError::TruncatedInput("skeleton piece"));
            }
            pieces.push(&header[pos..pos + plen]);
            pos += plen;
        }
        total_cols += k;
        templates.push(Template {
            pieces,
            row_count,
            key_col_byte,
        });
    }
    if pos != header.len() {
        return Err(PrismError::CorruptStream("trailing bytes in skeleton header"));
    }

    let tags = &streams[1];
    if tags.len() != total_records {
        return Err(PrismError::CorruptStream("skeleton tags length mismatch"));
    }

    let mut s_idx = 2usize;
    let seps = if mode == MODE_JSON_OBJECTS {
        if s_idx >= streams.len() {
            return Err(PrismError::CorruptStream("missing skeleton separators stream"));
        }
        let sep_count = total_records.saturating_sub(1);
        let decoded = decode_column(&streams[s_idx], sep_count, None)?;
        s_idx += 1;
        Some(decoded)
    } else {
        None
    };

    if s_idx + 1 + total_cols != streams.len() {
        return Err(PrismError::CorruptStream("skeleton stream count mismatch"));
    }

    let exceptions = decode_column(&streams[s_idx], exc_count, None)?;
    s_idx += 1;

    let mut tmpl_cols: Vec<Vec<Vec<Vec<u8>>>> = Vec::with_capacity(num_templates);
    for t in &templates {
        let k = t.pieces.len() - 1;
        let base_s = s_idx;
        s_idx += k;
        let mut cols: Vec<Option<Vec<Vec<u8>>>> = vec![None; k];

        let gkeys_owned: Option<Vec<u8>> = if t.key_col_byte != 0xFF {
            let kc = t.key_col_byte as usize;
            if kc >= k {
                return Err(PrismError::CorruptStream("skeleton key_col out of range"));
            }
            let key_vals = decode_column(&streams[base_s + kc], t.row_count, None)?;
            let gkeys = extract_group_keys(&key_vals)
                .ok_or(PrismError::CorruptStream("skeleton key_col extraction failed"))?;
            cols[kc] = Some(key_vals);
            Some(gkeys)
        } else {
            None
        };

        for c in 0..k {
            if cols[c].is_none() {
                cols[c] = Some(decode_column(
                    &streams[base_s + c],
                    t.row_count,
                    gkeys_owned.as_deref(),
                )?);
            }
        }
        tmpl_cols.push(cols.into_iter().map(|c| c.unwrap()).collect());
    }

    let mut out = Vec::new();
    if mode == MODE_JSON_OBJECTS {
        out.extend_from_slice(prefix);
    }

    let mut exc_cursor = 0usize;
    let mut tmpl_cursors = vec![0usize; num_templates];

    for (rec_idx, &tag) in tags.iter().enumerate() {
        if rec_idx > 0 {
            if mode == MODE_LINES {
                out.push(b'\n');
            } else if let Some(ref sep_list) = seps {
                out.extend_from_slice(&sep_list[rec_idx - 1]);
            }
        }
        if tag == 0 {
            if exc_cursor >= exceptions.len() {
                return Err(PrismError::CorruptStream("skeleton exception index overflow"));
            }
            out.extend_from_slice(&exceptions[exc_cursor]);
            exc_cursor += 1;
        } else {
            let ti = (tag - 1) as usize;
            if ti >= num_templates {
                return Err(PrismError::CorruptStream("skeleton template tag out of range"));
            }
            let row = tmpl_cursors[ti];
            if row >= templates[ti].row_count {
                return Err(PrismError::CorruptStream("skeleton template row overflow"));
            }
            tmpl_cursors[ti] += 1;
            let pieces = &templates[ti].pieces;
            let cols = &tmpl_cols[ti];
            for c in 0..cols.len() {
                out.extend_from_slice(pieces[c]);
                out.extend_from_slice(&cols[c][row]);
            }
            out.extend_from_slice(pieces[cols.len()]);
        }
    }

    if mode == MODE_JSON_OBJECTS {
        out.extend_from_slice(suffix);
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ndjson_and_json_array_roundtrip() {
        let mut ndjson = String::new();
        for i in 0..50 {
            ndjson.push_str(&format!(
                "{{\"ts\":{},\"service\":\"svc-{}\",\"latency_ms\":{:.2},\"ok\":true,\"path\":\"/v1/items/{}\"}}\n",
                1700000000 + i * 5,
                i % 4,
                12.34 + (i as f64) * 0.05,
                i
            ));
        }
        let streams = forward(ndjson.as_bytes()).expect("should match NDJSON");
        let rec = inverse(&streams).unwrap();
        assert_eq!(rec, ndjson.as_bytes());

        let mut arr = String::from("[\n");
        for i in 0..30 {
            if i > 0 {
                arr.push_str(",\n");
            }
            arr.push_str(&format!(
                "  {{\"id\": {}, \"user\": \"u_{}\", \"note\": \"a \\\"quoted\\\" {{val}}\", \"score\": {:.3}}}",
                1000 + i,
                i % 5,
                98.125 + (i as f64) * 0.001
            ));
        }
        arr.push_str("\n]\n");
        let streams2 = forward(arr.as_bytes()).expect("should match JSON array");
        let rec2 = inverse(&streams2).unwrap();
        assert_eq!(rec2, arr.as_bytes());
    }
}

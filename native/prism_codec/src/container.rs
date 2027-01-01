//! `.prsm` v2 container format, heterogeneous regime-change block splitter,
//! multi-core block scheduler, MDL tournament, streaming reader/writer API, and telemetry inspector.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::checksum::{crc32, crc32_update, frame_hash64, PrismError, Result};
use crate::cm::{self, CmProfile};
use crate::lz_rans;
use crate::transform::{self, TransformId};

pub const MAGIC: &[u8; 4] = b"PRSM";
pub const VERSION: u8 = 2;
pub const FLAG_STREAMING: u8 = 0x80;
pub const DEFAULT_BLOCK_SIZE: usize = 384 * 1024; // 384 KiB

/// Compression backend selected by the MDL tournament for a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BackendId {
    RawPassthrough = 0,
    LzRans = 1,
    CmArcLite = 2,
    CmArcUltra = 3,
}

impl BackendId {
    pub fn from_u8(v: u8) -> Result<Self> {
        match v {
            0 => Ok(BackendId::RawPassthrough),
            1 => Ok(BackendId::LzRans),
            2 => Ok(BackendId::CmArcLite),
            3 => Ok(BackendId::CmArcUltra),
            _ => Err(PrismError::CorruptStream("unknown backend ID")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BackendId::RawPassthrough => "RawPassthrough",
            BackendId::LzRans => "LZ-rANS",
            BackendId::CmArcLite => "CM-ARC-Lite",
            BackendId::CmArcUltra => "CM-ARC-Ultra",
        }
    }
}

/// Configuration options for PRISM compression.
#[derive(Debug, Clone)]
pub struct CompressOptions {
    /// Compression level: `1` (Fast LZ-rANS), `3` (Balanced CM-ARC Lite), `9` (Ultra CM-ARC).
    pub level: u8,
    /// Maximum independent block size in bytes (default: 384 KiB).
    pub block_size: usize,
    /// Number of worker threads (0 = auto-detect available parallelism).
    pub threads: usize,
}

impl Default for CompressOptions {
    fn default() -> Self {
        Self {
            level: 3,
            block_size: DEFAULT_BLOCK_SIZE,
            threads: 0,
        }
    }
}

impl CompressOptions {
    pub fn with_level(level: u8) -> Self {
        Self {
            level: level.clamp(1, 9),
            ..Self::default()
        }
    }
}

/// Per-block inspection telemetry stored inside the `.prsm` frame.
#[derive(Debug, Clone)]
pub struct BlockStats {
    pub index: usize,
    pub raw_size: usize,
    pub compressed_size: usize,
    pub transform: TransformId,
    pub backend: BackendId,
    pub stream_count: u16,
    pub crc32: u32,
}

/// Frame-level inspection telemetry.
#[derive(Debug, Clone)]
pub struct FrameStats {
    pub version: u8,
    pub level: u8,
    pub original_size: u64,
    pub compressed_size: usize,
    pub frame_hash: u64,
    pub blocks: Vec<BlockStats>,
}

struct EncodedBlock {
    raw_len: u32,
    transform: TransformId,
    backend: BackendId,
    stream_count: u16,
    crc32: u32,
    payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowRegime {
    is_binary: bool,
    printable_pct: u8,
    has_strong_stride: bool,
}

fn classify_window(win: &[u8]) -> WindowRegime {
    if win.is_empty() {
        return WindowRegime {
            is_binary: false,
            printable_pct: 100,
            has_strong_stride: false,
        };
    }
    let mut printable = 0usize;
    let mut ctrl = 0usize;
    for &b in win {
        if b == b'\n' || b == b'\t' || b == b'\r' || (0x20..=0x7E).contains(&b) || b >= 0x80 {
            printable += 1;
        } else {
            ctrl += 1;
        }
    }
    let is_binary = ctrl * 50 > win.len();
    let printable_pct = ((printable * 100) / win.len()) as u8;

    let mut has_strong_stride = false;
    if is_binary && win.len() >= 512 {
        let base_eq = win.windows(2).filter(|w| w[0] == w[1]).count() as f64 / (win.len() - 1) as f64;
        for &s in &[4usize, 8, 16] {
            let mut close = 0usize;
            let total = win.len() - s;
            for i in s..win.len() {
                let d = win[i].wrapping_sub(win[i - s]);
                if d <= 2 || d >= 254 {
                    close += 1;
                }
            }
            let ratio = close as f64 / total as f64;
            if ratio > 0.24 && ratio > base_eq + 0.08 {
                has_strong_stride = true;
                break;
            }
        }
    }

    WindowRegime {
        is_binary,
        printable_pct,
        has_strong_stride,
    }
}

/// Splits `input` into independent blocks, dynamically cutting at data-regime transitions
/// (e.g. float32 tensor -> ELF code, text -> binary) while respecting `max_block_size`.
pub fn split_into_blocks(input: &[u8], max_block_size: usize) -> Vec<&[u8]> {
    if input.is_empty() {
        return Vec::new();
    }
    let max_blk = max_block_size.max(4096);
    if input.len() <= 48 * 1024 {
        return input.chunks(max_blk).collect();
    }

    const WIN: usize = 8192;
    const MIN_SPLIT: usize = 32 * 1024;
    const MIN_TAIL: usize = 16 * 1024;

    let mut blocks = Vec::new();
    let mut start = 0usize;
    let n = input.len();

    while start < n {
        let limit = (start + max_blk).min(n);
        if limit - start < MIN_SPLIT + MIN_TAIL {
            blocks.push(&input[start..limit]);
            start = limit;
            continue;
        }

        let mut base_reg = classify_window(&input[start..(start + WIN).min(limit)]);
        let mut cut = limit;
        let mut pos = start + WIN;

        while pos + WIN <= limit {
            let reg = classify_window(&input[pos..pos + WIN]);
            let cur_len = pos - start;
            let rem = n - pos;
            let regime_flipped = reg.is_binary != base_reg.is_binary
                || reg.has_strong_stride != base_reg.has_strong_stride
                || reg.printable_pct.abs_diff(base_reg.printable_pct) >= 35;

            if regime_flipped && cur_len >= MIN_SPLIT && rem >= MIN_TAIL {
                cut = pos;
                break;
            }
            if cur_len < MIN_SPLIT {
                base_reg = reg;
            }
            pos += WIN;
        }

        blocks.push(&input[start..cut]);
        start = cut;
    }

    blocks
}

/// Compresses a single block using the ASTD + MDL Tournament across transforms and backends.
fn compress_block(block: &[u8], level: u8) -> EncodedBlock {
    let checksum = crc32(block);
    let raw_len = block.len() as u32;

    if block.is_empty() {
        return EncodedBlock {
            raw_len: 0,
            transform: TransformId::Raw,
            backend: BackendId::RawPassthrough,
            stream_count: 1,
            crc32: checksum,
            payload: Vec::new(),
        };
    }

    let (profile, candidates) = transform::generate_candidates(block, level);
    let lz_chain = match level {
        0..=2 => 16,
        3..=6 => 24,
        _ => 48,
    };

    // Stage 1: Evaluate all structural candidates rapidly via LZ-rANS v2
    struct EvalCand {
        cand_idx: usize,
        lz_payload: Vec<u8>,
    }

    let mut evals: Vec<EvalCand> = Vec::with_capacity(candidates.len());
    for (idx, cand) in candidates.iter().enumerate() {
        let lz_payload = lz_rans::compress_streams(&cand.streams, lz_chain);
        evals.push(EvalCand {
            cand_idx: idx,
            lz_payload,
        });
    }
    evals.sort_by_key(|e| e.lz_payload.len());

    let top_idx = evals[0].cand_idx;
    let mut best_transform = candidates[top_idx].id;
    let mut best_backend = BackendId::LzRans;
    let mut best_streams = candidates[top_idx].streams.len() as u16;
    let mut best_payload = evals[0].lz_payload.clone();

    // Stage 2: Neural-Logistic Context Mixing (CM-ARC v2) for level >= 3
    let looks_incompressible =
        best_payload.len() * 100 >= block.len() * 98 && profile.shannon_entropy > 7.85;

    if level >= 3 && !looks_incompressible {
        let cm_profile = if level >= 7 {
            CmProfile::Ultra
        } else {
            CmProfile::Lite
        };
        let cm_backend = match cm_profile {
            CmProfile::Lite => BackendId::CmArcLite,
            CmProfile::Ultra => BackendId::CmArcUltra,
        };

        let mut tested_cm: Vec<usize> = Vec::with_capacity(4);
        let mut try_cm = |cand_idx: usize,
                          best_t: &mut TransformId,
                          best_b: &mut BackendId,
                          best_s: &mut u16,
                          best_p: &mut Vec<u8>| {
            if tested_cm.contains(&cand_idx) {
                return;
            }
            tested_cm.push(cand_idx);
            let cand = &candidates[cand_idx];
            let cm_out = cm::compress_streams(&cand.streams, cm_profile);
            if cm_out.len() < best_p.len() {
                *best_t = cand.id;
                *best_b = cm_backend;
                *best_s = cand.streams.len() as u16;
                *best_p = cm_out;
            }
        };

        // Always test #1 LZ-rANS winner with CM-ARC
        try_cm(
            top_idx,
            &mut best_transform,
            &mut best_backend,
            &mut best_streams,
            &mut best_payload,
        );

        // If #1 was BwtMtf, CM-ARC often excels even more on LexDict or Raw directly (intact sequential contexts!)
        if candidates[top_idx].id == TransformId::BwtMtf {
            if let Some(non_bwt) = evals.iter().find(|e| candidates[e.cand_idx].id != TransformId::BwtMtf) {
                try_cm(
                    non_bwt.cand_idx,
                    &mut best_transform,
                    &mut best_backend,
                    &mut best_streams,
                    &mut best_payload,
                );
            }
        }

        // At Ultra level (>= 7), also test #2 (if within 35% of #1) and Raw/LexDict if distinct
        if level >= 7 {
            if evals.len() >= 2 && evals[1].lz_payload.len() * 100 <= evals[0].lz_payload.len() * 135 {
                try_cm(
                    evals[1].cand_idx,
                    &mut best_transform,
                    &mut best_backend,
                    &mut best_streams,
                    &mut best_payload,
                );
            }
            if candidates[top_idx].id == TransformId::BwtMtf {
                for &pref_id in &[TransformId::LexDict, TransformId::Raw] {
                    if let Some(pos) = candidates.iter().position(|c| c.id == pref_id) {
                        try_cm(
                            pos,
                            &mut best_transform,
                            &mut best_backend,
                            &mut best_streams,
                            &mut best_payload,
                        );
                    }
                }
            }
        }
    }

    // Stage 3: Strict Non-Expansion Guarantee
    if best_payload.len() >= block.len() {
        return EncodedBlock {
            raw_len,
            transform: TransformId::Raw,
            backend: BackendId::RawPassthrough,
            stream_count: 1,
            crc32: checksum,
            payload: block.to_vec(),
        };
    }

    EncodedBlock {
        raw_len,
        transform: best_transform,
        backend: best_backend,
        stream_count: best_streams,
        crc32: checksum,
        payload: best_payload,
    }
}

/// Decompresses a single block and verifies its CRC32 checksum.
fn decompress_block(
    raw_len: usize,
    transform: TransformId,
    backend: BackendId,
    expected_crc: u32,
    payload: &[u8],
) -> Result<Vec<u8>> {
    let raw = match backend {
        BackendId::RawPassthrough => {
            if payload.len() != raw_len {
                return Err(PrismError::CorruptStream("raw block length mismatch"));
            }
            payload.to_vec()
        }
        BackendId::LzRans => {
            let streams = lz_rans::decompress_streams(payload)?;
            transform::inverse_transform(transform, &streams)?
        }
        BackendId::CmArcLite | BackendId::CmArcUltra => {
            let streams = cm::decompress_streams(payload)?;
            transform::inverse_transform(transform, &streams)?
        }
    };

    if raw.len() != raw_len {
        return Err(PrismError::CorruptStream("decompressed block size mismatch"));
    }

    let actual_crc = crc32(&raw);
    if actual_crc != expected_crc {
        return Err(PrismError::ChecksumMismatch {
            expected: expected_crc as u64,
            actual: actual_crc as u64,
            context: "block CRC32",
        });
    }

    Ok(raw)
}

fn resolve_threads(requested: usize) -> usize {
    if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    }
}

fn encode_chunks_parallel(chunks: &[&[u8]], level: u8, threads: usize) -> Vec<EncodedBlock> {
    let num_blocks = chunks.len();
    let t = threads.min(num_blocks.max(1));
    if num_blocks <= 1 || t <= 1 {
        return chunks.iter().map(|c| compress_block(c, level)).collect();
    }

    let next_idx = AtomicUsize::new(0);
    let results: Vec<Mutex<Option<EncodedBlock>>> =
        (0..num_blocks).map(|_| Mutex::new(None)).collect();

    std::thread::scope(|s| {
        for _ in 0..t {
            let chunks_ref = chunks;
            let next_ref = &next_idx;
            let res_ref = &results;
            s.spawn(move || loop {
                let i = next_ref.fetch_add(1, Ordering::Relaxed);
                if i >= chunks_ref.len() {
                    break;
                }
                let enc = compress_block(chunks_ref[i], level);
                *res_ref[i].lock().unwrap() = Some(enc);
            });
        }
    });

    results
        .into_iter()
        .map(|m| m.into_inner().unwrap().unwrap())
        .collect()
}

/// Compresses `input` in memory into a complete `.prsm` v2 frame.
pub fn compress(input: &[u8], opts: &CompressOptions) -> Vec<u8> {
    let level = opts.level.clamp(1, 9);
    let chunks = split_into_blocks(input, opts.block_size);
    let threads = resolve_threads(opts.threads);
    let encoded_blocks = encode_chunks_parallel(&chunks, level, threads);

    let hash = frame_hash64(input);
    let total_payload: usize = encoded_blocks.iter().map(|b| 16 + b.payload.len()).sum();
    let mut out = Vec::with_capacity(26 + total_payload);

    // 26-byte frame header
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.push(level);
    out.extend_from_slice(&(input.len() as u64).to_le_bytes());
    out.extend_from_slice(&(encoded_blocks.len() as u32).to_le_bytes());
    out.extend_from_slice(&hash.to_le_bytes());

    for blk in encoded_blocks {
        out.extend_from_slice(&blk.raw_len.to_le_bytes());
        out.extend_from_slice(&(blk.payload.len() as u32).to_le_bytes());
        out.push(blk.transform as u8);
        out.push(blk.backend as u8);
        out.extend_from_slice(&blk.stream_count.to_le_bytes());
        out.extend_from_slice(&blk.crc32.to_le_bytes());
        out.extend_from_slice(&blk.payload);
    }

    out
}

/// Compresses an arbitrary `Read` stream to a `Write` sink in bounded memory using streaming `.prsm` v2 framing.
/// Returns `(bytes_read, bytes_written)`.
pub fn compress_stream<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    opts: &CompressOptions,
) -> Result<(u64, u64)> {
    let level = opts.level.clamp(1, 9);
    let block_size = opts.block_size.max(4096);
    let threads = resolve_threads(opts.threads);
    let batch_cap = block_size.saturating_mul(threads.clamp(1, 8));

    // Write 26-byte streaming frame header (`FLAG_STREAMING` set)
    let mut hdr = [0u8; 26];
    hdr[0..4].copy_from_slice(MAGIC);
    hdr[4] = VERSION;
    hdr[5] = level | FLAG_STREAMING;
    writer.write_all(&hdr)?;

    let mut total_in = 0u64;
    let mut total_out = 26u64;
    let mut rolling_crc = 0u32;
    let mut buf = vec![0u8; batch_cap];

    loop {
        let mut filled = 0usize;
        while filled < batch_cap {
            let n = reader.read(&mut buf[filled..batch_cap])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled == 0 {
            break;
        }
        let slice = &buf[..filled];
        total_in += filled as u64;
        rolling_crc = crc32_update(rolling_crc, slice);

        let chunks = split_into_blocks(slice, block_size);
        let encoded = encode_chunks_parallel(&chunks, level, threads);

        for blk in encoded {
            let mut bh = [0u8; 16];
            bh[0..4].copy_from_slice(&blk.raw_len.to_le_bytes());
            bh[4..8].copy_from_slice(&(blk.payload.len() as u32).to_le_bytes());
            bh[8] = blk.transform as u8;
            bh[9] = blk.backend as u8;
            bh[10..12].copy_from_slice(&blk.stream_count.to_le_bytes());
            bh[12..16].copy_from_slice(&blk.crc32.to_le_bytes());
            writer.write_all(&bh)?;
            writer.write_all(&blk.payload)?;
            total_out += 16 + blk.payload.len() as u64;
        }
    }

    // Write streaming EOF sentinel (`raw_len == 0`) + 12-byte trailer (`total_in: u64`, `rolling_crc: u32`)
    let mut trailer = [0u8; 16];
    trailer[0..4].copy_from_slice(&0u32.to_le_bytes());
    trailer[4..12].copy_from_slice(&total_in.to_le_bytes());
    trailer[12..16].copy_from_slice(&rolling_crc.to_le_bytes());
    writer.write_all(&trailer)?;
    writer.flush()?;
    total_out += 16;

    Ok((total_in, total_out))
}

struct ParsedBlock<'a> {
    raw_len: usize,
    transform: TransformId,
    backend: BackendId,
    stream_count: u16,
    crc32: u32,
    payload: &'a [u8],
}

struct ParsedFrame<'a> {
    version: u8,
    level: u8,
    is_streaming: bool,
    orig_size: u64,
    frame_hash: u64,
    blocks: Vec<ParsedBlock<'a>>,
}

fn parse_frame<'a>(data: &'a [u8]) -> Result<ParsedFrame<'a>> {
    if data.len() < 26 {
        return Err(PrismError::TruncatedInput("PRISM frame header"));
    }
    if &data[0..4] != MAGIC {
        return Err(PrismError::InvalidMagic);
    }
    let version = data[4];
    if version != VERSION {
        return Err(PrismError::UnsupportedVersion(version));
    }
    let level_flags = data[5];
    let is_streaming = (level_flags & FLAG_STREAMING) != 0;
    let level = level_flags & !FLAG_STREAMING;

    let mut pos = 26usize;
    let mut blocks = Vec::new();

    if is_streaming {
        loop {
            if pos + 4 > data.len() {
                return Err(PrismError::TruncatedInput("streaming block raw_len"));
            }
            let raw_len = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            if raw_len == 0 {
                pos += 4;
                if pos + 12 != data.len() {
                    return Err(PrismError::CorruptStream("streaming trailer length mismatch"));
                }
                let orig_size = u64::from_le_bytes(data[pos..pos + 8].try_into().unwrap());
                let stream_crc = u32::from_le_bytes(data[pos + 8..pos + 12].try_into().unwrap());
                return Ok(ParsedFrame {
                    version,
                    level,
                    is_streaming: true,
                    orig_size,
                    frame_hash: stream_crc as u64,
                    blocks,
                });
            }
            if pos + 16 > data.len() {
                return Err(PrismError::TruncatedInput("streaming block header"));
            }
            let comp_len = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let transform = TransformId::from_u8(data[pos + 8])?;
            let backend = BackendId::from_u8(data[pos + 9])?;
            let stream_count = u16::from_le_bytes(data[pos + 10..pos + 12].try_into().unwrap());
            let blk_crc = u32::from_le_bytes(data[pos + 12..pos + 16].try_into().unwrap());
            pos += 16;
            if pos + comp_len > data.len() {
                return Err(PrismError::TruncatedInput("streaming block payload"));
            }
            blocks.push(ParsedBlock {
                raw_len,
                transform,
                backend,
                stream_count,
                crc32: blk_crc,
                payload: &data[pos..pos + comp_len],
            });
            pos += comp_len;
        }
    } else {
        let orig_size = u64::from_le_bytes(data[6..14].try_into().unwrap());
        let block_count = u32::from_le_bytes(data[14..18].try_into().unwrap()) as usize;
        let frame_hash = u64::from_le_bytes(data[18..26].try_into().unwrap());
        blocks.reserve(block_count);

        for _ in 0..block_count {
            if pos + 16 > data.len() {
                return Err(PrismError::TruncatedInput("PRISM block header"));
            }
            let raw_len = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            let comp_len = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let transform = TransformId::from_u8(data[pos + 8])?;
            let backend = BackendId::from_u8(data[pos + 9])?;
            let stream_count = u16::from_le_bytes(data[pos + 10..pos + 12].try_into().unwrap());
            let blk_crc = u32::from_le_bytes(data[pos + 12..pos + 16].try_into().unwrap());
            pos += 16;

            if pos + comp_len > data.len() {
                return Err(PrismError::TruncatedInput("PRISM block payload"));
            }
            blocks.push(ParsedBlock {
                raw_len,
                transform,
                backend,
                stream_count,
                crc32: blk_crc,
                payload: &data[pos..pos + comp_len],
            });
            pos += comp_len;
        }

        if pos != data.len() {
            return Err(PrismError::CorruptStream("trailing bytes after PRISM frame"));
        }

        Ok(ParsedFrame {
            version,
            level,
            is_streaming: false,
            orig_size,
            frame_hash,
            blocks,
        })
    }
}

/// Decompresses a `.prsm` v2 frame (standard or streaming) back into exact original bytes.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    let frame = parse_frame(data)?;
    let num_blocks = frame.blocks.len();
    let threads = resolve_threads(0).min(num_blocks.max(1));

    let decoded_blocks: Vec<Vec<u8>> = if num_blocks <= 1 || threads <= 1 {
        let mut out_blocks = Vec::with_capacity(num_blocks);
        for b in &frame.blocks {
            out_blocks.push(decompress_block(
                b.raw_len,
                b.transform,
                b.backend,
                b.crc32,
                b.payload,
            )?);
        }
        out_blocks
    } else {
        let next_idx = AtomicUsize::new(0);
        let results: Vec<Mutex<Option<Result<Vec<u8>>>>> =
            (0..num_blocks).map(|_| Mutex::new(None)).collect();

        std::thread::scope(|s| {
            for _ in 0..threads {
                let blocks_ref = &frame.blocks;
                let next_ref = &next_idx;
                let res_ref = &results;
                s.spawn(move || loop {
                    let i = next_ref.fetch_add(1, Ordering::Relaxed);
                    if i >= blocks_ref.len() {
                        break;
                    }
                    let b = &blocks_ref[i];
                    let dec = decompress_block(
                        b.raw_len,
                        b.transform,
                        b.backend,
                        b.crc32,
                        b.payload,
                    );
                    *res_ref[i].lock().unwrap() = Some(dec);
                });
            }
        });

        let mut out_blocks = Vec::with_capacity(num_blocks);
        for m in results {
            out_blocks.push(m.into_inner().unwrap().unwrap()?);
        }
        out_blocks
    };

    let mut out = Vec::with_capacity(frame.orig_size as usize);
    for blk in decoded_blocks {
        out.extend_from_slice(&blk);
    }

    if out.len() as u64 != frame.orig_size {
        return Err(PrismError::CorruptStream("frame original size mismatch"));
    }

    if frame.is_streaming {
        let actual_crc = crc32(&out) as u64;
        if actual_crc != frame.frame_hash {
            return Err(PrismError::ChecksumMismatch {
                expected: frame.frame_hash,
                actual: actual_crc,
                context: "streaming frame CRC32",
            });
        }
    } else {
        let actual_hash = frame_hash64(&out);
        if actual_hash != frame.frame_hash {
            return Err(PrismError::ChecksumMismatch {
                expected: frame.frame_hash,
                actual: actual_hash,
                context: "frame 64-bit integrity hash",
            });
        }
    }

    Ok(out)
}

/// Decompresses any `.prsm` v2 frame (standard or streaming) from a `Read` stream to a `Write` sink.
/// Returns total decompressed bytes written.
pub fn decompress_stream<R: Read, W: Write>(reader: &mut R, writer: &mut W) -> Result<u64> {
    let mut hdr = [0u8; 26];
    reader.read_exact(&mut hdr)?;
    if &hdr[0..4] != MAGIC {
        return Err(PrismError::InvalidMagic);
    }
    let version = hdr[4];
    if version != VERSION {
        return Err(PrismError::UnsupportedVersion(version));
    }
    let is_streaming = (hdr[5] & FLAG_STREAMING) != 0;

    if !is_streaming {
        // Standard frame: read remainder and leverage parallel decompress
        let mut full = Vec::with_capacity(64 * 1024);
        full.extend_from_slice(&hdr);
        reader.read_to_end(&mut full)?;
        let out = decompress(&full)?;
        writer.write_all(&out)?;
        writer.flush()?;
        return Ok(out.len() as u64);
    }

    // True bounded-memory streaming decode block-by-block
    let mut total_out = 0u64;
    let mut rolling_crc = 0u32;
    let mut raw_len_buf = [0u8; 4];

    loop {
        reader.read_exact(&mut raw_len_buf)?;
        let raw_len = u32::from_le_bytes(raw_len_buf) as usize;
        if raw_len == 0 {
            let mut trailer = [0u8; 12];
            reader.read_exact(&mut trailer)?;
            let expected_size = u64::from_le_bytes(trailer[0..8].try_into().unwrap());
            let expected_crc = u32::from_le_bytes(trailer[8..12].try_into().unwrap());
            if total_out != expected_size {
                return Err(PrismError::CorruptStream("streaming total size mismatch"));
            }
            if rolling_crc != expected_crc {
                return Err(PrismError::ChecksumMismatch {
                    expected: expected_crc as u64,
                    actual: rolling_crc as u64,
                    context: "streaming frame CRC32",
                });
            }
            writer.flush()?;
            return Ok(total_out);
        }

        let mut rest = [0u8; 12];
        reader.read_exact(&mut rest)?;
        let comp_len = u32::from_le_bytes(rest[0..4].try_into().unwrap()) as usize;
        let transform = TransformId::from_u8(rest[4])?;
        let backend = BackendId::from_u8(rest[5])?;
        let blk_crc = u32::from_le_bytes(rest[8..12].try_into().unwrap());

        let mut payload = vec![0u8; comp_len];
        reader.read_exact(&mut payload)?;

        let decoded = decompress_block(raw_len, transform, backend, blk_crc, &payload)?;
        rolling_crc = crc32_update(rolling_crc, &decoded);
        total_out += decoded.len() as u64;
        writer.write_all(&decoded)?;
    }
}

/// Inspects a `.prsm` frame without decompressing payloads, returning full per-block telemetry.
pub fn inspect(data: &[u8]) -> Result<FrameStats> {
    let frame = parse_frame(data)?;
    let blocks = frame
        .blocks
        .into_iter()
        .enumerate()
        .map(|(index, b)| BlockStats {
            index,
            raw_size: b.raw_len,
            compressed_size: b.payload.len(),
            transform: b.transform,
            backend: b.backend,
            stream_count: b.stream_count,
            crc32: b.crc32,
        })
        .collect();

    Ok(FrameStats {
        version: frame.version,
        level: frame.level,
        original_size: frame.orig_size,
        compressed_size: data.len(),
        frame_hash: frame.frame_hash,
        blocks,
    })
}

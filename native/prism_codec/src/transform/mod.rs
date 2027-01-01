//! ASTD (Adaptive Structural Tensor/Stream Decomposition) dispatcher & block profiler (v0.2.0).
//!
//! Profiles an input block in `O(sample)` and generates a targeted shortlist of bijective
//! structural transform candidates for the MDL tournament.

pub mod binary_stride;
pub mod bwt;
pub mod column;
pub mod json_skeleton;
pub mod lex_dict;
pub mod tabular;

use crate::checksum::{PrismError, Result};

/// Unique identifier for every bijective structural transform in PRISM v0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TransformId {
    Raw = 0,
    SkeletonColumnar = 1,
    RecordColumnar = 2,
    LexDict = 3,
    ByteShuffle2 = 4,
    ByteShuffle4 = 5,
    ByteShuffle8 = 6,
    StrideDelta2 = 7,
    StrideDelta4 = 8,
    StrideDelta8 = 9,
    X86Bcj = 10,
    ByteShuffle16 = 11,
    StrideDelta16 = 12,
    BwtMtf = 13,
    Float32Pred1 = 14,
    Float32Pred4 = 15,
}

impl TransformId {
    pub fn from_u8(v: u8) -> Result<Self> {
        match v {
            0 => Ok(TransformId::Raw),
            1 => Ok(TransformId::SkeletonColumnar),
            2 => Ok(TransformId::RecordColumnar),
            3 => Ok(TransformId::LexDict),
            4 => Ok(TransformId::ByteShuffle2),
            5 => Ok(TransformId::ByteShuffle4),
            6 => Ok(TransformId::ByteShuffle8),
            7 => Ok(TransformId::StrideDelta2),
            8 => Ok(TransformId::StrideDelta4),
            9 => Ok(TransformId::StrideDelta8),
            10 => Ok(TransformId::X86Bcj),
            11 => Ok(TransformId::ByteShuffle16),
            12 => Ok(TransformId::StrideDelta16),
            13 => Ok(TransformId::BwtMtf),
            14 => Ok(TransformId::Float32Pred1),
            15 => Ok(TransformId::Float32Pred4),
            _ => Err(PrismError::CorruptStream("unknown transform ID")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TransformId::Raw => "Raw",
            TransformId::SkeletonColumnar => "SkeletonColumnar",
            TransformId::RecordColumnar => "RecordColumnar",
            TransformId::LexDict => "LexDict",
            TransformId::ByteShuffle2 => "ByteShuffle2",
            TransformId::ByteShuffle4 => "ByteShuffle4",
            TransformId::ByteShuffle8 => "ByteShuffle8",
            TransformId::StrideDelta2 => "StrideDelta2",
            TransformId::StrideDelta4 => "StrideDelta4",
            TransformId::StrideDelta8 => "StrideDelta8",
            TransformId::X86Bcj => "X86Bcj",
            TransformId::ByteShuffle16 => "ByteShuffle16",
            TransformId::StrideDelta16 => "StrideDelta16",
            TransformId::BwtMtf => "BwtMtf",
            TransformId::Float32Pred1 => "Float32Pred1",
            TransformId::Float32Pred4 => "Float32Pred4",
        }
    }
}

/// Output of a forward structural transform: its ID and 1+ homogeneous sub-streams.
#[derive(Debug, Clone)]
pub struct TransformedBlock {
    pub id: TransformId,
    pub streams: Vec<Vec<u8>>,
}

/// Fast statistical profile of a block used to select relevant transform candidates.
#[derive(Debug, Clone, Copy)]
pub struct BlockProfile {
    pub shannon_entropy: f64,
    pub printable_ratio: f64,
    pub newline_count: usize,
    pub has_braces_and_colons: bool,
    pub has_x86_calls: bool,
    pub is_binary: bool,
    pub best_stride: Option<usize>,
}

/// Computes an O(sample) profile of `input` (first 16 KB).
pub fn profile_block(input: &[u8]) -> BlockProfile {
    let sample = &input[..input.len().min(16384)];
    if sample.is_empty() {
        return BlockProfile {
            shannon_entropy: 0.0,
            printable_ratio: 1.0,
            newline_count: 0,
            has_braces_and_colons: false,
            has_x86_calls: false,
            is_binary: false,
            best_stride: None,
        };
    }

    let mut counts = [0u32; 256];
    let mut printable = 0usize;
    let mut newlines = 0usize;
    let mut braces = 0usize;
    let mut colons_or_eq = 0usize;
    let mut call_jmp_count = 0usize;

    for &b in sample {
        counts[b as usize] += 1;
        if b == b'\n' {
            newlines += 1;
            printable += 1;
        } else if (0x20..=0x7E).contains(&b) || b == b'\t' || b == b'\r' || b >= 0x80 {
            printable += 1;
        }
        if b == b'{' || b == b'}' {
            braces += 1;
        }
        if b == b':' || b == b'=' {
            colons_or_eq += 1;
        }
        if b == 0xE8 || b == 0xE9 {
            call_jmp_count += 1;
        }
    }

    let n = sample.len() as f64;
    let mut entropy = 0.0f64;
    for &c in &counts {
        if c > 0 {
            let p = (c as f64) / n;
            entropy -= p * p.log2();
        }
    }

    // Check stride byte-lane autocorrelation (for float32/float64/PCM/multi-channel binary structs)
    let mut best_stride = None;
    let mut best_score = 0.0f64;
    if sample.len() >= 256 {
        let base_eq = sample
            .windows(2)
            .filter(|w| w[0] == w[1])
            .count() as f64
            / (sample.len() - 1) as f64;

        for &s in &[2usize, 4, 8, 16] {
            let mut eq_or_close = 0usize;
            let total = sample.len() - s;
            for i in s..sample.len() {
                let d = sample[i].wrapping_sub(sample[i - s]);
                if d <= 2 || d >= 254 {
                    eq_or_close += 1;
                }
            }
            let ratio = (eq_or_close as f64) / (total as f64);
            if ratio > 0.20 && ratio > base_eq + 0.06 && ratio > best_score {
                best_score = ratio;
                best_stride = Some(s);
            }
        }
    }

    let mut ctrl_bytes = 0usize;
    for b in 0..32u8 {
        if b != b'\t' && b != b'\n' && b != b'\r' {
            ctrl_bytes += counts[b as usize] as usize;
        }
    }
    let is_binary = ctrl_bytes * 50 > sample.len(); // > 2% non-text control bytes

    BlockProfile {
        shannon_entropy: entropy,
        printable_ratio: (printable as f64) / n,
        newline_count: newlines,
        has_braces_and_colons: (braces >= 6 && colons_or_eq >= 6) || (newlines >= 8 && colons_or_eq >= 16),
        has_x86_calls: is_binary && call_jmp_count >= 16,
        is_binary,
        best_stride: if is_binary { best_stride } else { None },
    }
}

/// Generates candidate `TransformedBlock`s for the block according to its statistical profile and level.
pub fn generate_candidates(input: &[u8], level: u8) -> (BlockProfile, Vec<TransformedBlock>) {
    let profile = profile_block(input);
    let mut candidates = Vec::new();

    // Always include Raw baseline
    candidates.push(TransformedBlock {
        id: TransformId::Raw,
        streams: vec![input.to_vec()],
    });

    // Skip transforms on tiny blocks or near-random high-entropy data without binary structure
    if input.len() < 128
        || (profile.shannon_entropy > 7.92 && profile.best_stride.is_none() && !profile.has_x86_calls)
    {
        return (profile, candidates);
    }

    // 1. Structural JSON / NDJSON / key=value skeleton transposition
    if profile.has_braces_and_colons {
        if let Some(streams) = json_skeleton::forward(input) {
            candidates.push(TransformedBlock {
                id: TransformId::SkeletonColumnar,
                streams,
            });
        }
    }

    // 2. Tabular CSV / TSV / pipe / space-delimited log transposition
    if profile.newline_count >= 10 {
        if let Some(streams) = tabular::forward(input) {
            candidates.push(TransformedBlock {
                id: TransformId::RecordColumnar,
                streams,
            });
        }
    }

    // 3. Dynamic Lexical / Subword / UTF-8 Dictionary Compaction
    if profile.printable_ratio > 0.75 {
        if let Some(streams) = lex_dict::forward(input) {
            candidates.push(TransformedBlock {
                id: TransformId::LexDict,
                streams,
            });
        }
    }

    let has_columnar = candidates.iter().any(|c| {
        matches!(
            c.id,
            TransformId::SkeletonColumnar | TransformId::RecordColumnar
        )
    });

    // 4. Sentinel BWT + MTF (skip at level 1 if columnar structure already matched for max speed)
    if (level >= 3 || !has_columnar)
        && (profile.printable_ratio > 0.70 || profile.shannon_entropy < 6.8)
        && input.len() <= 512 * 1024
    {
        if let Some(streams) = bwt::forward(input) {
            candidates.push(TransformedBlock {
                id: TransformId::BwtMtf,
                streams,
            });
        }
    }

    // 5. Binary Stride Shuffle / Delta Shuffle + Float32 Predictive Coding
    if let Some(s) = profile.best_stride {
        let (shuf_id, delta_id) = match s {
            2 => (TransformId::ByteShuffle2, TransformId::StrideDelta2),
            4 => (TransformId::ByteShuffle4, TransformId::StrideDelta4),
            8 => (TransformId::ByteShuffle8, TransformId::StrideDelta8),
            _ => (TransformId::ByteShuffle16, TransformId::StrideDelta16),
        };
        candidates.push(TransformedBlock {
            id: shuf_id,
            streams: binary_stride::byte_shuffle_forward(input, s),
        });
        candidates.push(TransformedBlock {
            id: delta_id,
            streams: binary_stride::stride_delta_forward(input, s),
        });
        if level >= 3 && s != 4 {
            candidates.push(TransformedBlock {
                id: TransformId::ByteShuffle4,
                streams: binary_stride::byte_shuffle_forward(input, 4),
            });
            candidates.push(TransformedBlock {
                id: TransformId::StrideDelta4,
                streams: binary_stride::stride_delta_forward(input, 4),
            });
        }
        if level >= 3 && s != 16 {
            candidates.push(TransformedBlock {
                id: TransformId::ByteShuffle16,
                streams: binary_stride::byte_shuffle_forward(input, 16),
            });
            candidates.push(TransformedBlock {
                id: TransformId::StrideDelta16,
                streams: binary_stride::stride_delta_forward(input, 16),
            });
        }
        // IEEE-754 Float32 predictive total-order transform (1-channel and 4-channel)
        if input.len() >= 256 {
            candidates.push(TransformedBlock {
                id: TransformId::Float32Pred1,
                streams: binary_stride::float32_pred_forward(input, 1),
            });
            candidates.push(TransformedBlock {
                id: TransformId::Float32Pred4,
                streams: binary_stride::float32_pred_forward(input, 4),
            });
        }
    } else if profile.is_binary && profile.shannon_entropy < 7.90 && input.len() >= 256 {
        if level >= 3 {
            candidates.push(TransformedBlock {
                id: TransformId::ByteShuffle4,
                streams: binary_stride::byte_shuffle_forward(input, 4),
            });
            candidates.push(TransformedBlock {
                id: TransformId::StrideDelta4,
                streams: binary_stride::stride_delta_forward(input, 4),
            });
            candidates.push(TransformedBlock {
                id: TransformId::Float32Pred1,
                streams: binary_stride::float32_pred_forward(input, 1),
            });
            candidates.push(TransformedBlock {
                id: TransformId::Float32Pred4,
                streams: binary_stride::float32_pred_forward(input, 4),
            });
        }
    }

    // 6. Extended x86-64 Call/Jump Filter (0xE8, 0xE9, 0x0F 0x80..=0x8F)
    if profile.has_x86_calls {
        candidates.push(TransformedBlock {
            id: TransformId::X86Bcj,
            streams: binary_stride::x86_bcj_forward(input),
        });
    }

    (profile, candidates)
}

/// Applies the exact inverse of `id` to `streams`, returning the reconstructed raw block.
pub fn inverse_transform(id: TransformId, streams: &[Vec<u8>]) -> Result<Vec<u8>> {
    match id {
        TransformId::Raw => {
            if streams.len() != 1 {
                return Err(PrismError::CorruptStream("Raw transform expects 1 stream"));
            }
            Ok(streams[0].clone())
        }
        TransformId::SkeletonColumnar => json_skeleton::inverse(streams),
        TransformId::RecordColumnar => tabular::inverse(streams),
        TransformId::LexDict => lex_dict::inverse(streams),
        TransformId::ByteShuffle2 => binary_stride::byte_shuffle_inverse(streams, 2),
        TransformId::ByteShuffle4 => binary_stride::byte_shuffle_inverse(streams, 4),
        TransformId::ByteShuffle8 => binary_stride::byte_shuffle_inverse(streams, 8),
        TransformId::StrideDelta2 => binary_stride::stride_delta_inverse(streams, 2),
        TransformId::StrideDelta4 => binary_stride::stride_delta_inverse(streams, 4),
        TransformId::StrideDelta8 => binary_stride::stride_delta_inverse(streams, 8),
        TransformId::X86Bcj => binary_stride::x86_bcj_inverse(streams),
        TransformId::ByteShuffle16 => binary_stride::byte_shuffle_inverse(streams, 16),
        TransformId::StrideDelta16 => binary_stride::stride_delta_inverse(streams, 16),
        TransformId::BwtMtf => bwt::inverse(streams),
        TransformId::Float32Pred1 => binary_stride::float32_pred_inverse(streams, 1),
        TransformId::Float32Pred4 => binary_stride::float32_pred_inverse(streams, 4),
    }
}

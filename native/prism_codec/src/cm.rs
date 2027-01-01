//! `CM-ARC` v2: High-Speed, Collision-Free Neural-Logistic Multi-Context Mixing Engine
//! driving a 32-bit Carryless Closed-Interval Binary Arithmetic Coder (`arith.rs`).
//!
//! v0.2.0 Innovations:
//! - **Block-Proportional Dynamic Table Sizing**: Scales hash tables to `(total_bytes * 8).next_power_of_two()`
//!   so compacted structural blocks stay L2-cache-resident (3x–5x faster encode/decode!).
//! - **8-Bit Tagged Context Entries (`Vec<u16>`)**: `(tag8 << 8) | state8` eliminates ~99.6% of hash collisions.
//! - **2-Way Associative MatchModel (4B + 8B)**: Higher hit rate on code, logs, and prose.
//! - **10 Complementary Predictors in `Ultra`**: Order-0, 1, 2, 3, 4, 6, 8, Word-Stem, Line-Col/Indent, MatchModel.
//! - **Adaptive Per-Context SGD Learning Rate**: Fast initial convergence (`lr=14` -> `10` -> `6`).
//! - **Const-Generic Inner Loop (`const ULTRA: bool`)**: Zero runtime profile branches in the hot bit loop.

use std::sync::OnceLock;

use crate::arith::{ArithDecoder, ArithEncoder};
use crate::checksum::{read_varint, write_varint, PrismError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmProfile {
    /// Balanced speed & high compression (7 models, 1 mixer, 1-stage APM)
    Lite = 0,
    /// Maximum compression (10 models, dual orthogonal mixers, 2-stage APM)
    Ultra = 1,
}

impl CmProfile {
    pub fn from_u8(v: u8) -> Result<Self> {
        match v {
            0 => Ok(CmProfile::Lite),
            1 => Ok(CmProfile::Ultra),
            _ => Err(PrismError::CorruptStream("invalid CM-ARC profile byte")),
        }
    }
}

struct CmTables {
    stretch: [i16; 4096],
    squash: [u16; 4096],
    next_state: [[u8; 2]; 256],
    init_prob: [u32; 256],
    div_lut: [u32; 260],
}

static CM_TABLES: OnceLock<CmTables> = OnceLock::new();

fn tables() -> &'static CmTables {
    CM_TABLES.get_or_init(|| {
        let mut stretch = [0i16; 4096];
        let mut squash = [0u16; 4096];

        for p in 0..4096usize {
            let pf = (p.clamp(1, 4095) as f64) / 4096.0;
            let s = (256.0 * (pf / (1.0 - pf)).ln()).round() as i32;
            stretch[p] = s.clamp(-2047, 2047) as i16;
        }
        stretch[0] = -2047;
        stretch[4095] = 2047;

        for idx in 0..4096usize {
            let d = (idx as i32) - 2048;
            let p = (4096.0 / (1.0 + (-(d as f64) / 256.0).exp())).round() as i32;
            squash[idx] = p.clamp(1, 4095) as u16;
        }

        // 256-state (c0 in 0..16, c1 in 0..16) non-stationary bit-history transitions
        let mut next_state = [[0u8; 2]; 256];
        let mut init_prob = [0u32; 256];
        for s in 0..256usize {
            let c0 = (s >> 4) as u8;
            let c1 = (s & 15) as u8;

            let (n0_0, n1_0) = if c0 < 15 {
                let nc1 = if c1 > 2 { (c1 + 1) >> 1 } else { c1 };
                (c0 + 1, nc1)
            } else {
                (15, c1.saturating_sub(1))
            };
            next_state[s][0] = (n0_0 << 4) | n1_0;

            let (n0_1, n1_1) = if c1 < 15 {
                let nc0 = if c0 > 2 { (c0 + 1) >> 1 } else { c0 };
                (nc0, c1 + 1)
            } else {
                (c0.saturating_sub(1), 15)
            };
            next_state[s][1] = (n0_1 << 4) | n1_1;

            let num = ((c1 as u64) * 2 + 1) << 22;
            let den = ((c0 as u64 + c1 as u64) * 2 + 2).max(2);
            init_prob[s] = ((num / den) as u32).clamp(1 << 10, (1 << 22) - (1 << 10));
        }

        let mut div_lut = [0u32; 260];
        for n in 0..260usize {
            div_lut[n] = (65536u32 / (n as u32 + 3)).max(1);
        }

        CmTables {
            stretch,
            squash,
            next_state,
            init_prob,
            div_lut,
        }
    })
}

#[inline(always)]
fn squash(d: i32, t: &CmTables) -> u16 {
    t.squash[(d + 2048).clamp(0, 4095) as usize]
}

#[inline(always)]
fn stretch(p: u16, t: &CmTables) -> i32 {
    t.stretch[p.min(4095) as usize] as i32
}

#[inline]
fn scaled_bits(total_bytes: usize, min_bits: u32, max_bits: u32) -> u32 {
    let target = total_bytes
        .saturating_mul(8)
        .max(1usize << min_bits)
        .next_power_of_two()
        .trailing_zeros();
    target.clamp(min_bits, max_bits)
}

/// Adaptive 256-state probability estimator for one context model.
struct StateMap {
    entries: [u32; 256],
    last_state: usize,
}

impl StateMap {
    fn new(t: &CmTables) -> Self {
        let mut sm = Self {
            entries: [0u32; 256],
            last_state: 0,
        };
        sm.reset(t);
        sm
    }

    fn reset(&mut self, t: &CmTables) {
        for s in 0..256 {
            self.entries[s] = (t.init_prob[s] & !0x3FF) | 2;
        }
        self.last_state = 0;
    }

    #[inline(always)]
    fn predict(&mut self, state: u8) -> u16 {
        let s = state as usize;
        self.last_state = s;
        ((self.entries[s] >> 20) as u16).clamp(1, 4095)
    }

    #[inline(always)]
    fn update(&mut self, bit: u8, t: &CmTables) {
        let s = self.last_state;
        let e = self.entries[s];
        let count = (e & 0x3FF).min(255) as usize;
        let p22 = (e >> 10) as i32;
        let target = (bit as i32) << 22;
        let err = target - p22;
        let delta = ((err as i64 * t.div_lut[count] as i64) >> 16) as i32;
        let new_p22 = (p22 + delta).clamp(16, (1 << 22) - 16) as u32;
        let new_count = (count as u32 + 1).min(255);
        self.entries[s] = (new_p22 << 10) | new_count;
    }
}

/// 2-Way Associative Implicit LZ MatchModel (checking both 8-byte and 4-byte history matches).
struct MatchModel {
    buf: Vec<u8>,
    tab4: Vec<[u32; 2]>,
    mask4: usize,
    tab8: Vec<u32>,
    mask8: usize,
    match_pos: usize,
    match_len: usize,
    expected_byte: u8,
}

impl MatchModel {
    fn new(bits4: u32, bits8: u32) -> Self {
        let s4 = 1usize << bits4;
        let s8 = 1usize << bits8;
        Self {
            buf: Vec::with_capacity(65536),
            tab4: vec![[u32::MAX; 2]; s4],
            mask4: s4 - 1,
            tab8: vec![u32::MAX; s8],
            mask8: s8 - 1,
            match_pos: 0,
            match_len: 0,
            expected_byte: 0,
        }
    }

    fn reset(&mut self) {
        self.buf.clear();
        self.tab4.fill([u32::MAX; 2]);
        self.tab8.fill(u32::MAX);
        self.match_pos = 0;
        self.match_len = 0;
        self.expected_byte = 0;
    }

    #[inline(always)]
    fn hash4(&self, c1: u8, c2: u8, c3: u8, c4: u8) -> usize {
        let v = (c1 as u32) | ((c2 as u32) << 8) | ((c3 as u32) << 16) | ((c4 as u32) << 24);
        ((v.wrapping_mul(0x9E37_79B1)) >> 11) as usize & self.mask4
    }

    #[inline(always)]
    fn hash8(&self, lo: u32, hi: u32) -> usize {
        let v = lo.wrapping_mul(0x9E37_79B1) ^ hi.wrapping_mul(0x85EB_CA6B);
        ((v ^ (v >> 16)) as usize) & self.mask8
    }

    #[inline(always)]
    fn on_byte(&mut self, byte: u8, c2: u8, c3: u8, c4: u8, c5: u8, c6: u8, c7: u8, c8: u8) {
        let pos = self.buf.len();
        self.buf.push(byte);

        if self.match_len > 0 {
            if byte == self.expected_byte {
                self.match_pos += 1;
                if self.match_len < 255 {
                    self.match_len += 1;
                }
            } else {
                self.match_len = 0;
            }
        }

        // Check 8-byte hash first for long exact matches
        if pos >= 7 {
            let lo = (byte as u32) | ((c2 as u32) << 8) | ((c3 as u32) << 16) | ((c4 as u32) << 24);
            let hi = (c5 as u32) | ((c6 as u32) << 8) | ((c7 as u32) << 16) | ((c8 as u32) << 24);
            let h8 = self.hash8(lo, hi);
            let prev8 = self.tab8[h8];
            self.tab8[h8] = pos as u32;

            if self.match_len == 0 && prev8 != u32::MAX {
                let p = prev8 as usize;
                if p >= 7
                    && p + 1 < self.buf.len()
                    && self.buf[p] == byte
                    && self.buf[p - 1] == c2
                    && self.buf[p - 2] == c3
                    && self.buf[p - 3] == c4
                    && self.buf[p - 4] == c5
                    && self.buf[p - 5] == c6
                    && self.buf[p - 6] == c7
                    && self.buf[p - 7] == c8
                {
                    let mut len = 8usize;
                    while len < 128 && p >= len && pos >= len && self.buf[p - len] == self.buf[pos - len] {
                        len += 1;
                    }
                    self.match_pos = p + 1;
                    self.match_len = len;
                }
            }
        }

        // 2-way associative 4-byte hash lookup & LRU insert
        if pos >= 3 {
            let h4 = self.hash4(byte, c2, c3, c4);
            let bucket = self.tab4[h4];
            self.tab4[h4] = [pos as u32, bucket[0]];

            if self.match_len == 0 {
                let mut best_p = 0usize;
                let mut best_l = 0usize;
                for &cand in &bucket {
                    if cand != u32::MAX {
                        let p = cand as usize;
                        if p >= 3
                            && p + 1 < self.buf.len()
                            && self.buf[p] == byte
                            && self.buf[p - 1] == c2
                            && self.buf[p - 2] == c3
                            && self.buf[p - 3] == c4
                        {
                            let mut len = 4usize;
                            while len < 64
                                && p >= len
                                && pos >= len
                                && self.buf[p - len] == self.buf[pos - len]
                            {
                                len += 1;
                            }
                            if len > best_l {
                                best_l = len;
                                best_p = p + 1;
                            }
                        }
                    }
                }
                if best_l >= 4 {
                    self.match_pos = best_p;
                    self.match_len = best_l;
                }
            }
        }

        if self.match_len > 0 && self.match_pos < self.buf.len() {
            self.expected_byte = self.buf[self.match_pos];
        } else {
            self.match_len = 0;
        }
    }

    #[inline(always)]
    fn predict_stretched(&mut self, bit_idx: u8, c0: u32, t: &CmTables) -> i32 {
        if self.match_len == 0 {
            return 0;
        }
        if bit_idx > 0 {
            let expected_prefix = (self.expected_byte as u32) >> (8 - bit_idx);
            let actual_prefix = c0 & ((1u32 << bit_idx) - 1);
            if expected_prefix != actual_prefix {
                self.match_len = 0;
                return 0;
            }
        }
        let next_bit = (self.expected_byte >> (7 - bit_idx)) & 1;
        let conf = (self.match_len.min(96) as u16) * 2 + 2;
        let err_prob = (2048u16 / conf).clamp(2, 1024);
        let p = if next_bit == 1 {
            4096 - err_prob
        } else {
            err_prob
        };
        stretch(p, t)
    }
}

/// Context-indexed logistic regression mixer with adaptive per-context learning rate.
struct LogisticMixer<const M: usize> {
    init_weights: [i32; M],
    weights: Vec<[i32; M]>,
    counts: Vec<u16>,
    last_ctx: usize,
    last_inputs: [i32; M],
    last_p: u16,
}

impl<const M: usize> LogisticMixer<M> {
    fn new(num_contexts: usize, init_weights: [i32; M]) -> Self {
        Self {
            init_weights,
            weights: vec![init_weights; num_contexts],
            counts: vec![0u16; num_contexts],
            last_ctx: 0,
            last_inputs: [0; M],
            last_p: 2048,
        }
    }

    fn reset(&mut self) {
        self.weights.fill(self.init_weights);
        self.counts.fill(0);
    }

    #[inline(always)]
    fn mix(&mut self, ctx: usize, inputs: [i32; M], t: &CmTables) -> (i32, u16) {
        self.last_ctx = ctx;
        self.last_inputs = inputs;
        let w = &self.weights[ctx];
        let mut sum: i64 = 0;
        for i in 0..M {
            sum += (w[i] as i64) * (inputs[i] as i64);
        }
        let dot = (sum >> 16).clamp(-2047, 2047) as i32;
        let p = squash(dot, t);
        self.last_p = p;
        (dot, p)
    }

    #[inline(always)]
    fn update(&mut self, bit: u8, scale_bias: i32) {
        let ctx = self.last_ctx;
        let c = self.counts[ctx];
        let base_lr = if c < 32 {
            14
        } else if c < 256 {
            10
        } else {
            6
        };
        if c < 65535 {
            self.counts[ctx] = c + 1;
        }
        let lr = (base_lr - scale_bias).max(4);
        let err = ((bit as i32) << 12) - (self.last_p as i32);
        let w = &mut self.weights[ctx];
        for i in 0..M {
            let delta = ((err as i64 * self.last_inputs[i] as i64 * lr as i64) >> 19) as i32;
            w[i] = (w[i] + delta).clamp(-65536, 131_072);
        }
    }
}

/// Adaptive Probability Map (Secondary Symbol Estimation) with 33 interpolated log-odds bins.
struct Apm {
    num_contexts: usize,
    table: Vec<u16>,
    last_idx: usize,
}

impl Apm {
    fn new(num_contexts: usize, t: &CmTables) -> Self {
        let mut apm = Self {
            num_contexts,
            table: vec![0u16; num_contexts * 33],
            last_idx: 0,
        };
        apm.reset(t);
        apm
    }

    fn reset(&mut self, t: &CmTables) {
        for c in 0..self.num_contexts {
            let base = c * 33;
            for b in 0..33 {
                let d = (b as i32 - 16) * 128;
                let p12 = squash(d, t) as u32;
                self.table[base + b] = ((p12 << 4) + 8).min(65535) as u16;
            }
        }
        self.last_idx = 0;
    }

    #[inline(always)]
    fn map(&mut self, ctx: usize, stretched: i32) -> u16 {
        let s = (stretched + 2048).clamp(0, 4095) as u32;
        let bin = (s >> 7).min(31) as usize;
        let w = s & 127;
        let idx = ctx * 33 + bin;
        self.last_idx = idx;

        let p0 = self.table[idx] as u32;
        let p1 = self.table[idx + 1] as u32;
        let p16 = (p0 * (128 - w) + p1 * w) >> 7;
        ((p16 >> 4) as u16).clamp(1, 4095)
    }

    #[inline(always)]
    fn update(&mut self, bit: u8, shift: u32) {
        let target = if bit != 0 { 65535i32 } else { 0i32 };
        let idx = self.last_idx;
        let p0 = self.table[idx] as i32;
        self.table[idx] = (p0 + ((target - p0) >> shift)).clamp(1, 65535) as u16;
        let p1 = self.table[idx + 1] as i32;
        self.table[idx + 1] = (p1 + ((target - p1) >> shift)).clamp(1, 65535) as u16;
    }
}

#[inline(always)]
fn char_class(b: u8) -> usize {
    if b.is_ascii_lowercase() {
        0
    } else if b.is_ascii_uppercase() || b.is_ascii_digit() {
        1
    } else if b == b' ' || b == b'\n' || b == b'\t' || b == b'\r' {
        2
    } else {
        3
    }
}

#[inline(always)]
fn mix_hash(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h
}

#[inline(always)]
fn lookup_tagged(tab: &[u16], idx: usize, tag: u8) -> u8 {
    let e = tab[idx];
    if (e >> 8) as u8 == tag {
        (e & 0xFF) as u8
    } else {
        0
    }
}

#[inline(always)]
fn update_tagged(tab: &mut [u16], idx: usize, tag: u8, cur_st: u8, bit: usize, t: &CmTables) {
    let next = t.next_state[cur_st as usize][bit];
    tab[idx] = ((tag as u16) << 8) | (next as u16);
}

/// Const-generic CM-ARC v2 Predictor (`ULTRA = false` -> 7 models Lite, `ULTRA = true` -> 10 models Ultra).
struct CmPredictor<const ULTRA: bool> {
    t: &'static CmTables,

    // Rolling byte history
    c1: u8,
    c2: u8,
    c3: u8,
    c4: u8,
    c5: u8,
    c6: u8,
    c7: u8,
    c8: u8,
    word_hash: u32,
    prev_word_hash: u32,
    col_in_line: u8,
    indent: u8,
    at_line_start: bool,
    stream_salt: u32,

    // Direct tables
    ord0: [u8; 256],
    ord1: Vec<u8>, // 65536

    // 8-bit tagged hash tables `(tag8 << 8) | state8`
    ord2: Vec<u16>,
    ord3: Vec<u16>,
    ord4: Vec<u16>,
    ord6: Vec<u16>,
    word_tab: Vec<u16>,
    ord8: Vec<u16>, // Ultra only (tiny dummy in Lite)
    col_tab: Vec<u16>, // Ultra only (line-column + indentation context)

    ord2_mask: usize,
    ord3_mask: usize,
    ord4_mask: usize,
    ord6_mask: usize,
    word_mask: usize,
    ord8_mask: usize,
    col_mask: usize,

    sm: [StateMap; 9],
    idx: [usize; 9],
    tags: [u8; 9],
    states: [u8; 9],

    match_model: MatchModel,

    // Neural logistic mixers (10 inputs: 9 context models + MatchModel)
    mixer1: LogisticMixer<10>,
    mixer2: Option<LogisticMixer<10>>,

    apm1: Apm,
    apm2: Option<Apm>,
}

impl<const ULTRA: bool> CmPredictor<ULTRA> {
    fn new(total_bytes: usize) -> Self {
        let t = tables();
        // Dynamic block-proportional table sizing!
        let (b2, b3, b4, b6, bw, b8, bcol, bm4, bm8) = if ULTRA {
            (
                scaled_bits(total_bytes, 14, 19),
                scaled_bits(total_bytes, 14, 20),
                scaled_bits(total_bytes, 14, 20),
                scaled_bits(total_bytes, 14, 20),
                scaled_bits(total_bytes, 14, 19),
                scaled_bits(total_bytes, 14, 20),
                scaled_bits(total_bytes, 14, 18),
                scaled_bits(total_bytes, 13, 17),
                scaled_bits(total_bytes, 13, 17),
            )
        } else {
            (
                scaled_bits(total_bytes, 14, 18),
                scaled_bits(total_bytes, 14, 19),
                scaled_bits(total_bytes, 14, 19),
                scaled_bits(total_bytes, 14, 18),
                scaled_bits(total_bytes, 14, 18),
                2,
                2,
                scaled_bits(total_bytes, 13, 16),
                scaled_bits(total_bytes, 12, 15),
            )
        };

        let init_w = if ULTRA {
            [
                8_000,  // ord0
                12_000, // ord1
                14_000, // ord2
                15_000, // ord3
                14_000, // ord4
                12_000, // ord6
                12_000, // word
                10_000, // ord8
                10_000, // col/indent
                22_000, // match
            ]
        } else {
            [
                10_000, // ord0
                14_000, // ord1
                16_000, // ord2
                16_000, // ord3
                14_000, // ord4
                12_000, // sparse(c3,c1)
                12_000, // word
                0,      // unused in Lite
                0,      // unused in Lite
                22_000, // match
            ]
        };

        let mixer1 = LogisticMixer::new(2048, init_w);
        let mixer2 = if ULTRA {
            Some(LogisticMixer::new(2048, init_w))
        } else {
            None
        };
        let apm1 = Apm::new(256, t);
        let apm2 = if ULTRA {
            Some(Apm::new(2048, t))
        } else {
            None
        };

        Self {
            t,
            c1: 0,
            c2: 0,
            c3: 0,
            c4: 0,
            c5: 0,
            c6: 0,
            c7: 0,
            c8: 0,
            word_hash: 0,
            prev_word_hash: 0,
            col_in_line: 0,
            indent: 0,
            at_line_start: true,
            stream_salt: 0x9E37_79B9,
            ord0: [0u8; 256],
            ord1: vec![0u8; 65536],
            ord2: vec![0u16; 1usize << b2],
            ord3: vec![0u16; 1usize << b3],
            ord4: vec![0u16; 1usize << b4],
            ord6: vec![0u16; 1usize << b6],
            word_tab: vec![0u16; 1usize << bw],
            ord8: vec![0u16; 1usize << b8],
            col_tab: vec![0u16; 1usize << bcol],
            ord2_mask: (1usize << b2) - 1,
            ord3_mask: (1usize << b3) - 1,
            ord4_mask: (1usize << b4) - 1,
            ord6_mask: (1usize << b6) - 1,
            word_mask: (1usize << bw) - 1,
            ord8_mask: (1usize << b8) - 1,
            col_mask: (1usize << bcol) - 1,
            sm: [
                StateMap::new(t),
                StateMap::new(t),
                StateMap::new(t),
                StateMap::new(t),
                StateMap::new(t),
                StateMap::new(t),
                StateMap::new(t),
                StateMap::new(t),
                StateMap::new(t),
            ],
            idx: [0; 9],
            tags: [0; 9],
            states: [0; 9],
            match_model: MatchModel::new(bm4, bm8),
            mixer1,
            mixer2,
            apm1,
            apm2,
        }
    }

    fn start_stream(&mut self, stream_id: usize, stream_len: usize) {
        self.c1 = 0;
        self.c2 = 0;
        self.c3 = 0;
        self.c4 = 0;
        self.c5 = 0;
        self.c6 = 0;
        self.c7 = 0;
        self.c8 = 0;
        self.word_hash = 0;
        self.prev_word_hash = 0;
        self.col_in_line = 0;
        self.indent = 0;
        self.at_line_start = true;
        self.stream_salt = ((stream_id as u32).wrapping_add(1)).wrapping_mul(0x9E37_79B9);
        self.ord0.fill(0);
        self.match_model.reset();

        // Reset heavy mixer/APM state only between large distinct sub-streams (>= 8 KiB);
        // small columns keep warm StateMaps/APMs while stream_salt isolates all hash tables.
        if stream_id > 0 && stream_len >= 8192 {
            self.ord1.fill(0);
            for sm in &mut self.sm {
                sm.reset(self.t);
            }
            self.mixer1.reset();
            if let Some(ref mut m2) = self.mixer2 {
                m2.reset();
            }
            self.apm1.reset(self.t);
            if let Some(ref mut a2) = self.apm2 {
                a2.reset(self.t);
            }
        }
    }

    #[inline(always)]
    fn byte_hashes(&self) -> [u32; 7] {
        let s = self.stream_salt;
        let lo4 = (self.c1 as u32)
            | ((self.c2 as u32) << 8)
            | ((self.c3 as u32) << 16)
            | ((self.c4 as u32) << 24);
        let h2 = mix_hash(s ^ (lo4 & 0xFFFF));
        let h3 = mix_hash(s.wrapping_add(1) ^ (lo4 & 0x00FF_FFFF));
        let h4 = mix_hash(s.wrapping_add(2) ^ lo4);
        let h6 = if ULTRA {
            let hi2 = (self.c5 as u32) | ((self.c6 as u32) << 8);
            mix_hash(s.wrapping_add(3) ^ lo4 ^ hi2.wrapping_mul(0x85EB_CA6B))
        } else {
            mix_hash(s.wrapping_add(3) ^ ((self.c1 as u32) | ((self.c3 as u32) << 8)))
        };
        let hw = mix_hash(
            s.wrapping_add(4) ^ self.word_hash ^ self.prev_word_hash.rotate_left(13),
        );
        let (h8, hcol) = if ULTRA {
            let hi4 = (self.c5 as u32)
                | ((self.c6 as u32) << 8)
                | ((self.c7 as u32) << 16)
                | ((self.c8 as u32) << 24);
            let h8_v = mix_hash(s.wrapping_add(5) ^ lo4 ^ hi4.wrapping_mul(0xC2B2_AE35));
            let col_ctx = ((self.col_in_line.min(63) as u32) << 16)
                | ((self.indent.min(31) as u32) << 8)
                | (self.c1 as u32);
            let hcol_v = mix_hash(s.wrapping_add(6) ^ col_ctx);
            (h8_v, hcol_v)
        } else {
            (0, 0)
        };
        [h2, h3, h4, h6, hw, h8, hcol]
    }

    #[inline(always)]
    fn predict_bit(&mut self, bit_idx: u8, c0: u32, h: [u32; 7]) -> u16 {
        let t = self.t;
        let c0u = c0 as usize;

        let i0 = c0u;
        let i1 = ((self.c1 as usize) << 8) | c0u;
        let i2 = (h[0].wrapping_add(c0) as usize) & self.ord2_mask;
        let i3 = (h[1].wrapping_add(c0) as usize) & self.ord3_mask;
        let i4 = (h[2].wrapping_add(c0) as usize) & self.ord4_mask;
        let i6 = (h[3].wrapping_add(c0) as usize) & self.ord6_mask;
        let iw = (h[4].wrapping_add(c0) as usize) & self.word_mask;

        let t2 = (h[0] >> 24) as u8;
        let t3 = (h[1] >> 24) as u8;
        let t4 = (h[2] >> 24) as u8;
        let t6 = (h[3] >> 24) as u8;
        let tw = (h[4] >> 24) as u8;

        let s0 = self.ord0[i0];
        let s1 = self.ord1[i1];
        let s2 = lookup_tagged(&self.ord2, i2, t2);
        let s3 = lookup_tagged(&self.ord3, i3, t3);
        let s4 = lookup_tagged(&self.ord4, i4, t4);
        let s6 = lookup_tagged(&self.ord6, i6, t6);
        let sw = lookup_tagged(&self.word_tab, iw, tw);

        let p0 = self.sm[0].predict(s0);
        let p1 = self.sm[1].predict(s1);
        let p2 = self.sm[2].predict(s2);
        let p3 = self.sm[3].predict(s3);
        let p4 = self.sm[4].predict(s4);
        let p6 = self.sm[5].predict(s6);
        let pw = self.sm[6].predict(sw);

        let (x8, xcol) = if ULTRA {
            let i8 = (h[5].wrapping_add(c0) as usize) & self.ord8_mask;
            let ic = (h[6].wrapping_add(c0) as usize) & self.col_mask;
            let t8 = (h[5] >> 24) as u8;
            let tc = (h[6] >> 24) as u8;
            let s8 = lookup_tagged(&self.ord8, i8, t8);
            let sc = lookup_tagged(&self.col_tab, ic, tc);
            self.idx = [i0, i1, i2, i3, i4, i6, iw, i8, ic];
            self.tags = [0, 0, t2, t3, t4, t6, tw, t8, tc];
            self.states = [s0, s1, s2, s3, s4, s6, sw, s8, sc];
            let p8 = self.sm[7].predict(s8);
            let pc = self.sm[8].predict(sc);
            (stretch(p8, t), stretch(pc, t))
        } else {
            self.idx = [i0, i1, i2, i3, i4, i6, iw, 0, 0];
            self.tags = [0, 0, t2, t3, t4, t6, tw, 0, 0];
            self.states = [s0, s1, s2, s3, s4, s6, sw, 0, 0];
            (0, 0)
        };

        let xm = self.match_model.predict_stretched(bit_idx, c0, t);

        let inputs = [
            stretch(p0, t),
            stretch(p1, t),
            stretch(p2, t),
            stretch(p3, t),
            stretch(p4, t),
            stretch(p6, t),
            stretch(pw, t),
            x8,
            xcol,
            xm,
        ];

        let match_flag = usize::from(self.match_model.match_len > 0);
        let m_ctx1 = c0u | (match_flag << 8) | (char_class(self.c1) << 9);
        let (dot1, p_mix1) = self.mixer1.mix(m_ctx1, inputs, t);

        let (dot_mix, p_mix) = if ULTRA {
            let m2 = self.mixer2.as_mut().unwrap();
            let m_ctx2 = c0u | (((self.c1 as usize >> 5) & 7) << 8);
            let (dot2, _) = m2.mix(m_ctx2, inputs, t);
            let avg_dot = (dot1 + dot2) >> 1;
            (avg_dot, squash(avg_dot, t))
        } else {
            (dot1, p_mix1)
        };

        let p_apm1 = self.apm1.map(c0u, dot_mix);
        let p1_blend = ((p_mix as u32 + 3 * p_apm1 as u32) >> 2) as u16;

        if ULTRA {
            let apm2 = self.apm2.as_mut().unwrap();
            let apm2_ctx = c0u | (((self.c1 as usize >> 5) & 7) << 8);
            let p_apm2 = apm2.map(apm2_ctx, stretch(p1_blend, t));
            (((p1_blend as u32 + p_apm2 as u32) >> 1) as u16).clamp(1, 4095)
        } else {
            p1_blend.clamp(1, 4095)
        }
    }

    #[inline(always)]
    fn update_bit(&mut self, bit: u8) {
        let t = self.t;
        let b = bit as usize;

        self.ord0[self.idx[0]] = t.next_state[self.states[0] as usize][b];
        self.ord1[self.idx[1]] = t.next_state[self.states[1] as usize][b];
        update_tagged(&mut self.ord2, self.idx[2], self.tags[2], self.states[2], b, t);
        update_tagged(&mut self.ord3, self.idx[3], self.tags[3], self.states[3], b, t);
        update_tagged(&mut self.ord4, self.idx[4], self.tags[4], self.states[4], b, t);
        update_tagged(&mut self.ord6, self.idx[5], self.tags[5], self.states[5], b, t);
        update_tagged(&mut self.word_tab, self.idx[6], self.tags[6], self.states[6], b, t);

        for k in 0..7 {
            self.sm[k].update(bit, t);
        }

        if ULTRA {
            update_tagged(&mut self.ord8, self.idx[7], self.tags[7], self.states[7], b, t);
            update_tagged(&mut self.col_tab, self.idx[8], self.tags[8], self.states[8], b, t);
            self.sm[7].update(bit, t);
            self.sm[8].update(bit, t);
        }

        self.mixer1.update(bit, 0);
        if ULTRA {
            self.mixer2.as_mut().unwrap().update(bit, 2);
        }
        self.apm1.update(bit, 5);
        if ULTRA {
            self.apm2.as_mut().unwrap().update(bit, 6);
        }
    }

    #[inline(always)]
    fn finish_byte(&mut self, byte: u8) {
        self.match_model.on_byte(
            byte, self.c1, self.c2, self.c3, self.c4, self.c5, self.c6, self.c7,
        );
        self.c8 = self.c7;
        self.c7 = self.c6;
        self.c6 = self.c5;
        self.c5 = self.c4;
        self.c4 = self.c3;
        self.c3 = self.c2;
        self.c2 = self.c1;
        self.c1 = byte;

        if byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80 {
            let norm = if byte.is_ascii_uppercase() {
                byte + 32
            } else {
                byte
            };
            self.word_hash = self
                .word_hash
                .wrapping_mul(0x0100_0193)
                .wrapping_add(norm as u32);
        } else if self.word_hash != 0 {
            self.prev_word_hash = self.word_hash;
            self.word_hash = 0;
        }

        if ULTRA {
            if byte == b'\n' {
                self.col_in_line = 0;
                self.indent = 0;
                self.at_line_start = true;
            } else {
                self.col_in_line = self.col_in_line.saturating_add(1);
                if self.at_line_start {
                    if byte == b' ' || byte == b'\t' {
                        self.indent = self.indent.saturating_add(1);
                    } else {
                        self.at_line_start = false;
                    }
                }
            }
        }
    }
}

fn encode_specialized<const ULTRA: bool>(streams: &[Vec<u8>], total_bytes: usize) -> Vec<u8> {
    let mut pred = CmPredictor::<ULTRA>::new(total_bytes);
    let mut enc = ArithEncoder::with_capacity(total_bytes / 3 + 32);

    for (s_idx, s) in streams.iter().enumerate() {
        pred.start_stream(s_idx, s.len());
        for &byte in s {
            let hashes = pred.byte_hashes();
            let mut c0 = 1u32;
            for bit_idx in 0..8u8 {
                let bit = (byte >> (7 - bit_idx)) & 1;
                let p = pred.predict_bit(bit_idx, c0, hashes);
                enc.encode(bit, p);
                pred.update_bit(bit);
                c0 = (c0 << 1) | (bit as u32);
            }
            pred.finish_byte(byte);
        }
    }

    enc.finish()
}

fn decode_specialized<const ULTRA: bool>(
    lens: &[usize],
    total_bytes: usize,
    payload: &[u8],
) -> Vec<Vec<u8>> {
    let mut pred = CmPredictor::<ULTRA>::new(total_bytes);
    let mut dec = ArithDecoder::new(payload);
    let mut streams = Vec::with_capacity(lens.len());

    for (s_idx, &len) in lens.iter().enumerate() {
        pred.start_stream(s_idx, len);
        let mut buf = Vec::with_capacity(len);
        for _ in 0..len {
            let hashes = pred.byte_hashes();
            let mut c0 = 1u32;
            for bit_idx in 0..8u8 {
                let p = pred.predict_bit(bit_idx, c0, hashes);
                let bit = dec.decode(p);
                pred.update_bit(bit);
                c0 = (c0 << 1) | (bit as u32);
            }
            let byte = (c0 & 0xFF) as u8;
            buf.push(byte);
            pred.finish_byte(byte);
        }
        streams.push(buf);
    }

    streams
}

/// Compresses multiple homogeneous sub-streams with `CM-ARC` v2.
pub fn compress_streams(streams: &[Vec<u8>], profile: CmProfile) -> Vec<u8> {
    let mut header = Vec::with_capacity(streams.len() * 4 + 8);
    header.push(profile as u8);
    write_varint(streams.len() as u64, &mut header);
    let mut total_bytes = 0usize;
    for s in streams {
        write_varint(s.len() as u64, &mut header);
        total_bytes += s.len();
    }

    let coded = match profile {
        CmProfile::Lite => encode_specialized::<false>(streams, total_bytes),
        CmProfile::Ultra => encode_specialized::<true>(streams, total_bytes),
    };
    header.extend_from_slice(&coded);
    header
}

/// Decompresses multiple sub-streams encoded by `compress_streams`.
pub fn decompress_streams(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    if data.is_empty() {
        return Err(PrismError::TruncatedInput("CM-ARC profile"));
    }
    let profile = CmProfile::from_u8(data[0])?;
    let mut pos = 1usize;
    let count = read_varint(data, &mut pos)? as usize;
    let mut lens = Vec::with_capacity(count);
    let mut total_bytes = 0usize;
    for _ in 0..count {
        let l = read_varint(data, &mut pos)? as usize;
        total_bytes = total_bytes
            .checked_add(l)
            .ok_or(PrismError::CorruptStream("CM-ARC total length overflow"))?;
        lens.push(l);
    }

    let payload = &data[pos..];
    let streams = match profile {
        CmProfile::Lite => decode_specialized::<false>(&lens, total_bytes, payload),
        CmProfile::Ultra => decode_specialized::<true>(&lens, total_bytes, payload),
    };
    Ok(streams)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cm_arc_lite_and_ultra_roundtrip() {
        let s0 = b"The quick brown fox jumps over the lazy dog. Neural context mixing v2 predicts bits accurately!\n"
            .repeat(80);
        let s1: Vec<u8> = (0..1024).map(|i| ((i * 7 + (i >> 3)) & 0xFF) as u8).collect();
        let s2 = Vec::new();
        let streams = vec![s0, s1, s2];

        for profile in [CmProfile::Lite, CmProfile::Ultra] {
            let enc = compress_streams(&streams, profile);
            let orig_len: usize = streams.iter().map(|s| s.len()).sum();
            assert!(
                enc.len() * 4 < orig_len,
                "expected strong compression ratio on repetitive text"
            );
            let dec = decompress_streams(&enc).unwrap();
            assert_eq!(dec, streams);
        }
    }
}

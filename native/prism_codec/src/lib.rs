//! **PRISM v0.2.0** — Predictive Structural & Multi-Context Mixing Lossless Compression Engine.
//!
//! Combines:
//! 1. **ASTD v2** (Adaptive Structural Tensor/Stream Decomposition):
//!    - Relational Key-Grouped & Periodic Delta, Front-Back LCP+LCS, and Sub-Split Columnar codecs
//!    - `SkeletonColumnar` (JSON/NDJSON/key=value), `RecordColumnar` (CSV/TSV/Logs)
//!    - `BwtMtf` (Sentinel BWT + Move-To-Front), `LexDict` (Dynamic Code & UTF-8 Token Dictionary)
//!    - `Float32Pred` (IEEE-754 Total-Order Predictive Coding), `ByteShuffle`/`StrideDelta` (2/4/8/16), Extended `X86Bcj`
//! 2. **Dual Entropy Backends**:
//!    - `LZ-rANS` v2 (3-byte close matches, log2 bit-packed offsets, clustered literals, 64-bit rANS)
//!    - `CM-ARC` v2 (8-bit tagged contexts, block-scaled tables, 2-way MatchModel, 10 predictors, 2-Stage APM)
//! 3. **Regime-Change Multi-Core MDL Tournament + Streaming API**:
//!    - Automatically splits heterogeneous files at data-regime transitions (e.g. Float32 -> ELF)
//!    - Strict `RawPassthrough` non-expansion guarantee, CRC32 + 64-bit integrity, bounded-RAM streaming I/O.

pub mod arith;
pub mod checksum;
pub mod cm;
pub mod container;
pub mod ffi;
pub mod jni_bridge;
pub mod lz_rans;
pub mod rans;
pub mod transform;

pub const LIBRARY_VERSION: &str = env!("CARGO_PKG_VERSION");

pub use checksum::{PrismError, Result};
pub use container::{
    compress, compress_stream, decompress, decompress_stream, inspect, split_into_blocks,
    BackendId, BlockStats, CompressOptions, FrameStats, DEFAULT_BLOCK_SIZE,
};
pub use transform::TransformId;

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::io::Cursor;

    fn roundtrip_all_levels(data: &[u8]) {
        for &level in &[1u8, 3u8, 9u8] {
            let opts = CompressOptions::with_level(level);
            let compressed = compress(data, &opts);
            let stats = inspect(&compressed).expect("inspect failed");
            assert_eq!(stats.original_size as usize, data.len());
            assert_eq!(stats.compressed_size, compressed.len());
            let restored = decompress(&compressed).expect("decompress failed");
            assert_eq!(
                restored, data,
                "round-trip mismatch at level {} (len={})",
                level,
                data.len()
            );
        }
    }

    #[test]
    fn test_empty_and_tiny_inputs() {
        roundtrip_all_levels(b"");
        roundtrip_all_levels(b"X");
        roundtrip_all_levels(b"hello world");
        roundtrip_all_levels(&[0u8; 512]);
    }

    #[test]
    fn test_multiblock_mixed_corpus_and_corruption_detection() {
        let mut data = Vec::new();
        for i in 0..3500 {
            data.extend_from_slice(
                format!(
                    "{{\"seq\":{},\"ts\":\"2026-12-31T12:{:02}:{:02}.{:03}Z\",\"region\":\"ap-northeast-2\",\"latency\":{:.2},\"ok\":true}}\n",
                    100_000 + i,
                    (i / 60) % 60,
                    i % 60,
                    (i * 17) % 1000,
                    14.25 + ((i % 40) as f64) * 0.05
                )
                .as_bytes(),
            );
        }
        for i in 0..3000 {
            data.extend_from_slice(
                format!(
                    "170000{},sensor-{:02},{:.3},\"status, ok\",{}\n",
                    i * 5,
                    i % 8,
                    22.500 + (i as f64) * 0.002,
                    i * 3
                )
                .as_bytes(),
            );
        }
        for i in 0..50_000u32 {
            let f = ((i as f32) * 0.015).sin() * 100.0;
            data.extend_from_slice(&f.to_le_bytes());
        }
        assert!(data.len() > 600_000);

        for &level in &[1u8, 3u8] {
            let opts = CompressOptions::with_level(level);
            let comp = compress(&data, &opts);
            let stats = inspect(&comp).unwrap();
            assert!(stats.blocks.len() >= 2);
            assert!(
                comp.len() * 2 < data.len(),
                "expected >2x compression on mixed JSON+CSV+float32 at level {}, got {} -> {}",
                level,
                data.len(),
                comp.len()
            );
            let dec = decompress(&comp).unwrap();
            assert_eq!(dec, data);

            let mut corrupted = comp.clone();
            let mid = corrupted.len() / 2;
            corrupted[mid] ^= 0x01;
            assert!(
                decompress(&corrupted).is_err(),
                "bit-flip in compressed frame must be detected!"
            );
        }
    }

    #[test]
    fn test_regime_splitter_and_streaming_roundtrip() {
        // 160 KB smooth float32 followed by 80 KB text -> regime splitter must detect boundary!
        let mut mixed = Vec::new();
        for i in 0..40_000u32 {
            let f = ((i as f32) * 0.01).sin() * 50.0;
            mixed.extend_from_slice(&f.to_le_bytes());
        }
        for i in 0..1600 {
            mixed.extend_from_slice(
                format!("line {}: regular ASCII text log message for regime test\n", i).as_bytes(),
            );
        }
        let blocks = split_into_blocks(&mixed, DEFAULT_BLOCK_SIZE);
        assert!(
            blocks.len() >= 2,
            "regime splitter should split float32 and ASCII text into distinct blocks"
        );

        // Streaming compress_stream -> decompress_stream AND in-memory decompress cross-compat
        let opts = CompressOptions::with_level(1);
        let mut wire = Vec::new();
        let (n_in, n_out) =
            compress_stream(&mut Cursor::new(&mixed), &mut wire, &opts).unwrap();
        assert_eq!(n_in as usize, mixed.len());
        assert_eq!(n_out as usize, wire.len());

        let mut restored = Vec::new();
        let dec_len = decompress_stream(&mut Cursor::new(&wire), &mut restored).unwrap();
        assert_eq!(dec_len as usize, mixed.len());
        assert_eq!(restored, mixed);

        // Also verify in-memory decompress() and inspect() understand streaming frames
        assert_eq!(decompress(&wire).unwrap(), mixed);
        let st = inspect(&wire).unwrap();
        assert_eq!(st.original_size as usize, mixed.len());
    }

    #[test]
    fn test_incompressible_random_non_expansion() {
        let mut st = 0xCAFE_BABE_1234_5678u64;
        let mut rnd = Vec::with_capacity(65_536);
        for _ in 0..65_536 {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            rnd.push((st >> 32) as u8);
        }
        for &level in &[1u8, 3u8, 9u8] {
            let comp = compress(&rnd, &CompressOptions::with_level(level));
            assert_eq!(comp.len(), rnd.len() + 42);
            let stats = inspect(&comp).unwrap();
            assert_eq!(stats.blocks[0].backend, BackendId::RawPassthrough);
            assert_eq!(decompress(&comp).unwrap(), rnd);
        }
    }
}

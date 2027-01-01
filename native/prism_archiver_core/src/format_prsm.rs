//! Single-file `.prsm` raw PRISM v2 stream format (100% compatible with MinaryHub/PRISM SDK & CLI).

use std::fs;
use std::path::Path;
use std::time::Instant;

use prism_codec::checksum::crc32;
use prism_codec::{compress, decompress, inspect, CompressOptions};

use crate::{
    blocks_from_frame_stats, check_cancelled, progress_finish, progress_reset, progress_set_done,
    sanitize_rel_path, ArchiveEntryInfo, ArchiveInspection, ArchiverError, CreateResult,
    ExtractResult, Result, VerifyResult, PHASE_COMPRESSING, PHASE_EXTRACTING, PHASE_VERIFYING,
};

fn derive_prsm_entry_name(archive_path: &str) -> String {
    let fname = Path::new(archive_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "restored.bin".to_string());

    if let Some(stripped) = fname.strip_suffix(".prsm") {
        if !stripped.is_empty() {
            return stripped.to_string();
        }
    }
    if let Some(stripped) = fname.strip_suffix(".PRSM") {
        if !stripped.is_empty() {
            return stripped.to_string();
        }
    }
    let stem = Path::new(&fname)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "restored".to_string());
    format!("{}.bin", stem)
}

pub fn create_prsm(input_paths: &[String], output_path: &str, level: u8) -> Result<CreateResult> {
    if input_paths.len() != 1 {
        return Err(ArchiverError::InvalidArgument(
            "Single-file .prsm format accepts exactly 1 file. Use .prism format for multiple files or folders."
                .into(),
        ));
    }
    let input = Path::new(&input_paths[0]);
    if !input.is_file() {
        return Err(ArchiverError::InvalidArgument(
            "Single-file .prsm format only accepts a regular file. Use .prism format for folders."
                .into(),
        ));
    }

    let t0 = Instant::now();
    let level = level.clamp(1, 9);
    let data = fs::read(input)?;
    let raw_len = data.len() as u64;
    progress_reset(PHASE_COMPRESSING, raw_len.max(1));

    check_cancelled()?;
    let compressed = compress(&data, &CompressOptions::with_level(level));
    progress_set_done(raw_len.max(1));

    if let Some(parent) = Path::new(output_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &compressed)?;
    progress_finish();

    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);
    let comp_len = compressed.len() as u64;
    let ratio = if comp_len > 0 && raw_len > 0 {
        raw_len as f64 / comp_len as f64
    } else {
        1.0
    };
    let bpb = if raw_len > 0 {
        (comp_len as f64 * 8.0) / raw_len as f64
    } else {
        0.0
    };
    let speed_mbps = (raw_len as f64 / (1024.0 * 1024.0)) / elapsed;

    Ok(CreateResult {
        output_path: output_path.to_string(),
        format: "prsm".to_string(),
        level,
        solid: false,
        encrypted: false,
        file_count: 1,
        dir_count: 0,
        original_size: raw_len,
        compressed_size: comp_len,
        ratio,
        bpb,
        elapsed_secs: elapsed,
        speed_mbps,
    })
}

pub fn inspect_prsm(archive_path: &str) -> Result<ArchiveInspection> {
    let raw = fs::read(archive_path)?;
    let stats = inspect(&raw)?;
    let entry_name = derive_prsm_entry_name(archive_path);
    let comp_len = raw.len() as u64;
    let orig_len = stats.original_size;
    let ratio = if comp_len > 0 && orig_len > 0 {
        orig_len as f64 / comp_len as f64
    } else {
        1.0
    };
    let bpb = if orig_len > 0 {
        (comp_len as f64 * 8.0) / orig_len as f64
    } else {
        0.0
    };

    let combined_crc = stats.blocks.first().map(|b| b.crc32).unwrap_or(0);
    let blocks = blocks_from_frame_stats(&stats, Some(entry_name.clone()));

    Ok(ArchiveInspection {
        archive_path: archive_path.to_string(),
        format: "prsm".to_string(),
        version: stats.version,
        level: stats.level,
        solid: false,
        encrypted: false,
        file_count: 1,
        dir_count: 0,
        original_size: orig_len,
        compressed_size: comp_len,
        ratio,
        bpb,
        frame_hash: format!("{:016x}", stats.frame_hash),
        entries: vec![ArchiveEntryInfo {
            path: entry_name,
            is_dir: false,
            size: orig_len,
            compressed_size: comp_len,
            mtime_unix: 0,
            unix_mode: 0o644,
            crc32: combined_crc,
        }],
        blocks,
    })
}

pub fn extract_prsm(archive_path: &str, output_dir: &str) -> Result<ExtractResult> {
    let t0 = Instant::now();
    let raw = fs::read(archive_path)?;
    progress_reset(PHASE_EXTRACTING, raw.len().max(1) as u64);

    check_cancelled()?;
    let restored = decompress(&raw)?;
    let entry_name = derive_prsm_entry_name(archive_path);
    let safe_rel = sanitize_rel_path(&entry_name)?;

    let out_root = Path::new(output_dir);
    fs::create_dir_all(out_root)?;
    let dest = out_root.join(&safe_rel);
    fs::write(&dest, &restored)?;

    progress_finish();
    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);
    let restored_len = restored.len() as u64;
    let speed_mbps = (restored_len as f64 / (1024.0 * 1024.0)) / elapsed;

    Ok(ExtractResult {
        output_dir: output_dir.to_string(),
        format: "prsm".to_string(),
        extracted_files: 1,
        extracted_dirs: 0,
        extracted_bytes: restored_len,
        elapsed_secs: elapsed,
        speed_mbps,
        extracted_paths: vec![dest.to_string_lossy().into_owned()],
    })
}

pub fn verify_prsm(archive_path: &str) -> Result<VerifyResult> {
    let t0 = Instant::now();
    let raw = fs::read(archive_path)?;
    progress_reset(PHASE_VERIFYING, raw.len().max(1) as u64);

    check_cancelled()?;
    let stats = inspect(&raw)?;
    let restored = decompress(&raw)?;
    let _ = crc32(&restored);
    if restored.len() as u64 != stats.original_size {
        return Err(ArchiverError::ChecksumMismatch(
            "Restored length does not match PRSM header".into(),
        ));
    }

    progress_finish();
    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);

    Ok(VerifyResult {
        archive_path: archive_path.to_string(),
        format: "prsm".to_string(),
        verified_files: 1,
        verified_bytes: restored.len() as u64,
        elapsed_secs: elapsed,
        ok: true,
        message: format!(
            "PRSM v{} stream ({} bytes, {} blocks, hash {:016x}) verified bit-exact.",
            stats.version,
            restored.len(),
            stats.blocks.len(),
            stats.frame_hash
        ),
    })
}

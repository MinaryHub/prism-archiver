//! Standard `.zip` archive support (Deflate compression, inspection, selective extraction, verification).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use prism_codec::checksum::crc32;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{
    apply_unix_mode, check_cancelled, collect_inputs, progress_add, progress_finish,
    progress_reset, progress_set_phase, progress_set_total, sanitize_rel_path, ArchiveEntryInfo,
    ArchiveInspection, ArchiverError, CreateResult, ExtractResult, Result, VerifyResult,
    PHASE_COMPRESSING, PHASE_EXTRACTING, PHASE_SCANNING, PHASE_VERIFYING,
};

fn zip_err(e: zip::result::ZipError) -> ArchiverError {
    match e {
        zip::result::ZipError::Io(io_e) => ArchiverError::Io(io_e),
        zip::result::ZipError::InvalidArchive(msg) => {
            ArchiverError::CorruptArchive(format!("Invalid ZIP archive: {}", msg))
        }
        zip::result::ZipError::UnsupportedArchive(msg) => {
            ArchiverError::UnsupportedFormat(format!("Unsupported ZIP feature: {}", msg))
        }
        other => ArchiverError::CorruptArchive(format!("ZIP error: {}", other)),
    }
}

pub fn create_zip(input_paths: &[String], output_path: &str, level: u8) -> Result<CreateResult> {
    let t0 = Instant::now();
    progress_reset(PHASE_SCANNING, 1);

    let (items, total_raw_bytes) = collect_inputs(input_paths)?;
    progress_set_total(total_raw_bytes.max(1));
    progress_set_phase(PHASE_COMPRESSING);

    if let Some(parent) = Path::new(output_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let deflate_level: i64 = match level {
        1 => 1,
        2..=5 => 6,
        _ => 9,
    };

    let out_file = File::create(output_path)?;
    let mut writer = ZipWriter::new(out_file);
    let mut file_count = 0usize;
    let mut dir_count = 0usize;

    for item in &items {
        check_cancelled()?;
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(deflate_level))
            .unix_permissions(item.unix_mode);

        if item.is_dir {
            let dir_name = if item.rel_path.ends_with('/') {
                item.rel_path.clone()
            } else {
                format!("{}/", item.rel_path)
            };
            writer.add_directory(dir_name, opts).map_err(zip_err)?;
            dir_count += 1;
        } else {
            writer.start_file(&item.rel_path, opts).map_err(zip_err)?;
            let mut f = File::open(&item.abs_path)?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                check_cancelled()?;
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                progress_add(n as u64);
            }
            file_count += 1;
        }
    }

    let mut finished = writer.finish().map_err(zip_err)?;
    finished.flush()?;
    drop(finished);

    progress_finish();
    let compressed_size = fs::metadata(output_path)?.len();
    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);
    let ratio = if compressed_size > 0 && total_raw_bytes > 0 {
        total_raw_bytes as f64 / compressed_size as f64
    } else {
        1.0
    };
    let bpb = if total_raw_bytes > 0 {
        (compressed_size as f64 * 8.0) / total_raw_bytes as f64
    } else {
        0.0
    };
    let speed_mbps = (total_raw_bytes as f64 / (1024.0 * 1024.0)) / elapsed;

    Ok(CreateResult {
        output_path: output_path.to_string(),
        format: "zip".to_string(),
        level,
        solid: false,
        encrypted: false,
        file_count,
        dir_count,
        original_size: total_raw_bytes,
        compressed_size,
        ratio,
        bpb,
        elapsed_secs: elapsed,
        speed_mbps,
    })
}

pub fn inspect_zip(archive_path: &str) -> Result<ArchiveInspection> {
    let comp_file_size = fs::metadata(archive_path)?.len();
    let f = File::open(archive_path)?;
    let mut archive = ZipArchive::new(f).map_err(zip_err)?;

    let mut file_count = 0usize;
    let mut dir_count = 0usize;
    let mut original_size = 0u64;
    let mut encrypted = false;
    let mut entries = Vec::with_capacity(archive.len());

    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(zip_err)?;
        if entry.encrypted() {
            encrypted = true;
        }
        let is_dir = entry.is_dir();
        let name = entry.name().trim_end_matches('/').to_string();
        if name.is_empty() {
            continue;
        }
        if is_dir {
            dir_count += 1;
        } else {
            file_count += 1;
            original_size = original_size.saturating_add(entry.size());
        }
        entries.push(ArchiveEntryInfo {
            path: name,
            is_dir,
            size: entry.size(),
            compressed_size: entry.compressed_size(),
            mtime_unix: 0,
            unix_mode: entry.unix_mode().unwrap_or(if is_dir { 0o755 } else { 0o644 }),
            crc32: entry.crc32(),
        });
    }

    let ratio = if comp_file_size > 0 && original_size > 0 {
        original_size as f64 / comp_file_size as f64
    } else {
        1.0
    };
    let bpb = if original_size > 0 {
        (comp_file_size as f64 * 8.0) / original_size as f64
    } else {
        0.0
    };

    Ok(ArchiveInspection {
        archive_path: archive_path.to_string(),
        format: "zip".to_string(),
        version: 2,
        level: 6,
        solid: false,
        encrypted,
        file_count,
        dir_count,
        original_size,
        compressed_size: comp_file_size,
        ratio,
        bpb,
        frame_hash: String::from("ZIP-CRC32"),
        entries,
        blocks: Vec::new(),
    })
}

pub fn extract_zip(
    archive_path: &str,
    output_dir: &str,
    selected_entries: Option<&[String]>,
) -> Result<ExtractResult> {
    let t0 = Instant::now();
    progress_reset(PHASE_EXTRACTING, 1);

    let f = File::open(archive_path)?;
    let mut archive = ZipArchive::new(f).map_err(zip_err)?;

    let filter_set: Option<HashSet<&str>> =
        selected_entries.map(|list| list.iter().map(|s| s.as_str()).collect());
    let is_selected = |entry_path: &str| -> bool {
        match &filter_set {
            None => true,
            Some(set) => {
                if set.contains(entry_path) {
                    return true;
                }
                set.iter().any(|sel| {
                    let prefix = sel.trim_end_matches('/');
                    entry_path.starts_with(prefix)
                        && entry_path.as_bytes().get(prefix.len()) == Some(&b'/')
                })
            }
        }
    };

    let mut total_bytes = 0u64;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(zip_err)?;
        let clean = entry.name().trim_end_matches('/');
        if !entry.is_dir() && is_selected(clean) {
            total_bytes = total_bytes.saturating_add(entry.size());
        }
    }
    progress_set_total(total_bytes.max(1));

    let out_root = Path::new(output_dir);
    fs::create_dir_all(out_root)?;

    let mut extracted_files = 0usize;
    let mut extracted_dirs = 0usize;
    let mut extracted_bytes = 0u64;
    let mut extracted_paths = Vec::new();

    for i in 0..archive.len() {
        check_cancelled()?;
        let mut entry = archive.by_index(i).map_err(zip_err)?;
        let raw_name = entry.name().to_string();
        let clean_name = raw_name.trim_end_matches('/');
        if clean_name.is_empty() || !is_selected(clean_name) {
            continue;
        }

        // Dual path-traversal guard: zip crate enclosed_name + our strict sanitizer
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| ArchiverError::UnsafePath(raw_name.clone()))?;
        let rel_safe = sanitize_rel_path(&enclosed.to_string_lossy())?;
        let dest = out_root.join(&rel_safe);

        if entry.is_dir() {
            fs::create_dir_all(&dest)?;
            if let Some(m) = entry.unix_mode() {
                apply_unix_mode(&dest, m);
            }
            extracted_dirs += 1;
        } else {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_f = File::create(&dest)?;
            let mut buf = [0u8; 64 * 1024];
            let mut written = 0u64;
            loop {
                check_cancelled()?;
                let n = entry.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out_f.write_all(&buf[..n])?;
                written += n as u64;
                progress_add(n as u64);
            }
            if let Some(m) = entry.unix_mode() {
                apply_unix_mode(&dest, m);
            }
            extracted_files += 1;
            extracted_bytes = extracted_bytes.saturating_add(written);
            extracted_paths.push(dest.to_string_lossy().into_owned());
        }
    }

    progress_finish();
    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);
    let speed_mbps = (extracted_bytes as f64 / (1024.0 * 1024.0)) / elapsed;

    Ok(ExtractResult {
        output_dir: output_dir.to_string(),
        format: "zip".to_string(),
        extracted_files,
        extracted_dirs,
        extracted_bytes,
        elapsed_secs: elapsed,
        speed_mbps,
        extracted_paths,
    })
}

pub fn verify_zip(archive_path: &str) -> Result<VerifyResult> {
    let t0 = Instant::now();
    progress_reset(PHASE_VERIFYING, 1);

    let f = File::open(archive_path)?;
    let mut archive = ZipArchive::new(f).map_err(zip_err)?;
    let mut total_bytes = 0u64;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(zip_err)?;
        if !entry.is_dir() {
            total_bytes = total_bytes.saturating_add(entry.size());
        }
    }
    progress_set_total(total_bytes.max(1));

    let mut verified_files = 0usize;
    let mut verified_bytes = 0u64;

    for i in 0..archive.len() {
        check_cancelled()?;
        let mut entry = archive.by_index(i).map_err(zip_err)?;
        let raw_name = entry.name().to_string();
        if entry.enclosed_name().is_none() {
            return Err(ArchiverError::UnsafePath(raw_name));
        }
        if entry.is_dir() {
            continue;
        }
        let expected_crc = entry.crc32();
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut data)?;
        let actual_crc = crc32(&data);
        if actual_crc != expected_crc {
            return Err(ArchiverError::ChecksumMismatch(format!(
                "ZIP CRC32 mismatch on '{}'",
                raw_name
            )));
        }
        verified_files += 1;
        verified_bytes = verified_bytes.saturating_add(data.len() as u64);
        progress_add(data.len() as u64);
    }

    progress_finish();
    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);

    Ok(VerifyResult {
        archive_path: archive_path.to_string(),
        format: "zip".to_string(),
        verified_files,
        verified_bytes,
        elapsed_secs: elapsed,
        ok: true,
        message: format!(
            "All {} ZIP entries ({} bytes) passed CRC32 verification.",
            verified_files, verified_bytes
        ),
    })
}

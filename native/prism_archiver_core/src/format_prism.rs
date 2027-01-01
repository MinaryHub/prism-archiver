//! `.prism` (`PRMA` v1) multi-file & folder container with Solid/Independent modes
//! and optional AES-256-GCM + PBKDF2-HMAC-SHA256 authenticated encryption.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use pbkdf2::pbkdf2_hmac;
use prism_codec::checksum::crc32;
use prism_codec::{compress, decompress, inspect, CompressOptions};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::{
    apply_unix_mode, blocks_from_frame_stats, check_cancelled, collect_inputs, progress_add,
    progress_finish, progress_reset, progress_set_done, progress_set_phase, progress_set_total,
    sanitize_rel_path, ArchiveEntryInfo, ArchiveInspection, ArchiverError, BlockTelemetry,
    CreateResult, ExtractResult, Result, VerifyResult, PHASE_COMPRESSING, PHASE_DECRYPTING,
    PHASE_ENCRYPTING, PHASE_EXTRACTING, PHASE_SCANNING, PHASE_VERIFYING,
};

pub const PRMA_MAGIC: &[u8; 4] = b"PRMA";
pub const PRMA_VERSION: u8 = 1;
pub const FLAG_SOLID: u8 = 0x01;
pub const FLAG_ENCRYPTED: u8 = 0x02;
pub const DEFAULT_PBKDF2_ITERS: u32 = 200_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrismArchiveEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub offset: u64,
    pub compressed_size: u64,
    pub mtime_unix: i64,
    pub unix_mode: u32,
    pub crc32: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrismArchiveIndex {
    pub created_with: String,
    pub solid: bool,
    pub level: u8,
    pub entries: Vec<PrismArchiveEntry>,
}

struct ParsedHeader {
    version: u8,
    flags: u8,
    level: u8,
    header_bytes: [u8; 8],
}

fn parse_header(raw: &[u8]) -> Result<ParsedHeader> {
    if raw.len() < 8 {
        return Err(ArchiverError::CorruptArchive(
            "Archive file is shorter than 8-byte PRMA header".into(),
        ));
    }
    if &raw[0..4] != PRMA_MAGIC {
        return Err(ArchiverError::UnsupportedFormat(
            "Missing PRMA magic header".into(),
        ));
    }
    let version = raw[4];
    if version != PRMA_VERSION {
        return Err(ArchiverError::UnsupportedFormat(format!(
            "Unsupported .prism archive version: {}",
            version
        )));
    }
    let mut header_bytes = [0u8; 8];
    header_bytes.copy_from_slice(&raw[0..8]);
    Ok(ParsedHeader {
        version,
        flags: raw[5],
        level: raw[6],
        header_bytes,
    })
}

fn decrypt_inner(raw: &[u8], hdr: &ParsedHeader, password: Option<&str>) -> Result<Vec<u8>> {
    if (hdr.flags & FLAG_ENCRYPTED) == 0 {
        return Ok(raw[8..].to_vec());
    }
    let pwd = match password {
        Some(p) if !p.is_empty() => p,
        _ => return Err(ArchiverError::PasswordRequired),
    };
    // Envelope: 16-byte salt + 4-byte LE iters + 12-byte nonce + ciphertext (min 16-byte tag)
    if raw.len() < 8 + 16 + 4 + 12 + 16 {
        return Err(ArchiverError::CorruptArchive(
            "Truncated encrypted .prism envelope".into(),
        ));
    }
    progress_set_phase(PHASE_DECRYPTING);
    let salt = &raw[8..24];
    let iters = u32::from_le_bytes([raw[24], raw[25], raw[26], raw[27]]);
    if iters < 1_000 || iters > 5_000_000 {
        return Err(ArchiverError::CorruptArchive(
            "Invalid PBKDF2 iteration count in archive header".into(),
        ));
    }
    let nonce_bytes = &raw[28..40];
    let ciphertext = &raw[40..];

    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(pwd.as_bytes(), salt, iters, &mut key);
    let cipher = Aes256Gcm::new(&key.into());
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(nonce_bytes),
            Payload {
                msg: ciphertext,
                aad: &hdr.header_bytes,
            },
        )
        .map_err(|_| ArchiverError::InvalidPassword)?;
    Ok(plaintext)
}

fn split_inner_index_and_payload(inner: &[u8]) -> Result<(PrismArchiveIndex, &[u8])> {
    if inner.len() < 4 {
        return Err(ArchiverError::CorruptArchive(
            "Truncated .prism inner payload".into(),
        ));
    }
    let idx_len = u32::from_le_bytes([inner[0], inner[1], inner[2], inner[3]]) as usize;
    if inner.len() < 4 + idx_len {
        return Err(ArchiverError::CorruptArchive(
            "Truncated .prism compressed index".into(),
        ));
    }
    let idx_prsm = &inner[4..4 + idx_len];
    let idx_json = decompress(idx_prsm)?;
    let index: PrismArchiveIndex = serde_json::from_slice(&idx_json)
        .map_err(|e| ArchiverError::CorruptArchive(format!("Corrupt archive index JSON: {}", e)))?;
    Ok((index, &inner[4 + idx_len..]))
}

fn ext_sort_key(path: &str) -> (String, String) {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    (ext, path.to_string())
}

pub fn create_prism(
    input_paths: &[String],
    output_path: &str,
    level: u8,
    solid: bool,
    password: Option<&str>,
) -> Result<CreateResult> {
    let t0 = Instant::now();
    let level = level.clamp(1, 9);
    progress_reset(PHASE_SCANNING, 1);

    let (mut items, total_raw_bytes) = collect_inputs(input_paths)?;
    let total_work = total_raw_bytes.max(1);
    progress_set_total(total_work);
    progress_set_phase(PHASE_COMPRESSING);

    // Separate directories and files
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for item in items.drain(..) {
        if item.is_dir {
            dirs.push(item);
        } else {
            files.push(item);
        }
    }
    dirs.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    if solid {
        files.sort_by(|a, b| ext_sort_key(&a.rel_path).cmp(&ext_sort_key(&b.rel_path)));
    } else {
        files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    }

    let mut entries: Vec<PrismArchiveEntry> = Vec::with_capacity(dirs.len() + files.len());
    for d in &dirs {
        entries.push(PrismArchiveEntry {
            path: d.rel_path.clone(),
            is_dir: true,
            size: 0,
            offset: 0,
            compressed_size: 0,
            mtime_unix: d.mtime_unix,
            unix_mode: d.unix_mode,
            crc32: 0,
        });
    }

    let opts = CompressOptions::with_level(level);
    let data_payload: Vec<u8>;

    if solid {
        let mut solid_buf = Vec::with_capacity(total_raw_bytes as usize);
        let mut file_indices = Vec::with_capacity(files.len());

        for f in &files {
            check_cancelled()?;
            let bytes = fs::read(&f.abs_path)?;
            let offset = solid_buf.len() as u64;
            let file_crc = crc32(&bytes);
            solid_buf.extend_from_slice(&bytes);
            progress_add((bytes.len() as u64) / 2);

            let idx = entries.len();
            entries.push(PrismArchiveEntry {
                path: f.rel_path.clone(),
                is_dir: false,
                size: bytes.len() as u64,
                offset,
                compressed_size: 0,
                mtime_unix: f.mtime_unix,
                unix_mode: f.unix_mode,
                crc32: file_crc,
            });
            file_indices.push(idx);
        }

        check_cancelled()?;
        data_payload = if solid_buf.is_empty() {
            Vec::new()
        } else {
            compress(&solid_buf, &opts)
        };
        progress_set_done(total_work);

        // Assign proportional compressed sizes for UI display
        let solid_raw = solid_buf.len() as u64;
        let solid_comp = data_payload.len() as u64;
        if solid_raw > 0 {
            for idx in file_indices {
                let sz = entries[idx].size;
                entries[idx].compressed_size = ((sz as u128 * solid_comp as u128) / solid_raw as u128) as u64;
            }
        }
    } else {
        let mut payload = Vec::new();
        for f in &files {
            check_cancelled()?;
            let bytes = fs::read(&f.abs_path)?;
            let file_crc = crc32(&bytes);
            let offset = payload.len() as u64;
            let comp_len = if bytes.is_empty() {
                0u64
            } else {
                let comp = compress(&bytes, &opts);
                let clen = comp.len() as u64;
                payload.extend_from_slice(&comp);
                clen
            };
            progress_add(bytes.len() as u64);

            entries.push(PrismArchiveEntry {
                path: f.rel_path.clone(),
                is_dir: false,
                size: bytes.len() as u64,
                offset,
                compressed_size: comp_len,
                mtime_unix: f.mtime_unix,
                unix_mode: f.unix_mode,
                crc32: file_crc,
            });
        }
        data_payload = payload;
    }

    let index = PrismArchiveIndex {
        created_with: format!("PRISM Archiver {} (prism-codec {})", crate::ARCHIVER_VERSION, crate::CODEC_VERSION),
        solid,
        level,
        entries,
    };
    let index_json = serde_json::to_vec(&index)
        .map_err(|e| ArchiverError::Internal(format!("Index serialize error: {}", e)))?;
    let index_prsm = compress(&index_json, &CompressOptions::with_level(3));

    let mut inner = Vec::with_capacity(4 + index_prsm.len() + data_payload.len());
    inner.extend_from_slice(&(index_prsm.len() as u32).to_le_bytes());
    inner.extend_from_slice(&index_prsm);
    inner.extend_from_slice(&data_payload);

    let has_pwd = password.map(|p| !p.is_empty()).unwrap_or(false);
    let mut flags = 0u8;
    if solid {
        flags |= FLAG_SOLID;
    }
    if has_pwd {
        flags |= FLAG_ENCRYPTED;
    }
    let header8: [u8; 8] = [
        PRMA_MAGIC[0],
        PRMA_MAGIC[1],
        PRMA_MAGIC[2],
        PRMA_MAGIC[3],
        PRMA_VERSION,
        flags,
        level,
        0,
    ];

    let mut out_bytes = Vec::with_capacity(8 + 32 + inner.len() + 16);
    out_bytes.extend_from_slice(&header8);

    if let Some(pwd) = password.filter(|p| !p.is_empty()) {
        check_cancelled()?;
        progress_set_phase(PHASE_ENCRYPTING);
        let mut salt = [0u8; 16];
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut salt)
            .map_err(|e| ArchiverError::Internal(format!("RNG salt failure: {}", e)))?;
        getrandom::getrandom(&mut nonce)
            .map_err(|e| ArchiverError::Internal(format!("RNG nonce failure: {}", e)))?;

        let mut key = [0u8; 32];
        pbkdf2_hmac::<Sha256>(pwd.as_bytes(), &salt, DEFAULT_PBKDF2_ITERS, &mut key);
        let cipher = Aes256Gcm::new(&key.into());
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &inner,
                    aad: &header8,
                },
            )
            .map_err(|e| ArchiverError::Internal(format!("AES-256-GCM encryption failed: {}", e)))?;

        out_bytes.extend_from_slice(&salt);
        out_bytes.extend_from_slice(&DEFAULT_PBKDF2_ITERS.to_le_bytes());
        out_bytes.extend_from_slice(&nonce);
        out_bytes.extend_from_slice(&ciphertext);
    } else {
        out_bytes.extend_from_slice(&inner);
    }

    if let Some(parent) = Path::new(output_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &out_bytes)?;
    progress_finish();

    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);
    let compressed_size = out_bytes.len() as u64;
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
        format: "prism".to_string(),
        level,
        solid,
        encrypted: has_pwd,
        file_count: files.len(),
        dir_count: dirs.len(),
        original_size: total_raw_bytes,
        compressed_size,
        ratio,
        bpb,
        elapsed_secs: elapsed,
        speed_mbps,
    })
}

pub fn inspect_prism(archive_path: &str, password: Option<&str>) -> Result<ArchiveInspection> {
    let raw = fs::read(archive_path)?;
    let hdr = parse_header(&raw)?;
    let inner = decrypt_inner(&raw, &hdr, password)?;
    let (index, data_payload) = split_inner_index_and_payload(&inner)?;

    let solid = (hdr.flags & FLAG_SOLID) != 0;
    let encrypted = (hdr.flags & FLAG_ENCRYPTED) != 0;

    let mut file_count = 0usize;
    let mut dir_count = 0usize;
    let mut original_size = 0u64;
    let mut entries_info = Vec::with_capacity(index.entries.len());

    for e in &index.entries {
        if e.is_dir {
            dir_count += 1;
        } else {
            file_count += 1;
            original_size = original_size.saturating_add(e.size);
        }
        entries_info.push(ArchiveEntryInfo {
            path: e.path.clone(),
            is_dir: e.is_dir,
            size: e.size,
            compressed_size: e.compressed_size,
            mtime_unix: e.mtime_unix,
            unix_mode: e.unix_mode,
            crc32: e.crc32,
        });
    }

    let mut blocks: Vec<BlockTelemetry> = Vec::new();
    let mut frame_hash = String::from("0000000000000000");

    if solid {
        if !data_payload.is_empty() {
            let st = inspect(data_payload)?;
            frame_hash = format!("{:016x}", st.frame_hash);
            blocks = blocks_from_frame_stats(&st, Some("(Solid Stream)".to_string()));
        }
    } else {
        let mut combined_hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut global_idx = 0usize;
        for e in &index.entries {
            if e.is_dir || e.compressed_size == 0 {
                continue;
            }
            let start = e.offset as usize;
            let end = start.saturating_add(e.compressed_size as usize);
            if end > data_payload.len() {
                return Err(ArchiverError::CorruptArchive(format!(
                    "Entry '{}' exceeds payload bounds",
                    e.path
                )));
            }
            let st = inspect(&data_payload[start..end])?;
            combined_hash ^= st.frame_hash;
            combined_hash = combined_hash.wrapping_mul(0x0000_0100_0000_01b3);
            if blocks.len() < 512 {
                for mut b in blocks_from_frame_stats(&st, Some(e.path.clone())) {
                    b.index = global_idx;
                    global_idx += 1;
                    blocks.push(b);
                    if blocks.len() >= 512 {
                        break;
                    }
                }
            }
        }
        frame_hash = format!("{:016x}", combined_hash);
    }

    let compressed_size = raw.len() as u64;
    let ratio = if compressed_size > 0 && original_size > 0 {
        original_size as f64 / compressed_size as f64
    } else {
        1.0
    };
    let bpb = if original_size > 0 {
        (compressed_size as f64 * 8.0) / original_size as f64
    } else {
        0.0
    };

    Ok(ArchiveInspection {
        archive_path: archive_path.to_string(),
        format: "prism".to_string(),
        version: hdr.version,
        level: hdr.level,
        solid,
        encrypted,
        file_count,
        dir_count,
        original_size,
        compressed_size,
        ratio,
        bpb,
        frame_hash,
        entries: entries_info,
        blocks,
    })
}

pub fn extract_prism(
    archive_path: &str,
    output_dir: &str,
    password: Option<&str>,
    selected_entries: Option<&[String]>,
) -> Result<ExtractResult> {
    let t0 = Instant::now();
    progress_reset(PHASE_EXTRACTING, 1);

    let raw = fs::read(archive_path)?;
    let hdr = parse_header(&raw)?;
    let inner = decrypt_inner(&raw, &hdr, password)?;
    let (index, data_payload) = split_inner_index_and_payload(&inner)?;

    progress_set_phase(PHASE_EXTRACTING);
    let solid = (hdr.flags & FLAG_SOLID) != 0;

    let filter_set: Option<HashSet<&str>> =
        selected_entries.map(|list| list.iter().map(|s| s.as_str()).collect());
    let is_selected = |entry_path: &str| -> bool {
        match &filter_set {
            None => true,
            Some(set) => {
                if set.contains(entry_path) {
                    return true;
                }
                // Also match entries inside a selected folder
                set.iter().any(|sel| {
                    let prefix = sel.trim_end_matches('/');
                    entry_path.starts_with(prefix)
                        && entry_path.as_bytes().get(prefix.len()) == Some(&b'/')
                })
            }
        }
    };

    let target_entries: Vec<&PrismArchiveEntry> = index
        .entries
        .iter()
        .filter(|e| is_selected(&e.path))
        .collect();

    let total_bytes: u64 = target_entries.iter().map(|e| e.size).sum();
    progress_set_total(total_bytes.max(1));

    let out_root = Path::new(output_dir);
    fs::create_dir_all(out_root)?;

    let mut extracted_files = 0usize;
    let mut extracted_dirs = 0usize;
    let mut extracted_bytes = 0u64;
    let mut extracted_paths = Vec::new();

    if solid {
        let solid_buf = if data_payload.is_empty() {
            Vec::new()
        } else {
            decompress(data_payload)?
        };

        for e in target_entries {
            check_cancelled()?;
            let rel_safe = sanitize_rel_path(&e.path)?;
            let dest = out_root.join(&rel_safe);

            if e.is_dir {
                fs::create_dir_all(&dest)?;
                apply_unix_mode(&dest, e.unix_mode);
                extracted_dirs += 1;
            } else {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }
                let start = e.offset as usize;
                let end = start.saturating_add(e.size as usize);
                if end > solid_buf.len() {
                    return Err(ArchiverError::CorruptArchive(format!(
                        "Solid slice out of bounds for '{}'",
                        e.path
                    )));
                }
                let slice = &solid_buf[start..end];
                let actual_crc = crc32(slice);
                if actual_crc != e.crc32 {
                    return Err(ArchiverError::ChecksumMismatch(format!(
                        "CRC32 mismatch on '{}' (expected {:08x}, got {:08x})",
                        e.path, e.crc32, actual_crc
                    )));
                }
                fs::write(&dest, slice)?;
                apply_unix_mode(&dest, e.unix_mode);
                extracted_files += 1;
                extracted_bytes = extracted_bytes.saturating_add(e.size);
                extracted_paths.push(dest.to_string_lossy().into_owned());
                progress_add(e.size);
            }
        }
    } else {
        for e in target_entries {
            check_cancelled()?;
            let rel_safe = sanitize_rel_path(&e.path)?;
            let dest = out_root.join(&rel_safe);

            if e.is_dir {
                fs::create_dir_all(&dest)?;
                apply_unix_mode(&dest, e.unix_mode);
                extracted_dirs += 1;
            } else {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }
                let bytes = if e.size == 0 && e.compressed_size == 0 {
                    Vec::new()
                } else {
                    let start = e.offset as usize;
                    let end = start.saturating_add(e.compressed_size as usize);
                    if end > data_payload.len() {
                        return Err(ArchiverError::CorruptArchive(format!(
                            "Independent slice out of bounds for '{}'",
                            e.path
                        )));
                    }
                    decompress(&data_payload[start..end])?
                };
                if bytes.len() as u64 != e.size {
                    return Err(ArchiverError::CorruptArchive(format!(
                        "Size mismatch on '{}': expected {}, got {}",
                        e.path,
                        e.size,
                        bytes.len()
                    )));
                }
                let actual_crc = crc32(&bytes);
                if actual_crc != e.crc32 {
                    return Err(ArchiverError::ChecksumMismatch(format!(
                        "CRC32 mismatch on '{}' (expected {:08x}, got {:08x})",
                        e.path, e.crc32, actual_crc
                    )));
                }
                fs::write(&dest, &bytes)?;
                apply_unix_mode(&dest, e.unix_mode);
                extracted_files += 1;
                extracted_bytes = extracted_bytes.saturating_add(e.size);
                extracted_paths.push(dest.to_string_lossy().into_owned());
                progress_add(e.size);
            }
        }
    }

    progress_finish();
    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);
    let speed_mbps = (extracted_bytes as f64 / (1024.0 * 1024.0)) / elapsed;

    Ok(ExtractResult {
        output_dir: output_dir.to_string(),
        format: "prism".to_string(),
        extracted_files,
        extracted_dirs,
        extracted_bytes,
        elapsed_secs: elapsed,
        speed_mbps,
        extracted_paths,
    })
}

pub fn verify_prism(archive_path: &str, password: Option<&str>) -> Result<VerifyResult> {
    let t0 = Instant::now();
    progress_reset(PHASE_VERIFYING, 1);

    let raw = fs::read(archive_path)?;
    let hdr = parse_header(&raw)?;
    let inner = decrypt_inner(&raw, &hdr, password)?;
    let (index, data_payload) = split_inner_index_and_payload(&inner)?;

    progress_set_phase(PHASE_VERIFYING);
    let solid = (hdr.flags & FLAG_SOLID) != 0;
    let total_bytes: u64 = index.entries.iter().map(|e| e.size).sum();
    progress_set_total(total_bytes.max(1));

    let mut verified_files = 0usize;
    let mut verified_bytes = 0u64;

    if solid {
        let solid_buf = if data_payload.is_empty() {
            Vec::new()
        } else {
            decompress(data_payload)?
        };
        for e in &index.entries {
            check_cancelled()?;
            sanitize_rel_path(&e.path)?;
            if !e.is_dir {
                let start = e.offset as usize;
                let end = start.saturating_add(e.size as usize);
                if end > solid_buf.len() {
                    return Err(ArchiverError::CorruptArchive(format!(
                        "Solid bounds invalid for '{}'",
                        e.path
                    )));
                }
                let actual = crc32(&solid_buf[start..end]);
                if actual != e.crc32 {
                    return Err(ArchiverError::ChecksumMismatch(format!(
                        "CRC32 mismatch on '{}'",
                        e.path
                    )));
                }
                verified_files += 1;
                verified_bytes = verified_bytes.saturating_add(e.size);
                progress_add(e.size);
            }
        }
    } else {
        for e in &index.entries {
            check_cancelled()?;
            sanitize_rel_path(&e.path)?;
            if !e.is_dir {
                let bytes = if e.size == 0 && e.compressed_size == 0 {
                    Vec::new()
                } else {
                    let start = e.offset as usize;
                    let end = start.saturating_add(e.compressed_size as usize);
                    if end > data_payload.len() {
                        return Err(ArchiverError::CorruptArchive(format!(
                            "Independent bounds invalid for '{}'",
                            e.path
                        )));
                    }
                    decompress(&data_payload[start..end])?
                };
                if bytes.len() as u64 != e.size || crc32(&bytes) != e.crc32 {
                    return Err(ArchiverError::ChecksumMismatch(format!(
                        "Integrity check failed for '{}'",
                        e.path
                    )));
                }
                verified_files += 1;
                verified_bytes = verified_bytes.saturating_add(e.size);
                progress_add(e.size);
            }
        }
    }

    progress_finish();
    let elapsed = t0.elapsed().as_secs_f64().max(1e-6);

    Ok(VerifyResult {
        archive_path: archive_path.to_string(),
        format: "prism".to_string(),
        verified_files,
        verified_bytes,
        elapsed_secs: elapsed,
        ok: true,
        message: format!(
            "All {} files ({} bytes) passed CRC32 & PRISM frame integrity checks.",
            verified_files, verified_bytes
        ),
    })
}

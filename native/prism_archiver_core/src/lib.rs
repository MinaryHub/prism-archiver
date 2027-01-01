//! PRISM Archiver Core — Multi-format archive engine (.prism / .prsm / .zip),
//! AES-256-GCM password encryption, block telemetry inspection, C FFI, and CLI support.

pub mod ffi;
pub mod format_prism;
pub mod format_prsm;
pub mod format_zip;
pub mod ops;

use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

pub const ARCHIVER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CODEC_VERSION: &str = prism_codec::LIBRARY_VERSION;

/// Progress phase constants exposed to Dart FFI.
pub const PHASE_IDLE: u32 = 0;
pub const PHASE_SCANNING: u32 = 1;
pub const PHASE_COMPRESSING: u32 = 2;
pub const PHASE_ENCRYPTING: u32 = 3;
pub const PHASE_DECRYPTING: u32 = 4;
pub const PHASE_EXTRACTING: u32 = 5;
pub const PHASE_VERIFYING: u32 = 6;
pub const PHASE_BENCHMARKING: u32 = 7;

static PROGRESS_DONE: AtomicU64 = AtomicU64::new(0);
static PROGRESS_TOTAL: AtomicU64 = AtomicU64::new(0);
static PROGRESS_PHASE: AtomicU32 = AtomicU32::new(PHASE_IDLE);
static CANCEL_FLAG: AtomicBool = AtomicBool::new(false);

pub fn progress_reset(phase: u32, total: u64) {
    CANCEL_FLAG.store(false, Ordering::SeqCst);
    PROGRESS_DONE.store(0, Ordering::Relaxed);
    PROGRESS_TOTAL.store(total, Ordering::Relaxed);
    PROGRESS_PHASE.store(phase, Ordering::Relaxed);
}

pub fn progress_set_phase(phase: u32) {
    PROGRESS_PHASE.store(phase, Ordering::Relaxed);
}

pub fn progress_set_total(total: u64) {
    PROGRESS_TOTAL.store(total, Ordering::Relaxed);
}

pub fn progress_add(delta: u64) {
    PROGRESS_DONE.fetch_add(delta, Ordering::Relaxed);
}

pub fn progress_set_done(done: u64) {
    PROGRESS_DONE.store(done, Ordering::Relaxed);
}

pub fn progress_finish() {
    let total = PROGRESS_TOTAL.load(Ordering::Relaxed);
    PROGRESS_DONE.store(total, Ordering::Relaxed);
    PROGRESS_PHASE.store(PHASE_IDLE, Ordering::Relaxed);
}

pub fn progress_snapshot() -> (u64, u64, u32) {
    (
        PROGRESS_DONE.load(Ordering::Relaxed),
        PROGRESS_TOTAL.load(Ordering::Relaxed),
        PROGRESS_PHASE.load(Ordering::Relaxed),
    )
}

pub fn request_cancel() {
    CANCEL_FLAG.store(true, Ordering::SeqCst);
}

pub fn check_cancelled() -> Result<()> {
    if CANCEL_FLAG.load(Ordering::Relaxed) {
        Err(ArchiverError::Cancelled)
    } else {
        Ok(())
    }
}

/// Structured error type with machine-readable error codes for Flutter UI localization.
#[derive(Debug)]
pub enum ArchiverError {
    InvalidArgument(String),
    Io(std::io::Error),
    UnsupportedFormat(String),
    CorruptArchive(String),
    PasswordRequired,
    InvalidPassword,
    ChecksumMismatch(String),
    UnsafePath(String),
    Cancelled,
    Internal(String),
}

impl ArchiverError {
    pub fn code(&self) -> &'static str {
        match self {
            ArchiverError::InvalidArgument(_) => "INVALID_ARGUMENT",
            ArchiverError::Io(_) => "IO_ERROR",
            ArchiverError::UnsupportedFormat(_) => "UNSUPPORTED_FORMAT",
            ArchiverError::CorruptArchive(_) => "CORRUPT_ARCHIVE",
            ArchiverError::PasswordRequired => "PASSWORD_REQUIRED",
            ArchiverError::InvalidPassword => "INVALID_PASSWORD",
            ArchiverError::ChecksumMismatch(_) => "CHECKSUM_MISMATCH",
            ArchiverError::UnsafePath(_) => "UNSAFE_PATH",
            ArchiverError::Cancelled => "CANCELLED",
            ArchiverError::Internal(_) => "INTERNAL_ERROR",
        }
    }
}

impl fmt::Display for ArchiverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiverError::InvalidArgument(s) => write!(f, "Invalid argument: {}", s),
            ArchiverError::Io(e) => write!(f, "I/O error: {}", e),
            ArchiverError::UnsupportedFormat(s) => write!(f, "Unsupported archive format: {}", s),
            ArchiverError::CorruptArchive(s) => write!(f, "Corrupt archive: {}", s),
            ArchiverError::PasswordRequired => write!(f, "Password is required to open this encrypted archive"),
            ArchiverError::InvalidPassword => write!(f, "Incorrect password or damaged encrypted archive"),
            ArchiverError::ChecksumMismatch(s) => write!(f, "Integrity checksum mismatch: {}", s),
            ArchiverError::UnsafePath(s) => write!(f, "Rejected unsafe archive entry path: {}", s),
            ArchiverError::Cancelled => write!(f, "Operation cancelled by user"),
            ArchiverError::Internal(s) => write!(f, "Internal error: {}", s),
        }
    }
}

impl std::error::Error for ArchiverError {}

impl From<std::io::Error> for ArchiverError {
    fn from(e: std::io::Error) -> Self {
        ArchiverError::Io(e)
    }
}

impl From<prism_codec::PrismError> for ArchiverError {
    fn from(e: prism_codec::PrismError) -> Self {
        match e {
            prism_codec::PrismError::ChecksumMismatch {
                expected,
                actual,
                context,
            } => ArchiverError::ChecksumMismatch(format!(
                "PRISM checksum mismatch in {} (expected {:#018x}, got {:#018x})",
                context, expected, actual
            )),
            prism_codec::PrismError::InvalidMagic => {
                ArchiverError::CorruptArchive("Invalid PRISM frame magic".into())
            }
            prism_codec::PrismError::UnsupportedVersion(v) => {
                ArchiverError::UnsupportedFormat(format!("Unsupported PRISM version {}", v))
            }
            prism_codec::PrismError::TruncatedInput(ctx) => {
                ArchiverError::CorruptArchive(format!("Truncated PRISM stream while reading {}", ctx))
            }
            prism_codec::PrismError::CorruptStream(msg) => {
                ArchiverError::CorruptArchive(msg.to_string())
            }
            prism_codec::PrismError::IoError(msg) => ArchiverError::Internal(msg),
        }
    }
}

pub type Result<T> = std::result::Result<T, ArchiverError>;

/// Metadata for a single file or directory inside an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveEntryInfo {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: u64,
    pub mtime_unix: i64,
    pub unix_mode: u32,
    pub crc32: u32,
}

/// Per-block PRISM telemetry exposed to the Block Inspector tab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockTelemetry {
    pub index: usize,
    pub entry_name: Option<String>,
    pub raw_size: usize,
    pub compressed_size: usize,
    pub bpb: f64,
    pub transform: String,
    pub backend: String,
    pub streams: u16,
    pub crc32: String,
}

/// Unified inspection report for `.prism`, `.prsm`, and `.zip`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveInspection {
    pub archive_path: String,
    pub format: String, // "prism" | "prsm" | "zip"
    pub version: u8,
    pub level: u8,
    pub solid: bool,
    pub encrypted: bool,
    pub file_count: usize,
    pub dir_count: usize,
    pub original_size: u64,
    pub compressed_size: u64,
    pub ratio: f64,
    pub bpb: f64,
    pub frame_hash: String,
    pub entries: Vec<ArchiveEntryInfo>,
    pub blocks: Vec<BlockTelemetry>,
}

/// Result returned after creating an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateResult {
    pub output_path: String,
    pub format: String,
    pub level: u8,
    pub solid: bool,
    pub encrypted: bool,
    pub file_count: usize,
    pub dir_count: usize,
    pub original_size: u64,
    pub compressed_size: u64,
    pub ratio: f64,
    pub bpb: f64,
    pub elapsed_secs: f64,
    pub speed_mbps: f64,
}

/// Result returned after extracting an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractResult {
    pub output_dir: String,
    pub format: String,
    pub extracted_files: usize,
    pub extracted_dirs: usize,
    pub extracted_bytes: u64,
    pub elapsed_secs: f64,
    pub speed_mbps: f64,
    pub extracted_paths: Vec<String>,
}

/// Result returned after verifying archive integrity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyResult {
    pub archive_path: String,
    pub format: String,
    pub verified_files: usize,
    pub verified_bytes: u64,
    pub elapsed_secs: f64,
    pub ok: bool,
    pub message: String,
}

/// Single row in the live benchmark comparison table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkRow {
    pub label: String,
    pub format: String,
    pub level: u8,
    pub original_size: u64,
    pub compressed_size: u64,
    pub ratio: f64,
    pub bpb: f64,
    pub compress_secs: f64,
    pub decompress_secs: f64,
    pub compress_mbps: f64,
    pub decompress_mbps: f64,
    pub winners: String,
    pub verified: bool,
}

/// Full benchmark output.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkResult {
    pub source_label: String,
    pub original_size: u64,
    pub rows: Vec<BenchmarkRow>,
}

/// Strictly validates a relative archive path to prevent Zip-Slip / path traversal attacks.
pub fn sanitize_rel_path(rel: &str) -> Result<PathBuf> {
    let normalized = rel.replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./").trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(ArchiverError::UnsafePath(rel.to_string()));
    }
    if trimmed.starts_with('/') {
        return Err(ArchiverError::UnsafePath(rel.to_string()));
    }
    // Reject Windows drive letter prefixes such as C:/... or C:\...
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(ArchiverError::UnsafePath(rel.to_string()));
    }

    let mut out = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.contains('\0') {
                    return Err(ArchiverError::UnsafePath(rel.to_string()));
                }
                out.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ArchiverError::UnsafePath(rel.to_string()));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(ArchiverError::UnsafePath(rel.to_string()));
    }
    Ok(out)
}

/// Convert a sanitized PathBuf into canonical forward-slash UTF-8 archive path.
pub fn path_to_archive_slash(path: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => parts.push(seg.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => {
                return Err(ArchiverError::UnsafePath(
                    path.to_string_lossy().into_owned(),
                ))
            }
        }
    }
    if parts.is_empty() {
        return Err(ArchiverError::UnsafePath(
            path.to_string_lossy().into_owned(),
        ));
    }
    Ok(parts.join("/"))
}

/// Collected filesystem item ready to be archived.
#[derive(Debug, Clone)]
pub struct CollectedItem {
    pub abs_path: PathBuf,
    pub rel_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime_unix: i64,
    pub unix_mode: u32,
}

fn file_mtime_unix(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn file_unix_mode(meta: &fs::Metadata, is_dir: bool) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    let m = meta.permissions().mode() & 0o7777;
    if m == 0 {
        if is_dir { 0o755 } else { 0o644 }
    } else {
        m
    }
}

#[cfg(not(unix))]
fn file_unix_mode(_meta: &fs::Metadata, is_dir: bool) -> u32 {
    if is_dir { 0o755 } else { 0o644 }
}

/// Recursively collects files and directories from user-selected input paths.
pub fn collect_inputs(input_paths: &[String]) -> Result<(Vec<CollectedItem>, u64)> {
    if input_paths.is_empty() {
        return Err(ArchiverError::InvalidArgument(
            "No input files or folders selected".into(),
        ));
    }

    let mut items = Vec::new();
    let mut total_bytes: u64 = 0;

    for raw in input_paths {
        check_cancelled()?;
        let p = PathBuf::from(raw);
        if !p.exists() {
            return Err(ArchiverError::InvalidArgument(format!(
                "Input path does not exist: {}",
                raw
            )));
        }
        let meta = fs::metadata(&p)?;
        let base_name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "archive_root".to_string());

        if meta.is_file() {
            let rel = path_to_archive_slash(&sanitize_rel_path(&base_name)?)?;
            total_bytes = total_bytes.saturating_add(meta.len());
            items.push(CollectedItem {
                abs_path: p,
                rel_path: rel,
                is_dir: false,
                size: meta.len(),
                mtime_unix: file_mtime_unix(&meta),
                unix_mode: file_unix_mode(&meta, false),
            });
        } else if meta.is_dir() {
            let root_rel = path_to_archive_slash(&sanitize_rel_path(&base_name)?)?;
            items.push(CollectedItem {
                abs_path: p.clone(),
                rel_path: root_rel.clone(),
                is_dir: true,
                size: 0,
                mtime_unix: file_mtime_unix(&meta),
                unix_mode: file_unix_mode(&meta, true),
            });
            walk_dir(&p, &root_rel, &mut items, &mut total_bytes)?;
        }
    }

    // Deduplicate identical rel_paths while keeping deterministic order
    let mut seen = std::collections::HashSet::new();
    items.retain(|it| seen.insert((it.rel_path.clone(), it.is_dir)));

    Ok((items, total_bytes))
}

fn walk_dir(
    dir: &Path,
    prefix: &str,
    items: &mut Vec<CollectedItem>,
    total_bytes: &mut u64,
) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        check_cancelled()?;
        let path = entry.path();
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            // Skip symlinks to avoid infinite loops and cross-boundary leaks
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel_raw = format!("{}/{}", prefix, name);
        let rel = path_to_archive_slash(&sanitize_rel_path(&rel_raw)?)?;
        let meta = entry.metadata()?;

        if ft.is_dir() {
            items.push(CollectedItem {
                abs_path: path.clone(),
                rel_path: rel.clone(),
                is_dir: true,
                size: 0,
                mtime_unix: file_mtime_unix(&meta),
                unix_mode: file_unix_mode(&meta, true),
            });
            walk_dir(&path, &rel, items, total_bytes)?;
        } else if ft.is_file() {
            *total_bytes = total_bytes.saturating_add(meta.len());
            items.push(CollectedItem {
                abs_path: path,
                rel_path: rel,
                is_dir: false,
                size: meta.len(),
                mtime_unix: file_mtime_unix(&meta),
                unix_mode: file_unix_mode(&meta, false),
            });
        }
    }
    Ok(())
}

/// Apply unix mode safely on Unix platforms.
pub fn apply_unix_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if mode != 0 {
            let safe_mode = mode & 0o777;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(safe_mode));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
    }
}

pub fn blocks_from_frame_stats(
    stats: &prism_codec::FrameStats,
    entry_name: Option<String>,
) -> Vec<BlockTelemetry> {
    stats
        .blocks
        .iter()
        .map(|b| {
            let bpb = if b.raw_size > 0 {
                (b.compressed_size as f64 * 8.0) / (b.raw_size as f64)
            } else {
                0.0
            };
            BlockTelemetry {
                index: b.index,
                entry_name: entry_name.clone(),
                raw_size: b.raw_size,
                compressed_size: b.compressed_size,
                bpb,
                transform: b.transform.name().to_string(),
                backend: b.backend.name().to_string(),
                streams: b.stream_count,
                crc32: format!("{:08x}", b.crc32),
            }
        })
        .collect()
}

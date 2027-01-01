//! Unified multi-format archive operations and live PRISM vs ZIP benchmark engine.

use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::time::Instant;

use prism_codec::{compress, decompress, inspect, CompressOptions};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::format_prism::{create_prism, extract_prism, inspect_prism, verify_prism, PRMA_MAGIC};
use crate::format_prsm::{create_prsm, extract_prsm, inspect_prsm, verify_prsm};
use crate::format_zip::{create_zip, extract_zip, inspect_zip, verify_zip};
use crate::{
    check_cancelled, collect_inputs, progress_finish, progress_reset, progress_set_done,
    ArchiveInspection, ArchiverError, BenchmarkResult, BenchmarkRow, CreateResult, ExtractResult,
    Result, VerifyResult, PHASE_BENCHMARKING,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedFormat {
    Prism,
    Prsm,
    Zip,
}

/// Inspects the first 4 magic bytes of a file to identify `.prism`, `.prsm`, or `.zip`.
pub fn detect_format(archive_path: &str) -> Result<DetectedFormat> {
    let mut f = File::open(archive_path)?;
    let mut magic = [0u8; 4];
    let n = f.read(&mut magic)?;
    if n < 4 {
        return Err(ArchiverError::UnsupportedFormat(
            "File is too small to be a valid PRISM or ZIP archive".into(),
        ));
    }
    if &magic == PRMA_MAGIC {
        Ok(DetectedFormat::Prism)
    } else if &magic == b"PRSM" {
        Ok(DetectedFormat::Prsm)
    } else if magic[0] == b'P'
        && magic[1] == b'K'
        && ((magic[2] == 0x03 && magic[3] == 0x04)
            || (magic[2] == 0x05 && magic[3] == 0x06)
            || (magic[2] == 0x07 && magic[3] == 0x08))
    {
        Ok(DetectedFormat::Zip)
    } else {
        Err(ArchiverError::UnsupportedFormat(format!(
            "Unrecognized archive header ({:02x} {:02x} {:02x} {:02x})",
            magic[0], magic[1], magic[2], magic[3]
        )))
    }
}

pub fn create_archive(
    input_paths: &[String],
    output_path: &str,
    format: &str,
    level: u8,
    solid: bool,
    password: Option<&str>,
) -> Result<CreateResult> {
    match format.to_ascii_lowercase().as_str() {
        "prism" | "prma" => create_prism(input_paths, output_path, level, solid, password),
        "prsm" => {
            if password.map(|p| !p.is_empty()).unwrap_or(false) {
                return Err(ArchiverError::InvalidArgument(
                    "Password encryption is only supported for .prism archive format.".into(),
                ));
            }
            create_prsm(input_paths, output_path, level)
        }
        "zip" => {
            if password.map(|p| !p.is_empty()).unwrap_or(false) {
                return Err(ArchiverError::InvalidArgument(
                    "AES-256 encryption is supported for .prism format. Choose .prism for password-protected archives."
                        .into(),
                ));
            }
            create_zip(input_paths, output_path, level)
        }
        other => Err(ArchiverError::UnsupportedFormat(format!(
            "Unsupported target format '{}'. Expected prism, prsm, or zip.",
            other
        ))),
    }
}

pub fn inspect_archive(archive_path: &str, password: Option<&str>) -> Result<ArchiveInspection> {
    match detect_format(archive_path)? {
        DetectedFormat::Prism => inspect_prism(archive_path, password),
        DetectedFormat::Prsm => inspect_prsm(archive_path),
        DetectedFormat::Zip => inspect_zip(archive_path),
    }
}

pub fn extract_archive(
    archive_path: &str,
    output_dir: &str,
    password: Option<&str>,
    selected_entries: Option<&[String]>,
) -> Result<ExtractResult> {
    match detect_format(archive_path)? {
        DetectedFormat::Prism => extract_prism(archive_path, output_dir, password, selected_entries),
        DetectedFormat::Prsm => extract_prsm(archive_path, output_dir),
        DetectedFormat::Zip => extract_zip(archive_path, output_dir, selected_entries),
    }
}

pub fn verify_archive(archive_path: &str, password: Option<&str>) -> Result<VerifyResult> {
    match detect_format(archive_path)? {
        DetectedFormat::Prism => verify_prism(archive_path, password),
        DetectedFormat::Prsm => verify_prsm(archive_path),
        DetectedFormat::Zip => verify_zip(archive_path),
    }
}

/// Generates a rich heterogeneous sample payload (JSON telemetry + CSV sensors + IEEE-754 float32 waveform)
/// for instant benchmarking when the user has not selected a custom file.
fn build_builtin_sample_corpus() -> Vec<u8> {
    let mut data = Vec::with_capacity(380 * 1024);
    for i in 0..1800 {
        data.extend_from_slice(
            format!(
                "{{\"seq\":{},\"ts\":\"2027-01-01T09:{:02}:{:02}.{:03}Z\",\"node\":\"kr-seoul-{:02}\",\"temp\":{:.2},\"load\":{:.3},\"ok\":true}}\n",
                500_000 + i,
                (i / 60) % 60,
                i % 60,
                (i * 37) % 1000,
                i % 12,
                36.10 + ((i % 45) as f64) * 0.04,
                0.250 + ((i % 100) as f64) * 0.005
            )
            .as_bytes(),
        );
    }
    data.extend_from_slice(b"timestamp,sensor_id,temperature_c,pressure_kpa,status\n");
    for i in 0..2200 {
        data.extend_from_slice(
            format!(
                "179876{:04},S-{:02},{:.3},{:.2},OK\n",
                i * 3,
                i % 10,
                21.400 + (i as f64) * 0.0015,
                101.25 + ((i % 20) as f64) * 0.01
            )
            .as_bytes(),
        );
    }
    for i in 0..24_000u32 {
        let f = ((i as f32) * 0.02).sin() * 120.0 + ((i as f32) * 0.005).cos() * 15.0;
        data.extend_from_slice(&f.to_le_bytes());
    }
    data
}

/// Benchmarks PRISM -1, PRISM -3, PRISM -9, and ZIP (Deflate -6) on up to 16 MiB of user input
/// (or on the built-in heterogeneous telemetry corpus if `input_paths` is empty).
pub fn benchmark_inputs(input_paths: &[String]) -> Result<BenchmarkResult> {
    const MAX_BENCH_BYTES: usize = 16 * 1024 * 1024;
    progress_reset(PHASE_BENCHMARKING, 4);

    let (source_label, payload) = if input_paths.is_empty() {
        (
            "Built-in Mixed Sample (JSON + CSV + Float32)".to_string(),
            build_builtin_sample_corpus(),
        )
    } else {
        let (items, _) = collect_inputs(input_paths)?;
        let mut buf = Vec::new();
        let mut file_count = 0usize;
        for it in items {
            if it.is_dir {
                continue;
            }
            check_cancelled()?;
            let mut f = File::open(&it.abs_path)?;
            let remaining = MAX_BENCH_BYTES.saturating_sub(buf.len());
            if remaining == 0 {
                break;
            }
            let mut chunk = vec![0u8; remaining.min(it.size as usize)];
            let n = f.read(&mut chunk)?;
            buf.extend_from_slice(&chunk[..n]);
            file_count += 1;
        }
        if buf.is_empty() {
            return Err(ArchiverError::InvalidArgument(
                "Selected input contains no non-empty files to benchmark".into(),
            ));
        }
        let label = if input_paths.len() == 1 && file_count == 1 {
            std::path::Path::new(&input_paths[0])
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| input_paths[0].clone())
        } else {
            format!("{} files (up to 16 MiB sample)", file_count)
        };
        (label, buf)
    };

    let orig_len = payload.len() as u64;
    let mb = orig_len as f64 / (1024.0 * 1024.0);
    let mut rows = Vec::with_capacity(4);

    for (idx, &(label, level)) in [
        ("PRISM -1 (Fast)", 1u8),
        ("PRISM -3 (Balanced)", 3u8),
        ("PRISM -9 (Ultra)", 9u8),
    ]
    .iter()
    .enumerate()
    {
        check_cancelled()?;
        let opts = CompressOptions::with_level(level);
        let t0 = Instant::now();
        let comp = compress(&payload, &opts);
        let ct = t0.elapsed().as_secs_f64().max(1e-6);

        let t1 = Instant::now();
        let dec = decompress(&comp)?;
        let dt = t1.elapsed().as_secs_f64().max(1e-6);
        let verified = dec == payload;

        let stats = inspect(&comp)?;
        let winners = stats
            .blocks
            .iter()
            .take(3)
            .map(|b| format!("{}+{}", b.transform.name(), b.backend.name()))
            .collect::<Vec<_>>()
            .join(" | ");

        let comp_len = comp.len() as u64;
        rows.push(BenchmarkRow {
            label: label.to_string(),
            format: "prism".to_string(),
            level,
            original_size: orig_len,
            compressed_size: comp_len,
            ratio: orig_len as f64 / comp_len.max(1) as f64,
            bpb: (comp_len as f64 * 8.0) / orig_len.max(1) as f64,
            compress_secs: ct,
            decompress_secs: dt,
            compress_mbps: mb / ct,
            decompress_mbps: mb / dt,
            winners,
            verified,
        });
        progress_set_done((idx + 1) as u64);
    }

    // Standard ZIP (Deflate -6) baseline
    check_cancelled()?;
    let t0 = Instant::now();
    let mut zip_buf = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut zip_buf);
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(6));
        zw.start_file("payload.bin", opts)
            .map_err(|e| ArchiverError::Internal(format!("ZIP bench write error: {}", e)))?;
        zw.write_all(&payload)?;
        zw.finish()
            .map_err(|e| ArchiverError::Internal(format!("ZIP bench finish error: {}", e)))?;
    }
    let ct = t0.elapsed().as_secs_f64().max(1e-6);
    let zip_bytes = zip_buf.into_inner();

    let t1 = Instant::now();
    let mut zr = ZipArchive::new(Cursor::new(&zip_bytes))
        .map_err(|e| ArchiverError::Internal(format!("ZIP bench read error: {}", e)))?;
    let mut restored = Vec::with_capacity(payload.len());
    {
        let mut zf = zr
            .by_index(0)
            .map_err(|e| ArchiverError::Internal(format!("ZIP bench entry error: {}", e)))?;
        zf.read_to_end(&mut restored)?;
    }
    let dt = t1.elapsed().as_secs_f64().max(1e-6);
    let zip_len = zip_bytes.len() as u64;

    rows.push(BenchmarkRow {
        label: "ZIP (Deflate -6)".to_string(),
        format: "zip".to_string(),
        level: 6,
        original_size: orig_len,
        compressed_size: zip_len,
        ratio: orig_len as f64 / zip_len.max(1) as f64,
        bpb: (zip_len as f64 * 8.0) / orig_len.max(1) as f64,
        compress_secs: ct,
        decompress_secs: dt,
        compress_mbps: mb / ct,
        decompress_mbps: mb / dt,
        winners: "Deflate (RFC 1951)".to_string(),
        verified: restored == payload,
    });

    progress_finish();

    Ok(BenchmarkResult {
        source_label,
        original_size: orig_len,
        rows,
    })
}

/// Ensures sample files exist in a directory for quick user demos if desired.
pub fn write_demo_sample_dir(dir: &str) -> Result<String> {
    let root = std::path::Path::new(dir);
    fs::create_dir_all(root.join("telemetry"))?;
    fs::write(
        root.join("telemetry/sensors.csv"),
        "ts,node,temp_c,hum\n1700000001,kr-01,23.4,45.2\n1700000002,kr-01,23.5,45.1\n",
    )?;
    fs::write(
        root.join("readme_ko.txt"),
        "PRISM 압축 프로그램 샘플 파일입니다.\n",
    )?;
    Ok(dir.to_string())
}

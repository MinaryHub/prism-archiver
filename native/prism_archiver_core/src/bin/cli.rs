//! Standalone CLI binary `prism-archiver-cli` supporting `.prism`, `.prsm`, and `.zip`.

use std::env;
use std::process;

use prism_archiver_ffi::ops::{
    benchmark_inputs, create_archive, extract_archive, inspect_archive, verify_archive,
};
use prism_archiver_ffi::{ARCHIVER_VERSION, CODEC_VERSION};

fn format_bytes(b: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let v = b as f64;
    if v >= GB {
        format!("{:.2} GiB", v / GB)
    } else if v >= MB {
        format!("{:.2} MiB", v / MB)
    } else if v >= KB {
        format!("{:.2} KiB", v / KB)
    } else {
        format!("{} B", b)
    }
}

fn print_usage() {
    println!(
        "PRISM Archiver CLI v{} (prism-codec v{})\n\
         \n\
         USAGE:\n\
           prism-archiver-cli compress <output> <input...> [-f prism|prsm|zip] [-l 1|3|9] [--no-solid] [-p <password>]\n\
           prism-archiver-cli extract  <archive> <output_dir> [-p <password>] [-s <entry>...]\n\
           prism-archiver-cli list     <archive> [-p <password>]\n\
           prism-archiver-cli inspect  <archive> [-p <password>] [--json]\n\
           prism-archiver-cli verify   <archive> [-p <password>]\n\
           prism-archiver-cli bench    [input...]\n\
         \n\
         SHORT ALIASES: c (compress), x (extract), l (list), i (inspect), v (verify), b (bench)",
        ARCHIVER_VERSION, CODEC_VERSION
    );
}

fn infer_format_from_output(output: &str) -> String {
    let lower = output.to_ascii_lowercase();
    if lower.ends_with(".prsm") {
        "prsm".to_string()
    } else if lower.ends_with(".zip") {
        "zip".to_string()
    } else {
        "prism".to_string()
    }
}

fn cmd_compress(args: &[String]) {
    let mut format: Option<String> = None;
    let mut level: u8 = 3;
    let mut solid = true;
    let mut password: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-f" | "--format" => {
                i += 1;
                if i < args.len() {
                    format = Some(args[i].clone());
                }
            }
            "-l" | "--level" => {
                i += 1;
                if i < args.len() {
                    level = args[i].parse::<u8>().unwrap_or(3).clamp(1, 9);
                }
            }
            "--no-solid" => solid = false,
            "--solid" => solid = true,
            "-p" | "--password" => {
                i += 1;
                if i < args.len() {
                    password = Some(args[i].clone());
                }
            }
            other => positional.push(other.to_string()),
        }
        i += 1;
    }

    if positional.len() < 2 {
        eprintln!("Error: compress requires <output> and at least one <input>.");
        print_usage();
        process::exit(1);
    }

    let output = &positional[0];
    let inputs = &positional[1..];
    let fmt = format.unwrap_or_else(|| infer_format_from_output(output));

    match create_archive(inputs, output, &fmt, level, solid, password.as_deref()) {
        Ok(res) => {
            println!(
                "Created '{}' [{}] | {} files, {} dirs | {} -> {} ({:.3}x, {:.3} bpb) | {:.2} MB/s ({:.3}s){}",
                res.output_path,
                res.format.to_uppercase(),
                res.file_count,
                res.dir_count,
                format_bytes(res.original_size),
                format_bytes(res.compressed_size),
                res.ratio,
                res.bpb,
                res.speed_mbps,
                res.elapsed_secs,
                if res.encrypted { " [AES-256-GCM]" } else { "" }
            );
        }
        Err(e) => {
            eprintln!("Compression failed [{}]: {}", e.code(), e);
            process::exit(1);
        }
    }
}

fn cmd_extract(args: &[String]) {
    let mut password: Option<String> = None;
    let mut selected: Vec<String> = Vec::new();
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-p" | "--password" => {
                i += 1;
                if i < args.len() {
                    password = Some(args[i].clone());
                }
            }
            "-s" | "--select" => {
                i += 1;
                if i < args.len() {
                    selected.push(args[i].clone());
                }
            }
            other => positional.push(other.to_string()),
        }
        i += 1;
    }

    if positional.len() < 2 {
        eprintln!("Error: extract requires <archive> and <output_dir>.");
        print_usage();
        process::exit(1);
    }

    let sel_opt = if selected.is_empty() {
        None
    } else {
        Some(selected.as_slice())
    };

    match extract_archive(&positional[0], &positional[1], password.as_deref(), sel_opt) {
        Ok(res) => {
            println!(
                "Extracted [{}] -> '{}' | {} files, {} dirs ({}) | {:.2} MB/s ({:.3}s)",
                res.format.to_uppercase(),
                res.output_dir,
                res.extracted_files,
                res.extracted_dirs,
                format_bytes(res.extracted_bytes),
                res.speed_mbps,
                res.elapsed_secs
            );
        }
        Err(e) => {
            eprintln!("Extraction failed [{}]: {}", e.code(), e);
            process::exit(1);
        }
    }
}

fn cmd_list_or_inspect(args: &[String], detailed: bool) {
    let mut password: Option<String> = None;
    let mut as_json = false;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-p" | "--password" => {
                i += 1;
                if i < args.len() {
                    password = Some(args[i].clone());
                }
            }
            "--json" => as_json = true,
            other => positional.push(other.to_string()),
        }
        i += 1;
    }

    if positional.is_empty() {
        eprintln!("Error: archive path required.");
        print_usage();
        process::exit(1);
    }

    match inspect_archive(&positional[0], password.as_deref()) {
        Ok(info) => {
            if as_json {
                println!("{}", serde_json::to_string_pretty(&info).unwrap());
                return;
            }
            println!(
                "Archive: {} [{} v{}, level -{}{}{}]",
                info.archive_path,
                info.format.to_uppercase(),
                info.version,
                info.level,
                if info.solid { ", solid" } else { "" },
                if info.encrypted { ", AES-256-GCM" } else { "" }
            );
            println!(
                "Summary: {} files, {} dirs | {} -> {} ({:.3}x, {:.3} bpb) | hash {}",
                info.file_count,
                info.dir_count,
                format_bytes(info.original_size),
                format_bytes(info.compressed_size),
                info.ratio,
                info.bpb,
                info.frame_hash
            );
            println!("{:<10} {:<12} {:<12} {:<10} {}", "Type", "Size", "Comp", "CRC32", "Path");
            for e in &info.entries {
                println!(
                    "{:<10} {:<12} {:<12} {:08x}   {}",
                    if e.is_dir { "DIR" } else { "FILE" },
                    e.size,
                    e.compressed_size,
                    e.crc32,
                    e.path
                );
            }
            if detailed && !info.blocks.is_empty() {
                println!("\nPRISM Blocks ({}):", info.blocks.len());
                println!(
                    "{:<6} {:<10} {:<10} {:<8} {:<18} {:<14} {:<10}",
                    "Idx", "Raw", "Comp", "BPB", "Transform", "Backend", "CRC32"
                );
                for b in &info.blocks {
                    println!(
                        "{:<6} {:<10} {:<10} {:<8.3} {:<18} {:<14} {:<10}",
                        b.index, b.raw_size, b.compressed_size, b.bpb, b.transform, b.backend, b.crc32
                    );
                }
            }
        }
        Err(e) => {
            eprintln!("Inspect failed [{}]: {}", e.code(), e);
            process::exit(1);
        }
    }
}

fn cmd_verify(args: &[String]) {
    let mut password: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-p" | "--password" => {
                i += 1;
                if i < args.len() {
                    password = Some(args[i].clone());
                }
            }
            other => positional.push(other.to_string()),
        }
        i += 1;
    }
    if positional.is_empty() {
        eprintln!("Error: verify requires <archive>.");
        process::exit(1);
    }
    match verify_archive(&positional[0], password.as_deref()) {
        Ok(res) => {
            println!("PASS [{}] ({:.3}s) {}", res.format.to_uppercase(), res.elapsed_secs, res.message);
        }
        Err(e) => {
            eprintln!("VERIFY FAILED [{}]: {}", e.code(), e);
            process::exit(1);
        }
    }
}

fn cmd_bench(args: &[String]) {
    match benchmark_inputs(args) {
        Ok(res) => {
            println!("Benchmark: {} ({})", res.source_label, format_bytes(res.original_size));
            println!(
                "{:<20} {:<12} {:<8} {:<8} {:<11} {:<11} {}",
                "Engine", "Comp(B)", "Ratio", "BPB", "Comp MB/s", "Dec MB/s", "Winners"
            );
            for r in &res.rows {
                println!(
                    "{:<20} {:<12} {:<8.3} {:<8.3} {:<11.2} {:<11.2} {}",
                    r.label,
                    r.compressed_size,
                    r.ratio,
                    r.bpb,
                    r.compress_mbps,
                    r.decompress_mbps,
                    r.winners
                );
            }
        }
        Err(e) => {
            eprintln!("Benchmark failed [{}]: {}", e.code(), e);
            process::exit(1);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        process::exit(1);
    }
    match args[0].as_str() {
        "compress" | "c" => cmd_compress(&args[1..]),
        "extract" | "x" => cmd_extract(&args[1..]),
        "list" | "l" => cmd_list_or_inspect(&args[1..], false),
        "inspect" | "i" => cmd_list_or_inspect(&args[1..], true),
        "verify" | "v" => cmd_verify(&args[1..]),
        "bench" | "b" => cmd_bench(&args[1..]),
        "-h" | "--help" | "help" => print_usage(),
        "-V" | "--version" | "version" => {
            println!("prism-archiver-cli {} (prism-codec {})", ARCHIVER_VERSION, CODEC_VERSION);
        }
        other => {
            eprintln!("Unknown subcommand: '{}'", other);
            print_usage();
            process::exit(1);
        }
    }
}

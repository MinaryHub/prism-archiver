use std::ffi::{CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use prism_archiver_ffi::ffi::{
    prism_archiver_abi_version, prism_archiver_free_string, prism_archiver_invoke,
};
use prism_archiver_ffi::ops::{
    benchmark_inputs, create_archive, extract_archive, inspect_archive, verify_archive,
};
use prism_archiver_ffi::{sanitize_rel_path, ArchiverError};

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("prism_archiver_test_{}_{}", tag, nanos));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_fixture_tree(root: &Path) -> PathBuf {
    let src = root.join("샘플프로젝트");
    fs::create_dir_all(src.join("하위폴더/빈폴더")).unwrap();
    fs::create_dir_all(src.join("data")).unwrap();

    fs::write(src.join("한글문서.txt"), "안녕하세요! PRISM 무손실 압축 테스트 데이터입니다.\n".repeat(400)).unwrap();
    fs::write(src.join("empty.dat"), b"").unwrap();

    let mut csv = String::from("ts,sensor,temp,status\n");
    for i in 0..800 {
        csv.push_str(&format!("170000{:04},S-{:02},{:.2},OK\n", i, i % 5, 22.0 + (i as f64) * 0.01));
    }
    fs::write(src.join("data/sensors.csv"), csv).unwrap();

    let mut bin = Vec::with_capacity(40_000);
    for i in 0..10_000u32 {
        let f = ((i as f32) * 0.02).sin() * 50.0;
        bin.extend_from_slice(&f.to_le_bytes());
    }
    fs::write(src.join("data/wave.f32"), bin).unwrap();
    src
}

fn assert_trees_equal(orig: &Path, restored: &Path) {
    assert_eq!(
        fs::read(orig.join("한글문서.txt")).unwrap(),
        fs::read(restored.join("한글문서.txt")).unwrap()
    );
    assert_eq!(
        fs::read(orig.join("empty.dat")).unwrap(),
        fs::read(restored.join("empty.dat")).unwrap()
    );
    assert_eq!(
        fs::read(orig.join("data/sensors.csv")).unwrap(),
        fs::read(restored.join("data/sensors.csv")).unwrap()
    );
    assert_eq!(
        fs::read(orig.join("data/wave.f32")).unwrap(),
        fs::read(restored.join("data/wave.f32")).unwrap()
    );
    assert!(restored.join("하위폴더/빈폴더").is_dir());
}

#[test]
fn test_prism_solid_and_independent_roundtrip_and_selective_extract() {
    let tmp = make_temp_dir("prism_modes");
    let src = build_fixture_tree(&tmp);

    for &solid in &[true, false] {
        let archive_path = tmp.join(if solid { "out_solid.prism" } else { "out_indep.prism" });
        let res = create_archive(
            &[src.to_string_lossy().into_owned()],
            &archive_path.to_string_lossy(),
            "prism",
            3,
            solid,
            None,
        )
        .unwrap();
        assert_eq!(res.file_count, 4);
        assert!(res.compressed_size < res.original_size);

        let info = inspect_archive(&archive_path.to_string_lossy(), None).unwrap();
        assert_eq!(info.format, "prism");
        assert_eq!(info.solid, solid);
        assert!(!info.encrypted);
        assert!(!info.blocks.is_empty());

        let ver = verify_archive(&archive_path.to_string_lossy(), None).unwrap();
        assert!(ver.ok);
        assert_eq!(ver.verified_files, 4);

        // Full extraction
        let out_full = tmp.join(if solid { "ext_solid" } else { "ext_indep" });
        let ext = extract_archive(
            &archive_path.to_string_lossy(),
            &out_full.to_string_lossy(),
            None,
            None,
        )
        .unwrap();
        assert_eq!(ext.extracted_files, 4);
        assert_trees_equal(&src, &out_full.join("샘플프로젝트"));

        // Selective extraction
        let out_sel = tmp.join(if solid { "sel_solid" } else { "sel_indep" });
        let sel = extract_archive(
            &archive_path.to_string_lossy(),
            &out_sel.to_string_lossy(),
            None,
            Some(&["샘플프로젝트/data/sensors.csv".to_string()]),
        )
        .unwrap();
        assert_eq!(sel.extracted_files, 1);
        assert!(out_sel.join("샘플프로젝트/data/sensors.csv").is_file());
        assert!(!out_sel.join("샘플프로젝트/한글문서.txt").exists());
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_prism_aes256_encryption_and_tamper_detection() {
    let tmp = make_temp_dir("prism_crypto");
    let src = build_fixture_tree(&tmp);
    let archive_path = tmp.join("secret.prism");

    let created = create_archive(
        &[src.to_string_lossy().into_owned()],
        &archive_path.to_string_lossy(),
        "prism",
        3,
        true,
        Some("CorrectHorseBatteryStaple!2027"),
    )
    .unwrap();
    assert!(created.encrypted);

    // Inspect without password -> PASSWORD_REQUIRED
    let err_no_pwd = inspect_archive(&archive_path.to_string_lossy(), None).unwrap_err();
    assert_eq!(err_no_pwd.code(), "PASSWORD_REQUIRED");

    // Wrong password -> INVALID_PASSWORD
    let err_bad_pwd =
        inspect_archive(&archive_path.to_string_lossy(), Some("wrong_password")).unwrap_err();
    assert_eq!(err_bad_pwd.code(), "INVALID_PASSWORD");

    // Right password -> succeeds and restores bit-exact
    let info = inspect_archive(
        &archive_path.to_string_lossy(),
        Some("CorrectHorseBatteryStaple!2027"),
    )
    .unwrap();
    assert!(info.encrypted);
    assert_eq!(info.file_count, 4);

    let out_dir = tmp.join("decrypted");
    extract_archive(
        &archive_path.to_string_lossy(),
        &out_dir.to_string_lossy(),
        Some("CorrectHorseBatteryStaple!2027"),
        None,
    )
    .unwrap();
    assert_trees_equal(&src, &out_dir.join("샘플프로젝트"));

    // Flip 1 bit in ciphertext -> AES-GCM authentication tag MUST reject
    let mut raw = fs::read(&archive_path).unwrap();
    let mid = raw.len() / 2;
    raw[mid] ^= 0x01;
    let tampered_path = tmp.join("tampered.prism");
    fs::write(&tampered_path, &raw).unwrap();
    let err_tamper = verify_archive(
        &tampered_path.to_string_lossy(),
        Some("CorrectHorseBatteryStaple!2027"),
    )
    .unwrap_err();
    assert_eq!(err_tamper.code(), "INVALID_PASSWORD");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_prsm_single_file_sdk_compatibility() {
    let tmp = make_temp_dir("prsm_compat");
    let raw_file = tmp.join("telemetry.json");
    let sample = "{\"id\":1,\"msg\":\"PRISM v1.1.0 compatibility\"}\n".repeat(500);
    fs::write(&raw_file, &sample).unwrap();

    let prsm_path = tmp.join("telemetry.json.prsm");
    let created = create_archive(
        &[raw_file.to_string_lossy().into_owned()],
        &prsm_path.to_string_lossy(),
        "prsm",
        3,
        false,
        None,
    )
    .unwrap();
    assert_eq!(created.format, "prsm");

    // Verify 100% compatibility with upstream prism_codec::decompress
    let raw_prsm = fs::read(&prsm_path).unwrap();
    let direct_dec = prism_codec::decompress(&raw_prsm).unwrap();
    assert_eq!(direct_dec, sample.as_bytes());

    let info = inspect_archive(&prsm_path.to_string_lossy(), None).unwrap();
    assert_eq!(info.format, "prsm");
    assert_eq!(info.entries[0].path, "telemetry.json");
    assert!(!info.blocks.is_empty());

    let out_dir = tmp.join("out_prsm");
    extract_archive(&prsm_path.to_string_lossy(), &out_dir.to_string_lossy(), None, None).unwrap();
    assert_eq!(fs::read(out_dir.join("telemetry.json")).unwrap(), sample.as_bytes());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_zip_roundtrip_selective_and_verify() {
    let tmp = make_temp_dir("zip_mode");
    let src = build_fixture_tree(&tmp);
    let zip_path = tmp.join("bundle.zip");

    let created = create_archive(
        &[src.to_string_lossy().into_owned()],
        &zip_path.to_string_lossy(),
        "zip",
        6,
        false,
        None,
    )
    .unwrap();
    assert_eq!(created.format, "zip");
    assert_eq!(created.file_count, 4);

    let ver = verify_archive(&zip_path.to_string_lossy(), None).unwrap();
    assert!(ver.ok);
    assert_eq!(ver.verified_files, 4);

    let out_dir = tmp.join("zip_ext");
    extract_archive(&zip_path.to_string_lossy(), &out_dir.to_string_lossy(), None, None).unwrap();
    assert_trees_equal(&src, &out_dir.join("샘플프로젝트"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_zip_slip_path_traversal_rejected() {
    for bad in &[
        "../../evil.txt",
        "/etc/passwd",
        "a/../../../escape.sh",
        "C:\\Windows\\System32\\cmd.exe",
        "C:/evil.dll",
        "",
    ] {
        let err = sanitize_rel_path(bad).unwrap_err();
        assert!(matches!(err, ArchiverError::UnsafePath(_)), "must reject {}", bad);
    }
    assert!(sanitize_rel_path("folder/한글_파일.txt").is_ok());
}

#[test]
fn test_c_ffi_json_roundtrip_and_benchmark() {
    assert_eq!(prism_archiver_abi_version(), 100);
    let tmp = make_temp_dir("ffi_test");
    let f1 = tmp.join("hello.txt");
    fs::write(&f1, "PRISM FFI JSON test line\n".repeat(300)).unwrap();
    let out_archive = tmp.join("ffi.prism");

    let req = serde_json::json!({
        "op": "create",
        "input_paths": [f1.to_string_lossy()],
        "output_path": out_archive.to_string_lossy(),
        "format": "prism",
        "level": 1,
        "solid": true,
        "password": "ffi-secret-password"
    });
    let c_req = CString::new(req.to_string()).unwrap();
    let raw_resp = prism_archiver_invoke(c_req.as_ptr());
    assert!(!raw_resp.is_null());
    let resp_str = unsafe { CStr::from_ptr(raw_resp) }.to_str().unwrap().to_string();
    prism_archiver_free_string(raw_resp);

    let parsed: serde_json::Value = serde_json::from_str(&resp_str).unwrap();
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["data"]["encrypted"], true);

    // Run built-in benchmark
    let bench = benchmark_inputs(&[]).unwrap();
    assert_eq!(bench.rows.len(), 4);
    assert!(bench.rows.iter().all(|r| r.verified));

    let _ = fs::remove_dir_all(&tmp);
}

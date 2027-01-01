//! C ABI exports for Flutter `dart:ffi` (Windows DLL, Linux .so, Android arm64-v8a / x86_64 .so).

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic;

use serde::{Deserialize, Serialize};

use crate::ops::{
    benchmark_inputs, create_archive, extract_archive, inspect_archive, verify_archive,
};
use crate::{progress_snapshot, request_cancel, ArchiverError};

const ENGINE_VERSION_CSTR: &[u8] = b"PRISM Archiver Engine 1.0.0 (prism-codec 1.1.0)\0";

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum FfiRequest {
    Create {
        input_paths: Vec<String>,
        output_path: String,
        #[serde(default = "default_format")]
        format: String,
        #[serde(default = "default_level")]
        level: u8,
        #[serde(default = "default_true")]
        solid: bool,
        password: Option<String>,
    },
    Inspect {
        archive_path: String,
        password: Option<String>,
    },
    Extract {
        archive_path: String,
        output_dir: String,
        password: Option<String>,
        selected_entries: Option<Vec<String>>,
    },
    Verify {
        archive_path: String,
        password: Option<String>,
    },
    Benchmark {
        #[serde(default)]
        input_paths: Vec<String>,
    },
}

fn default_format() -> String {
    "prism".to_string()
}
fn default_level() -> u8 {
    3
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize)]
struct OkEnvelope<T: Serialize> {
    ok: bool,
    data: T,
}

#[derive(Debug, Serialize)]
struct ErrEnvelope {
    ok: bool,
    error_code: &'static str,
    message: String,
}

fn err_json(code: &'static str, message: String) -> String {
    serde_json::to_string(&ErrEnvelope {
        ok: false,
        error_code: code,
        message,
    })
    .unwrap_or_else(|_| r#"{"ok":false,"error_code":"INTERNAL_ERROR","message":"JSON encode failed"}"#.to_string())
}

fn ok_json<T: Serialize>(data: T) -> String {
    serde_json::to_string(&OkEnvelope { ok: true, data })
        .unwrap_or_else(|e| err_json("INTERNAL_ERROR", format!("JSON encode failed: {}", e)))
}

fn dispatch_json(req_str: &str) -> String {
    let req: FfiRequest = match serde_json::from_str(req_str) {
        Ok(r) => r,
        Err(e) => return err_json("INVALID_ARGUMENT", format!("Invalid request JSON: {}", e)),
    };

    let res_json = match req {
        FfiRequest::Create {
            input_paths,
            output_path,
            format,
            level,
            solid,
            password,
        } => match create_archive(
            &input_paths,
            &output_path,
            &format,
            level,
            solid,
            password.as_deref(),
        ) {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e.code(), e.to_string()),
        },
        FfiRequest::Inspect {
            archive_path,
            password,
        } => match inspect_archive(&archive_path, password.as_deref()) {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e.code(), e.to_string()),
        },
        FfiRequest::Extract {
            archive_path,
            output_dir,
            password,
            selected_entries,
        } => match extract_archive(
            &archive_path,
            &output_dir,
            password.as_deref(),
            selected_entries.as_deref(),
        ) {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e.code(), e.to_string()),
        },
        FfiRequest::Verify {
            archive_path,
            password,
        } => match verify_archive(&archive_path, password.as_deref()) {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e.code(), e.to_string()),
        },
        FfiRequest::Benchmark { input_paths } => match benchmark_inputs(&input_paths) {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e.code(), e.to_string()),
        },
    };
    res_json
}

fn to_c_string(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new(
            r#"{"ok":false,"error_code":"INTERNAL_ERROR","message":"Response contained interior NUL"}"#,
        )
        .unwrap()
        .into_raw(),
    }
}

#[no_mangle]
pub extern "C" fn prism_archiver_abi_version() -> u32 {
    100
}

#[no_mangle]
pub extern "C" fn prism_archiver_engine_version() -> *const c_char {
    ENGINE_VERSION_CSTR.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn prism_archiver_invoke(req_json: *const c_char) -> *mut c_char {
    let result = panic::catch_unwind(|| {
        if req_json.is_null() {
            return err_json("INVALID_ARGUMENT", "Null JSON request pointer".into());
        }
        let cstr = unsafe { CStr::from_ptr(req_json) };
        let req_str = match cstr.to_str() {
            Ok(s) => s,
            Err(_) => {
                return err_json(
                    ArchiverError::InvalidArgument("Non-UTF8 request string".into()).code(),
                    "Request JSON must be valid UTF-8".into(),
                )
            }
        };
        dispatch_json(req_str)
    });

    match result {
        Ok(json) => to_c_string(json),
        Err(_) => to_c_string(err_json(
            "INTERNAL_ERROR",
            "Unexpected Rust panic caught at FFI boundary".into(),
        )),
    }
}

#[no_mangle]
pub extern "C" fn prism_archiver_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

#[no_mangle]
pub extern "C" fn prism_archiver_get_progress(
    done_out: *mut u64,
    total_out: *mut u64,
    phase_out: *mut u32,
) {
    let (done, total, phase) = progress_snapshot();
    unsafe {
        if !done_out.is_null() {
            *done_out = done;
        }
        if !total_out.is_null() {
            *total_out = total;
        }
        if !phase_out.is_null() {
            *phase_out = phase;
        }
    }
}

#[no_mangle]
pub extern "C" fn prism_archiver_cancel() {
    request_cancel();
}

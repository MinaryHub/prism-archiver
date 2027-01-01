//! C ABI Foreign Function Interface (FFI) for `libprism_codec`.
//!
//! All exported functions are panic-safe (`std::panic::catch_unwind`) and return
//! non-negative byte lengths on success or negative `PRISM_ERR_*` codes on failure.
//! See `include/prism.h` for the C/C++ header declarations.

use std::ffi::{c_char, c_int};
use std::panic::catch_unwind;
use std::ptr;
use std::slice;

use crate::checksum::PrismError;
use crate::container::{compress, decompress, inspect, CompressOptions};

pub const PRISM_ERR_INVALID_ARG: isize = -1;
pub const PRISM_ERR_BUFFER_TOO_SMALL: isize = -2;
pub const PRISM_ERR_CORRUPT: isize = -3;
pub const PRISM_ERR_CHECKSUM: isize = -4;
pub const PRISM_ERR_INTERNAL: isize = -99;

static VERSION_CSTR: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();

fn map_prism_error(err: PrismError) -> isize {
    match err {
        PrismError::ChecksumMismatch { .. } => PRISM_ERR_CHECKSUM,
        PrismError::InvalidMagic
        | PrismError::UnsupportedVersion(_)
        | PrismError::TruncatedInput(_)
        | PrismError::CorruptStream(_) => PRISM_ERR_CORRUPT,
        PrismError::IoError(_) => PRISM_ERR_INTERNAL,
    }
}

/// Returns a static NUL-terminated UTF-8 version string (e.g. `"1.0.0"`).
#[no_mangle]
pub extern "C" fn prism_version() -> *const c_char {
    VERSION_CSTR.as_ptr() as *const c_char
}

/// Returns a conservative upper bound (in bytes) required to hold a compressed `.prsm` frame
/// for an input of `raw_len` bytes, accounting for multi-block framing overhead.
#[no_mangle]
pub extern "C" fn prism_compress_bound(raw_len: usize) -> usize {
    raw_len.saturating_add((raw_len / 32_768 + 2).saturating_mul(32) + 64)
}

/// Compresses `src[0..src_len]` into `dst[0..dst_cap]` at `level` (`1`, `3`, or `9`).
///
/// Returns the compressed byte count (`>= 0`) on success, or a negative `PRISM_ERR_*` code on error.
///
/// # Safety
/// - When `src_len > 0`, `src` must point to `src_len` readable bytes.
/// - `dst` must point to `dst_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn prism_compress(
    src: *const u8,
    src_len: usize,
    dst: *mut u8,
    dst_cap: usize,
    level: c_int,
) -> isize {
    let res = catch_unwind(|| {
        if (src_len > 0 && src.is_null()) || (dst_cap > 0 && dst.is_null()) {
            return PRISM_ERR_INVALID_ARG;
        }
        let input: &[u8] = if src_len == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(src, src_len) }
        };
        let clamped_level = level.clamp(1, 9) as u8;
        let compressed = compress(input, &CompressOptions::with_level(clamped_level));
        if compressed.len() > dst_cap {
            return PRISM_ERR_BUFFER_TOO_SMALL;
        }
        if !compressed.is_empty() {
            if dst.is_null() {
                return PRISM_ERR_INVALID_ARG;
            }
            unsafe {
                ptr::copy_nonoverlapping(compressed.as_ptr(), dst, compressed.len());
            }
        }
        compressed.len() as isize
    });

    res.unwrap_or(PRISM_ERR_INTERNAL)
}

/// Inspects a compressed `.prsm` buffer and returns the exact original uncompressed size (`>= 0`),
/// or a negative `PRISM_ERR_*` code if the frame header is invalid.
///
/// # Safety
/// - When `src_len > 0`, `src` must point to `src_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn prism_uncompressed_size(src: *const u8, src_len: usize) -> i64 {
    let res = catch_unwind(|| {
        if src.is_null() || src_len == 0 {
            return PRISM_ERR_INVALID_ARG as i64;
        }
        let input = unsafe { slice::from_raw_parts(src, src_len) };
        match inspect(input) {
            Ok(stats) => stats.original_size as i64,
            Err(e) => map_prism_error(e) as i64,
        }
    });

    res.unwrap_or(PRISM_ERR_INTERNAL as i64)
}

/// Decompresses `src[0..src_len]` into `dst[0..dst_cap]`, verifying per-block CRC32 and
/// frame-level 64-bit integrity checksums.
///
/// Returns the exact restored byte count (`>= 0`) on success, or a negative `PRISM_ERR_*` code on error.
///
/// # Safety
/// - When `src_len > 0`, `src` must point to `src_len` readable bytes.
/// - When `dst_cap > 0`, `dst` must point to `dst_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn prism_decompress(
    src: *const u8,
    src_len: usize,
    dst: *mut u8,
    dst_cap: usize,
) -> isize {
    let res = catch_unwind(|| {
        if src.is_null() || src_len == 0 || (dst_cap > 0 && dst.is_null()) {
            return PRISM_ERR_INVALID_ARG;
        }
        let input = unsafe { slice::from_raw_parts(src, src_len) };
        let restored = match decompress(input) {
            Ok(v) => v,
            Err(e) => return map_prism_error(e),
        };
        if restored.len() > dst_cap {
            return PRISM_ERR_BUFFER_TOO_SMALL;
        }
        if !restored.is_empty() {
            if dst.is_null() {
                return PRISM_ERR_INVALID_ARG;
            }
            unsafe {
                ptr::copy_nonoverlapping(restored.as_ptr(), dst, restored.len());
            }
        }
        restored.len() as isize
    });

    res.unwrap_or(PRISM_ERR_INTERNAL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn test_ffi_roundtrip_and_errors() {
        unsafe {
            let ver = CStr::from_ptr(prism_version()).to_str().unwrap();
            assert_eq!(ver, env!("CARGO_PKG_VERSION"));

            // Empty round-trip
            let bound0 = prism_compress_bound(0);
            let mut cbuf0 = vec![0u8; bound0];
            let clen0 = prism_compress(ptr::null(), 0, cbuf0.as_mut_ptr(), cbuf0.len(), 3);
            assert!(clen0 > 0);
            assert_eq!(prism_uncompressed_size(cbuf0.as_ptr(), clen0 as usize), 0);
            let dlen0 = prism_decompress(cbuf0.as_ptr(), clen0 as usize, ptr::null_mut(), 0);
            assert_eq!(dlen0, 0);

            // Structured data round-trip
            let sample = b"{\"id\":1,\"temp\":23.45,\"ok\":true}\n".repeat(40);
            let bound = prism_compress_bound(sample.len());
            let mut cbuf = vec![0u8; bound];
            let clen = prism_compress(
                sample.as_ptr(),
                sample.len(),
                cbuf.as_mut_ptr(),
                cbuf.len(),
                3,
            );
            assert!(clen > 0 && (clen as usize) < sample.len());

            // Buffer too small error
            let mut tiny = [0u8; 4];
            assert_eq!(
                prism_compress(sample.as_ptr(), sample.len(), tiny.as_mut_ptr(), tiny.len(), 1),
                PRISM_ERR_BUFFER_TOO_SMALL
            );

            // Uncompressed size & full decompress
            let orig_sz = prism_uncompressed_size(cbuf.as_ptr(), clen as usize);
            assert_eq!(orig_sz as usize, sample.len());
            let mut dbuf = vec![0u8; orig_sz as usize];
            let dlen = prism_decompress(
                cbuf.as_ptr(),
                clen as usize,
                dbuf.as_mut_ptr(),
                dbuf.len(),
            );
            assert_eq!(dlen as usize, sample.len());
            assert_eq!(dbuf, sample);

            // Corruption detection via bit-flip
            cbuf[(clen as usize) / 2] ^= 0x01;
            let err = prism_decompress(
                cbuf.as_ptr(),
                clen as usize,
                dbuf.as_mut_ptr(),
                dbuf.len(),
            );
            assert!(err < 0);
        }
    }
}

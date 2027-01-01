//! Zero-dependency pure-Rust JNI bridge for `com.minaryhub.prism.Prism`.
//!
//! Uses the standardized `JNINativeInterface_` function table offsets (identical across
//! Java 8 through Java 25 on Linux, macOS, and Windows, x86_64 and arm64):
//!   - Slot   6: `FindClass`
//!   - Slot  14: `ThrowNew`
//!   - Slot 167: `NewStringUTF`
//!   - Slot 171: `GetArrayLength`
//!   - Slot 176: `NewByteArray`
//!   - Slot 200: `GetByteArrayRegion`
//!   - Slot 208: `SetByteArrayRegion`

use std::ffi::{c_char, c_void, CString};
use std::mem::transmute;
use std::panic::catch_unwind;
use std::ptr;

use crate::container::{compress, decompress, inspect, CompressOptions};

pub type JniEnv = *mut *const *const c_void;
pub type JClass = *mut c_void;
pub type JObject = *mut c_void;
pub type JString = *mut c_void;
pub type JByteArray = *mut c_void;

type FindClassFn = unsafe extern "system" fn(JniEnv, *const c_char) -> JClass;
type ThrowNewFn = unsafe extern "system" fn(JniEnv, JClass, *const c_char) -> i32;
type NewStringUtfFn = unsafe extern "system" fn(JniEnv, *const c_char) -> JString;
type GetArrayLengthFn = unsafe extern "system" fn(JniEnv, JByteArray) -> i32;
type NewByteArrayFn = unsafe extern "system" fn(JniEnv, i32) -> JByteArray;
type GetByteArrayRegionFn = unsafe extern "system" fn(JniEnv, JByteArray, i32, i32, *mut i8);
type SetByteArrayRegionFn = unsafe extern "system" fn(JniEnv, JByteArray, i32, i32, *const i8);

const SLOT_FIND_CLASS: usize = 6;
const SLOT_THROW_NEW: usize = 14;
const SLOT_NEW_STRING_UTF: usize = 167;
const SLOT_GET_ARRAY_LENGTH: usize = 171;
const SLOT_NEW_BYTE_ARRAY: usize = 176;
const SLOT_GET_BYTE_ARRAY_REGION: usize = 200;
const SLOT_SET_BYTE_ARRAY_REGION: usize = 208;

static VERSION_CSTR: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
static PRISM_EX_CLASS: &[u8] = b"com/minaryhub/prism/PrismException\0";
static RUNTIME_EX_CLASS: &[u8] = b"java/lang/RuntimeException\0";

#[inline]
unsafe fn vtable_fn(env: JniEnv, slot: usize) -> *const c_void {
    let table = *env;
    *table.add(slot)
}

unsafe fn throw_prism_exception(env: JniEnv, msg: &str) {
    if env.is_null() {
        return;
    }
    let find_class: FindClassFn = transmute(vtable_fn(env, SLOT_FIND_CLASS));
    let throw_new: ThrowNewFn = transmute(vtable_fn(env, SLOT_THROW_NEW));

    let mut cls = find_class(env, PRISM_EX_CLASS.as_ptr() as *const c_char);
    if cls.is_null() {
        cls = find_class(env, RUNTIME_EX_CLASS.as_ptr() as *const c_char);
    }
    if !cls.is_null() {
        let c_msg = CString::new(msg).unwrap_or_else(|_| CString::new("PRISM native error").unwrap());
        let _ = throw_new(env, cls, c_msg.as_ptr());
    }
}

unsafe fn read_jbyte_array(env: JniEnv, arr: JByteArray) -> Option<Vec<u8>> {
    if arr.is_null() {
        return None;
    }
    let get_len: GetArrayLengthFn = transmute(vtable_fn(env, SLOT_GET_ARRAY_LENGTH));
    let len = get_len(env, arr);
    if len < 0 {
        return None;
    }
    let len_u = len as usize;
    let mut buf = vec![0u8; len_u];
    if len_u > 0 {
        let get_region: GetByteArrayRegionFn = transmute(vtable_fn(env, SLOT_GET_BYTE_ARRAY_REGION));
        get_region(env, arr, 0, len, buf.as_mut_ptr() as *mut i8);
    }
    Some(buf)
}

unsafe fn write_jbyte_array(env: JniEnv, data: &[u8]) -> JByteArray {
    if data.len() > i32::MAX as usize {
        throw_prism_exception(env, "PRISM output exceeds Java byte[] maximum size");
        return ptr::null_mut();
    }
    let new_arr: NewByteArrayFn = transmute(vtable_fn(env, SLOT_NEW_BYTE_ARRAY));
    let out = new_arr(env, data.len() as i32);
    if out.is_null() {
        return ptr::null_mut();
    }
    if !data.is_empty() {
        let set_region: SetByteArrayRegionFn = transmute(vtable_fn(env, SLOT_SET_BYTE_ARRAY_REGION));
        set_region(env, out, 0, data.len() as i32, data.as_ptr() as *const i8);
    }
    out
}

/// `com.minaryhub.prism.Prism.nativeVersion() -> String`
#[no_mangle]
pub unsafe extern "system" fn Java_com_minaryhub_prism_Prism_nativeVersion(
    env: JniEnv,
    _cls: JClass,
) -> JString {
    if env.is_null() {
        return ptr::null_mut();
    }
    let res = catch_unwind(|| {
        let new_str: NewStringUtfFn = transmute(vtable_fn(env, SLOT_NEW_STRING_UTF));
        new_str(env, VERSION_CSTR.as_ptr() as *const c_char)
    });
    res.unwrap_or(ptr::null_mut())
}

/// `com.minaryhub.prism.Prism.nativeCompress(byte[] input, int level) -> byte[]`
#[no_mangle]
pub unsafe extern "system" fn Java_com_minaryhub_prism_Prism_nativeCompress(
    env: JniEnv,
    _cls: JClass,
    input: JByteArray,
    level: i32,
) -> JByteArray {
    if env.is_null() {
        return ptr::null_mut();
    }
    let res = catch_unwind(|| {
        let Some(raw) = read_jbyte_array(env, input) else {
            throw_prism_exception(env, "input byte[] must not be null");
            return ptr::null_mut();
        };
        let lvl = level.clamp(1, 9) as u8;
        let compressed = compress(&raw, &CompressOptions::with_level(lvl));
        write_jbyte_array(env, &compressed)
    });
    match res {
        Ok(arr) => arr,
        Err(_) => {
            throw_prism_exception(env, "internal panic in PRISM nativeCompress");
            ptr::null_mut()
        }
    }
}

/// `com.minaryhub.prism.Prism.nativeDecompress(byte[] input) -> byte[]`
#[no_mangle]
pub unsafe extern "system" fn Java_com_minaryhub_prism_Prism_nativeDecompress(
    env: JniEnv,
    _cls: JClass,
    input: JByteArray,
) -> JByteArray {
    if env.is_null() {
        return ptr::null_mut();
    }
    let res = catch_unwind(|| {
        let Some(comp) = read_jbyte_array(env, input) else {
            throw_prism_exception(env, "compressed byte[] must not be null");
            return ptr::null_mut();
        };
        match decompress(&comp) {
            Ok(restored) => write_jbyte_array(env, &restored),
            Err(e) => {
                throw_prism_exception(env, &e.to_string());
                ptr::null_mut()
            }
        }
    });
    match res {
        Ok(arr) => arr,
        Err(_) => {
            throw_prism_exception(env, "internal panic in PRISM nativeDecompress");
            ptr::null_mut()
        }
    }
}

/// `com.minaryhub.prism.Prism.nativeUncompressedSize(byte[] input) -> long`
#[no_mangle]
pub unsafe extern "system" fn Java_com_minaryhub_prism_Prism_nativeUncompressedSize(
    env: JniEnv,
    _cls: JClass,
    input: JByteArray,
) -> i64 {
    if env.is_null() {
        return -1;
    }
    let res = catch_unwind(|| {
        let Some(comp) = read_jbyte_array(env, input) else {
            throw_prism_exception(env, "compressed byte[] must not be null");
            return -1;
        };
        match inspect(&comp) {
            Ok(stats) => stats.original_size as i64,
            Err(e) => {
                throw_prism_exception(env, &e.to_string());
                -1
            }
        }
    });
    match res {
        Ok(sz) => sz,
        Err(_) => {
            throw_prism_exception(env, "internal panic in PRISM nativeUncompressedSize");
            -1
        }
    }
}

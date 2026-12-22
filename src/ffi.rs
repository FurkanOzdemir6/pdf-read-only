//! C Foreign Function Interface (FFI) for pdf_oxide
//!
//! Provides `#[no_mangle] pub extern "C"` functions that Go (CGO), Node.js (N-API),
//! and C# (P/Invoke) bindings can link against. The compiled `libpdf_oxide.so` / `.dylib` / `.dll`
//! exports these symbols when built as a cdylib.
#![allow(missing_docs)]
#![allow(non_snake_case)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::collapsible_match)]
#![allow(clippy::collapsible_if)]
#![allow(clippy::too_many_arguments)]
//!
//! # Error Convention
//! Most functions accept an `error_code: *mut i32` out-parameter:
//! - 0 = success
//! - 1 = invalid argument / path
//! - 2 = file not found / IO error
//! - 3 = parse error / invalid PDF
//! - 4 = extraction failed
//! - 5 = internal error
//! - 6 = invalid page index
//! - 7 = search error
//! - 8 = unsupported feature
//!
//! # Memory Convention
//! - Strings returned as `*mut c_char` are owned by the caller and must be freed with `free_string`.
//! - Byte buffers returned as `*mut u8` must be freed with `free_bytes`.
//! - Opaque handles (Box pointers) must be freed with their corresponding `*_free` function.
//!
//! # Handle Ownership Contract
//! Every opaque handle (`*mut PdfDocument`, `*mut DocumentEditor`, `*mut Pdf`, etc.) is a
//! `Box<T>` cast to a raw pointer. Functions dereference these pointers via `handle_mut`
//! or `handle_ref`. The following invariants **must** be upheld by all callers:
//!
//! 1. **Exclusive ownership** — at any point in time, at most one logical caller holds a given
//!    handle. Passing the same handle to two threads concurrently (without external
//!    synchronisation) is undefined behaviour.
//! 2. **Validity** — the handle must be non-null and point to a live, fully-initialised `T`
//!    allocated by the corresponding `*_open` / `*_new` function.
//! 3. **No use after free** — callers must not call any function on a handle after the
//!    corresponding `*_free` function returns.
//!
//! All language bindings (Go/CGO, C#/P-Invoke, Node.js/N-API) serialise access to handles
//! at the binding layer and satisfy these invariants. A future release will enforce constraint 1
//! inside the library via `Mutex<T>`; see issue #410.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use crate::document::PdfDocument;

// ─── Handle dereference helpers ──────────────────────────────────────────────
//
// Use handle_mut() for every pointer deref that calls a &mut self method.
// Use handle_ref() for every pointer deref that calls a &self method.
// This centralises the unsafe block so a future Mutex<T> migration only
// needs to change these two functions — see issue #410.

/// Dereference a raw handle pointer as a shared reference.
///
/// Callers must uphold the Handle Ownership Contract (see module docs):
/// non-null, valid, and no concurrent `&mut` alias exists.
#[allow(unsafe_code)]
#[inline(always)]
fn handle_ref<'a, T>(ptr: *const T) -> &'a T {
    // NonNull::new checks null via safe code; expect panics if null.
    let nn = std::ptr::NonNull::new(ptr as *mut T).expect("FFI: handle pointer must be non-null");
    // SAFETY: non-null proven by NonNull above; Handle Ownership Contract — see module docs.
    unsafe { nn.as_ref() }
}

// ─── Error helpers ───────────────────────────────────────────────────────────

const ERR_SUCCESS: i32 = 0;
const ERR_INVALID_ARG: i32 = 1;
const ERR_IO: i32 = 2;
const ERR_PARSE: i32 = 3;
const ERR_EXTRACTION: i32 = 4;
const ERR_INTERNAL: i32 = 5;
const _ERR_UNSUPPORTED: i32 = 8;

fn set_error(ptr: *mut i32, code: i32) {
    if !ptr.is_null() {
        unsafe {
            *ptr = code;
        }
    }
}

/// Runs `body`; a panic sets `ERR_INTERNAL` and gives `on_panic`. A panic that
/// leaves an `extern "C"` function ends the whole host process.
fn guard<T>(error_code: *mut i32, on_panic: T, body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_| {
        set_error(error_code, ERR_INTERNAL);
        on_panic
    })
}

fn classify_error(e: &crate::error::Error) -> i32 {
    use crate::error::Error;
    match e {
        Error::Io(_) => ERR_IO,
        Error::InvalidHeader(_)
        | Error::UnsupportedVersion(_)
        | Error::ParseError { .. }
        | Error::ParseWarning { .. }
        | Error::InvalidXref
        | Error::ObjectNotFound(_, _)
        | Error::InvalidObjectType { .. }
        | Error::UnexpectedEof
        | Error::InvalidPdf(_)
        | Error::Decode(_) => ERR_PARSE,
        Error::LayoutAnalysis(_) => ERR_EXTRACTION,
        Error::InvalidOperation(_) => ERR_INVALID_ARG,
        Error::Unsupported(_) | Error::UnsupportedFilter(_) | Error::Barcode(_) => _ERR_UNSUPPORTED,
        _ => ERR_INTERNAL,
    }
}

fn to_c_string(s: &str) -> *mut c_char {
    match CString::new(s) {
        Ok(cs) => cs.into_raw(),
        Err(_) => {
            // Fallback: replace NUL bytes
            let cleaned: String = s.replace('\0', "");
            CString::new(cleaned)
                .map(|c| c.into_raw())
                .unwrap_or(ptr::null_mut())
        },
    }
}

/// Convert a C string pointer to `&str`. Returns `Err(())` if null or invalid UTF-8.
///
/// Callers must ensure `ptr`, when non-null, points to a valid null-terminated C string.
#[allow(unsafe_code)]
fn c_str<'a>(ptr: *const c_char) -> Result<&'a str, ()> {
    if ptr.is_null() {
        return Err(());
    }
    // SAFETY: non-null, caller ensures valid null-terminated string per FFI contract.
    unsafe { CStr::from_ptr(ptr) }.to_str().map_err(|_| ())
}

/// Convert a C pointer+length pair into a Rust slice.
/// Returns an empty slice if `ptr` is null or `len` is zero.
///
/// Callers must ensure `ptr..ptr+len` is a valid, aligned, initialized memory region.
#[allow(unsafe_code)]
fn raw_slice<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if ptr.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: non-null, len is caller-supplied and correct per FFI contract.
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

/// Free a string returned by any FFI function.
#[no_mangle]
pub extern "C" fn free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

/// Open a PDF document from a byte buffer.
#[no_mangle]
pub extern "C" fn pdf_document_open_from_bytes(
    data: *const u8,
    len: usize,
    error_code: *mut i32,
) -> *mut PdfDocument {
    if data.is_null() || len == 0 {
        set_error(error_code, ERR_INVALID_ARG);
        return ptr::null_mut();
    }
    let bytes = raw_slice(data, len).to_vec();
    guard(error_code, ptr::null_mut(), || match PdfDocument::from_bytes(bytes) {
            Ok(doc) => {
                set_error(error_code, ERR_SUCCESS);
                Box::into_raw(Box::new(doc))
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                ptr::null_mut()
            },
        })
}

/// Check if the document is encrypted.
#[no_mangle]
pub extern "C" fn pdf_document_is_encrypted(handle: *const PdfDocument) -> bool {
    if handle.is_null() {
        return false;
    }
    handle_ref(handle).is_encrypted()
}

/// Authenticate with password.
#[no_mangle]
pub extern "C" fn pdf_document_authenticate(
    handle: *mut PdfDocument,
    password: *const c_char,
    error_code: *mut i32,
) -> bool {
    if handle.is_null() || password.is_null() {
        set_error(error_code, ERR_INVALID_ARG);
        return false;
    }
    let doc = handle_ref(handle);
    let pwd = match c_str(password) {
        Ok(s) => s,
        Err(_) => {
            set_error(error_code, ERR_INVALID_ARG);
            return false;
        },
    };
    guard(error_code, false, || match doc.authenticate(pwd.as_bytes()) {
            Ok(ok) => {
                set_error(error_code, ERR_SUCCESS);
                ok
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                false
            },
        })
}

/// Get the page count.
#[no_mangle]
pub extern "C" fn pdf_document_get_page_count(
    handle: *mut PdfDocument,
    error_code: *mut i32,
) -> i32 {
    if handle.is_null() {
        set_error(error_code, ERR_INVALID_ARG);
        return -1;
    }
    let doc = handle_ref(handle);
    guard(error_code, -1, || match doc.page_count() {
            Ok(count) => {
                set_error(error_code, ERR_SUCCESS);
                count as i32
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                -1
            },
        })
}

/// Extract text from a single page.
#[no_mangle]
pub extern "C" fn pdf_document_extract_text(
    handle: *mut PdfDocument,
    page_index: i32,
    error_code: *mut i32,
) -> *mut c_char {
    if handle.is_null() {
        set_error(error_code, ERR_INVALID_ARG);
        return ptr::null_mut();
    }
    let doc = handle_ref(handle);
    guard(error_code, ptr::null_mut(), || match doc.extract_text(page_index as usize) {
            Ok(text) => {
                set_error(error_code, ERR_SUCCESS);
                to_c_string(&text)
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                ptr::null_mut()
            },
        })
}

/// Free a PdfDocument handle.
///
/// # Safety
/// `handle` must have been returned by [`pdf_document_open`] and must not be used after this call.
/// Passing null is safe (no-op).
#[no_mangle]
pub extern "C" fn pdf_document_free(handle: *mut PdfDocument) {
    if !handle.is_null() {
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}

/// Set the global content-stream operator cap.
/// `limit < 0` restores the default (1,000,000); any non-negative
/// value (including 0) is used as the explicit cap. Returns the
/// previous cap (or -1 if the default was active).
///
/// Bindings (Java JNI, Ruby FFI, PHP FFI, Go cgo / purego, C# P/Invoke,
/// Node N-API, WASM) call this via the cdylib's exported symbol.
#[no_mangle]
pub extern "C" fn pdf_oxide_set_max_ops_per_stream(limit: i64) -> i64 {
    let new_limit = if limit < 0 {
        None
    } else {
        Some(limit as usize)
    };
    let prev = crate::content::parser::set_max_ops_per_stream(new_limit);
    prev.map(|v| v as i64).unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_becomes_an_error_code() {
        let mut code = ERR_SUCCESS;
        assert_eq!(guard(&mut code, -1, || panic!("bad file")), -1);
        assert_eq!(code, ERR_INTERNAL);
    }
}

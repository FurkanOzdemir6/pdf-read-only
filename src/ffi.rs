//! C Foreign Function Interface (FFI) for pdf_oxide
//!
//! Provides `#[no_mangle] pub extern "C"` functions that Go (CGO), Node.js (N-API),
//! and C# (P/Invoke) bindings can link against. The compiled `libpdf_oxide.so` / `.dylib` / `.dll`
//! exports these symbols when built as a cdylib.
#![allow(missing_docs)]
#![allow(unused_variables)]
#![allow(unused_mut)]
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
//! # Panic Policy
//! No panic unwinds out of an export. Each one runs its body under
//! `catch_unwind`: a panic sets `error_code` to 5 (internal error), or 1 for a
//! null handle where a handle is required, and the function returns its
//! failure value (null, `false`, `-1`, `0`/`0.0`, or nothing). A handle the
//! panicking call was mutating may be left partly updated; free it rather than
//! reuse it. A build with `panic = "abort"` cannot contain panics and aborts.
//!
//! # Memory Convention
//! - Strings returned as `*mut c_char` are owned by the caller and must be freed with `free_string`.
//! - Byte buffers returned as `*mut u8` must be freed with `free_bytes`.
//! - Opaque handles (Box pointers) must be freed with their corresponding `*_free` function.
//!
//! # Handle Ownership Contract
//! Every opaque handle (`*mut PdfDocument`, `*mut DocumentEditor`, `*mut Pdf`, etc.) is a
//! boxed allocation that starts with a tag naming its kind, cast to a raw pointer. Functions
//! dereference these pointers via `handle_mut` or `handle_ref`, which check the tag first: a
//! live handle of another kind — several kinds share `void *` in the C header — is refused
//! with `ERR_INVALID_ARG` (the refusal is a contained panic, so the host's panic output, by
//! default stderr, shows a line for it), and a `*_free` given one releases nothing. The
//! check catches a swapped handle; a freed handle or a pointer the library did not hand out
//! is still undefined behaviour, since reading its tag already reads memory the caller
//! does not own.
//! The following invariants **must** be upheld by all callers:
//!
//! 1. **Exclusive ownership for mutation** — a handle that a call takes mutably
//!    (`handle_mut`, for example editors and authentication) must not be passed to two
//!    threads concurrently without external synchronisation; that is undefined behaviour.
//!    For a `PdfDocument` these calls are `pdf_document_sign` and `pdf_convert_to_pdf_a`
//!    (they replace the document), `pdf_document_set_strict` and `pdf_document_free`; a
//!    pointer borrowed from the document is invalid after any of them. Validation, OCR, the
//!    source bytes and the form-data export only read it.
//!    A `PdfDocument` handle that a call only reads (`handle_ref`) may be shared between
//!    threads: the document is `Send + Sync` and concurrent reads are regression-tested. The Go
//!    binding relies on this with a per-handle read/write lock (shared reads, exclusive close and
//!    mutation), and the Java and C# bindings do the same.
//! 2. **Validity** — the handle must be non-null and point to a live, fully-initialised `T`
//!    allocated by the corresponding `*_open` / `*_new` function.
//! 3. **No use after free** — callers must not call any function on a handle after the
//!    corresponding `*_free` function returns.
//!
//! The language bindings (Go/CGO, C#/P-Invoke, Java/JNI, Node.js/N-API) order access to handles
//! at the binding layer and satisfy these invariants.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;

use crate::document::PdfDocument;
use crate::page_read_options::{ClippedText, PageReadOptions};
// ─── Handle dereference helpers ──────────────────────────────────────────────
//
// Every opaque handle is a `Tagged<T>` allocation handed out as `*mut T`: a
// tag naming the handle's kind, then the value. Several handle families share
// `void *` in the C header, and bindings hold handles as untyped pointers, so
// a handle of one kind can reach a call that expects another. Each entry
// point reads the tag before it touches the value: a handle of another kind,
// or a pointer the library did not hand out, is refused with
// `ERR_INVALID_ARG` instead of being read as the wrong structure.
//
// Create a handle with `into_handle`, reach it with `handle_ref` /
// `handle_mut`, and release it with `free_handle` or `take_handle`. Nothing
// else may dereference or free a handle pointer.

/// A type the C ABI hands out as an opaque handle.
trait FfiHandle: Sized {
    /// The kind's name, as error messages give it.
    const NAME: &'static str;
    /// The tag at the start of every allocation of this kind.
    const TAG: u64 = handle_tag(Self::NAME);
}

/// A 64-bit FNV-1a hash of `name`, never zero (zero marks a released handle).
const fn handle_tag(name: &str) -> u64 {
    let bytes = name.as_bytes();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    if hash == RELEASED_TAG {
        1
    } else {
        hash
    }
}

/// The tag a handle's allocation holds while it is being released.
const RELEASED_TAG: u64 = 0;

/// The allocation behind a handle of kind `T`.
#[repr(C)]
struct Tagged<T> {
    tag: u64,
    value: T,
}

/// Declare the types handed out as handles, each with the name its error
/// messages use.
macro_rules! ffi_handles {
    ($($(#[$meta:meta])* $ty:ty => $name:literal,)+) => {
        $(
            $(#[$meta])*
            impl FfiHandle for $ty {
                const NAME: &'static str = $name;
            }
        )+
        /// Every handle kind's name, for the test that the tags differ.
        #[cfg(test)]
        const HANDLE_NAMES: &[&str] = &[$($name),+];
    };
}

ffi_handles! {
    PdfDocument => "PdfDocument",
    FfiRenderedImage => "FfiRenderedImage",
}

/// Hand `value` to C as a handle of its kind.
fn into_handle<T: FfiHandle>(value: T) -> *mut T {
    Box::into_raw(Box::new(Tagged { tag: T::TAG, value })) as *mut T
}

/// The allocation behind `ptr`, once its tag shows a live handle of kind `T`.
///
/// Panics (contained by `ffi_guard` as `ERR_INVALID_ARG`) on a null pointer
/// or a tag of another kind. The tag check is what stands between a swapped
/// handle and a misread structure; it cannot make a dangling pointer safe.
#[allow(unsafe_code)]
fn checked_handle<T: FfiHandle>(ptr: *const T) -> *mut Tagged<T> {
    let tagged = std::ptr::NonNull::new(ptr as *mut Tagged<T>).expect(NULL_HANDLE_PANIC);
    // SAFETY: a handle points at a `Tagged` allocation, which starts with
    // its tag; any library handle of any kind has eight readable bytes there.
    let tag = unsafe { std::ptr::read_unaligned(tagged.as_ptr() as *const u64) };
    if tag != T::TAG {
        panic!("{WRONG_HANDLE_PANIC}{} handle", T::NAME);
    }
    tagged.as_ptr()
}

/// Dereference a raw handle pointer as a shared reference.
///
/// Callers must uphold the Handle Ownership Contract (see module docs):
/// non-null, valid, and no concurrent `&mut` alias exists.
#[allow(unsafe_code)]
#[inline(always)]
fn handle_ref<'a, T: FfiHandle>(ptr: *const T) -> &'a T {
    let tagged = checked_handle(ptr);
    // SAFETY: tag checked above; Handle Ownership Contract — see module docs.
    unsafe { &(*tagged).value }
}

/// Take back the value of handle `ptr` and release its allocation. The
/// handle is invalid afterwards.
#[allow(unsafe_code)]
fn take_handle<T: FfiHandle>(ptr: *mut T) -> T {
    let tagged = checked_handle(ptr);
    // SAFETY: tag checked above; the caller gives up the handle, so this is
    // the one owner of the `Box` `into_handle` made.
    let mut boxed = unsafe { Box::from_raw(tagged) };
    // Best effort only: a handle freed twice may then meet a tag of no kind,
    // but the allocator is free to reuse or overwrite the memory first.
    // SAFETY: the field is valid for writes; volatile keeps the store
    // from being dropped as dead before the deallocation.
    unsafe { std::ptr::write_volatile(&mut boxed.tag, RELEASED_TAG) };
    boxed.value
}

/// Release handle `ptr`; a null pointer is a no-op.
fn free_handle<T: FfiHandle>(ptr: *mut T) {
    if !ptr.is_null() {
        drop(take_handle(ptr));
    }
}

// ─── Error helpers ───────────────────────────────────────────────────────────

const ERR_SUCCESS: i32 = 0;
const ERR_INVALID_ARG: i32 = 1;
const ERR_INTERNAL: i32 = 5;
const _ERR_UNSUPPORTED: i32 = 8;

/// The message behind the last failure this thread reported, with the code it
/// was reported under and whether `set_error` has yet to publish it.
struct LastError {
    code: i32,
    message: String,
    unpublished: bool,
}

thread_local! {
    static LAST_ERROR: std::cell::RefCell<Option<LastError>> =
        const { std::cell::RefCell::new(None) };
}

/// Remember `message` as the reason for the failure about to be reported
/// under `code`.
fn record_error(code: i32, message: String) {
    // A thread whose locals are already torn down has nobody left to read it.
    let _ = LAST_ERROR.try_with(|slot| {
        *slot.borrow_mut() = Some(LastError {
            code,
            message,
            unpublished: true,
        });
    });
}

fn set_error(ptr: *mut i32, code: i32) {
    let _ = LAST_ERROR.try_with(|slot| {
        let mut slot = slot.borrow_mut();
        match slot.as_mut() {
            Some(last) if last.unpublished && last.code == code => last.unpublished = false,
            _ => *slot = None,
        }
    });
    if !ptr.is_null() {
        unsafe {
            *ptr = code;
        }
    }
}

const NULL_HANDLE_PANIC: &str = "FFI: handle pointer must be non-null";
/// The start of the message a handle of another kind panics with.
const WRONG_HANDLE_PANIC: &str = "FFI: the handle is not a live ";

/// Run an exported function's body with its panics contained.
///
/// An unwind that reaches an `extern "C"` frame aborts the process, taking
/// the host program down with it. A panic in `body` instead sets
/// `error_code` — `ERR_INVALID_ARG` for a null handle where a handle is
/// required, `ERR_INTERNAL` otherwise — and the export returns `on_panic`,
/// its failure value. A handle the panicking call was mutating may be left
/// partly updated; free it rather than reuse it.
fn ffi_guard<R>(error_code: *mut i32, on_panic: R, body: impl FnOnce() -> R) -> R {
    ffi_guard_then(error_code, on_panic, body, || {})
}

/// [`ffi_guard`] for a call that reports a length through `out_len`: when the
/// body panics the length is reset to zero, so a caller that reads it without
/// checking the error code does not act on whatever its stack held.
fn ffi_guard_len<L: Default, R>(
    error_code: *mut i32,
    out_len: *mut L,
    on_panic: R,
    body: impl FnOnce() -> R,
) -> R {
    ffi_guard_then(error_code, on_panic, body, || {
        if !out_len.is_null() {
            // SAFETY: the caller passed a writable length slot, as for every `out_len`.
            unsafe { *out_len = L::default() };
        }
    })
}

/// [`ffi_guard`] for a call that reports scalar results through out-pointers
/// (a position, a size, a version, a count): when the body panics each named
/// out-pointer is reset to its default, so a caller that reads them without
/// checking the error code does not act on whatever its stack held.
macro_rules! ffi_guard_reset {
    ($error_code:expr, $on_panic:expr, [$($out:ident),+ $(,)?], $body:expr) => {
        ffi_guard_then($error_code, $on_panic, $body, || {
            $(
                if !$out.is_null() {
                    // SAFETY: the caller passed a writable slot for each out-pointer.
                    unsafe { *$out = Default::default() };
                }
            )+
        })
    };
}

fn ffi_guard_then<R>(
    error_code: *mut i32,
    on_panic: R,
    body: impl FnOnce() -> R,
    on_failure: impl FnOnce(),
) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(value) => value,
        Err(payload) => {
            let message = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
            let code = if message == Some(NULL_HANDLE_PANIC)
                || message.is_some_and(|m| m.starts_with(WRONG_HANDLE_PANIC))
            {
                ERR_INVALID_ARG
            } else {
                ERR_INTERNAL
            };
            record_error(code, message.unwrap_or("panic").to_string());
            set_error(error_code, code);
            on_failure();
            on_panic
        },
    }
}

fn classify_error(e: &crate::error::Error) -> i32 {
    let code = classify_error_code(e);
    record_error(code, e.to_string());
    code
}

pub(crate) fn classify_error_code(e: &crate::error::Error) -> i32 {
    e.c_abi_code()
}

/// Buffers returned to C are `malloc`-allocated so callers can free them
/// with `free_bytes(ptr)` using no length argument; every byte-buffer return
/// goes through [`ffi_bytes_out`].
///
/// `len` in the integer type of a length out-parameter, or `None` where that
/// type cannot hold it (an `i32` length above 2 GiB was written truncated).
fn ffi_len<L: TryFrom<usize>>(len: usize) -> Option<L> {
    L::try_from(len).ok()
}

/// Return `bytes` to a C caller: the buffer, its length through `out_len`,
/// and `ERR_SUCCESS` — or, where the length does not fit the out-parameter's
/// type or the allocation fails, a null pointer, length 0 and an error.
/// The status is written last, so no caller can be told "success" about a
/// buffer that does not exist.
fn ffi_bytes_out<L: TryFrom<usize> + Copy + Default>(
    bytes: impl AsRef<[u8]>,
    out_len: *mut L,
    error_code: *mut i32,
) -> *mut u8 {
    ffi_bytes_out_with(bytes, out_len, error_code, |n| unsafe { libc::malloc(n) as *mut u8 })
}

fn ffi_bytes_out_with<L: TryFrom<usize> + Copy + Default>(
    bytes: impl AsRef<[u8]>,
    out_len: *mut L,
    error_code: *mut i32,
    alloc: impl Fn(usize) -> *mut u8,
) -> *mut u8 {
    let bytes = bytes.as_ref();
    let Some(len) = ffi_len::<L>(bytes.len()) else {
        write_out(out_len, L::default());
        set_error(error_code, ERR_INVALID_ARG);
        return ptr::null_mut();
    };
    if bytes.is_empty() {
        write_out(out_len, len);
        set_error(error_code, ERR_SUCCESS);
        return ptr::null_mut();
    }
    let ptr = alloc(bytes.len());
    if ptr.is_null() {
        write_out(out_len, L::default());
        set_error(error_code, ERR_INTERNAL);
        return ptr::null_mut();
    }
    // SAFETY: `ptr` is a fresh allocation of `bytes.len()` bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len()) };
    write_out(out_len, len);
    set_error(error_code, ERR_SUCCESS);
    ptr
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

/// Write a value through a raw out-parameter pointer. No-op if null.
///
/// Callers must ensure `ptr`, when non-null, is a valid writable pointer.
#[allow(unsafe_code)]
#[inline]
fn write_out<T: Copy>(ptr: *mut T, val: T) {
    if !ptr.is_null() {
        // SAFETY: non-null, caller ensures valid writable pointer per FFI contract.
        unsafe { *ptr = val }
    }
}

// ─── Logging ───────────────────────────────────────────────────────────────

/// Set the global content-stream operator cap.
/// `limit < 0` restores the default (1,000,000); any non-negative
/// value (including 0) is used as the explicit cap. Returns the
/// previous cap (or -1 if the default was active).
///
/// Bindings (Java JNI, Ruby FFI, PHP FFI, Go cgo / purego, C# P/Invoke,
/// Node N-API, WASM) call this via the cdylib's exported symbol.
#[no_mangle]
pub extern "C" fn pdf_oxide_set_max_ops_per_stream(limit: i64) -> i64 {
    ffi_guard(ptr::null_mut(), -1, || {
        let new_limit = if limit < 0 {
            None
        } else {
            Some(limit as usize)
        };
        let prev = crate::content::parser::set_max_ops_per_stream(new_limit);
        prev.map(|v| v as i64).unwrap_or(-1)
    })
}

// ─── Crypto provider ──────────────────────────────────────────

// ─── Crypto governance policy ───────────────────────────────────────

// ─── Memory management ──────────────────────────────────────────────────────

/// Free a string returned by any FFI function.
#[no_mangle]
pub extern "C" fn free_string(ptr: *mut c_char) {
    ffi_guard(ptr::null_mut(), (), || {
        if !ptr.is_null() {
            unsafe {
                drop(CString::from_raw(ptr));
            }
        }
    })
}

/// Free a byte buffer returned by any FFI function.
///
/// Byte buffers are allocated with the C system allocator (malloc) so that
/// callers can free them with a plain pointer and no length argument.
#[no_mangle]
pub extern "C" fn free_bytes(ptr: *mut u8) {
    ffi_guard(ptr::null_mut(), (), || {
        if !ptr.is_null() {
            unsafe {
                libc::free(ptr as *mut libc::c_void);
            }
        }
    })
}

// ─── PdfDocument ────────────────────────────────────────────────────────────

/// Free a PdfDocument handle.
///
/// # Safety
/// `handle` must have been returned by [`pdf_document_open`] and must not be used after this call.
/// Passing null is safe (no-op).
#[no_mangle]
pub extern "C" fn pdf_document_free(handle: *mut PdfDocument) {
    ffi_guard(ptr::null_mut(), (), || {
        if !handle.is_null() {
            free_handle(handle);
        }
    })
}

/// Get the page count.
#[no_mangle]
pub extern "C" fn pdf_document_get_page_count(
    handle: *mut PdfDocument,
    error_code: *mut i32,
) -> i32 {
    ffi_guard(error_code, -1, || {
        if handle.is_null() {
            set_error(error_code, ERR_INVALID_ARG);
            return -1;
        }
        let doc = handle_ref(handle);
        match doc.page_count() {
            Ok(count) => {
                set_error(error_code, ERR_SUCCESS);
                count as i32
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                -1
            },
        }
    })
}

/// Extract text from a single page.
#[no_mangle]
pub extern "C" fn pdf_document_extract_text(
    handle: *mut PdfDocument,
    page_index: i32,
    error_code: *mut i32,
) -> *mut c_char {
    ffi_guard(error_code, ptr::null_mut(), || {
        if handle.is_null() {
            set_error(error_code, ERR_INVALID_ARG);
            return ptr::null_mut();
        }
        let doc = handle_ref(handle);
        match doc.extract_text(page_index as usize) {
            Ok(text) => {
                set_error(error_code, ERR_SUCCESS);
                to_c_string(&text)
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                ptr::null_mut()
            },
        }
    })
}

// ─── DocumentEditor ─────────────────────────────────────────────────────────



// ─── DocumentEditor: new functions ─────────────────────────────────────────

// ─── PDF Creator (Pdf type) ────────────────────────────────────────────────

// ─── Search ─────────────────────────────────────────────────────────────────

// ─── Font extraction ────────────────────────────────────────────────────────

// ─── Image extraction ───────────────────────────────────────────────────────

// ─── Image placements (no decode) ───────────────────────────────────────────

// ─── Annotations ────────────────────────────────────────────────────────────

// ─── Page operations ────────────────────────────────────────────────────────

// ─── Page elements ──────────────────────────────────────────────────────────

// ─── Barcodes ───────────────────────────────────────────────────────────────

// ─── Signatures ─────────────────────────────────────────────────────────────

// ─── PAdES LTV ───────────────────────────────────────────────────────
//
// FROZEN ENUM CONTRACT — `PadesLevel` integer mapping is part of the
// stable C ABI and every binding depends on it (plan §7.1).
// Mirrors the discipline of `pdf_timestamp_get_hash_algorithm`:
//
//     0 = B-B 1 = B-T 2 = B-LT 3 = B-LTA
//
// NEVER renumber. Adding a level later must append a new code only.
// The single source of truth is `signatures::PadesLevel::code` /
// `from_code` (asserted frozen in `pades/mod.rs` tests).






// ─── Rendering ──────────────────────────────────────────────────────────────

#[cfg(feature = "rendering")]
use crate::rendering::{
    self, ImageFormat as RenderImageFormat, RenderOptions as RustRenderOptions,
    RenderedImage as RustRenderedImage,
};

#[cfg(feature = "rendering")]
pub struct FfiRenderedImage {
    inner: RustRenderedImage,
}

#[cfg(not(feature = "rendering"))]
pub struct FfiRenderedImage {
    _dummy: (),
}

/// Render a page and return the raw premultiplied RGBA8888 pixel buffer.
///
/// The caller retrieves the pixel bytes via `pdf_get_rendered_image_data`
/// the dimensions via `out_width`/`out_height` (set on success). Pixels are
/// row-major, top-left origin; `data_len == *out_width * *out_height * 4`.
/// Free the returned handle with `pdf_rendered_image_free`.
///
/// Returns null on error; check `error_code`. `out_width` and `out_height`
/// are only written when the return value is non-null.
#[no_mangle]
pub extern "C" fn pdf_render_page_raw(
    doc: *mut PdfDocument,
    page_index: i32,
    dpi: i32,
    out_width: *mut i32,
    out_height: *mut i32,
    error_code: *mut i32,
) -> *mut FfiRenderedImage {
    ffi_guard_reset!(error_code, ptr::null_mut(), [out_width, out_height], || {
        #[cfg(feature = "rendering")]
        {
            if doc.is_null() || out_width.is_null() || out_height.is_null() {
                set_error(error_code, ERR_INVALID_ARG);
                return ptr::null_mut();
            }
            let effective_dpi = if dpi <= 0 { 150 } else { dpi as u32 };
            let d = handle_ref(doc as *const _);
            let opts = RustRenderOptions {
                dpi: effective_dpi,
                format: RenderImageFormat::RawRgba8,
                ..Default::default()
            };
            match rendering::render_page(d, page_index as usize, &opts) {
                Ok(img) => {
                    write_out(out_width, img.width as i32);
                    write_out(out_height, img.height as i32);
                    set_error(error_code, ERR_SUCCESS);
                    into_handle(FfiRenderedImage { inner: img })
                },
                Err(e) => {
                    set_error(error_code, classify_error(&e));
                    ptr::null_mut()
                },
            }
        }
        #[cfg(not(feature = "rendering"))]
        {
            let _ = (doc, page_index, dpi, out_width, out_height);
            set_error(error_code, _ERR_UNSUPPORTED);
            ptr::null_mut()
        }
    })
}

#[no_mangle]
pub extern "C" fn pdf_get_rendered_image_data(
    img: *const FfiRenderedImage,
    data_len: *mut i32,
    error_code: *mut i32,
) -> *mut u8 {
    ffi_guard_len(error_code, data_len, ptr::null_mut(), || {
        #[cfg(feature = "rendering")]
        {
            if img.is_null() || data_len.is_null() {
                set_error(error_code, ERR_INVALID_ARG);
                return ptr::null_mut();
            }
            // Copied once, from the image into the caller's buffer.
            ffi_bytes_out(handle_ref(img).inner.as_bytes(), data_len, error_code)
        }
        #[cfg(not(feature = "rendering"))]
        {
            let _ = (img, data_len);
            set_error(error_code, _ERR_UNSUPPORTED);
            ptr::null_mut()
        }
    })
}

#[no_mangle]
pub extern "C" fn pdf_rendered_image_free(handle: *mut FfiRenderedImage) {
    ffi_guard(ptr::null_mut(), (), || {
        if !handle.is_null() {
            free_handle(handle);
        }
    })
}

// ─── TSA (Time Stamp Authority) ────────────────────────────────────────────
// TSA is integrated into signatures via SignOptions::with_timestamp()
// No standalone TSA client in the Rust library — these remain stubs

// ─── PDF/UA Validation (always available) ──────────────────────────────────

// ─── FDF/XFDF Import/Export (always available) ─────────────────────────────

// ─── Open from bytes / password ─────────────────────────────────────────────

/// Open a PDF document from a byte buffer.
#[no_mangle]
pub extern "C" fn pdf_document_open_from_bytes(
    data: *const u8,
    len: usize,
    error_code: *mut i32,
) -> *mut PdfDocument {
    ffi_guard(error_code, ptr::null_mut(), || {
        if data.is_null() || len == 0 {
            set_error(error_code, ERR_INVALID_ARG);
            return ptr::null_mut();
        }
        let bytes = raw_slice(data, len).to_vec();
        match PdfDocument::from_bytes(bytes) {
            Ok(mut doc) => {
                // text that a page hides behind a clip is text of the file: the reader keeps it
                doc.set_page_read_options(PageReadOptions::default().with_clipped_text(ClippedText::Keep));
                set_error(error_code, ERR_SUCCESS);
                into_handle(doc)
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                ptr::null_mut()
            },
        }
    })
}

/// Check if the document is encrypted.
#[no_mangle]
pub extern "C" fn pdf_document_is_encrypted(handle: *const PdfDocument) -> bool {
    ffi_guard(ptr::null_mut(), false, || {
        if handle.is_null() {
            return false;
        }
        handle_ref(handle).is_encrypted()
    })
}

/// Authenticate with password.
#[no_mangle]
pub extern "C" fn pdf_document_authenticate(
    handle: *mut PdfDocument,
    password: *const c_char,
    error_code: *mut i32,
) -> bool {
    ffi_guard(error_code, false, || {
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
        match doc.authenticate(pwd.as_bytes()) {
            Ok(ok) => {
                set_error(error_code, ERR_SUCCESS);
                ok
            },
            Err(e) => {
                set_error(error_code, classify_error(&e));
                false
            },
        }
    })
}

// ─── Extract all text / all HTML / all plain text ───────────────────────────


// ─── Granular extraction: chars, words, lines, tables ───────────────────────

// --- Chars ---


// --- Words ---

// --- Text Lines ---

// --- Tables ---

// ─── Whole-list records ─────────────────────────────────────────────────────
//
// The per-item getters above cost a call per field and a heap C string per
// text, per word or character: a binding reading a page of 1000 words made
// some 7000 calls and 2000 allocations. A `*_records` call answers a whole
// list in one call: an array of plain structs, one per item, whose strings
// are borrowed from the list. Nothing in it is copied out of the list or
// allocated per item, and nothing in it is the caller's to free.

/// A UTF-8 string borrowed from the list it was read from: `len` bytes at
/// `ptr`, without a terminating NUL, valid until that list is freed. `ptr`
/// is null for a string that is absent (a table cell past the end of its
/// row); an empty string has a non-null `ptr` and `len` 0. A NUL byte in
/// the text is left out, as the per-item getters' C strings leave it out.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PdfOxideStr {
    /// The first byte, or null for an absent string.
    pub ptr: *const c_char,
    /// The number of bytes at `ptr`.
    pub len: usize,
}


/// One word of a word list, as the `pdf_oxide_word_get_*` getters give it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PdfOxideWordRecord {
    /// `pdf_oxide_word_get_sequence`.
    pub sequence: i64,
    /// `pdf_oxide_word_get_text`.
    pub text: PdfOxideStr,
    /// `pdf_oxide_word_get_font_name`.
    pub font_name: PdfOxideStr,
    /// `pdf_oxide_word_get_bbox`.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// `pdf_oxide_word_get_font_size`.
    pub font_size: f32,
    /// `pdf_oxide_word_get_rotation`.
    pub rotation_degrees: f32,
    /// `pdf_oxide_word_is_bold`: 1 or 0.
    pub is_bold: u8,
}

/// One character of a character list, as the `pdf_oxide_char_get_*` getters
/// give it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PdfOxideCharRecord {
    /// `pdf_oxide_char_get_sequence`.
    pub sequence: u64,
    /// `pdf_oxide_char_get_font_name`.
    pub font_name: PdfOxideStr,
    /// `pdf_oxide_char_get_char`: the Unicode scalar value.
    pub character: u32,
    /// `pdf_oxide_char_get_bbox`.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// `pdf_oxide_char_get_font_size`.
    pub font_size: f32,
    /// `pdf_oxide_char_get_ascent`.
    pub ascent: f32,
    /// `pdf_oxide_char_get_descent`.
    pub descent: f32,
    /// `pdf_oxide_char_get_rendered_advance`.
    pub rendered_advance: f32,
    /// `pdf_oxide_char_get_matrix` when `has_matrix` is 1; zeros otherwise.
    pub matrix: [f32; 6],
    /// `pdf_oxide_char_get_font_ascent` when `has_font_ascent` is 1; 0
    /// otherwise.
    pub font_ascent: f32,
    /// `pdf_oxide_char_get_font_descent` when `has_font_descent` is 1; 0
    /// otherwise.
    pub font_descent: f32,
    /// `pdf_oxide_char_get_synthetic`: 1 or 0.
    pub synthetic: u8,
    /// 1 when the character has a text rendering matrix.
    pub has_matrix: u8,
    /// 1 when the font declares its ascent.
    pub has_font_ascent: u8,
    /// 1 when the font declares its descent.
    pub has_font_descent: u8,
    /// `pdf_oxide_char_get_color`: the fill colour, RGB 0 to 1.
    pub color: [f32; 3],
    /// `pdf_oxide_char_get_stroke_color` when `has_stroke_color` is 1; zeros
    /// otherwise.
    pub stroke_color: [f32; 3],
    /// `pdf_oxide_char_get_render_mode`.
    pub render_mode: u8,
    /// 1 when the character records its stroke colour.
    pub has_stroke_color: u8,
}

/// One line of a text-line list, as the `pdf_oxide_line_get_*` getters give
/// it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PdfOxideLineRecord {
    /// `pdf_oxide_line_get_text`.
    pub text: PdfOxideStr,
    /// `pdf_oxide_line_get_bbox`.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// `pdf_oxide_line_get_word_count`.
    pub word_count: i32,
}

/// One table of a table list, as the `pdf_oxide_table_*` getters give it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PdfOxideTableRecord {
    /// `row_count × col_count` cells, row by row: the cell at (`r`, `c`)
    /// is `cells[r * col_count + c]`, the text of
    /// `pdf_oxide_table_get_cell_text`. A cell past the end of its row,
    /// for which that getter fails, has a null `ptr`. Null when the table
    /// has no cells.
    pub cells: *const PdfOxideStr,
    /// `pdf_oxide_table_get_row_count`.
    pub row_count: i32,
    /// `pdf_oxide_table_get_col_count`.
    pub col_count: i32,
    /// `pdf_oxide_table_has_header`: 1 or 0.
    pub has_header: u8,
}

/// One text span of an element list, as the `pdf_oxide_element_get_*`
/// getters give it (`pdf_oxide_element_get_type` is always `"text"`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PdfOxideElementRecord {
    /// `pdf_oxide_element_get_sequence`.
    pub sequence: i64,
    /// `pdf_oxide_element_get_text`.
    pub text: PdfOxideStr,
    /// `pdf_oxide_element_get_provenance`; absent (null `ptr`) when the
    /// font could not be resolved.
    pub provenance: PdfOxideStr,
    /// `pdf_oxide_element_get_rect`.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// `pdf_oxide_element_get_page_rect`.
    pub page_x: f32,
    pub page_y: f32,
    pub page_width: f32,
    pub page_height: f32,
}

/// One field of a form-field list, as the `pdf_oxide_form_field_get_*`
/// getters give it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PdfOxideFormFieldRecord {
    /// `pdf_oxide_form_field_get_name`.
    pub name: PdfOxideStr,
    /// `pdf_oxide_form_field_get_type`.
    pub field_type: PdfOxideStr,
    /// `pdf_oxide_form_field_get_value`.
    pub value: PdfOxideStr,
    /// `pdf_oxide_form_field_is_readonly`: 1 or 0.
    pub readonly: u8,
    /// `pdf_oxide_form_field_is_required`: 1 or 0.
    pub required: u8,
}

// The records' layout is part of the C ABI: every binding declares these
// structs by hand (or reads the header), so a reordered or retyped field
// must fail the build here, not misread fields there. The sizes are those of
// a 64-bit target (8-byte pointers and `usize`); a 32-bit target lays the
// records out with 4-byte pointers, which the header describes as well.
#[cfg(target_pointer_width = "64")]
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<PdfOxideStr>() == 16);
    assert!(offset_of!(PdfOxideStr, len) == 8);
    assert!(size_of::<PdfOxideWordRecord>() == 72);
    assert!(offset_of!(PdfOxideWordRecord, text) == 8);
    assert!(offset_of!(PdfOxideWordRecord, font_name) == 24);
    assert!(offset_of!(PdfOxideWordRecord, x) == 40);
    assert!(offset_of!(PdfOxideWordRecord, font_size) == 56);
    assert!(offset_of!(PdfOxideWordRecord, rotation_degrees) == 60);
    assert!(offset_of!(PdfOxideWordRecord, is_bold) == 64);
    assert!(size_of::<PdfOxideCharRecord>() == 128);
    assert!(offset_of!(PdfOxideCharRecord, font_name) == 8);
    assert!(offset_of!(PdfOxideCharRecord, character) == 24);
    assert!(offset_of!(PdfOxideCharRecord, x) == 28);
    assert!(offset_of!(PdfOxideCharRecord, font_size) == 44);
    assert!(offset_of!(PdfOxideCharRecord, rendered_advance) == 56);
    assert!(offset_of!(PdfOxideCharRecord, matrix) == 60);
    assert!(offset_of!(PdfOxideCharRecord, font_ascent) == 84);
    assert!(offset_of!(PdfOxideCharRecord, synthetic) == 92);
    assert!(offset_of!(PdfOxideCharRecord, has_font_descent) == 95);
    assert!(offset_of!(PdfOxideCharRecord, color) == 96);
    assert!(offset_of!(PdfOxideCharRecord, stroke_color) == 108);
    assert!(offset_of!(PdfOxideCharRecord, render_mode) == 120);
    assert!(offset_of!(PdfOxideCharRecord, has_stroke_color) == 121);
    assert!(size_of::<PdfOxideLineRecord>() == 40);
    assert!(offset_of!(PdfOxideLineRecord, x) == 16);
    assert!(offset_of!(PdfOxideLineRecord, word_count) == 32);
    assert!(size_of::<PdfOxideTableRecord>() == 24);
    assert!(offset_of!(PdfOxideTableRecord, row_count) == 8);
    assert!(offset_of!(PdfOxideTableRecord, col_count) == 12);
    assert!(offset_of!(PdfOxideTableRecord, has_header) == 16);
    assert!(size_of::<PdfOxideElementRecord>() == 72);
    assert!(offset_of!(PdfOxideElementRecord, text) == 8);
    assert!(offset_of!(PdfOxideElementRecord, provenance) == 24);
    assert!(offset_of!(PdfOxideElementRecord, x) == 40);
    assert!(offset_of!(PdfOxideElementRecord, page_x) == 56);
    assert!(size_of::<PdfOxideFormFieldRecord>() == 56);
    assert!(offset_of!(PdfOxideFormFieldRecord, field_type) == 16);
    assert!(offset_of!(PdfOxideFormFieldRecord, value) == 32);
    assert!(offset_of!(PdfOxideFormFieldRecord, readonly) == 48);
    assert!(offset_of!(PdfOxideFormFieldRecord, required) == 49);
};

// ─── Region extraction ──────────────────────────────────────────────────────

// ─── Form fields ────────────────────────────────────────────────────────────

// ─── Artifact removal ───────────────────────────────────────────────────────

// ─── Editor: page operations ────────────────────────────────────────────────

// ─── PDF Creation extras ────────────────────────────────────────────────────

// ─── PDF/A Validation ──────────────────────────────────────────────────────

// ─── PDF/X Validation ──────────────────────────────────────────────────────

// ─── Encryption ─────────────────────────────────────────────────────────────

// ─── Extract paths ──────────────────────────────────────────────────────────

// ─── Page labels ────────────────────────────────────────────────────────────

// ─── Document information ───────────────────────────────────────────────────

// ─── XMP Metadata ───────────────────────────────────────────────────────────

// ─── Document outline ───────────────────────────────────────────────────────

// ─── Split by bookmarks — JSON in, JSON out ─────────────────────────


// ─── Comprehensive auto extraction ──────────────────────────────────
//
// JSON-string result at the C-ABI (matches the shipped split-by-bookmarks
// idiom —; the frozen parity contract for all bindings).
// Enums serialise as stable snake_case tokens. Read-only inspection;
// encrypted-unauthenticated fails closed (case L) via `classify_error`.

// ─── Form field mutation (via DocumentEditor) ──────────────────────────────

// ─── C# compatibility aliases ──────────────────────────────────────────────
// C# P/Invoke uses PascalCase names. These re-export the snake_case functions.

// ─── JSON bulk extractors ───────────────────────────────────────────────────
//
// These functions serialize an entire list handle to a single JSON string so
// that language bindings can make one FFI crossing per list instead of N*M
// per-field calls. The returned pointer is a UTF-8 C string that the caller
// must free with `free_string()`.
//
// The JSON schemas are stable contracts — downstream bindings depend on them.
// Field names use lowerCamelCase to match the idioms of the primary consumer
// languages (Go, JS, C#).
//
// Image data is NOT exposed via JSON because base64 overhead makes it worse
// than the per-item binary extraction path already available.

// ─── OCR ────────────────────────────────────────────────────────────────────

// =============================================================================
// Write-side API: EmbeddedFont / DocumentBuilder / PageBuilder
// =============================================================================
//
// C-FFI mirror of the pyo3 / wasm-bindgen exposure, with FFI-appropriate
// idioms: opaque handles, out-parameter error codes, explicit free
// functions, no fluent chaining (each method returns an int status, not
// a handle, so C / C# / Go / Node wrappers rebuild fluency above this).
//
// **Handle-lifetime contract** — read carefully before wrapping this FFI:
//
//   1. `pdf_document_builder_create` returns a builder handle. The
//      caller owns it until one of
//        * `pdf_document_builder_free`
//        * `pdf_document_builder_save` / `_save_encrypted`
//        * `pdf_document_builder_build` / `_to_bytes_encrypted`
//      Each terminal method **consumes** the handle — subsequent use
//      is undefined behaviour.
//
//   2. `pdf_document_builder_a4_page` / `_letter_page` / `_page`
//      returns a page handle. While any page handle is outstanding,
//      its parent builder's open-page slot is held; a second
//      `pdf_document_builder_*_page` call on the same builder before
//      the prior `pdf_page_builder_done` returns `ERR_INVALID_ARG (1)`.
//
//  3. `pdf_page_builder_done` commits the buffered operations
//      clears the parent's open-page slot. The page handle becomes
//      invalid. `pdf_page_builder_free` drops without committing
//      (error recovery only).
//
//   4. `pdf_document_builder_register_embedded_font` **consumes** the
//      `font` handle. Caller must NOT call `pdf_embedded_font_free`
//      afterward.
//
//   5. Byte buffers returned from `_build` / `_to_bytes_encrypted`
//      must be freed with `free_bytes`.

#[cfg(test)]
thread_local! {
    /// How many page builders this thread has released.
    static PAGE_BUILDER_DROPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Makes the next commit on this thread panic.
    static PANIC_IN_COMMIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// ───────────────────────────────────────────────────────────────────────────
// EmbeddedFont
// ───────────────────────────────────────────────────────────────────────────

// ───────────────────────────────────────────────────────────────────────────
// DocumentBuilder
// ───────────────────────────────────────────────────────────────────────────

// ───────────────────────────────────────────────────────────────────────────
// PageBuilder operations
// ───────────────────────────────────────────────────────────────────────────

// ── Annotations (direct-method variant) ───────────────────────────────────

// ── Form-field widget creation ─────────────────────────────────────────

// ── Rich text inline runs ─────────────────────────────────────────────

// ── Barcode helpers ───────────────────────────────────────────────────

// ── Low-level graphics primitives (PdfWriter exposure) ────────────────

// ───────────────────────────────────────────────────────────────────────────
// Finalisation
// ───────────────────────────────────────────────────────────────────────────

// =============================================================================
// HTML+CSS pipeline
// =============================================================================

#[cfg(test)]
mod tests {

    /// A one-page PDF drawing `content` with Helvetica as `/F1`.
    fn helvetica_text_pdf(content: &str) -> Vec<u8> {
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]\
             /Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>"
                .to_string(),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_string(),
            format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()),
        ];
        let mut out = String::from("%PDF-1.7\n");
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
        for o in offsets {
            out.push_str(&format!("{o:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        ));
        out.into_bytes()
    }

    /// Two lines of text, the second rotated, in two sizes.
    const TWO_LINES: &str = "BT /F1 12 Tf 20 150 Td (Alpha Beta) Tj ET \
                             BT /F1 9 Tf 0 1 -1 0 200 40 Tm (Gamma) Tj ET";

    /// The bytes of a borrowed string; `None` when it is absent.
    fn borrowed(s: PdfOxideStr) -> Option<Vec<u8>> {
        if s.ptr.is_null() {
            return None;
        }
        // SAFETY: a non-null `PdfOxideStr` from a live list has `len` bytes.
        Some(unsafe { std::slice::from_raw_parts(s.ptr as *const u8, s.len) }.to_vec())
    }

    /// The bytes of a C string a getter returned, which this frees; `None`
    /// for null.
    fn taken(p: *mut c_char) -> Option<Vec<u8>> {
        if p.is_null() {
            return None;
        }
        // SAFETY: a getter's non-null answer is a NUL-terminated C string.
        let bytes = unsafe { std::ffi::CStr::from_ptr(p) }.to_bytes().to_vec();
        free_string(p);
        Some(bytes)
    }

    /// The records of `n` items, as a slice.
    fn records_slice<'a, R>(p: *const R, n: i32) -> &'a [R] {
        assert!(!p.is_null());
        // SAFETY: a records call's answer has `n` records.
        unsafe { std::slice::from_raw_parts(p, n as usize) }
    }

    fn table_cell(text: &str) -> crate::structure::table_extractor::TableCell {
        crate::structure::table_extractor::TableCell {
            text: text.to_string(),
            spans: Vec::new(),
            colspan: 1,
            rowspan: 1,
            mcids: Vec::new(),
            bbox: None,
            is_header: false,
        }
    }

    /// A page drawing one 32×32 RGB image (the least size extraction keeps),
    /// its samples stored unfiltered.
    fn raw_image_pdf() -> Vec<u8> {
        let samples: Vec<u8> = (0..32 * 32 * 3).map(|i| (i % 251) as u8).collect();
        let samples = &samples[..];
        let content = "q 100 0 0 100 50 50 cm /Im1 Do Q";
        let mut objects: Vec<Vec<u8>> = vec![
            b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
            b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
            b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]\
               /Resources<</XObject<</Im1 4 0 R>>>>/Contents 5 0 R>>"
                .to_vec(),
        ];
        let mut image = format!(
            "<</Type/XObject/Subtype/Image/Width 32/Height 32/ColorSpace/DeviceRGB\
             /BitsPerComponent 8/Length {}>>\nstream\n",
            samples.len()
        )
        .into_bytes();
        image.extend_from_slice(samples);
        image.extend_from_slice(b"\nendstream");
        objects.push(image);
        objects.push(
            format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()).into_bytes(),
        );
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF", objects.len() + 1)
                .as_bytes(),
        );
        out
    }

    fn text_annotation_pdf(icon: Option<&str>) -> Vec<u8> {
        let name = icon.map(|n| format!("/Name/{n}")).unwrap_or_default();
        text_annotation_pdf_with(&name)
    }

    /// A one-page PDF whose text annotation carries `extra` dictionary entries.
    fn text_annotation_pdf_with(extra: &str) -> Vec<u8> {
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Annots[4 0 R]>>".to_string(),
            format!("<</Type/Annot/Subtype/Text/Rect[10 10 30 30]/Contents(note){extra}>>"),
        ];
        let mut out = String::from("%PDF-1.7\n");
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
        for o in offsets {
            out.push_str(&format!("{o:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        ));
        out.into_bytes()
    }

    fn form_pdf(field_value: &str) -> Vec<u8> {
        let objects = [
            "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[5 0 R]>>>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Annots[5 0 R]>>".to_string(),
            "<</Length 0>>stream\nendstream".to_string(),
            format!(
                "<</Type/Annot/Subtype/Widget/FT/Tx/T(city)/V({field_value})/Rect[10 10 100 30]/P 3 0 R>>"
            ),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
        for o in offsets {
            out.push_str(&format!("{o:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        ));
        out.into_bytes()
    }

    /// A byte buffer the allocator could not provide is an error, not a
    /// success with a null pointer: `vec_to_ffi_bytes` returned the null
    /// after its callers had already written `ERR_SUCCESS` and the length, so
    /// a C caller read `len` bytes from address 0.
    #[test]
    fn test_ffi_bytes_out_reports_a_failed_allocation() {
        let mut err = -1;
        let mut len: usize = 99;
        let ptr = ffi_bytes_out_with(vec![1, 2, 3], &mut len, &mut err, |_| ptr::null_mut());
        assert!(ptr.is_null());
        assert_eq!((err, len), (ERR_INTERNAL, 0));
    }

    /// A length an `i32` out-parameter cannot hold is refused rather than
    /// written truncated (`bytes.len() as i32` wrapped above 2 GiB).
    #[test]
    fn test_ffi_len_refuses_a_length_its_type_cannot_hold() {
        assert_eq!(ffi_len::<i32>(i32::MAX as usize), Some(i32::MAX));
        assert_eq!(ffi_len::<i32>(i32::MAX as usize + 1), None);
        assert_eq!(ffi_len::<usize>(usize::MAX), Some(usize::MAX));
    }

    #[test]
    fn test_ffi_bytes_out_copies_and_reports_success() {
        let mut err = -1;
        let mut len: i32 = 0;
        let ptr = ffi_bytes_out(vec![7, 8, 9], &mut len, &mut err);
        assert_eq!((err, len), (ERR_SUCCESS, 3));
        let copied = unsafe { std::slice::from_raw_parts(ptr, 3) }.to_vec();
        unsafe { libc::free(ptr as *mut libc::c_void) };
        assert_eq!(copied, [7, 8, 9]);
    }

    use super::*;
    use crate::error::Error;

    // classify_error must map each error variant to the correct FFI code.
    // Previously Error::Barcode fell through to ERR_INTERNAL (5) via string
    // matching; now variant matching guarantees _ERR_UNSUPPORTED (8).

    #[test]
    fn classify_barcode_error_returns_unsupported() {
        let e = Error::Barcode("requires barcodes feature".into());
        assert_eq!(classify_error(&e), _ERR_UNSUPPORTED);
    }

    #[test]
    fn classify_unsupported_error_returns_unsupported() {
        let e = Error::Unsupported("not supported".into());
        assert_eq!(classify_error(&e), _ERR_UNSUPPORTED);
    }

    #[test]
    fn classify_unsupported_filter_returns_unsupported() {
        let e = Error::UnsupportedFilter("JBIG2".into());
        assert_eq!(classify_error(&e), _ERR_UNSUPPORTED);
    }

    #[test]
    fn classify_invalid_operation_returns_invalid_arg() {
        let e = Error::InvalidOperation("called on closed doc".into());
        assert_eq!(classify_error(&e), ERR_INVALID_ARG);
    }

    // ── FFI builder/page helpers ─────────────────────────────────────────

    /// Each handle kind has its own tag, and none is the released tag.
    #[test]
    fn test_every_handle_kind_has_a_distinct_tag() {
        let tags: Vec<u64> = HANDLE_NAMES.iter().map(|n| handle_tag(n)).collect();
        for (i, a) in tags.iter().enumerate() {
            assert_ne!(*a, RELEASED_TAG, "{}", HANDLE_NAMES[i]);
            for (j, b) in tags.iter().enumerate().skip(i + 1) {
                assert_ne!(a, b, "{} and {}", HANDLE_NAMES[i], HANDLE_NAMES[j]);
            }
        }
    }

    // ── Form data import ─────────────────────────────────────────────────

    /// A one-page form with a text field `given`.
    fn form_pdf_bytes() -> Vec<u8> {
        let objects = [
            "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R]/DA(/Helv 0 Tf 0 g)>>>>",
            "<</Type/Pages/Kids[3 0 R]/Count 1>>",
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Annots[4 0 R]>>",
            "<</Type/Annot/Subtype/Widget/FT/Tx/T(given)/Rect[10 150 190 170]/F 4>>",
        ];
        let mut out = String::from("%PDF-1.7\n");
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
        for o in offsets {
            out.push_str(&format!("{o:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        ));
        out.into_bytes()
    }

    // ── Panic paths reset scalar outputs ─────────────────────────────────

    #[test]
    fn test_a_panic_resets_every_named_scalar_output() {
        let mut ec = 0i32;
        let (mut x, mut y, mut w) = (1.5f32, 2.5f32, 3.5f32);
        let (px, py, pw): (*mut f32, *mut f32, *mut f32) = (&mut x, &mut y, &mut w);
        let out: i32 =
            ffi_guard_reset!(&mut ec, -1, [px, py, pw], || -> i32 { panic!("forced failure") });
        assert_eq!(out, -1);
        assert_eq!((x, y, w), (0.0, 0.0, 0.0));
        assert_eq!(ec, ERR_INTERNAL);
    }

    #[test]
    fn test_a_panic_resets_outputs_of_mixed_types_and_ignores_null_ones() {
        let mut major = 7u8;
        let mut count = 9i32;
        let (pmajor, pcount): (*mut u8, *mut i32) = (&mut major, &mut count);
        let null_slot: *mut f64 = ptr::null_mut();
        let _: () = ffi_guard_reset!(ptr::null_mut(), (), [pmajor, pcount, null_slot], || {
            panic!("forced failure")
        });
        assert_eq!((major, count), (0, 0));
    }

    #[test]
    fn test_outputs_a_call_set_are_kept_when_it_does_not_panic() {
        let mut ec = 0i32;
        let mut x = 4.0f32;
        let px: *mut f32 = &mut x;
        let out: i32 = ffi_guard_reset!(&mut ec, -1, [px], || 5);
        assert_eq!(out, 5);
        assert_eq!(x, 4.0);
    }

    // ── Panic paths reset the length output ──────────────────────────────

    /// Every exported function, including those a macro writes out, runs its
    /// body under a panic guard: an unwind that reaches an `extern "C"` frame
    /// aborts the host process.
    #[test]
    fn test_every_export_runs_under_a_panic_guard() {
        let src = include_str!("ffi.rs");
        let mut unguarded = Vec::new();
        let mut total = 0;
        let mut rest = src;
        while let Some(at) = rest.find("extern \"C\" fn ") {
            rest = &rest[at + "extern \"C\" fn ".len()..];
            let name = &rest[..rest.find('(').unwrap()];
            // The test module itself names no exports.
            if name.is_empty() {
                continue;
            }
            total += 1;
            let body_start = rest.find("{\n").unwrap();
            let head: String = rest[body_start..].chars().take(200).collect();
            if !head.contains("ffi_guard") {
                unguarded.push(name.to_string());
            }
        }
        assert!(total > 10, "the scan found only {total} exports");
        assert!(unguarded.is_empty(), "exports without a panic guard: {unguarded:?}");
    }

    #[test]
    fn test_a_panic_resets_the_length_output_to_zero() {
        let mut ec = 0i32;
        let mut len = 0xdead_beef_usize;
        let out: *mut u8 =
            ffi_guard_len(&mut ec, &mut len, ptr::null_mut(), || panic!("forced failure"));
        assert!(out.is_null());
        assert_eq!(len, 0);
        assert_eq!(ec, ERR_INTERNAL);
    }

    #[test]
    fn test_a_panic_resets_a_signed_length_output_to_zero() {
        let mut ec = 0i32;
        let mut len = 123_456i32;
        let out: *mut u8 =
            ffi_guard_len(&mut ec, &mut len, ptr::null_mut(), || panic!("forced failure"));
        assert!(out.is_null());
        assert_eq!(len, 0);
    }

    #[test]
    fn test_a_call_that_does_not_panic_keeps_the_length_it_set() {
        let mut ec = 0i32;
        let mut len = 7usize;
        let out: i32 = ffi_guard_len(&mut ec, &mut len, -1, || 5);
        assert_eq!(out, 5);
        assert_eq!(len, 7);
    }

    // ── Page builder outliving its document builder ─────────────────────

    // ── Dashed stroke tests ──────────────────────────────────────────────

    // ── StreamingTable batch-tracking tests ──────────────────────────────

}

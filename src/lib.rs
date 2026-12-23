// SPDX-License-Identifier: MIT OR Apache-2.0
// Allow some clippy lints that are too pedantic for this project
#![allow(clippy::type_complexity)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::needless_range_loop)]
#![allow(clippy::enum_variant_names)]
#![allow(clippy::wrong_self_convention)]
#![allow(clippy::explicit_counter_loop)]
#![allow(clippy::doc_overindented_list_items)]
#![allow(clippy::should_implement_trait)]
#![allow(clippy::redundant_guards)]
#![allow(clippy::regex_creation_in_loops)]
#![allow(clippy::manual_find)]
#![allow(clippy::match_like_matches_macro)]
#![allow(clippy::collapsible_match)]
// fields and enum cases that only the original uses; code that only `rendering` uses
#![allow(dead_code)]
#![cfg_attr(not(feature = "rendering"), allow(unused_imports))]
// Allow unused for tests
#![cfg_attr(test, allow(unused_variables))]

//! Reads the text of PDF files, and with the feature `rendering` turns a page into a picture.
//! A read-only fork of PDFOxide: see README.md. The interface is the C one in [`ffi`].

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

// `fips` and `legacy-crypto` can both be on (Cargo unifies features across a
// dependency graph). FIPS 140-3 forbids MD5 and RC4, so `fips` wins: build.rs
// sets the `legacy_crypto` cfg only without `fips`, and every legacy path
// takes its refusal branch.

// Glibc 2.34 compatibility: LLVM may emit calls to __memcmpeq@GLIBC_2.35,
// which does not exist in glibc 2.34 (Amazon Linux 2023, some Ubuntu 22.04 builds).
// A weak stub redirecting to plain memcmp satisfies the reference on older glibc;
// glibc 2.35's own definition wins when available. global_asm! works with both
// GNU ld and lld, unlike --defsym which lld rejects for PLT-resolved symbols.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
core::arch::global_asm!(
    ".weak __memcmpeq",
    ".type __memcmpeq, @function",
    "__memcmpeq:",
    "jmp memcmp@PLT",
);

// Error handling
mod error;

// General-purpose caching utilities
mod cache;

// Allocation limits for buffers a file sizes
mod limits;

// Text strings (§7.9.2.2): the one decoder
mod text_string;

// Core PDF parsing
mod document;
// A document's bytes: in memory, or a file read by offset
mod byte_source;
mod lexer;
mod object;
mod objstm;
mod page_read_options;
mod parser;
/// Parser configuration options
mod parser_config;
mod xref;
mod xref_reconstruction;

// Stream decoders
mod decoders;

// PDF function evaluators (Type 4 PostScript calculator)
mod functions;

// Colour management (ICC profile handling)
mod color;

// Pluggable cryptographic backend (FIPS / sovereign-jurisdiction
// providers). An earlier report.
mod crypto;

// Encryption support
mod encryption;

// Layout analysis
/// Helpers every layer may use, using none of them.
mod foundation;
mod geometry;
mod layout;
/// The text model every layer passes around (runs, glyphs, styling, marked-content
/// scope, artifact kind, Unicode-mapping provenance), below every reading layer.
mod model;

mod content;
mod extractors;
mod fonts;
/// Multimedia read side: sound parameters, movies and rendition trees (§13.2–§13.4)
mod multimedia;
mod optional_content;
/// Prepress data for preseparated pages (ISO 32000-1 §14.11).
mod prepress;
mod text;

// Document structure
/// The JSON form of destinations and actions the language bindings return.
mod action_json;
/// Core annotation types and enums per PDF spec
mod annotation_types;
mod annotations;
/// Content elements for PDF generation
mod elements;
/// File specification strings and dictionaries (ISO 32000-1 §7.11).
mod file_spec;
mod outline;
mod read_json;
#[doc(hidden)]
mod work;

// Changes a certified or field-locked document permits (§12.8.2)
mod certification;
/// PDF logical structure (Tagged PDFs)
mod structure;

/// Structured per-page extraction (`extract_structured`, an earlier report)
mod structured;

// Format converters
mod converters;

// Pipeline architecture for text extraction
mod pipeline;

// PDF writing/creation (v0.3.0)
mod writer;

// PDF editing (v0.3.0)
mod editor;

// Text search (v0.3.0)
mod search;

// Page rendering to images (optional, v0.3.0)
#[cfg(feature = "rendering")]
#[cfg_attr(docsrs, doc(cfg(feature = "rendering")))]
mod rendering;

// Configuration
mod config;

// C FFI for Go, Node.js, C# bindings (not available on wasm32)
#[cfg(not(target_arch = "wasm32"))]
pub mod ffi;

// Re-exports
pub(crate) use error::{Error, Result};
// Internal utilities
/// CPU time of the calling thread, for unit tests that bound the cost of
/// work: a bound on wall-clock time fails on a loaded machine, where the test
/// waits for a core, and the CPU time of the thread doing the work is what the
/// work cost.
#[cfg(test)]
mod test_clock {
    use std::time::Duration;

    /// CPU time the calling thread has used so far.
    #[cfg(unix)]
    pub(crate) fn thread_cpu() -> Duration {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `ts` is a valid, writable `timespec` for the call's duration.
        let rc = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
        assert_eq!(rc, 0, "the thread CPU clock is unavailable");
        Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
    }

    /// Without a per-thread CPU clock, the time since the first call.
    #[cfg(not(unix))]
    pub(crate) fn thread_cpu() -> Duration {
        use std::sync::OnceLock;
        use std::time::Instant;
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed()
    }
}

mod utils;

#[cfg(test)]
mod tests {

}

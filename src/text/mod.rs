//! Text processing and analysis module.
//!
//! This module provides tools for working with extracted text from PDF documents,
//! including word boundary detection per ISO 32000-1:2008 specification.

pub mod bidi;
pub mod cjk_punctuation;
pub mod complex_script_detector;
pub mod kangxi;
pub mod ligature_processor;
pub(crate) mod numerals;
pub mod rtl_detector;
pub(crate) mod script_class;
pub mod script_detector;
pub(crate) mod sentence;
pub mod word_boundary;

pub use word_boundary::{
    BoundaryContext, CharacterInfo, DocumentScript, WordBoundaryDetector,
};

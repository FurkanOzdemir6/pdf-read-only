//! Text and content extraction from PDF documents.
//!
//! Provides high-performance extraction of text, images, paths, and layout analysis.

pub mod auto;
pub mod ccitt_bilevel;
pub mod forms;
pub mod gap_statistics;
mod glyph_chains;
pub mod images;
pub mod page_labels;
pub mod paths;
pub(crate) mod separate_accents;
pub mod text;
pub(crate) mod text_color;
pub mod warnings;

pub use images::{
    ImageData, PdfImage,
};
pub use text::{TextExtractionConfig, TextExtractor};

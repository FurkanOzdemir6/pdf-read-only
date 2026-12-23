//! Layout analysis algorithms for PDF documents.
//!
//! This module provides algorithms for analyzing document layout:
//! - DBSCAN clustering (characters → words → lines)
//! - Reading order determination
//! - Font clustering and normalization
//! - Bounded text extraction (v0.3.1)

pub mod area_filter;
pub(crate) mod cell_band_index;
pub mod clustering;
pub mod column_thresholds;
pub(crate) mod compact_spans;
pub mod document_analyzer;
pub mod font_stats;
pub mod region_classifier;
pub mod text_block;
pub(crate) mod whitespace_cover;

// Re-export main types
pub use area_filter::{RectFilterMode, SpatialCollectionFiltering};
pub use document_analyzer::{AdaptiveLayoutParams, DocumentProperties};
pub use font_stats::PageFontStats;
pub use region_classifier::{classify_region, RegionClass};
pub use text_block::{
    Color, FontWeight,  TextBlock, TextChar,  TextSpan, Word,
};


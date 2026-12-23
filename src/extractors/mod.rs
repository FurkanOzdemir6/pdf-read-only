//! Text and content extraction from PDF documents.
//!
//! Provides high-performance extraction of text, images, paths, and layout analysis.

pub mod auto;
#[cfg(feature = "rendering")]
pub mod ccitt_bilevel;
pub mod forms;
pub mod gap_statistics;
pub mod hierarchical;
pub mod images;
pub mod paths;
pub mod pattern_detector;
pub mod text;
pub mod warnings;


pub use hierarchical::HierarchicalExtractor;
pub use images::{
    expand_inline_image_dict, extract_image_from_xobject,  ImageData, PdfImage,
    };
pub use pattern_detector::{PatternDetector, PatternPreservationConfig};
pub use text::{SpanMergingConfig, TextExtractionConfig, TextExtractor};

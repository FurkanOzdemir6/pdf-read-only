//! Font handling and encoding.
//!
//! This module provides font dictionary parsing, encoding handling,
//! and ToUnicode CMap parsing for accurate text extraction.
//!
//! # PDF Creation (v0.3.0)
//!
//! For PDF creation with embedded fonts, this module also provides:
//! - `truetype_parser` - Parse TTF/OTF fonts for embedding
//! - `font_subsetter` - Subset fonts to reduce file size
//! - `encoding` - Unicode encoding support for CID fonts

mod adobe_glyph_list;
pub(crate) mod annex_d_names;
pub mod cff_encoding;
// Defines deprecated types (kept until 0.4.0); their own uses are allowed.
#[allow(deprecated)]
pub mod character_mapper;
/// CID to Unicode mappings for predefined Adobe CJK character collections.
pub mod cid_mappings;
pub mod cmap;
pub mod encoding;
pub mod font_dict; // Private module - only used internally by font_dict
/// Process-level cross-document font cache for batch processing.
pub mod global_cache;
pub(crate) mod int_hash;
pub(crate) mod mac_glyph_order;
/// Adobe predefined CIDFont base-name registry for substitution when the PDF
/// references one of the Adobe-Japan1 / Adobe-GB1 / Adobe-CNS1 / Adobe-Korea1
/// faces (Ryumin-Light, GothicBBB-Medium, STSong-Light, …) without embedding
/// glyph outlines. ISO 32000-2 §9.7.5.2 mandates support for these collections.
pub mod predefined_cidfont;
pub(crate) mod predefined_cmap;
/// How a code was mapped to Unicode: part of the text model (`crate::model`).
pub use crate::model::provenance;
pub(crate) mod std14_ink_extents;
pub(crate) mod std14_upper_widths;
pub(crate) mod symbol_dingbats_widths;
pub(crate) mod symbol_names;
/// TrueType font CMap parsing for glyph-to-character mapping.
pub mod truetype_cmap;
/// Type 1 font encoding parser for extracting built-in encoding from FontFile data.
pub mod type1_encoding;
pub mod type1_program;
/// The one glyph decoder shared by extraction and rendering.
pub(crate) mod unicode_decode;
pub(crate) mod zapf_dingbats;

pub use font_dict::{CIDToGIDMap, Encoding, FontInfo, VerticalMetrics};
pub use provenance::MappingProvenance;
pub use truetype_cmap::TrueTypeCMap;

//! PDF Text Extraction Profiles
//!
//! This module defines extraction profiles for different document types.
//! Each profile specifies thresholds and heuristics optimized for particular PDF types.
//!
//! Per ISO 32000-1:2008, word boundary detection involves heuristic thresholds
//! for converting geometric/positioning data to semantic word boundaries.
//! This module provides pre-tuned profiles for common document types.

/// Extraction profile with document-type-specific thresholds.
///
/// # Which knobs take effect
///
/// [`TextExtractionConfig::with_profile`](crate::extractors::TextExtractionConfig::with_profile)
/// applies three of them, and they decide when a `TJ` offset (ISO 32000-1:2008
/// §9.4.4) is a word gap:
///
/// - `tj_offset_threshold` — the fixed threshold, in thousandths of an em,
///   used when `use_adaptive_threshold` is false;
/// - `use_adaptive_threshold` — when true, the threshold is computed per
///   `TJ` from the current font instead: its space glyph width × font size ×
///   `word_margin_ratio` (three times the ratio on a line whose offsets
///   vary like justified text);
/// - `word_margin_ratio` — that ratio.
///
/// The other five — `space_threshold_em_ratio`, `space_char_multiplier`,
/// `enable_document_type_detection`, `enable_email_detection` and
/// `enable_citation_detection` — are read by no extraction code. They are
/// deprecated, kept so existing code compiles, and no built-in profile
/// switches a detection on.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractionProfile {
    /// Human-readable name for the profile
    pub name: &'static str,

    /// TJ offset threshold (thousandths of em)
    /// Negative values indicate word boundary signal
    /// Range: -80 to -150 (0.08em to 0.15em)
    /// Lower (more negative) = more conservative, fewer spaces
    /// Higher (less negative) = more aggressive, more spaces
    pub tj_offset_threshold: f32,

    /// Word margin ratio for geometric gap detection
    /// Ratio of space glyph width to use as threshold
    /// Range: 0.05 to 0.2 (5% to 20%)
    /// Lower = tighter spacing (academic), Higher = looser spacing
    pub word_margin_ratio: f32,

    /// Fallback space threshold as a ratio of font size.
    ///
    /// **Not read by the extractor; setting it has no effect.**
    #[deprecated(
        since = "0.3.79",
        note = "no extraction code reads it; word gaps come from the `TJ` offset threshold and the page geometry, so setting it has no effect"
    )]
    pub space_threshold_em_ratio: f32,

    /// Multiplier for the space character's width.
    ///
    /// **Not read by the extractor; setting it has no effect.**
    #[deprecated(
        since = "0.3.79",
        note = "no extraction code reads it; word gaps come from the `TJ` offset threshold and the page geometry, so setting it has no effect"
    )]
    pub space_char_multiplier: f32,

    /// Compute the `TJ` word-gap threshold from the current font rather than
    /// use `tj_offset_threshold`: space glyph width × font size ×
    /// `word_margin_ratio`, tripled on a line whose offsets vary like
    /// justified text. Decided per `TJ`; nothing is analysed ahead of time.
    pub use_adaptive_threshold: bool,

    /// Classify the document and choose a profile for it.
    ///
    /// **Not implemented; setting it has no effect.** Choose a profile with
    /// [`ExtractionProfile::for_document_type`].
    #[deprecated(
        since = "0.3.79",
        note = "the detection it names is not implemented, so setting it has no effect"
    )]
    pub enable_document_type_detection: bool,

    /// Spacing rules for text shaped like an e-mail address.
    ///
    /// **Not implemented; setting it has no effect.** Word gaps are decided
    /// from geometry and `TJ` offsets, not from what the text looks like.
    #[deprecated(
        since = "0.3.79",
        note = "the detection it names is not implemented, so setting it has no effect"
    )]
    pub enable_email_detection: bool,

    /// Spacing rules for raised citation markers.
    ///
    /// **Not implemented; setting it has no effect.** A smaller, raised run
    /// takes the same word-gap rule as any other.
    #[deprecated(
        since = "0.3.79",
        note = "the detection it names is not implemented, so setting it has no effect"
    )]
    pub enable_citation_detection: bool,
}

#[allow(deprecated)] // the constants initialise the knobs kept for compatibility
impl ExtractionProfile {

}

#[cfg(test)]
mod tests {

}

//! Text post-processing for PDF extraction quality improvements.
//!
//! This module implements PDF Spec-compliant text post-processing to fix
//! common text extraction issues:
//!
//! - **Soft hyphen handling** (PDF Spec Section 14.8.2.2.3):
//!   Removes U+00AD (soft hyphen) characters at line breaks when rejoining
//!   hyphenated words across lines.
//!
//! - **Whitespace normalization**:
//!   Removes excessive spaces within words while preserving intentional spacing
//!   between words.
//!
//! - **Special character spacing**:
//!   Ensures proper spacing around Greek letters, mathematical symbols,
//!   other special characters that require boundary detection.

/// Text post-processor for improving extraction quality per PDF specification.
pub struct TextPostProcessor;

impl TextPostProcessor {

    /// Map Unicode typographic spaces to U+0020 and strip zero-width spaces.
    ///
    /// Some PDF producers use hairspace (U+200A) or other typographic space
    /// variants (U+2000–U+200A, U+202F, U+205F) as word separators in justified
    /// layouts, and encode them directly in ToUnicode CMaps. For extraction
    /// purposes every Unicode spacing character is equivalent to a regular space;
    /// keeping the original codepoints breaks word-level tokenisation downstream.
    ///
    /// Zero-width space (U+200B) carries no width and is removed entirely.
    pub(crate) fn normalize_unicode_spaces(text: &str) -> std::borrow::Cow<'_, str> {
        // Fast path: skip allocation when no typographic spaces are present.
        let needs_work = text
            .chars()
            .any(|c| matches!(c, '\u{2000}'..='\u{200B}' | '\u{202F}' | '\u{205F}'));
        if !needs_work {
            return std::borrow::Cow::Borrowed(text);
        }
        let mut result = String::with_capacity(text.len());
        for ch in text.chars() {
            match ch {
                // EN QUAD … HAIR SPACE, NARROW NO-BREAK SPACE, MEDIUM MATH SPACE
                '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' => result.push(' '),
                // Zero-width space: not a visible character, omit
                '\u{200B}' => {},
                _ => result.push(ch),
            }
        }
        std::borrow::Cow::Owned(result)
    }

}

#[cfg(test)]
#[allow(deprecated)] // tests the deprecated repairs
mod tests {

    // ===== TDD Tests for Special Character Spacing (Phase 2B Extended) =====

    // ===== Ligature Repair Tests =====

    // ===== Tests for Leader Dot Normalization =====

    // === regression tests ===
    //
    // Per the release goal, every fix needs at least one
    // test that fails on the broken output and passes on
    // the fix. These tests assert the repair-pass behaviour directly
    // on the v0.3.54-shaped input strings (taken verbatim from each
    // issue's "Actual" output) and verify the post-processed result
    // matches the issue's "Expected" output.

}

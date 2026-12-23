//! Markdown output converter.
//!
//! Converts ordered text spans to Markdown format.



// The former `coalesce_camelcase_bold_fragments` post-process is gone: at
// the string level a torn brand name (`**S alesF orce**`) is
// indistinguishable from legitimate bold prose whose second word is
// CamelCase (`**A gitHub repo**`), and the pass deleted the real spaces
// from the latter. The tear it compensated for is prevented upstream in
// span assembly, where glyph geometry (a zero raw gap between fragments)
// identifies it unambiguously.

#[cfg(test)]
pub(crate) mod heading_shape_probe {
    use std::cell::Cell;
    thread_local! {
        static TESTED: Cell<usize> = const { Cell::new(0) };
    }
    pub(super) fn tested() {
        TESTED.with(|c| c.set(c.get() + 1));
    }
    /// How many times this thread asked whether a text has a heading's shape.
    pub(crate) fn take() -> usize {
        TESTED.with(|c| c.replace(0))
    }
}

#[cfg(test)]
mod tests {


    // ---- Heading size-ratio promotion: body text must not be over-promoted ----

    // ---- WS2.7 footnote detection ----

    // ============================================================================
    // render_table_markdown() tests
    // ============================================================================

    // ============================================================================
    // span_in_table() tests
    // ============================================================================

    // ============================================================================
    // convert_with_tables() integration tests
    // ============================================================================

    // ============================================================================
    // Bullet detection tests
    // ============================================================================

    // ============================================================================
    // Heading over-detection prevention
    // ============================================================================

    // ============================================================================
    // Single-word BT/ET blocks should have spaces between words
    // ============================================================================

    // ============================================================================
    // Bold consolidation tests
    // ============================================================================

    // ============================================================================
    // Issue: table cell dropping during markdown conversion
    // ============================================================================

    /// Is_rtl_text / looks_rtl must return true for Arabic Unicode ranges
    /// and false for ASCII.  Pins the detector contract used by the converter.
    #[test]
    fn test_rtl_detection_arabic_and_ascii() {
        // Arabic main block
        assert!(crate::text::bidi::looks_rtl("مرحبا"), "Arabic U+0600-U+06FF must be RTL");
        // Arabic Presentation Forms-B (common in PDFs using contextual forms)
        assert!(
            crate::text::bidi::looks_rtl("\u{FE80}"),
            "Arabic Presentation Forms-B U+FE80 must be RTL"
        );
        // Hebrew
        assert!(crate::text::bidi::looks_rtl("שלום"), "Hebrew U+0590-U+05FF must be RTL");
        // Pure ASCII must not trigger the RTL path.
        assert!(!crate::text::bidi::looks_rtl("hello world"), "ASCII must not be RTL");
        assert!(!crate::text::bidi::looks_rtl(""), "empty string must not be RTL");
    }

    // ─────────────────────────────────────────────────────────────────
    // Regression suite for the v0.3.51/v0.3.52 markdown-extraction
    // quality issues (external reporter). Each test
    // exercises ONE issue with synthetic input — no external PDF
    // dependency — so the harness stays deterministic and survives
    // upstream re-extractor changes. Where a fix is post-process only,
    // the helper function is invoked directly; where the fix is
    // structural, a full `convert()` pass is used.
    // ─────────────────────────────────────────────────────────────────

    // ==========================================================================
    // Bidi-isolation markers in markdown output (follow-up — v0.3.55).
    // Acceptance tests from
    // docs/releases/plans/v0.3.55/fix-537-followup-bidi-isolation-markers.md.
    // ==========================================================================

    // ---------------------------------------------------------------------
    // Emphasis nesting: a marker may only close after what was opened inside
    // it. Runs of four or more asterisks in the markdown were already there
    // and grew when slope detection was added.
    // ---------------------------------------------------------------------

}

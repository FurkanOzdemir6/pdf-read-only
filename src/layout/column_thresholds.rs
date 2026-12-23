//! The five empty-channel widths that decide where a column ends.
//!
//! Every one of these was once a `const MIN_GUTTER_PT` local to its own
//! function, five definitions with four values spanning 4.5× — so a 20 pt gap
//! was a gutter to two of them and not to the other two, and the same page
//! could be one column to `extract_structured` and two to the converters with
//! no way for a caller to reconcile the answers.
//!
//! They are **not** collapsed to one value here, and that is the finding of
//! reading them rather than counting them. Each detector measures a different
//! quantity, over a different population, behind different structural guards:
//! a corridor in a 1-D projection of body lines is not the same measurement as
//! a zero-count stretch in a histogram of line *starts*, and a threshold that
//! is right for one is wrong for the other. `measure_single_central_gutter`'s
//! own doc comment has said so since it was written: unifying them is high
//! blast radius for no benefit.
//!
//! What was wrong was the shared name. One name with four values reads as one
//! decision that disagrees with itself, which is what the audit found and what
//! a reader would have to reverse-engineer. Each threshold now names the
//! question it answers, and they sit side by side so the spread is visible in
//! one place instead of being a `grep` result.
//!
//! ISO 32000-1 does not specify column detection — §14.8.2.5 says outright
//! that identifying word and line breaks is not specified, and to a conforming
//! reader an untagged page has no columns at all. These are ours, and the
//! numbers are empirical.
//!
//! Widened or narrowed, any of these moves reading order on every multi-column
//! page in the corpus, so a change here is a change that needs the sweep.

/// `PdfDocument::has_clean_column_gutter` — the width of a forward jump in a
/// left-to-right sweep-merge of span extents that counts as an empty channel.
///
/// Higher than the projected corridor because the sweep keeps spans the
/// projection drops: it only removes those over 60 % of the content width, so
/// a wide inter-cell gap in a table is still in the population and would read
/// as a gutter at 8 pt.
pub(crate) const SWEEP_CHANNEL_MIN_PT: f32 = 18.0;

/// `PdfDocument::measure_single_central_gutter` — the width of the one central
/// corridor a page must have exactly one of, at 0.30..=0.70 of the content
/// width, for the marginalia pre-filter and the union-find veto to fire.
///
/// Deliberately equal to [`SWEEP_CHANNEL_MIN_PT`]: it is the same
/// quantity — an empty channel between merged span extents — asked of a
/// narrower population (one corridor, near the middle). It is a separate
/// constant rather than a reuse because the two answers are free to part, and
/// a reader following one must not be told the other moved with it.
pub(crate) const CENTRAL_CORRIDOR_MIN_PT: f32 = 18.0;

/// `PdfDocument::has_bimodal_line_starts` — the zero-count stretch, in a 5 pt
/// histogram of line *start* positions, that separates two start modes.
///
/// The highest of the three `document.rs` figures because it measures the gap
/// between where lines *begin*, not the gap between where ink *is*. Body lines
/// are ragged on the right, so the channel between two columns' ink is
/// narrower than the distance between their left margins; a bar set at the ink
/// gap would pair a hanging indent with its own paragraph.
pub(crate) const LINE_START_MODE_GAP_MIN_PT: f32 = 30.0;

#[cfg(test)]
mod tests {

}

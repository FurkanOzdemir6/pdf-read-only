//! Table of Contents detection and reformatting.
//!
//! This module detects table of contents entries in PDF pages and reformats them
//! from dot-leader style (1.1 ...........71) to clean format (1.1 Section Title........71)
//!
//! Per PDF Spec Section 14.7.2 (Structure Tree), when /TOC elements are present,
//! this module checks structure tree first. For non-tagged PDFs, uses geometric
//! pattern detection (dot leaders, right-aligned page numbers).

/// Whether `c` is a glyph a dot leader is drawn with: the full stop, the
/// bullet, the one- and two-dot leaders, the ellipsis, the middle dot and the
/// midline ellipsis (U+22EF, common in East Asian contents pages).
pub(crate) fn is_leader_glyph(c: char) -> bool {
    matches!(c, '.' | '•' | '․' | '‥' | '…' | '·' | '⋯')
}

/// Whether `text` is a run of dot leaders: at least three leader glyphs and
/// nothing else but whitespace. Bullets are not counted: a column of `•••`
/// marks is a rating, not the fill between an entry and its page number.
pub(crate) fn is_leader_run(text: &str) -> bool {
    let text = text.trim();
    text.chars()
        .filter(|c| is_leader_glyph(*c) && *c != '•')
        .count()
        >= 3
        && text
            .chars()
            .all(|c| (is_leader_glyph(c) && c != '•') || c.is_whitespace())
}

#[cfg(test)]
mod tests {

}

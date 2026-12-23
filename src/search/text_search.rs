//! Text search implementation with regex support.
//!
//! Provides text search functionality that tracks positions, allowing
//! matches to be highlighted or processed with their bounding boxes.

use crate::geometry::Rect;
/// Lightweight per-page search index: page text plus per-span bounding
/// boxes, no font names or per-character positions.
///
/// Finding a match needs only the text, so this projection is what stays
/// cached for every page across repeated `search()` calls on the same
/// document (see `PdfDocument::search_index`). The glyph positions a match
/// is measured by are read from the page's spans when a match is found.
pub(crate) struct SearchPageIndex {
    full_text: String,
    span_positions: Vec<(usize, usize, usize)>,
    span_boxes: Vec<Rect>,
}

impl SearchPageIndex {
    /// The approximate heap this index holds, for its cache's byte budget.
    pub(crate) fn heap_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.full_text.capacity()
            + self.span_positions.capacity() * std::mem::size_of::<(usize, usize, usize)>()
            + self.span_boxes.capacity() * std::mem::size_of::<Rect>()
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans_x(r: &Rect) -> (f32, f32) {
        (r.x, r.x + r.width)
    }

    fn assert_spans_x(r: &Rect, left: f32, right: f32) {
        let (l, rt) = spans_x(r);
        assert!(
            (l - left).abs() < 0.001 && (rt - right).abs() < 0.001,
            "expected {left}..{right}, got {l}..{rt}"
        );
    }

    /// A run's glyph origins five points apart from `x`.
    fn origins(x: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| x + 5.0 * i as f32).collect()
    }

}

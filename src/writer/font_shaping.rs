//! Text shaping via harfrust (the HarfBuzz project's own Rust port, MIT-licensed).
//!
//! `EmbeddedFont::encode_string` produces a naive char→glyph hex string
//! that works correctly for ASCII and most Latin Extended content but
//! falls down on:
//!
//! - **Ligatures** — e.g. `fi` should fuse to a single glyph in fonts
//!   that have one (DejaVu Sans Bold has `f_i`, Latin Modern has many).
//! - **Kerning** — `Av`, `To` etc. need glyph-pair x-advance adjustment.
//! - **Complex scripts** — Arabic glyph shaping is contextual; Devanagari
//!   reorders glyphs around base consonants; Indic clusters need rules
//!   from the font's GSUB/GPOS tables. None of this works without a
//!   shaping engine.
//!
//! This module wraps harfrust's shaper to produce a `ShapedRun` of
//! positioned glyphs that the v0.3.35 inline-formatting layer (Phase
//! LAYOUT) consumes when computing line widths and emitting Tj
//! operators with correct widths.
//!
//! Feature-gated on `system-fonts` (same as `font_discovery`) — the two
//! always travel together: discover a font with fontdb, shape with
//! harfrust against the same face bytes.

use std::sync::Arc;

use harfrust::Font;

/// Direction of the text run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left-to-right (Latin, Cyrillic, CJK, …).
    Ltr,
    /// Right-to-left (Arabic, Hebrew).
    Rtl,
    /// Top-to-bottom — vertical scripts. Out of scope for v0.3.35
    /// (HTML→PDF doesn't ship CSS `writing-mode` until v0.3.36); we
    /// accept the variant so the API doesn't break when we add it.
    Ttb,
}

impl From<Direction> for harfrust::Direction {
    fn from(d: Direction) -> Self {
        match d {
            Direction::Ltr => harfrust::Direction::LeftToRight,
            Direction::Rtl => harfrust::Direction::RightToLeft,
            Direction::Ttb => harfrust::Direction::TopToBottom,
        }
    }
}

/// The shaping font for `data` at `index`, for an sfnt only: a TrueType or
/// OpenType font or a collection of them, the formats the shaper took before
/// it read more. A bare CFF program is declined, so the renderer draws it
/// with a substitute font and its warning, and the writer, which embeds sfnt
/// fonts only, gives no run, rather than a shaper that could not draw it.
pub(crate) fn sfnt_font(data: &Arc<Vec<u8>>, index: u32) -> Option<Font> {
    let signature = data.get(..4)?;
    if !matches!(signature, [0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf") {
        return None;
    }
    let bytes: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::clone(data) as _;
    Font::new(bytes, index)
}

#[cfg(test)]
mod tests {

    /// A bare CFF font set holding one font: the `CFF ` table of an OpenType
    /// CFF font, cut out of the font by its table directory (ISO/IEC 14496-22
    /// §4.5: numTables at offset 4, 16-byte records from offset 12).
    fn bare_cff() -> Vec<u8> {
        let otf: &[u8] = include_bytes!("../../tests/fixtures/fonts/StandardSymbolsPS.otf");
        assert_eq!(&otf[..4], b"OTTO", "an OpenType font with CFF outlines");
        let be32 = |at: usize| u32::from_be_bytes(otf[at..at + 4].try_into().unwrap()) as usize;
        let tables = u16::from_be_bytes([otf[4], otf[5]]) as usize;
        let record = (0..tables)
            .map(|i| 12 + 16 * i)
            .find(|&at| &otf[at..at + 4] == b"CFF ")
            .expect("the font has a CFF table");
        let (offset, length) = (be32(record + 8), be32(record + 12));
        otf[offset..offset + length].to_vec()
    }

    const DEJAVU: &[u8] = include_bytes!("../../tests/fixtures/fonts/DejaVuSans.ttf");

}

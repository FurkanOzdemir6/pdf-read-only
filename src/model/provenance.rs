//! Provenance of a decoded character's Unicode value.
//!
//! [`MappingProvenance`] records *which tier of the ISO 32000-1 §9.10.2
//! character-to-Unicode cascade produced a character's Unicode value* — or that
//! none did and the value was chosen by fallback. It is a **fact** about how the
//! value was derived, not a **judgment** about whether the text is "correct" or
//! "corrupt".
//!
//! The library deliberately exposes this fact rather than shipping the
//! judgments callers build from it. From provenance a caller composes their own
//! policy — route a page to OCR, flag low-confidence runs, detect a "text layer
//! that can't be read", or keep the raw glyph-index echo for an intentional
//! payload — without the library having to add a flag per use case. See §9.10.2:
//! when every method fails, "there is no way to determine what the character
//! code represents … a conforming reader may choose a character code of their
//! choosing" — that case is [`MappingProvenance::Fallback`].
//!
//! Variants are ordered most-authoritative to least. [`MappingProvenance::rank`]
//! exposes that order so a multi-character span can be summarised by its
//! *weakest* character (the honest signal for "does this run contain anything
//! fabricated?").

/// Which §9.10.2 tier produced a character's Unicode value.
///
/// Serializes as the same stable lowercase labels [`Self::as_str`] returns, so
/// every serde-based binding (WASM/JSON) and every explicit accessor agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[non_exhaustive]
pub enum MappingProvenance {
    /// An `/ActualText` replacement on a structure element or marked-content
    /// sequence (§14.9.4). An explicit, authoritative override of the shown
    /// characters.
    #[serde(rename = "actual_text")]
    ActualText,
    /// The font's `/ToUnicode` CMap (§9.10.3) — the authoritative per-font map.
    #[serde(rename = "to_unicode")]
    ToUnicode,
    /// The font `/Encoding` → glyph name → Adobe Glyph List path (§9.10.2, the
    /// simple-font branch).
    #[serde(rename = "encoding")]
    EncodingName,
    /// A predefined CID→Unicode CMap for a known character collection (§9.10.2,
    /// e.g. `Adobe-Japan1-UCS2`).
    #[serde(rename = "predefined_cmap")]
    PredefinedCMap,
    /// Inversion of the embedded font program's own `cmap` table — the
    /// recoverable byte-as-GID / Identity subset shape.
    #[serde(rename = "embedded_cmap")]
    EmbeddedCmap,
    /// No mapping tier produced a value; the character was chosen by fallback
    /// (a CID-as-Unicode echo, or `U+FFFD`). Per §9.10.2 the character code's
    /// meaning is undetermined, so any Unicode here is **fabricated by the
    /// extractor, not read from the file**.
    #[serde(rename = "fallback")]
    Fallback,
}

impl MappingProvenance {

}

#[cfg(test)]
mod tests {

}

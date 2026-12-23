//! Comprehensive auto-extraction — public vocabulary.
//!
//! The configured-once [`AutoExtractor`] returns *all* recoverable text
//! from a PDF — native text **and** text embedded in images,
//! image-tables and figures — decided per-page/per-region, with a
//! machine-readable [`ReasonCode`] for every degraded result.
//!
//! This module is the **dependency root** and is *pure PDF inspection*:
//! it carries **no `#[cfg(feature = "ocr")]`** gate and is fully
//! testable on the no-`ocr` build (00-common-foundation §5/§9). The
//! classification signal model (T2/T3) and the [`AutoExtractor`]
//! pipeline (T4–T8) build on these types.
//!
//! Design contracts (api-design.md §3, README "Locked decisions"):
//! - **Strictly additive** — existing `extract_text`/`extract_spans`/…
//!   are byte-identical; this is a *new* surface.
//! - **Single mode knob** [`ExtractMode`] (Tika/unstructured pattern),
//!   not boolean soup.
//! - **Typed reason per region** — never a bare empty string; degraded
//!   results always say *why* (the #1 cross-tool user pain).
//! - **Graceful, never fail-loud** — OCR unavailable → warn + native
//!   fallback + [`ReasonCode::OcrRequestedButUnavailable`] (best-effort
//!   extraction degrades gracefully; only security ops fail-closed).
//! - All public types are `#[non_exhaustive]` + `serde` (the JSON
//!   C-ABI boundary, matching the shipped split-by-bookmarks idiom) so
//!   later tiers (T2/T3) are additive and non-breaking.

use serde::{Deserialize, Serialize};

/// How [`AutoExtractor`](crate::extractors::auto) decides text-vs-OCR.
///
/// One knob collapses off/auto/force (Tika `OCR_STRATEGY` /
/// unstructured `strategy` — the cleanest mode model; the multi-boolean
/// designs are the ones that caused upstream bugs). `#[non_exhaustive]`
/// → a future tier is a non-breaking addition (T2/T3 are deliberately
/// *not* present — `tier-model-strategy.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtractMode {
    /// Native text layer only — never OCR (≈ today's `extract_text`).
    TextOnly,
    /// Per-region heuristic: text-layer vs OCR vs image-table recovery.
    /// The default (README locked decision 2).
    #[default]
    Auto,
    /// OCR everything, ignore any native text layer (the "suspect text
    /// layer" forced-OCR escape hatch).
    ForceOcr,
}


/// Options for [`AutoExtractor`](crate::extractors::auto).
///
/// Plain struct + `Default` + `#[non_exhaustive]` (house style:
/// `RedactionOptions`/`SplitByBookmarksOptions`); construct with
/// struct-update (`..Default::default()`), a preset
/// ([`fast`](Self::fast)/[`balanced`](Self::balanced)/
/// [`high_fidelity`](Self::high_fidelity)), or the
/// [`builder`](Self::builder) (mirrors the in-repo `OcrConfigBuilder`).
/// `serde` is the JSON config wire at the C-ABI.
// `deny_unknown_fields`: a misspelt key in the JSON config is an error, not
// a setting silently left at its default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub struct AutoExtractOptions {
    /// Text-vs-OCR mode. Default [`ExtractMode::Auto`].
    pub mode: ExtractMode,
    /// Reconstruct image-tables into a structured [`TableData`] via the
    /// existing spatial detector over OCR spans (default `true`).
    pub reconstruct_image_tables: bool,
    /// Emit positioned `Figure`/`Table` placeholders in the text flow
    /// so reading order is never silently corrupted (default `true`).
    pub emit_placeholders: bool,
    /// OCR language hints (engine dict selection). Empty = auto/default.
    pub ocr_languages: Vec<String>,
    /// Auto-decision confidence threshold (`None` = preset/calibrated).
    pub min_text_confidence: Option<f32>,
    /// Image-table reconstruction confidence threshold (`None` =
    /// preset/calibrated).
    pub table_confidence: Option<f32>,
    /// Force OCR on these **0-based** page indices regardless of `mode`
    /// (additive on `Auto`; does not change [`ExtractMode`]). Empty =
    /// honour `mode` for every page.
    pub force_ocr_pages: Vec<usize>,
}

impl Default for AutoExtractOptions {
    fn default() -> Self {
        // `balanced()` is the documented default (README locked dec. 2;
        // api-design.md §3).
        Self::balanced()
    }
}

impl AutoExtractOptions {

    /// The default — `Auto` per-region routing with image-table
    /// reconstruction (calibrated thresholds).
    #[must_use]
    pub fn balanced() -> Self {
        Self {
            mode: ExtractMode::Auto,
            reconstruct_image_tables: true,
            emit_placeholders: true,
            ocr_languages: Vec::new(),
            min_text_confidence: None,
            table_confidence: None,
            force_ocr_pages: Vec::new(),
        }
    }

}

/// Per-page classification outcome (T0/T0.5 — pure inspection).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PageKind {
    /// Usable native text dominates — extract the text layer.
    TextLayer,
    /// Image-dominated, no/garbled text — OCR the page.
    Scanned,
    /// Native text **and** image regions containing text — hybrid
    /// (native + region OCR).
    ImageText,
    /// Heterogeneous within the page (text + image-table/figure).
    Mixed,
    /// Blank/near-empty — neither extract nor OCR; not an error.
    Empty,
}

/// Machine-readable *why* for a region/page result — **the #1
/// cross-tool user-pain fix**. A non-degraded result is
/// [`Ok`](ReasonCode::Ok); any degraded one **must** name the cause.
/// `#[non_exhaustive]`, frozen `snake_case` wire tokens (append-only —
/// never renumber/rename, the `PadesLevel` lesson).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReasonCode {
    /// Extracted cleanly.
    Ok,
    /// Native text present and high-confidence.
    NativeTextHighConfidence,
    /// No text layer on the page at all.
    NoTextLayerPresent,
    /// Text layer present but below the usable-quality threshold.
    TextLayerBelowThreshold,
    /// Glyphs without usable ToUnicode/`(cid:NN)`/garbled mapping.
    GlyphMappingMissing,
    /// Encrypted and not authorised to extract.
    EncryptedNoExtractPermission,
    /// An image-table was reconstructed into [`TableData`].
    ImageTableReconstructed,
    /// A table region was detected but structure could not be
    /// recovered (graceful — heuristic fallback used, not fail-loud).
    ImageTableNoStructure,
    /// A chart/figure was detected; its internal data is **not**
    /// transcribed (honest scope boundary — placeholder emitted).
    ChartNotTranscribed,
    /// OCR was needed but unavailable (feature off / models absent /
    /// `mode = TextOnly`) → fell back to native text + warned.
    OcrRequestedButUnavailable,
    /// OCR ran but confidence was low → native used/merged.
    OcrLowConfidenceFallback,
    /// Region/page yielded no recoverable content.
    Empty,
    /// OCR produced the text, but its character-weighted confidence is
    /// below 0.70: the text is likely wrong in places and worth review.
    OcrLowConfidence,
}

// ───────────────────────── classifier (T2/T2.5/T3) ─────────────────────────
//
// Pure inspection of pdf_oxide *internals* — never the flattened output
// string (00-common-foundation §9). Lowest-level decision logic takes
// **injected primitives** so it is unit-testable without a
// `PdfDocument` (00-common-foundation §8 — the `sanitize_catalog`
// injected-resolver precedent). `PdfDocument::classify_page` /
// `classify_document` (in `document.rs`) gather the internal signals and
// delegate here. No `#[cfg(feature = "ocr")]`.

/// Dominant raster codec on a page — a strong scan-vs-pictorial prior.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ImageCodecClass {
    /// No raster images.
    None,
    /// CCITT Group 3/4 fax — 1-bit, almost always a scan.
    Ccitt,
    /// JBIG2 — 1-bit, almost always a scan.
    Jbig2,
    /// DCT/JPEG — photo or colour scan.
    Dct,
    /// Flate/other raster.
    Other,
}

/// Document-level scanner-vs-authoring prior (case P). Weak, never
/// decisive — only a tie-break nudge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProducerPrior {
    /// Producer/Creator looks like scanner/OCR software.
    Scanner,
    /// Producer/Creator looks like authoring software.
    Authoring,
    /// Unknown / no Info.
    Unknown,
}

/// Per-page signals gathered from pdf_oxide internals (T2). All ratios
/// are `0.0..=1.0`. Serde so it can ride the explainable result.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub struct PageSignals {
    /// Non-artifact glyph count from the native text layer.
    pub text_glyph_count: usize,
    /// Σ text-box area ∩ page ÷ page area.
    pub text_area_ratio: f32,
    /// Σ CTM-transformed image-box area ∩ page ÷ page area (clamped;
    /// summed not max'd → multi-strip scans, case J, are caught).
    pub image_area_ratio: f32,
    /// Dominant raster codec.
    pub codec: ImageCodecClass,
    /// Tr-mode-3 (invisible) glyphs ÷ all glyphs — the OCR-sidecar /
    /// painted-over signal (cases C/C2).
    pub invisible_text_ratio: f32,
    /// (U+FFFD + control + replacement) ÷ chars — `(cid:NN)`/garbled.
    pub garbled_ratio: f32,
    /// Short-fragmented-"word" ratio (broken CMaps split every glyph).
    pub fragmented_word_ratio: f32,
    /// Consecutive/duplicated-token run ratio — 2-column born-digital
    /// scramble (the T0.5 addition, research §3a).
    pub consecutive_repeat_ratio: f32,
    /// Path-ish ops ÷ all content ops — outlined/vectorised text
    /// (case F).
    pub vector_path_density: f32,
    /// How many painted paths the page carries.
    ///
    /// The density beside it is `paths / (paths + glyphs + images)`, which
    /// saturates at 1.0 as soon as the page has no glyphs and no images —
    /// four paths and four thousand are indistinguishable by that ratio
    /// alone. Outlined text is the case the ratio exists to catch, and it is
    /// a case with *many* paths, so the count is what separates it from a
    /// diagram, a logo, or a pattern swatch.
    pub vector_path_count: usize,
    /// `MarkInfo.marked && !suspects` — high-precision digital prior.
    pub has_reliable_structure: bool,
    /// Scanner-vs-authoring producer prior (weak).
    pub producer_prior: ProducerPrior,
    /// No text, no significant image, no paths.
    pub page_is_empty: bool,
}

/// Cheap per-page classification (the `classify_page` preflight — no
/// OCR, no rasterisation): kind + confidence + typed reason + the raw
/// signals (explainable; our differentiator over downstream wrappers).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub struct PageClassification {
    /// 0-based page index.
    pub page: usize,
    /// Decided page kind.
    pub kind: PageKind,
    /// Confidence `0.0..=1.0`.
    pub confidence: f32,
    /// Typed reason for the decision.
    pub reason: ReasonCode,
    /// Raw signals (explainability).
    pub signals: PageSignals,
}

/// Whether `text` is CJK/Hangul-dominant: a majority of its non-whitespace
/// characters fall in the Han, Hiragana, Katakana, or Hangul Unicode
/// blocks. These scripts don't use inter-word spaces, so glyph-adjacency
/// word clustering naturally produces short (often 1-2 character) tokens —
/// a `frag`/`avg_word_len` signal calibrated for space-separated Latin
/// text misreads that as fragmentation. Used to skip the Latin-specific
/// checks in [`text_quality_gate`] for such text; script-agnostic signals
/// (garbled/repeat ratio) still apply normally.
#[must_use]
pub fn is_cjk_dominant_text(text: &str) -> bool {
    let mut total = 0usize;
    let mut cjk = 0usize;
    for c in text.chars() {
        if c.is_whitespace() {
            continue;
        }
        total += 1;
        let cp = c as u32;
        if (0x4E00..=0x9FFF).contains(&cp)   // CJK Unified Ideographs
            || (0x3400..=0x4DBF).contains(&cp) // CJK Extension A
            || (0x3040..=0x309F).contains(&cp) // Hiragana
            || (0x30A0..=0x30FF).contains(&cp) // Katakana
            || (0xAC00..=0xD7A3).contains(&cp)
        // Hangul Syllables
        {
            cjk += 1;
        }
    }
    total > 0 && (cjk as f32 / total as f32) > 0.5
}

/// The share of a page's codes past which its text layer is unusable: the
/// limit the replacement-character check below applies to decoded text.
const UNUSABLE_CODE_SHARE: f32 = 0.20;

/// What a page's codes say about whether its text is what it shows
/// (ISO 32000-1:2008 §9.10.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MappingEvidence {
    /// Every code (or all but a few) mapped through a method §9.10.2 names:
    /// the text is the file's own, whatever its words look like.
    Mapped,
    /// This share of the codes has no Unicode value from any method.
    Unmapped(f32),
    /// Some codes were read as Unicode code points by guess, or nothing is
    /// known about the page's codes: the text alone has to be judged.
    Unknown,
}

/// The share of a page's words, past which a page whose codes all mapped is
/// still judged by its text: a font whose encoding maps its codes to the
/// wrong characters (a producer reusing a standard encoding for another
/// script's glyphs) yields mostly words of punctuation and symbols.
const MARK_WORD_SHARE: f32 = 0.30;

/// The evidence of a page's code counts, beside its `text` (an unmapped code
/// is dropped from the text, so it is added back to the glyphs shown).
pub(crate) fn mapping_evidence(
    mapping: Option<crate::extractors::text::CodeMapping>,
    text: &str,
) -> MappingEvidence {
    // A code with no value is counted once: when the text keeps its U+FFFD
    // (`set_preserve_unmapped_glyphs`) that character is not a shown glyph.
    let shown = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{FFFD}')
        .count();
    let Some(mapping) = mapping else {
        return MappingEvidence::Unknown;
    };
    let total = shown + mapping.unmapped as usize;
    if total == 0 {
        return MappingEvidence::Unknown;
    }
    let unmapped = mapping.unmapped as f32 / total as f32;
    if unmapped > UNUSABLE_CODE_SHARE {
        return MappingEvidence::Unmapped(unmapped);
    }
    if mapping.guessed > 0 || mark_word_share(text) >= MARK_WORD_SHARE {
        return MappingEvidence::Unknown;
    }
    MappingEvidence::Mapped
}

/// The share of `text`'s words with no letter or digit (of any script), a run
/// of one word repeated (dot leaders, rules) counted once.
fn mark_word_share(text: &str) -> f32 {
    let mut total = 0usize;
    let mut marks = 0usize;
    let mut prev: Option<&str> = None;
    for word in text.split_whitespace() {
        if prev == Some(word) {
            continue;
        }
        prev = Some(word);
        total += 1;
        if !word.chars().any(char::is_alphanumeric) {
            marks += 1;
        }
    }
    if total == 0 {
        0.0
    } else {
        marks as f32 / total as f32
    }
}

/// [`text_quality_gate`] with what the page's codes say. Unmapped codes make
/// the layer unusable; codes that all mapped make it usable unless the text
/// itself is replacement, control or private-use characters; and with no
/// evidence the text alone is judged, as [`text_quality_gate`] does.
pub(crate) fn text_quality_gate_with(text: &str, evidence: MappingEvidence) -> Option<ReasonCode> {
    match evidence {
        MappingEvidence::Unmapped(_) => Some(ReasonCode::GlyphMappingMissing),
        MappingEvidence::Unknown => text_quality_gate(text),
        MappingEvidence::Mapped => {
            let total = text.chars().count();
            if total < 16 {
                return None;
            }
            if garbled_share(text) > UNUSABLE_CODE_SHARE {
                return Some(ReasonCode::GlyphMappingMissing);
            }
            // Codes a font's encoding maps to the wrong characters read as
            // punctuation and symbols with almost no letters or digits, in
            // any script. A run of one mark repeated (dot leaders, rules) is
            // one mark here, so a table of contents is not mistaken for it.
            (letter_share_beside_marks(text) < UNUSABLE_CODE_SHARE)
                .then_some(ReasonCode::TextLayerBelowThreshold)
        },
    }
}

/// The share of `text`'s characters other than white space that are letters
/// or digits (of any script), counting a run of one repeated mark once.
fn letter_share_beside_marks(text: &str) -> f32 {
    let mut total = 0usize;
    let mut letters = 0usize;
    let mut prev_mark: Option<char> = None;
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        if c.is_alphanumeric() {
            letters += 1;
            total += 1;
            prev_mark = None;
        } else if prev_mark != Some(c) {
            total += 1;
            prev_mark = Some(c);
        }
    }
    if total == 0 {
        1.0
    } else {
        letters as f32 / total as f32
    }
}

/// The share of `text` that is U+FFFD, a control character other than
/// whitespace, or a private-use character (a notdef or tofu glyph).
fn garbled_share(text: &str) -> f32 {
    let mut total = 0usize;
    let mut bad = 0usize;
    for c in text.chars() {
        total += 1;
        // Half-open ranges: HT, LF, VT, FF, CR and SP are whitespace and are
        // not counted.
        if c == '\u{FFFD}'
            || ('\u{0}'..'\u{9}').contains(&c)
            || ('\u{E}'..'\u{20}').contains(&c)
            || ('\u{E000}'..='\u{F8FF}').contains(&c)
        {
            bad += 1;
        }
    }
    if total == 0 {
        0.0
    } else {
        bad as f32 / total as f32
    }
}

/// T0.5 enriched text-quality gate (research §3a).
/// Pure: operates on the native-extracted text only. Returns the
/// degrading [`ReasonCode`] if the "born-digital" text is unusable, or
/// `None` if it is good.
///
/// Signals (thresholds are conservative defaults; presets/calibration
/// own tuning — we encode the signals, not 16 user knobs):
/// - U+FFFD / replacement / control ratio (`(cid:NN)`/garbled);
/// - **critical** short-fragmented-word ratio — a hard trigger that
///   overrides everything else;
/// - **consecutive-repeat / column-scramble** ratio;
/// - average word length & alphanumeric ratio;
/// - Unicode-block-aware script validity (no ASCII bias — case H).
#[must_use]
pub fn text_quality_gate(text: &str) -> Option<ReasonCode> {
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    if total < 16 {
        // Too little to judge; let the coverage cascade decide.
        return None;
    }
    // Half-open `..` ranges are intentional: HT(0x09) LF(0x0A) VT(0x0B)
    // FF(0x0C) CR(0x0D) and SP(0x20) are legitimate whitespace and are
    // deliberately NOT counted as garbled (the range stops *before*
    // 0x09 and *before* 0x20) — a review finding.
    let bad = chars
        .iter()
        .filter(|&&c| {
            c == '\u{FFFD}'
                || ('\u{0}'..'\u{9}').contains(&c)
                || ('\u{E}'..'\u{20}').contains(&c)
                || ('\u{E000}'..='\u{F8FF}').contains(&c) // private-use (notdef/tofu)
        })
        .count();
    let garbled_ratio = bad as f32 / total as f32;
    if garbled_ratio > 0.20 {
        return Some(ReasonCode::GlyphMappingMissing);
    }

    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() >= 8 {
        let frag =
            words.iter().filter(|w| w.chars().count() <= 2).count() as f32 / words.len() as f32;
        // CJK/Hangul text has no inter-word spaces, so glyph-adjacency
        // clustering naturally produces short tokens — `frag` and
        // `avg_word_len` below are calibrated for space-separated Latin
        // text and would otherwise misread ordinary dense CJK prose as
        // fragmented. The repeat-ratio check (script-agnostic) still
        // applies normally.
        let cjk_dominant = is_cjk_dominant_text(text);
        // Critical hard-trigger (broken CMap splitting every glyph).
        if frag > 0.80 && !cjk_dominant {
            return Some(ReasonCode::GlyphMappingMissing);
        }
        // Consecutive-repeat / 2-column scramble: long runs of the
        // same token, or duplicated adjacent tokens.
        let mut repeats = 0usize;
        for w in words.windows(2) {
            if w[0] == w[1] {
                repeats += 1;
            }
        }
        let repeat_ratio = repeats as f32 / words.len() as f32;
        let avg_word_len =
            words.iter().map(|w| w.chars().count()).sum::<usize>() as f32 / words.len() as f32;
        if repeat_ratio > 0.30 || (frag > 0.55 && avg_word_len < 2.5 && !cjk_dominant) {
            return Some(ReasonCode::TextLayerBelowThreshold);
        }
    }

    // Unicode-block-aware validity: a page dominated by control /
    // replacement / private-use is unusable regardless of script.
    let alnum = chars.iter().filter(|c| c.is_alphanumeric()).count();
    if (alnum as f32 / total as f32) < 0.20 {
        return Some(ReasonCode::TextLayerBelowThreshold);
    }
    None
}

/// T3 decision cascade — pure, from gathered [`PageSignals`] + config.
/// Deterministic ordered guards then a coverage/density verdict (KISS:
/// a rule cascade, not ML). Returns `(kind, confidence, reason)`.
#[must_use]
pub fn classify_from_signals(
    s: &PageSignals,
    cfg: &AutoExtractOptions,
) -> (PageKind, f32, ReasonCode) {
    // Calibrated defaults (research §3/§4); presets/cfg override.
    let min_text_conf = cfg.min_text_confidence.unwrap_or(0.70);
    let scan_cover_min = 0.80_f32;
    let sparse_text_max = 0.10_f32;
    let min_glyphs = 24_usize;

    if s.page_is_empty {
        return (PageKind::Empty, 0.99, ReasonCode::Empty);
    }

    let usable_text = s.text_glyph_count >= min_glyphs
        && s.garbled_ratio <= 0.20
        && s.fragmented_word_ratio <= 0.80;

    // Outlined/vectorised text (case F): paths dominate, ~no text/raster.
    //
    // The path COUNT is load-bearing, not only the density. Text converted to
    // outlines produces one or more paths per glyph, so a page of it carries
    // paths in the hundreds or thousands; `min_glyphs` is already the bar for
    // "enough characters to be text", and outlined text cannot clear that bar
    // with fewer paths than glyphs it stands in for. Without the count a page
    // holding four vector drawings and nothing else scores a density of 1.0 —
    // the ratio saturates when there are no glyphs and no images to divide by
    // — and a diagram, a logo or a pattern swatch is reported as a scan that
    // OCR will recover. It is not a scan, there is no raster in it, and OCR
    // returns nothing from it.
    if !usable_text
        && s.vector_path_density > 0.60
        && s.vector_path_count >= min_glyphs
        && s.image_area_ratio < 0.20
    {
        return (PageKind::Scanned, 0.80, ReasonCode::NoTextLayerPresent);
    }

    // Scan dominates the page.
    if s.image_area_ratio >= scan_cover_min {
        // OCR sidecar already present and usable (cases C/C2) → keep it.
        if usable_text && s.invisible_text_ratio >= 0.50 {
            return (PageKind::TextLayer, 0.85, ReasonCode::NativeTextHighConfidence);
        }
        // Sparse text over a scan (case G) — the headline fix: text
        // *presence* is not enough; coverage must be relative.
        if s.text_area_ratio < sparse_text_max || !usable_text {
            // Clean, visible native glyphs over a scan (a stamp, a Bates
            // number, a slide headline) are content the raster does not
            // hold: the page is mixed, and its native text is merged with
            // the OCR of the raster rather than discarded for it. An
            // invisible layer is an OCR sidecar, not content of its own.
            if s.text_glyph_count > 0 && s.garbled_ratio <= 0.20 && s.invisible_text_ratio < 0.50 {
                return (PageKind::Mixed, 0.80, ReasonCode::TextLayerBelowThreshold);
            }
            let conf = if s.codec == ImageCodecClass::Ccitt || s.codec == ImageCodecClass::Jbig2 {
                0.95
            } else {
                0.85
            };
            // A full-bleed background image with a real, extractable
            // headline is not "no text layer" — the glyphs are there
            // and mapped. `usable_text` requires `min_glyphs` (24), so
            // a short slide title ("Quarterly Results") was reported as
            // having no text layer even though `extract_text` returned
            // it. Any clean native glyphs mean a text layer exists; it
            // is just too sparse to outweigh the scan coverage.
            let reason = if s.text_glyph_count > 0 && s.garbled_ratio <= 0.20 {
                ReasonCode::TextLayerBelowThreshold
            } else {
                ReasonCode::NoTextLayerPresent
            };
            return (PageKind::Scanned, conf, reason);
        }
    }

    // Genuine hybrid: real text AND sub-page image region(s) (cases D/S).
    if usable_text && s.image_area_ratio > 0.05 && s.image_area_ratio < scan_cover_min {
        return (PageKind::ImageText, 0.75, ReasonCode::Ok);
    }

    // Usable native text dominates (case A, good sidecar).
    if usable_text {
        let mut conf = min_text_conf.max(0.80);
        if s.has_reliable_structure {
            conf = (conf + 0.10).min(0.99);
        }
        return (PageKind::TextLayer, conf, ReasonCode::NativeTextHighConfidence);
    }

    // Text present but below the high-confidence bar (< min_glyphs).
    if s.text_glyph_count > 0 {
        // Distinguish "few but CLEAN glyphs" from "garbled glyphs".
        // A short page of well-mapped, image-free text (e.g. a cover
        // line, a stub, a placeholder) is a *text* page — not a scan.
        // Only genuinely garbled glyphs (broken CMap/CID) or text
        // sitting over raster route to OCR. Without this guard a tiny
        // valid text PDF was misclassified `Scanned` and wrongly
        // listed in `pages_needing_ocr` (cross-binding smoke).
        let clean = s.garbled_ratio <= 0.20 && s.fragmented_word_ratio <= 0.80;
        if clean && s.image_area_ratio < 0.05 {
            return (PageKind::TextLayer, 0.60, ReasonCode::NativeTextHighConfidence);
        }
        return (PageKind::Scanned, 0.80, ReasonCode::GlyphMappingMissing);
    }

    // Nothing usable, some raster → OCR; tie-break with producer prior.
    //
    // "Some raster" was the stated premise and was never tested. A page with
    // no text and no image — vector artwork, a chart, a rule-only frame —
    // reached here and was reported as a scan, so a caller was told OCR would
    // recover text from a page holding nothing OCR can read. `Empty` is the
    // honest answer: its contract is "neither extract nor OCR; not an error",
    // which is exactly the instruction such a page warrants. The page need not
    // be visually blank for that to hold — `PageKind` classifies what text
    // extraction should do, not whether the page has ink.
    //
    // The test keys on the CODEC, not the measured area: an image whose
    // placement rectangle cannot be resolved contributes 0 to
    // `image_area_ratio` while still being a raster the page draws, and gating
    // on area alone would report a genuine scan as needing no OCR.
    if s.codec == ImageCodecClass::None && s.image_area_ratio <= 0.0 {
        return (PageKind::Empty, 0.80, ReasonCode::Empty);
    }
    let conf = match s.producer_prior {
        ProducerPrior::Scanner => 0.85,
        _ => 0.70,
    };
    (PageKind::Scanned, conf, ReasonCode::NoTextLayerPresent)
}

// ─────────────────────────── AutoExtractor (T4–T8) ─────────────────────────
//
// The configured-once, reusable object (api-design.md §3 — rejected the
// document-bolted sketch). Construction is cheap & infallible (no I/O,
// never downloads); model provisioning is the separate
// build-time `prefetch_models()`. The native/markdown/html/classify
// surface needs **no** `ocr` feature; OCR enrichment is `#[cfg(feature
// = "ocr")]` and **always** degrades gracefully (warn + native
// fallback + typed reason — never fail-loud; only security ops
// fail-closed — `feedback_extraction_graceful_fallback`).

#[cfg(test)]
mod tests {
    use super::*;

    fn is_hex(s: &str, len: usize) -> bool {
        s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
    }

    /// The JSON config is the options' wire format at every binding; a
    /// misspelt key must be refused, not leave its setting at the default.
    #[test]
    fn test_options_json_with_an_unknown_key_is_refused() {
        assert!(
            serde_json::from_str::<AutoExtractOptions>(r#"{"min_text_confidance": 0.9}"#).is_err()
        );
        let known: AutoExtractOptions =
            serde_json::from_str(r#"{"emit_placeholders": false}"#).expect("a known key parses");
        assert!(!known.emit_placeholders);
        let all = serde_json::to_string(&AutoExtractOptions::default()).expect("serialize");
        assert_eq!(serde_json::from_str::<AutoExtractOptions>(&all).ok(), Some(Default::default()));
    }

    #[test]
    fn extract_mode_default_is_auto() {
        // README locked decision 2.
        assert_eq!(ExtractMode::default(), ExtractMode::Auto);
        assert_eq!(AutoExtractOptions::default().mode, ExtractMode::Auto);
    }

    // ── classifier (pure, injected primitives — no PdfDocument) ──

    fn sig() -> PageSignals {
        PageSignals {
            text_glyph_count: 0,
            text_area_ratio: 0.0,
            image_area_ratio: 0.0,
            codec: ImageCodecClass::None,
            invisible_text_ratio: 0.0,
            garbled_ratio: 0.0,
            fragmented_word_ratio: 0.0,
            consecutive_repeat_ratio: 0.0,
            vector_path_density: 0.0,
            vector_path_count: 0,
            has_reliable_structure: false,
            producer_prior: ProducerPrior::Unknown,
            page_is_empty: false,
        }
    }

    /// A page with no glyphs is classified by its images, paths and
    /// structure alone: its text's render modes, garbling, fragmented and
    /// repeated words change nothing, so a reader that need not gather them
    /// may leave them at zero. Nor is such a page ever a text layer, the one
    /// kind the text-quality gate can override.
    #[test]
    fn test_a_page_without_glyphs_is_classified_alike_whatever_its_text_signals() {
        let mut seed = 0x51a7_e5c0_9d3b_11f7u64;
        let mut next = move |m: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % m
        };
        let unit = |v: u64| v as f32 / 1000.0;
        let opts = AutoExtractOptions::balanced();
        let codecs = [
            ImageCodecClass::None,
            ImageCodecClass::Ccitt,
            ImageCodecClass::Jbig2,
            ImageCodecClass::Dct,
            ImageCodecClass::Other,
        ];
        let priors = [
            ProducerPrior::Scanner,
            ProducerPrior::Authoring,
            ProducerPrior::Unknown,
        ];
        let mut kinds = std::collections::HashSet::new();
        for _ in 0..20_000 {
            let mut s = sig();
            s.image_area_ratio = if next(4) == 0 { 0.0 } else { unit(next(1001)) };
            s.codec = codecs[next(5) as usize];
            s.vector_path_count = [0, 1, 10, 23, 24, 25, 400][next(7) as usize];
            s.vector_path_density = unit(next(1001));
            s.has_reliable_structure = next(2) == 0;
            s.producer_prior = priors[next(3) as usize];
            s.page_is_empty = next(3) == 0;
            // No glyph covers any of the page.
            s.text_area_ratio = 0.0;
            let neutral = s;
            s.invisible_text_ratio = unit(next(1001));
            s.garbled_ratio = unit(next(1001));
            s.fragmented_word_ratio = unit(next(1001));
            s.consecutive_repeat_ratio = unit(next(1001));
            let (kind, _, _) = classify_from_signals(&s, &opts);
            let (neutral_kind, _, _) = classify_from_signals(&neutral, &opts);
            assert_eq!(kind, neutral_kind, "{s:?}");
            assert_ne!(kind, PageKind::TextLayer, "{s:?}");
            kinds.insert(format!("{kind:?}"));
        }
        assert!(kinds.len() >= 2, "kinds reached: {kinds:?}");
    }

    /// Text of `n` letters, in words of five.
    fn words(n: usize) -> String {
        "abcde ".repeat(n / 5)
    }

    #[test]
    fn test_codes_that_map_to_words_of_punctuation_leave_the_text_to_be_judged() {
        // A standard encoding laid over another script's glyphs: every code
        // maps, to marks and symbols.
        let soup = ". *( )+( ,-( ! ! \"# $%& '() y/3 = 9 / : ( / ^ .(:& #$ ! & , / ( ! 1L";
        assert_eq!(mapping_evidence(counts(0, 0), soup), MappingEvidence::Unknown);
        // Dot leaders repeat one word, counted once: a contents page stays mapped.
        let contents = "Contents 1 Introduction . . . . . . . . . . 1 2 Methods . . . . . . . 3";
        assert_eq!(mapping_evidence(counts(0, 0), contents), MappingEvidence::Mapped);
    }

    fn counts(unmapped: u32, guessed: u32) -> Option<crate::extractors::text::CodeMapping> {
        Some(crate::extractors::text::CodeMapping { unmapped, guessed })
    }

    #[test]
    fn test_codes_that_all_mapped_are_mapped_evidence() {
        assert_eq!(mapping_evidence(counts(0, 0), &words(200)), MappingEvidence::Mapped);
        // A few codes without a value among many mapped ones stay mapped.
        assert_eq!(mapping_evidence(counts(3, 0), &words(200)), MappingEvidence::Mapped);
    }

    #[test]
    fn test_unmapped_codes_past_the_limit_make_the_layer_unusable() {
        // 120 codes dropped as unmapped beside 30 shown: 80% have no value.
        assert_eq!(mapping_evidence(counts(120, 0), &words(30)), MappingEvidence::Unmapped(0.8));
        assert_eq!(
            text_quality_gate_with("readable looking text here", MappingEvidence::Unmapped(0.8)),
            Some(ReasonCode::GlyphMappingMissing)
        );
    }

    #[test]
    fn test_a_kept_replacement_character_is_not_counted_as_shown() {
        // 20 mapped letters and 6 unmapped codes kept as U+FFFD: 6 of 26
        // codes have no value, past a fifth, whether or not they are kept.
        let kept = format!("{} {}", "abcde ".repeat(4), "\u{FFFD}".repeat(6));
        let dropped = "abcde ".repeat(4);
        assert_eq!(mapping_evidence(counts(6, 0), &kept), mapping_evidence(counts(6, 0), &dropped));
        assert!(matches!(mapping_evidence(counts(6, 0), &dropped), MappingEvidence::Unmapped(_)));
    }

    #[test]
    fn test_guessed_codes_or_no_counts_leave_the_text_to_be_judged() {
        assert_eq!(mapping_evidence(counts(0, 5), &words(200)), MappingEvidence::Unknown);
        assert_eq!(mapping_evidence(None, &words(200)), MappingEvidence::Unknown);
        assert_eq!(mapping_evidence(counts(0, 0), ""), MappingEvidence::Unknown);
        let frag = "a b c d e f g h i j k l m n o p q r s t";
        assert_eq!(
            text_quality_gate_with(frag, MappingEvidence::Unknown),
            text_quality_gate(frag),
            "with no evidence the text gate decides"
        );
    }

    #[test]
    fn test_mapped_short_tokens_pass_but_mapped_replacement_text_does_not() {
        let short = "a an to be is it of on at by in up so no we he me us do go";
        assert!(text_quality_gate(short).is_some(), "the text gate alone flags it");
        assert_eq!(text_quality_gate_with(short, MappingEvidence::Mapped), None);
        let tofu: String = "\u{E000}".repeat(40);
        assert_eq!(
            text_quality_gate_with(&tofu, MappingEvidence::Mapped),
            Some(ReasonCode::GlyphMappingMissing),
            "codes mapped to private-use characters are still unusable"
        );
    }

    #[test]
    fn test_mapped_punctuation_soup_is_unusable_but_a_dotted_contents_page_is_not() {
        let soup = ",- ./+.( ,/.0, .'.( 1.$.$$#.$.'!.$..& ?@''/ ?/&'3 ?&'@ ,-( ! ! \"# $%&";
        assert_eq!(
            text_quality_gate_with(soup, MappingEvidence::Mapped),
            Some(ReasonCode::TextLayerBelowThreshold)
        );
        let contents = "Contents 1 Introduction . . . . . . . . . . . . . . . . . . . 1 \
                        2 Methods . . . . . . . . . . . . . . . . . . . . . . . 3 \
                        3 Results ...................................... 7";
        assert_eq!(text_quality_gate_with(contents, MappingEvidence::Mapped), None);
        // Letters of any script count as letters.
        let other_script = "Перв. примен. Справ. № Подп. и дата Взам. инв. № Инв. № дубл.";
        assert_eq!(text_quality_gate_with(other_script, MappingEvidence::Mapped), None);
    }

    #[test]
    fn quality_gate_flags_cid_garbage_and_passes_clean() {
        let garbage: String = "\u{FFFD}".repeat(40);
        assert_eq!(text_quality_gate(&garbage), Some(ReasonCode::GlyphMappingMissing));
        assert_eq!(
            text_quality_gate("The quick brown fox jumps over the lazy dog repeatedly."),
            None
        );
    }

    #[test]
    fn quality_gate_catches_column_scramble_and_fragmentation() {
        // Critical fragmentation hard-trigger (every glyph split).
        let frag = "a b c d e f g h i j k l m n o p q r s t";
        assert_eq!(text_quality_gate(frag), Some(ReasonCode::GlyphMappingMissing));
        // Consecutive-repeat / 2-column scramble.
        let scramble = "alpha alpha beta beta gamma gamma delta delta epsilon epsilon zeta zeta";
        assert_eq!(text_quality_gate(scramble), Some(ReasonCode::TextLayerBelowThreshold));
    }

    #[test]
    fn quality_gate_does_not_flag_dense_cjk_prose_as_fragmented() {
        // Real Japanese sentence about cats (no inter-word spaces — this
        // script never has them). Naturally clusters into short 1-3
        // character "words" once split at whatever boundary a caller
        // uses; that must not read as glyph-per-span CMap breakage the
        // way it legitimately would for Latin text.
        let ja = "ネコ 猫 は 狭義 に は 食肉目 ネコ科 ネコ属 に 分類 される \
                  リビア ヤマネコ が 家畜 化 された イエネコ に 対する 通称 である";
        assert_eq!(
            text_quality_gate(ja),
            None,
            "dense CJK prose must not trigger the text-quality gate"
        );
        assert!(is_cjk_dominant_text(ja));
        assert!(!is_cjk_dominant_text("The quick brown fox jumps over the lazy dog."));
    }

    #[test]
    fn cascade_empty_scanned_sparse_over_scan_hybrid_textlayer() {
        // Empty.
        let mut s = sig();
        s.page_is_empty = true;
        assert_eq!(classify_from_signals(&s, &AutoExtractOptions::balanced()).0, PageKind::Empty);

        // Pure scan (CCITT) → high-confidence Scanned.
        let mut s = sig();
        s.image_area_ratio = 0.97;
        s.codec = ImageCodecClass::Ccitt;
        let (k, c, _) = classify_from_signals(&s, &AutoExtractOptions::balanced());
        assert_eq!(k, PageKind::Scanned);
        assert!(c >= 0.95);

        // Sparse text over a scan (case G — the headline fix): a tiny
        // header must NOT classify as TextLayer. Its clean, visible glyphs
        // are kept alongside the OCR of the scan: Mixed.
        let mut s = sig();
        s.image_area_ratio = 0.95;
        s.text_glyph_count = 60; // a Bates/header line
        s.text_area_ratio = 0.02; // but covers ~nothing
        assert_eq!(classify_from_signals(&s, &AutoExtractOptions::balanced()).0, PageKind::Mixed);

        // Hybrid: real text + sub-page image (cases D/S).
        let mut s = sig();
        s.text_glyph_count = 800;
        s.text_area_ratio = 0.5;
        s.image_area_ratio = 0.25;
        assert_eq!(
            classify_from_signals(&s, &AutoExtractOptions::balanced()).0,
            PageKind::ImageText
        );

        // Clean born-digital → TextLayer; structure boosts confidence.
        let mut s = sig();
        s.text_glyph_count = 1200;
        s.text_area_ratio = 0.6;
        s.has_reliable_structure = true;
        let (k, c, r) = classify_from_signals(&s, &AutoExtractOptions::balanced());
        assert_eq!(k, PageKind::TextLayer);
        assert_eq!(r, ReasonCode::NativeTextHighConfidence);
        assert!(c >= 0.90);
    }

    /// A scan with a vector stamp ("PAID") is mixed: the stamp's glyphs are
    /// kept and merged with the OCR of the raster. Mixed was never returned,
    /// so the stamp was dropped for OCR alone. An invisible OCR layer, or
    /// garbled glyphs, do not make a page mixed.
    #[test]
    fn test_a_scan_with_visible_native_glyphs_is_mixed() {
        let mut s = sig();
        s.image_area_ratio = 0.97;
        s.text_glyph_count = 4; // "PAID"
        s.text_area_ratio = 0.01;
        let (kind, _, reason) = classify_from_signals(&s, &AutoExtractOptions::balanced());
        assert_eq!(kind, PageKind::Mixed);
        assert_eq!(reason, ReasonCode::TextLayerBelowThreshold);

        let mut invisible = s;
        invisible.invisible_text_ratio = 1.0;
        assert_eq!(
            classify_from_signals(&invisible, &AutoExtractOptions::balanced()).0,
            PageKind::Scanned
        );
        let mut garbled = s;
        garbled.garbled_ratio = 0.9;
        assert_eq!(
            classify_from_signals(&garbled, &AutoExtractOptions::balanced()).0,
            PageKind::Scanned
        );
    }

    #[test]
    fn cascade_keeps_good_ocr_sidecar_over_scan() {
        // Case C/C2: scan + usable invisible OCR text → keep the text.
        let mut s = sig();
        s.image_area_ratio = 0.96;
        s.text_glyph_count = 1500;
        s.text_area_ratio = 0.55;
        s.invisible_text_ratio = 0.95;
        assert_eq!(
            classify_from_signals(&s, &AutoExtractOptions::balanced()).0,
            PageKind::TextLayer
        );
    }

}

#[cfg(test)]
mod vector_artwork_is_not_a_scan_tests {
    use super::*;

    fn base() -> PageSignals {
        PageSignals {
            text_glyph_count: 0,
            text_area_ratio: 0.0,
            image_area_ratio: 0.0,
            codec: ImageCodecClass::None,
            invisible_text_ratio: 0.0,
            garbled_ratio: 0.0,
            fragmented_word_ratio: 0.0,
            consecutive_repeat_ratio: 0.0,
            vector_path_density: 0.0,
            vector_path_count: 0,
            has_reliable_structure: false,
            producer_prior: ProducerPrior::Unknown,
            page_is_empty: false,
        }
    }

    /// The outlined-text branch keys on path *density*, which is
    /// `paths / (paths + glyphs + images)` and so saturates at 1.0 the moment a
    /// page has no glyphs and no images — four drawings score exactly what four
    /// thousand outlined glyphs would. The count is what separates them.
    #[test]
    fn test_handful_of_paths_is_artwork_not_outlined_text() {
        let mut s = base();
        s.vector_path_density = 1.0;
        s.vector_path_count = 4;
        let (kind, _, _) = classify_from_signals(&s, &AutoExtractOptions::default());
        assert_ne!(
            kind,
            PageKind::Scanned,
            "four vector paths and no raster is artwork; OCR recovers nothing"
        );
    }

    /// The control: outlined text still routes to OCR, so the fix cannot pass
    /// by disabling the branch. Text converted to outlines emits at least one
    /// path per glyph, so its count is high.
    #[test]
    fn outlined_text_is_still_an_ocr_candidate() {
        let mut s = base();
        s.vector_path_density = 1.0;
        s.vector_path_count = 2400;
        let (kind, _, reason) = classify_from_signals(&s, &AutoExtractOptions::default());
        assert_eq!(kind, PageKind::Scanned, "a page of outlined glyphs still needs OCR");
        assert_eq!(reason, ReasonCode::NoTextLayerPresent);
    }

    /// The terminal fallback claimed "some raster" and never tested it.
    #[test]
    fn no_text_and_no_raster_is_not_a_scan() {
        let s = base();
        let (kind, _, _) = classify_from_signals(&s, &AutoExtractOptions::default());
        assert_eq!(
            kind,
            PageKind::Empty,
            "no text and no image: nothing to extract and nothing for OCR to read"
        );
    }

    /// But an image whose placement cannot be measured is still a raster.
    #[test]
    fn test_unmeasurable_image_is_still_a_scan() {
        let mut s = base();
        s.codec = ImageCodecClass::Dct;
        s.image_area_ratio = 0.0;
        let (kind, _, _) = classify_from_signals(&s, &AutoExtractOptions::default());
        assert_eq!(
            kind,
            PageKind::Scanned,
            "gating on measured area alone would report a real scan as needing no OCR"
        );
    }
}

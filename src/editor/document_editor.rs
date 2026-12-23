//! Main document editing interface.
//!
//! Provides the DocumentEditor type for modifying PDF documents.

use crate::object::ObjectRef;
use std::collections::HashMap;
/// Information about a page.
#[derive(Debug, Clone)]
pub struct PageInfo {
    /// Page index (0-based)
    pub index: usize,
    /// Page width in points
    pub width: f32,
    /// Page height in points
    pub height: f32,
    /// Page rotation (0, 90, 180, 270)
    pub rotation: i32,
    /// Object reference for this page
    pub object_ref: ObjectRef,
}

/// The codes a value is written in to be shown in a `/DA` font
/// (§9.4.3: a string's bytes are the current font's character codes).
pub(crate) struct DaFontCodes {
    codes: HashMap<char, u16>,
    /// Two-byte codes: a `Type0` font with an Identity CMap (§9.7.6.2).
    two_byte: bool,
}

impl DaFontCodes {
    pub(crate) fn code(&self, c: char) -> Option<u16> {
        self.codes.get(&c).copied()
    }

    /// `s` as a string operand in the font's codes — a hex string of
    /// two-byte codes, or a literal string of one-byte codes with every
    /// byte outside printable ASCII written as an octal escape (§7.3.4.2) —
    /// or `None` when a character has no code. Line ends are not drawn (a
    /// single-line field shows one line).
    pub(crate) fn operand(&self, s: &str) -> Option<String> {
        let chars = s.chars().filter(|c| !matches!(c, '\r' | '\n'));
        let mut out = String::with_capacity(s.len() * 4 + 2);
        if self.two_byte {
            out.push('<');
            for c in chars {
                out.push_str(&format!("{:04X}", self.code(c)?));
            }
            out.push('>');
        } else {
            out.push('(');
            for c in chars {
                match self.code(c)? {
                    code @ (0x28 | 0x29 | 0x5C) => {
                        out.push('\\');
                        out.push(char::from(code as u8));
                    },
                    code @ 0x20..=0x7E => out.push(char::from(code as u8)),
                    code => out.push_str(&format!("\\{code:03o}")),
                }
            }
            out.push(')');
        }
        Some(out)
    }
}

/// The codes of `font` for the characters of `text`, read back from the
/// font's own code-to-Unicode mapping (§9.10.2), so a code is used only
/// when the font says it shows that character. Without a font in `/DR` the
/// name is taken for a standard font in WinAnsiEncoding (Annex D). The
/// error names the first character the font has no code for.
pub(crate) fn da_font_codes(
    font: Option<&crate::fonts::FontInfo>,
    text: &str,
) -> std::result::Result<DaFontCodes, String> {
    let (codes, needed) = da_font_coverage(font, text)?;
    if let Some(c) = needed.iter().find(|c| !codes.codes.contains_key(c)) {
        return Err(format!("it has no code for {c:?} (U+{:04X})", u32::from(*c)));
    }
    Ok(codes)
}

/// The codes `font` has for the characters of `text` it can show, and the
/// distinct characters `text` needs: [`da_font_codes`] without the refusal of a
/// character it has none for. `Err` when the font's codes cannot be read at all.
fn da_font_coverage(
    font: Option<&crate::fonts::FontInfo>,
    text: &str,
) -> std::result::Result<(DaFontCodes, Vec<char>), String> {
    let needed: Vec<char> = {
        let mut v: Vec<char> = text.chars().filter(|c| !matches!(c, '\r' | '\n')).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let mut codes: HashMap<char, u16> = HashMap::new();
    let two_byte = match font {
        None => {
            for &c in &needed {
                if let Some(b) = crate::fonts::encoding::unicode_to_winansi(u32::from(c)) {
                    codes.insert(c, u16::from(b));
                }
            }
            false
        },
        Some(font) if font.subtype == "Type0" => {
            // §9.7.4.3: Identity-V is written top to bottom; the value is laid
            // out along a horizontal line.
            if font.wmode != 0 {
                return Err("it is a vertical font (Identity-V), and the value is laid out \
                            horizontally"
                    .to_string());
            }
            if !matches!(font.encoding, crate::fonts::Encoding::Identity) {
                return Err(format!(
                    "its CMap is not Identity-H or Identity-V ({:?}), so its codes for the \
                     value are not known",
                    font.encoding
                ));
            }
            // The codes come from the font's ToUnicode CMap read backwards
            // (§9.10.3), one lookup per distinct character, and each is kept
            // only when the font maps it back to that character.
            let Some(cmap) = font.to_unicode.as_ref().and_then(|t| t.get()) else {
                return Err("it has no ToUnicode CMap, so its codes for the value are not known"
                    .to_string());
            };
            for &c in &needed {
                let code = cmap
                    .lowest_code_for(c)
                    .and_then(|code| u16::try_from(code).ok())
                    .filter(|&code| single_char(font.char_to_unicode(u32::from(code))) == Some(c));
                if let Some(code) = code {
                    codes.insert(c, code);
                }
            }
            true
        },
        Some(font) => {
            // A code is usable when the font can lay it out and draw it: a font
            // that declares /Widths gives each glyph it has a width (§9.6.2.1:
            // a code outside /FirstChar../LastChar, or of no width, has none to
            // place), and an embedded program says which glyphs exist (§9.6.6;
            // a subset keeps the widths of glyphs it dropped, §9.6.4).
            let subset = font.base_font.split_once('+').is_some_and(|(tag, _)| {
                tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase())
            });
            //
            // With a readable program the program decides (a zero-width glyph,
            // a combining mark, is still a glyph). Without one the declared
            // width does: get_glyph_width gives /MissingWidth outside
            // FirstChar..LastChar (Table 122), and a standard font the reader
            // supplies keeps its own metrics for the codes /Widths leaves out.
            let declared = subset || font.has_explicit_widths();
            let program = font.embedded_glyph_codes();
            // A subset is never the reader's own copy of a standard font.
            let standard = !subset
                && font.subtype != "Type3"
                && font.embedded_font_data.is_none()
                && crate::fonts::font_dict::standard14_width(&font.base_font, b'A').is_some();
            for code in 0..=255u16 {
                let usable = match &program {
                    Some(present) => present[usize::from(code)],
                    None if declared => {
                        font.get_glyph_width(code) > 0.0
                            || (standard
                                && u8::try_from(code).ok().is_some_and(|b| {
                                    crate::fonts::font_dict::standard14_width(&font.base_font, b)
                                        .is_some_and(|w| w > 0.0)
                                }))
                    },
                    None => true,
                };
                if !usable {
                    continue;
                }
                if let Some(c) = single_char(font.char_to_unicode(u32::from(code))) {
                    if needed.binary_search(&c).is_ok() {
                        codes.entry(c).or_insert(code);
                    }
                }
            }
            false
        },
    };
    Ok((DaFontCodes { codes, two_byte }, needed))
}

/// The one character `s` holds, if it holds exactly one.
fn single_char(s: Option<String>) -> Option<char> {
    let s = s?;
    let mut chars = s.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

// Host-only: these tests read files by path and call the C ABI, which the
// wasm32 build does not have. The wasm32 tier runs the rest of the crate's
// tests, the wasm module's and tests/wasm_bindgen_tests.rs.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    // =========================================================================
    // DocumentInfo: additional coverage
    // =========================================================================

    // =========================================================================
    // SaveOptions: additional coverage
    // =========================================================================

    // =========================================================================
    // EncryptionAlgorithm
    // =========================================================================

    // =========================================================================
    // Permissions
    // =========================================================================

    // =========================================================================
    // EncryptionConfig
    // =========================================================================

    // =========================================================================
    // ModifiedPageProps
    // =========================================================================

    // =========================================================================
    // apply_page_props_to_object (private, tested from within module)
    // =========================================================================

    fn minimal_pdf_bytes() -> Vec<u8> {
        let pdf = b"%PDF-1.4\n\
            1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
            2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
            3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n\
            xref\n\
            0 4\n\
            0000000000 65535 f \n\
            0000000009 00000 n \n\
            0000000058 00000 n \n\
            0000000115 00000 n \n\
            trailer\n<< /Size 4 /Root 1 0 R >>\n\
            startxref\n197\n%%EOF\n";
        pdf.to_vec()
    }

    /// A document whose object 5 is a form XObject, with a correct xref.
    fn pdf_with_a_form_xobject() -> Vec<u8> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
            "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Length 0 >>\nstream\n\nendstream",
        ];
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
        for off in &offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        out
    }

    // =========================================================================
    // generate_erase_overlay
    // =========================================================================

    // =========================================================================
    // generate_flatten_overlay
    // =========================================================================

    // =========================================================================
    // generate_redaction_overlay
    // =========================================================================

    // =========================================================================
    // serialize_operator
    // =========================================================================

    // =========================================================================
    // serialize_object
    // =========================================================================

    // =========================================================================
    // build_image_xobject
    // =========================================================================

    // =========================================================================
    // parse_media_box
    // =========================================================================

    // =========================================================================
    // find_prev_xref_offset
    // =========================================================================

    // =========================================================================
    // allocate_object_id
    // =========================================================================

    // =========================================================================
    // current_page_count and page manipulation
    // =========================================================================

    // =========================================================================
    // is_modified
    // =========================================================================

    // =========================================================================
    // source_path
    // =========================================================================

    // =========================================================================
    // version
    // =========================================================================

    // =========================================================================
    // build_info_object
    // =========================================================================

    // =========================================================================
    // RedactionData
    // =========================================================================

    // =========================================================================
    // AnnotationAppearance
    // =========================================================================

    // =========================================================================
    // ImageInfo
    // =========================================================================

    // =========================================================================
    // ImageModification
    // =========================================================================

    // =========================================================================
    // PageInfo
    // =========================================================================

    #[test]
    fn test_page_info_construction() {
        let info = PageInfo {
            index: 0,
            width: 612.0,
            height: 792.0,
            rotation: 90,
            object_ref: ObjectRef::new(5, 0),
        };
        assert_eq!(info.index, 0);
        assert_eq!(info.width, 612.0);
        assert_eq!(info.rotation, 90);
        assert_eq!(info.object_ref.id, 5);
    }

    // =========================================================================
    // Metadata setters (set_title, set_author, etc.)
    // =========================================================================

    // =========================================================================
    // Erase region API methods
    // =========================================================================

    // =========================================================================
    // Annotation flatten methods
    // =========================================================================

    // =========================================================================
    // Form flatten methods
    // =========================================================================

    // =========================================================================
    // Redaction methods
    // =========================================================================

    // =========================================================================
    // Image modification methods
    // =========================================================================

    // =========================================================================
    // Embedded files
    // =========================================================================

    // =========================================================================
    // set_page_rotation and rotate_page_by
    // =========================================================================

    // =========================================================================
    // EditableDocument trait: page_count, set_info, get_info
    // =========================================================================

    // =========================================================================
    // set_page_content - error path
    // =========================================================================

    // =========================================================================
    // Annotations query methods
    // =========================================================================

    // =========================================================================
    // rewrite_content_stream_with_image_mods
    // =========================================================================

    // =========================================================================
    // Open with non-existent file
    // =========================================================================

    // =========================================================================
    // EditableDocument trait: remove_page, move_page, duplicate_page
    // =========================================================================

    // =========================================================================
    // get_page_info
    // =========================================================================

    // =========================================================================
    // extract_pages error
    // =========================================================================

    // =========================================================================
    // rotate_page_by normalization
    // =========================================================================

    // =========================================================================
    // crop_margins
    // =========================================================================

    // =========================================================================
    // next_free_object_id
    // =========================================================================

    // =========================================================================
    // Operator: MoveTo, LineTo, Tm, TD
    // =========================================================================

    // =========================================================================
    // CLI merge creates blank documents
    // =========================================================================

    /// A PDF of `n` pages, page `i` showing the text `P<i>` with Helvetica.
    fn pages_with_labels_pdf_bytes(n: usize) -> Vec<u8> {
        let mut pdf = b"%PDF-1.4\n".to_vec();
        // Objects: 1 catalog, 2 pages, 3 font, then (page, content) pairs.
        let mut offsets = vec![0usize; 4 + 2 * n];
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
        let mut put = |pdf: &mut Vec<u8>, id: usize, body: String| {
            offsets[id] = pdf.len();
            pdf.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
        };
        put(&mut pdf, 1, "<< /Type /Catalog /Pages 2 0 R >>".to_string());
        put(&mut pdf, 2, format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
        put(
            &mut pdf,
            3,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_string(),
        );
        for i in 0..n {
            let page_id = 4 + 2 * i;
            let content = format!("BT /F1 12 Tf 72 700 Td (P{i}) Tj ET");
            put(
                &mut pdf,
                page_id,
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
                     /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                    page_id + 1
                ),
            );
            put(
                &mut pdf,
                page_id + 1,
                format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            );
        }
        let xref = pdf.len();
        let size = offsets.len();
        pdf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
        for off in &offsets[1..] {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n")
                .as_bytes(),
        );
        pdf
    }

    // =========================================================================
    // Regression: destructive redaction + add_text() interaction on the same
    // page (three related bugs found together — see PR description).
    // =========================================================================

    /// A minimal single-page PDF with two separate text-showing (`Tj`) runs
    /// on one Type1/Helvetica font — unlike `minimal_pdf_bytes()` above,
    /// this page has real extractable text, split into two runs so that
    /// redacting one leaves the other's extraction untouched.
    fn minimal_pdf_with_text_bytes() -> Vec<u8> {
        let content_stream: &[u8] = b"BT\n/F1 12 Tf\n1 0 0 1 100 700 Tm\n(SECRETVALUE) Tj\n\
             1 0 0 1 100 680 Tm\n(public text) Tj\nET\n";
        let mut objs: Vec<Vec<u8>> = Vec::new();
        objs.push(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec());
        objs.push(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_vec());
        objs.push(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
              /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n"
                .to_vec(),
        );
        objs.push(
            [
                format!("4 0 obj\n<< /Length {} >>\nstream\n", content_stream.len()).into_bytes(),
                content_stream.to_vec(),
                b"\nendstream\nendobj\n".to_vec(),
            ]
            .concat(),
        );
        objs.push(
            b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec(),
        );

        let header = b"%PDF-1.4\n".to_vec();
        let mut body = header.clone();
        let mut offsets = vec![0u64];
        let mut pos = header.len() as u64;
        for o in &objs {
            offsets.push(pos);
            body.extend_from_slice(o);
            pos += o.len() as u64;
        }
        let xref_offset = pos;
        let mut xref = format!("xref\n0 {}\n", objs.len() + 1).into_bytes();
        xref.extend_from_slice(b"0000000000 65535 f \n");
        for off in &offsets[1..] {
            xref.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
        }
        let trailer = format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objs.len() + 1,
            xref_offset
        )
        .into_bytes();

        [body, xref, trailer].concat()
    }

    /// A single-page PDF whose *original* `/Contents` is already a
    /// two-element array `[c1 c2]` (ISO 32000-1 §7.7.3.3), with the
    /// page's `/Resources` **and** `/Resources/Font` reached through
    /// *indirect* references (the common shape for a page loaded from a
    /// real document). `c1` holds the secret, `c2` holds unrelated text.
    fn multi_stream_indirect_resources_pdf_bytes() -> Vec<u8> {
        let c1: &[u8] = b"BT\n/F1 12 Tf\n1 0 0 1 100 700 Tm\n(SECRETVALUE) Tj\nET\n";
        let c2: &[u8] = b"BT\n/F1 12 Tf\n1 0 0 1 100 680 Tm\n(public text) Tj\nET\n";
        let mut objs: Vec<Vec<u8>> = Vec::new();
        objs.push(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec());
        objs.push(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_vec());
        // Page: /Contents is an array [4 0 R 5 0 R]; /Resources is an
        // indirect reference to obj 6; obj 6's /Font is an indirect
        // reference to obj 7.
        objs.push(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
              /Contents [4 0 R 5 0 R] /Resources 6 0 R >>\nendobj\n"
                .to_vec(),
        );
        objs.push(
            [
                format!("4 0 obj\n<< /Length {} >>\nstream\n", c1.len()).into_bytes(),
                c1.to_vec(),
                b"\nendstream\nendobj\n".to_vec(),
            ]
            .concat(),
        );
        objs.push(
            [
                format!("5 0 obj\n<< /Length {} >>\nstream\n", c2.len()).into_bytes(),
                c2.to_vec(),
                b"\nendstream\nendobj\n".to_vec(),
            ]
            .concat(),
        );
        objs.push(b"6 0 obj\n<< /Font 7 0 R >>\nendobj\n".to_vec());
        objs.push(b"7 0 obj\n<< /F1 8 0 R >>\nendobj\n".to_vec());
        objs.push(
            b"8 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec(),
        );

        let header = b"%PDF-1.4\n".to_vec();
        let mut body = header.clone();
        let mut offsets = vec![0u64];
        let mut pos = header.len() as u64;
        for o in &objs {
            offsets.push(pos);
            body.extend_from_slice(o);
            pos += o.len() as u64;
        }
        let xref_offset = pos;
        let mut xref = format!("xref\n0 {}\n", objs.len() + 1).into_bytes();
        xref.extend_from_slice(b"0000000000 65535 f \n");
        for off in &offsets[1..] {
            xref.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
        }
        let trailer = format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objs.len() + 1,
            xref_offset
        )
        .into_bytes();

        [body, xref, trailer].concat()
    }

    /// Assert that every reference in the page's `/Contents` array points
    /// to an object that is **physically defined** in the saved bytes —
    /// i.e. no *dangling* reference. This is the property strict validators
    /// (veraPDF / Poppler strict mode) reject and the one the multi-stream
    /// `/Contents` must-fix is about.
    ///
    /// This deliberately works on the raw saved bytes rather than through
    /// `DocumentEditor::load_object`: a missing object is silently
    /// recovered by `load_object` (file-scan fallback, or `Object::Null`
    /// per §7.3.10), which would *mask* a dangling reference. A strict
    /// validator has no such tolerance, so the test must not either.
    fn assert_no_dangling_contents_in_bytes(bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        // Find the page object's /Contents array. Our fixtures have a
        // single /Type /Page; locate its dict and the [...] after
        // /Contents.
        let page_pos = text
            .find("/Type /Page")
            .or_else(|| text.find("/Type/Page"))
            .expect("no /Type /Page object found in saved bytes");
        let contents_pos = text[page_pos..]
            .find("/Contents")
            .map(|p| page_pos + p)
            .expect("page has no /Contents");
        let after = &text[contents_pos + "/Contents".len()..];
        let after = after.trim_start();
        assert!(
            after.starts_with('['),
            "expected an array /Contents in this multi-stream fixture, got: {}",
            &after[..after.len().min(40)]
        );
        let close = after.find(']').expect("unterminated /Contents array");
        let inner = &after[1..close];

        // Parse "N G R" triples out of the array.
        let toks: Vec<&str> = inner.split_whitespace().collect();
        let mut ids: Vec<u32> = Vec::new();
        let mut i = 0;
        while i + 2 < toks.len() + 1 && i + 2 <= toks.len() {
            if toks.get(i + 2) == Some(&"R") {
                if let Ok(id) = toks[i].parse::<u32>() {
                    ids.push(id);
                }
                i += 3;
            } else {
                i += 1;
            }
        }
        assert!(!ids.is_empty(), "no object references parsed from /Contents array");

        for id in ids {
            // A defined object appears as "\n<id> <gen> obj". Accept any
            // generation number.
            let defined =
                text.contains(&format!("\n{id} 0 obj")) || text.starts_with(&format!("{id} 0 obj"));
            assert!(
                defined,
                "dangling /Contents reference to object {id}: it appears in the \
                 array but no `{id} 0 obj` is defined in the saved file — strict \
                 validators reject this"
            );
        }
    }

    /// A single-page PDF where the page has NO own `/Resources` and inherits
    /// it from the `/Pages` node. The inherited `/Resources` carries both a
    /// `/Font` sub-dict (needed by the page's text) and an `/XObject`
    /// sub-dict referencing a Form XObject (`/SecretForm`) whose stream
    /// contains sensitive text. This models the shape behind the
    /// inherited-/Resources leak concern.
    fn inherited_resources_with_xobject_pdf_bytes() -> Vec<u8> {
        let content: &[u8] = b"BT\n/F1 12 Tf\n1 0 0 1 100 700 Tm\n(visible text) Tj\nET\n";
        let secret: &[u8] = b"BT\n/F1 12 Tf\n1 0 0 1 10 10 Tm\n(XOBJECTSECRET) Tj\nET\n";
        let mut objs: Vec<Vec<u8>> = Vec::new();
        objs.push(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec());
        // /Pages node holds the inheritable /Resources (Font + XObject).
        objs.push(
            b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 \
              /Resources << /Font << /F1 5 0 R >> /XObject << /SecretForm 6 0 R >> >> >>\nendobj\n"
                .to_vec(),
        );
        // Page: NO own /Resources — must inherit from /Pages (§7.7.3.4).
        objs.push(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
              /Contents 4 0 R >>\nendobj\n"
                .to_vec(),
        );
        objs.push(
            [
                format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()).into_bytes(),
                content.to_vec(),
                b"\nendstream\nendobj\n".to_vec(),
            ]
            .concat(),
        );
        objs.push(
            b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec(),
        );
        objs.push(
            [
                format!(
                    "6 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length {} >>\nstream\n",
                    secret.len()
                )
                .into_bytes(),
                secret.to_vec(),
                b"\nendstream\nendobj\n".to_vec(),
            ]
            .concat(),
        );

        let header = b"%PDF-1.4\n".to_vec();
        let mut body = header.clone();
        let mut offsets = vec![0u64];
        let mut pos = header.len() as u64;
        for o in &objs {
            offsets.push(pos);
            body.extend_from_slice(o);
            pos += o.len() as u64;
        }
        let xref_offset = pos;
        let mut xref = format!("xref\n0 {}\n", objs.len() + 1).into_bytes();
        xref.extend_from_slice(b"0000000000 65535 f \n");
        for off in &offsets[1..] {
            xref.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
        }
        let trailer = format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objs.len() + 1,
            xref_offset
        )
        .into_bytes();

        [body, xref, trailer].concat()
    }

    /// One page under a Redact annotation `redact`; object 6 is a 10 × 20
    /// form XObject.
    fn redact_annotation_pdf_bytes(redact: &str) -> Vec<u8> {
        redact_annotation_pdf_bytes_with_resources(redact, "<< >>")
    }

    /// As [`redact_annotation_pdf_bytes`], the page's resources `resources`.
    fn redact_annotation_pdf_bytes_with_resources(redact: &str, resources: &str) -> Vec<u8> {
        redact_annotation_pdf_bytes_full(redact, resources, "", "")
    }

    /// As [`redact_annotation_pdf_bytes_with_resources`] (no page
    /// /Resources when `resources` is empty), with `pages_extra` in the
    /// page-tree root and `form_extra` in object 6.
    fn redact_annotation_pdf_bytes_full(
        redact: &str,
        resources: &str,
        pages_extra: &str,
        form_extra: &str,
    ) -> Vec<u8> {
        let resources = if resources.is_empty() {
            String::new()
        } else {
            format!("/Resources {resources}")
        };
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            format!("<< /Type /Pages /Kids [3 0 R] /Count 1 {pages_extra} >>"),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R \
                 {resources} /Annots [5 0 R] >>"
            ),
            "<< /Length 0 >>\nstream\n\nendstream".to_string(),
            redact.to_string(),
            format!(
                "<< /Type /XObject /Subtype /Form /BBox [0 0 10 20] {form_extra} /Length 0 >>\n\
                 stream\n\nendstream"
            ),
        ];
        let mut pdf = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = pdf.len();
        let n = objects.len() + 1;
        pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
        for off in &offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        pdf
    }

}

#[cfg(test)]
mod button_state_tests {

}

#[cfg(test)]
mod annotation_redaction_tests {

    /// Build a file from numbered object bodies, `objects[k]` being object
    /// `k + 1`.
    fn file(objects: &[String]) -> Vec<u8> {
        let mut pdf = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = pdf.len();
        let n = objects.len() + 1;
        pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
        for off in &offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        pdf
    }

}

#[cfg(test)]
mod structure_redaction_tests {

}

#[cfg(test)]
mod replaced_content_untag_tests {

}

#[cfg(test)]
mod need_appearances_flush_tests {

}

#[cfg(test)]
mod effective_page_resources_tests {

}

#[cfg(test)]
mod certification_scope_tests {

}

#[cfg(test)]
mod widget_removal_tests {

}

#[cfg(test)]
mod da_font_codes_tests {
    use super::*;

    /// Without a `/DR` font the name is a standard font in WinAnsiEncoding:
    /// a character it lacks is named, never replaced.
    #[test]
    fn test_character_without_a_code_is_named() {
        let codes = da_font_codes(None, "Caf\u{E9}").expect("WinAnsi has these");
        assert_eq!(codes.operand("Caf\u{E9}").as_deref(), Some("(Caf\\351)"));
        let err = match da_font_codes(None, "a\u{3B1}") {
            Ok(_) => panic!("alpha has no WinAnsi code"),
            Err(e) => e,
        };
        assert!(err.contains("U+03B1"), "{err}");
    }

    /// One-byte codes escape the string delimiters; two-byte codes are hex.
    #[test]
    fn test_operands_are_written_in_the_font_codes() {
        let one = DaFontCodes {
            codes: HashMap::from([('(', 0x28), (')', 0x29), ('\\', 0x5C), ('x', 0x78)]),
            two_byte: false,
        };
        assert_eq!(one.operand("(x)\\").as_deref(), Some("(\\(x\\)\\\\)"));
        assert_eq!(one.operand("x\ny").as_deref(), None, "no code for y");
        let two = DaFontCodes {
            codes: HashMap::from([('A', 1), ('B', 2)]),
            two_byte: true,
        };
        assert_eq!(two.operand("AB").as_deref(), Some("<00010002>"));
    }
}

#[cfg(test)]
mod incremental_trailer_tests {

}

#[cfg(test)]
mod annots_without_tests {

}

#[cfg(test)]
mod rewrite_fidelity_tests {

    /// A file from `(number, generation, body)` objects; object 1 is the catalog.
    fn pdf_from(objects: &[(u32, u16, &str)]) -> Vec<u8> {
        let mut pdf = b"%PDF-1.7\n".to_vec();
        let max = objects.iter().map(|o| o.0).max().unwrap_or(0) as usize;
        let mut offsets: Vec<Option<(usize, u16)>> = vec![None; max + 1];
        for (id, gen, body) in objects {
            offsets[*id as usize] = Some((pdf.len(), *gen));
            pdf.extend_from_slice(format!("{id} {gen} obj\n{body}\nendobj\n").as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max + 1).as_bytes());
        for entry in &offsets[1..] {
            match entry {
                Some((off, gen)) => {
                    pdf.extend_from_slice(format!("{off:010} {gen:05} n \n").as_bytes())
                },
                None => pdf.extend_from_slice(b"0000000000 65535 f \n"),
            }
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", max + 1)
                .as_bytes(),
        );
        pdf
    }

    fn nested_tree() -> Vec<u8> {
        pdf_from(&[
            (1, 0, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, 0, "<< /Type /Pages /Kids [3 0 R] /Count 2 >>"),
            (3, 0, "<< /Type /Pages /Parent 2 0 R /Kids [4 0 R 5 0 R] /Count 2 /Rotate 90 >>"),
            (4, 0, "<< /Type /Page /Parent 3 0 R /MediaBox [0 0 10 10] >>"),
            (5, 0, "<< /Type /Page /Parent 3 0 R /MediaBox [0 0 10 10] >>"),
        ])
    }

    fn tagged_destination() -> Vec<u8> {
        pdf_from(&[
            (1, 0, "<< /Type /Catalog /Pages 2 0 R /MarkInfo << /Marked true >> >>"),
            (2, 0, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (3, 0, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /StructParents 0 >>"),
        ])
    }

}

#[cfg(test)]
mod inline_annotation_redaction_tests {

}

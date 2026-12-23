//! AcroForm field extraction.
//!
//! Extracts form fields from PDF documents that use AcroForms (Interactive Forms).
//! See ISO 32000-1:2008, Section 12.7 - Interactive Forms.

use crate::object::Object;

/// The cells of a text field with flags `flags` and `/MaxLen` `max_len`
/// (Table 228), see [`FormField::comb_cells`].
pub(crate) fn comb_cells(flags: u32, max_len: Option<u32>) -> Option<u32> {
    use field_flags::{COMB, MULTILINE, PASSWORD};
    const FILE_SELECT: u32 = 1 << 20;
    if flags & COMB == 0 || flags & (MULTILINE | PASSWORD | FILE_SELECT) != 0 {
        return None;
    }
    max_len.filter(|&n| n > 0)
}

/// Border style from /BS dictionary (PDF Table 166).
#[derive(Debug, Clone, PartialEq)]
pub struct BorderStyle {
    /// Border width in points
    pub width: f32,
    /// Border style type
    pub style: BorderStyleType,
    /// Dash pattern for dashed borders, in points (Table 166 `/D`, default
    /// `[3]` for a dashed style)
    pub dash_array: Option<Vec<f32>>,
}

impl Default for BorderStyle {
    fn default() -> Self {
        Self {
            width: 1.0,
            style: BorderStyleType::Solid,
            dash_array: None,
        }
    }
}

/// Border style type from /S key in /BS dictionary.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum BorderStyleType {
    /// Solid border
    #[default]
    Solid,
    /// Dashed border
    Dashed,
    /// Beveled border (3D effect, raised)
    Beveled,
    /// Inset border (3D effect, recessed)
    Inset,
    /// Underline only
    Underline,
}

impl BorderStyleType {
    /// Parse from PDF name.
    pub fn from_pdf_name(name: &str) -> Self {
        match name {
            "S" => BorderStyleType::Solid,
            "D" => BorderStyleType::Dashed,
            "B" => BorderStyleType::Beveled,
            "I" => BorderStyleType::Inset,
            "U" => BorderStyleType::Underline,
            _ => BorderStyleType::Solid,
        }
    }

}

/// Field flag constants from PDF Table 221.
pub mod field_flags {

    // Text field flags (PDF Table 228)
    /// Text field allows multiple lines (bit 13)
    pub const MULTILINE: u32 = 1 << 12;
    /// Text field is a password field (bit 14)
    pub const PASSWORD: u32 = 1 << 13;
    /// Text field allows comb formatting (bit 25)
    pub const COMB: u32 = 1 << 24;

    // Button field flags (PDF Table 226)
    /// Button is a push button (bit 17)
    pub const PUSH_BUTTON: u32 = 1 << 16;

    // Choice field flags (PDF Table 230)
    /// Choice is a combo box (bit 18)
    pub const COMBO: u32 = 1 << 17;
}

/// AcroForm extractor.
pub struct FormExtractor;


impl FormExtractor {

    /// Parse border style from /BS dictionary.
    pub(crate) fn parse_border_style(obj: &Object) -> Option<BorderStyle> {
        let dict = obj.as_dict()?;

        let width = dict
            .get("W")
            .and_then(|o| match o {
                Object::Integer(i) => Some(*i as f32),
                Object::Real(f) => Some(*f as f32),
                _ => None,
            })
            .unwrap_or(1.0);

        let style = dict
            .get("S")
            .and_then(|o| o.as_name())
            .map(BorderStyleType::from_pdf_name)
            .unwrap_or(BorderStyleType::Solid);

        // Table 166: dash lengths are numbers, and /D defaults to [3] for a
        // dashed border.
        let dash_array = dict
            .get("D")
            .and_then(|o| o.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| match item {
                        Object::Integer(i) => Some(*i as f32),
                        Object::Real(f) => Some(*f as f32),
                        _ => None,
                    })
                    .collect()
            })
            .or_else(|| (style == BorderStyleType::Dashed).then(|| vec![3.0]));

        Some(BorderStyle {
            width,
            style,
            dash_array,
        })
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    // === FormField construction tests ===

    // === FieldType tests ===

    // === FieldValue tests ===

    // === parse_field_value edge cases ===

    // === BorderStyle tests ===

    #[test]
    fn test_border_style_default() {
        let bs = BorderStyle::default();
        assert_eq!(bs.width, 1.0);
        assert_eq!(bs.style, BorderStyleType::Solid);
        assert!(bs.dash_array.is_none());
    }

    #[test]
    fn test_border_style_custom() {
        let bs = BorderStyle {
            width: 2.5,
            style: BorderStyleType::Dashed,
            dash_array: Some(vec![3.0, 2.0]),
        };
        assert_eq!(bs.width, 2.5);
        assert_eq!(bs.style, BorderStyleType::Dashed);
        assert_eq!(bs.dash_array.as_ref().unwrap(), &vec![3.0, 2.0]);
    }

    #[test]
    fn test_border_style_type_from_pdf_name_all_variants() {
        assert_eq!(BorderStyleType::from_pdf_name("S"), BorderStyleType::Solid);
        assert_eq!(BorderStyleType::from_pdf_name("D"), BorderStyleType::Dashed);
        assert_eq!(BorderStyleType::from_pdf_name("B"), BorderStyleType::Beveled);
        assert_eq!(BorderStyleType::from_pdf_name("I"), BorderStyleType::Inset);
        assert_eq!(BorderStyleType::from_pdf_name("U"), BorderStyleType::Underline);
    }

    #[test]
    fn test_border_style_type_from_pdf_name_unknown() {
        // Unknown names should default to Solid
        assert_eq!(BorderStyleType::from_pdf_name("X"), BorderStyleType::Solid);
        assert_eq!(BorderStyleType::from_pdf_name(""), BorderStyleType::Solid);
    }

    #[test]
    fn test_border_style_type_default() {
        let bst: BorderStyleType = Default::default();
        assert_eq!(bst, BorderStyleType::Solid);
    }

    // === AppearanceCharacteristics tests ===

    // === parse_border_style tests ===

    #[test]
    fn test_parse_border_style_full() {
        use std::collections::HashMap;
        let mut dict = HashMap::new();
        dict.insert("W".to_string(), Object::Real(2.0));
        dict.insert("S".to_string(), Object::Name("D".to_string()));
        dict.insert("D".to_string(), Object::Array(vec![Object::Integer(3), Object::Integer(1)]));
        let obj = Object::Dictionary(dict);
        let bs = FormExtractor::parse_border_style(&obj).unwrap();
        assert_eq!(bs.width, 2.0);
        assert_eq!(bs.style, BorderStyleType::Dashed);
        assert_eq!(bs.dash_array.unwrap(), vec![3.0, 1.0]);
    }

    #[test]
    fn test_parse_border_style_integer_width() {
        use std::collections::HashMap;
        let mut dict = HashMap::new();
        dict.insert("W".to_string(), Object::Integer(3));
        let obj = Object::Dictionary(dict);
        let bs = FormExtractor::parse_border_style(&obj).unwrap();
        assert_eq!(bs.width, 3.0);
        assert_eq!(bs.style, BorderStyleType::Solid); // default
    }

    /// Table 166: a dashed style without /D takes [3]; dash lengths are
    /// numbers, kept as given.
    #[test]
    fn test_parse_border_style_dash_default_and_numbers() {
        use std::collections::HashMap;
        let mut d = HashMap::new();
        d.insert("S".to_string(), Object::Name("D".into()));
        let bs = FormExtractor::parse_border_style(&Object::Dictionary(d.clone())).unwrap();
        assert_eq!(bs.dash_array, Some(vec![3.0]));
        d.insert("D".to_string(), Object::Array(vec![Object::Real(2.5), Object::Integer(1)]));
        let bs = FormExtractor::parse_border_style(&Object::Dictionary(d)).unwrap();
        assert_eq!(bs.dash_array, Some(vec![2.5, 1.0]));
    }

    #[test]
    fn test_parse_border_style_defaults() {
        use std::collections::HashMap;
        let dict = HashMap::new();
        let obj = Object::Dictionary(dict);
        let bs = FormExtractor::parse_border_style(&obj).unwrap();
        assert_eq!(bs.width, 1.0); // default width
        assert_eq!(bs.style, BorderStyleType::Solid); // default style
        assert!(bs.dash_array.is_none());
    }

    #[test]
    fn test_parse_border_style_not_dict() {
        let obj = Object::Integer(42);
        let result = FormExtractor::parse_border_style(&obj);
        assert!(result.is_none());
    }

    // === field_flags tests ===

    #[test]
    fn test_a_comb_needs_its_flag_a_max_len_and_no_conflicting_flag() {
        use field_flags::{COMB, MULTILINE, PASSWORD};
        assert_eq!(comb_cells(COMB, Some(6)), Some(6));
        assert_eq!(comb_cells(COMB, None), None);
        assert_eq!(comb_cells(COMB, Some(0)), None);
        assert_eq!(comb_cells(0, Some(6)), None);
        assert_eq!(comb_cells(COMB | MULTILINE, Some(6)), None);
        assert_eq!(comb_cells(COMB | PASSWORD, Some(6)), None);
        assert_eq!(comb_cells(COMB | 1 << 20, Some(6)), None, "FileSelect");
    }

    // === decode_text_string tests ===

    // === FormField clone and debug tests ===

    // === FieldType and FieldValue parse tests ===

}

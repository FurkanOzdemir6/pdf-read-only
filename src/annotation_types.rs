//! Core annotation types and enums per PDF spec ISO 32000-1:2008, Section 12.5.
//!
//! This module provides shared types used by both annotation reading and writing.

/// Annotation subtype per PDF spec Table 169.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnotationSubtype {
    /// Text annotation (sticky note) - Section 12.5.6.4
    Text,
    /// Link annotation - Section 12.5.6.5
    Link,
    /// Free text annotation - Section 12.5.6.6
    FreeText,
    /// Line annotation - Section 12.5.6.7
    Line,
    /// Square annotation - Section 12.5.6.8
    Square,
    /// Circle annotation - Section 12.5.6.8
    Circle,
    /// Polygon annotation - Section 12.5.6.9
    Polygon,
    /// Polyline annotation - Section 12.5.6.9
    PolyLine,
    /// Highlight annotation - Section 12.5.6.10
    Highlight,
    /// Underline annotation - Section 12.5.6.10
    Underline,
    /// Squiggly underline annotation - Section 12.5.6.10
    Squiggly,
    /// Strikeout annotation - Section 12.5.6.10
    StrikeOut,
    /// Rubber stamp annotation - Section 12.5.6.12
    Stamp,
    /// Caret annotation - Section 12.5.6.11
    Caret,
    /// Ink annotation - Section 12.5.6.13
    Ink,
    /// Popup annotation - Section 12.5.6.14
    Popup,
    /// File attachment annotation - Section 12.5.6.15
    FileAttachment,
    /// Sound annotation - Section 12.5.6.16
    Sound,
    /// Movie annotation - Section 12.5.6.17
    Movie,
    /// Widget annotation (form field) - Section 12.5.6.19
    Widget,
    /// Screen annotation - Section 12.5.6.18
    Screen,
    /// Printer's mark annotation - Section 12.5.6.20
    PrinterMark,
    /// Trap network annotation - Section 12.5.6.21
    TrapNet,
    /// Watermark annotation - Section 12.5.6.22
    Watermark,
    /// 3D annotation - Section 12.5.6.24
    ThreeD,
    /// Redaction annotation - Section 12.5.6.23
    Redact,
    /// RichMedia annotation - Adobe Extension Level 3
    RichMedia,
    /// Unknown annotation type
    Unknown,
}

impl AnnotationSubtype {

    /// Parse from PDF name.
    pub fn from_pdf_name(name: &str) -> Self {
        match name {
            "Text" => Self::Text,
            "Link" => Self::Link,
            "FreeText" => Self::FreeText,
            "Line" => Self::Line,
            "Square" => Self::Square,
            "Circle" => Self::Circle,
            "Polygon" => Self::Polygon,
            "PolyLine" => Self::PolyLine,
            "Highlight" => Self::Highlight,
            "Underline" => Self::Underline,
            "Squiggly" => Self::Squiggly,
            "StrikeOut" => Self::StrikeOut,
            "Stamp" => Self::Stamp,
            "Caret" => Self::Caret,
            "Ink" => Self::Ink,
            "Popup" => Self::Popup,
            "FileAttachment" => Self::FileAttachment,
            "Sound" => Self::Sound,
            "Movie" => Self::Movie,
            "Widget" => Self::Widget,
            "Screen" => Self::Screen,
            "PrinterMark" => Self::PrinterMark,
            "TrapNet" => Self::TrapNet,
            "Watermark" => Self::Watermark,
            "3D" => Self::ThreeD,
            "Redact" => Self::Redact,
            "RichMedia" => Self::RichMedia,
            _ => Self::Unknown,
        }
    }

    /// Check if this is a text markup annotation.
    pub fn is_text_markup(&self) -> bool {
        matches!(self, Self::Highlight | Self::Underline | Self::Squiggly | Self::StrikeOut)
    }
}

/// Where an annotation is being presented (Table 165): its flags differ
/// for the screen and for print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presentation {
    /// On screen: Hidden and NoView hide it.
    Display,
    /// In print: Hidden hides it, and only the Print flag prints it.
    Print,
}

/// ISO 32000-1:2008 Table 169: the annotation subtypes a conforming reader
/// recognises (with the ISO 32000-2 additions). Table 165's Invisible flag
/// hides an annotation of any other subtype.
pub fn is_standard_annotation_subtype(subtype: &str) -> bool {
    matches!(
        subtype,
        "Text"
            | "Link"
            | "FreeText"
            | "Line"
            | "Square"
            | "Circle"
            | "Polygon"
            | "PolyLine"
            | "Highlight"
            | "Underline"
            | "Squiggly"
            | "StrikeOut"
            | "Stamp"
            | "Caret"
            | "Ink"
            | "Popup"
            | "FileAttachment"
            | "Sound"
            | "Movie"
            | "Widget"
            | "Screen"
            | "PrinterMark"
            | "TrapNet"
            | "Watermark"
            | "3D"
            | "Redact"
            | "Projection"
            | "RichMedia"
    )
}

/// Annotation flags per PDF spec Table 165.
///
/// These flags control how the annotation behaves when displayed or printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnnotationFlags(u32);

impl AnnotationFlags {
    /// Invisible flag (bit 1) - If set, do not display if no AP.
    pub const INVISIBLE: u32 = 1 << 0;
    /// Hidden flag (bit 2) - If set, do not display or print.
    pub const HIDDEN: u32 = 1 << 1;
    /// Print flag (bit 3) - If set, print annotation when printing.
    pub const PRINT: u32 = 1 << 2;
    /// NoRotate flag (bit 5) - If set, do not rotate with page.
    pub const NO_ROTATE: u32 = 1 << 4;
    /// NoView flag (bit 6) - If set, do not display on screen.
    pub const NO_VIEW: u32 = 1 << 5;

    /// Create new flags from raw value.
    pub fn new(value: u32) -> Self {
        Self(value)
    }

    /// Check if a flag is set.
    pub fn contains(&self, flag: u32) -> bool {
        (self.0 & flag) != 0
    }

    /// Whether an annotation of `subtype` with these flags is shown in
    /// `presentation` (Table 165). Hidden always hides it; on screen NoView
    /// hides it, and in print only the Print flag prints it, "regardless of
    /// whether it is displayed on the screen"; Invisible hides only an
    /// annotation of a subtype that is not standard (Table 169).
    pub fn shows(&self, subtype: Option<&str>, presentation: Presentation) -> bool {
        let presented = match presentation {
            Presentation::Display => !self.contains(Self::NO_VIEW),
            Presentation::Print => self.contains(Self::PRINT),
        };
        presented && !self.suppresses(subtype)
    }

    /// Whether these flags hide an annotation of `subtype` wherever it is
    /// presented (Table 165): Hidden, or Invisible on a subtype that is not
    /// standard. Flattening, which makes the appearance page content both
    /// shown and printed, leaves such an annotation out, as qpdf does.
    pub fn suppresses(&self, subtype: Option<&str>) -> bool {
        self.contains(Self::HIDDEN)
            || (self.contains(Self::INVISIBLE)
                && !subtype.is_some_and(is_standard_annotation_subtype))
    }

}

/// Reply type for annotation replies per PDF spec Table 170.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReplyType {
    /// Reply annotation
    #[default]
    Reply,
    /// Group annotation
    Group,
}

impl ReplyType {

    /// Parse from PDF name.
    pub fn from_pdf_name(name: &str) -> Self {
        match name {
            "Group" => Self::Group,
            _ => Self::Reply,
        }
    }
}

/// Widget field type for form fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum WidgetFieldType {
    /// Text input field
    #[default]
    Text,
    /// Checkbox
    Checkbox {
        /// Whether the checkbox is checked
        checked: bool,
    },
    /// Radio button
    Radio {
        /// Selected option value
        selected: Option<String>,
    },
    /// Push button
    Button,
    /// Choice field (dropdown or list)
    Choice {
        /// Available options
        options: Vec<String>,
        /// Selected option(s)
        selected: Option<String>,
    },
    /// Signature field
    Signature,
    /// Unknown field type
    Unknown,
}

/// Helper functions for quad points.
pub mod quad_points {

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_flags_decide_where_an_annotation_shows() {
        use Presentation::{Display, Print};
        let f = |bits| AnnotationFlags::new(bits);
        // Invisible hides only a subtype that is not standard.
        assert!(f(AnnotationFlags::INVISIBLE).shows(Some("Widget"), Display));
        assert!(!f(AnnotationFlags::INVISIBLE).shows(Some("Custom"), Display));
        assert!(!f(AnnotationFlags::INVISIBLE).shows(None, Display));
        // Hidden hides everywhere.
        let hidden_print = AnnotationFlags::HIDDEN | AnnotationFlags::PRINT;
        assert!(!f(hidden_print).shows(Some("Text"), Display));
        assert!(!f(hidden_print).shows(Some("Text"), Print));
        // NoView is screen-only; print needs the Print flag.
        let no_view_print = AnnotationFlags::NO_VIEW | AnnotationFlags::PRINT;
        assert!(!f(no_view_print).shows(Some("Text"), Display));
        assert!(f(no_view_print).shows(Some("Text"), Print));
        assert!(f(0).shows(Some("Text"), Display));
        assert!(!f(0).shows(Some("Text"), Print));
        // Suppressed everywhere: Hidden, or Invisible on an unknown subtype.
        assert!(f(AnnotationFlags::HIDDEN).suppresses(Some("Square")));
        assert!(f(AnnotationFlags::INVISIBLE).suppresses(Some("Custom")));
        assert!(!f(AnnotationFlags::INVISIBLE).suppresses(Some("Square")));
        assert!(!f(AnnotationFlags::NO_VIEW).suppresses(Some("Square")));
    }

    #[test]
    fn test_is_text_markup() {
        assert!(AnnotationSubtype::Highlight.is_text_markup());
        assert!(AnnotationSubtype::Underline.is_text_markup());
        assert!(AnnotationSubtype::Squiggly.is_text_markup());
        assert!(AnnotationSubtype::StrikeOut.is_text_markup());
        assert!(!AnnotationSubtype::Text.is_text_markup());
        assert!(!AnnotationSubtype::Ink.is_text_markup());
    }

    // =========================================================================
    // Comprehensive AnnotationSubtype roundtrip tests for all variants
    // =========================================================================

    #[test]
    fn test_annotation_subtype_unknown_name() {
        let parsed = AnnotationSubtype::from_pdf_name("NonExistentType");
        assert_eq!(parsed, AnnotationSubtype::Unknown);
    }

    // =========================================================================
    // AnnotationFlags extended tests
    // =========================================================================

    // =========================================================================
    // BorderStyleType tests
    // =========================================================================

    // =========================================================================
    // AnnotationBorderStyle tests
    // =========================================================================

    // =========================================================================
    // BorderEffectStyle tests
    // =========================================================================

    // =========================================================================
    // LineEndingStyle complete tests
    // =========================================================================

    // =========================================================================
    // AnnotationColor extended tests
    // =========================================================================

    // =========================================================================
    // TextAnnotationIcon tests
    // =========================================================================

    // =========================================================================
    // TextMarkupType tests
    // =========================================================================

    // =========================================================================
    // StampType extended tests
    // =========================================================================

    // =========================================================================
    // FreeTextIntent tests
    // =========================================================================

    // =========================================================================
    // TextAlignment tests
    // =========================================================================

    // =========================================================================
    // CaretSymbol tests
    // =========================================================================

    // =========================================================================
    // FileAttachmentIcon tests
    // =========================================================================

    // =========================================================================
    // ReplyType tests
    // =========================================================================

    #[test]
    fn test_reply_type_unknown_defaults_to_reply() {
        assert_eq!(ReplyType::from_pdf_name("X"), ReplyType::Reply);
        assert_eq!(ReplyType::from_pdf_name(""), ReplyType::Reply);
    }

    #[test]
    fn test_reply_type_default() {
        let default: ReplyType = Default::default();
        assert_eq!(default, ReplyType::Reply);
    }

    // =========================================================================
    // HighlightMode tests
    // =========================================================================

    // =========================================================================
    // WidgetFieldType tests
    // =========================================================================

    #[test]
    fn test_widget_field_type_default() {
        let default: WidgetFieldType = Default::default();
        assert_eq!(default, WidgetFieldType::Text);
    }

    #[test]
    fn test_widget_field_type_checkbox() {
        let checked = WidgetFieldType::Checkbox { checked: true };
        let unchecked = WidgetFieldType::Checkbox { checked: false };
        assert_ne!(checked, unchecked);
        match checked {
            WidgetFieldType::Checkbox { checked } => assert!(checked),
            _ => panic!("Expected Checkbox"),
        }
    }

    #[test]
    fn test_widget_field_type_radio() {
        let radio = WidgetFieldType::Radio {
            selected: Some("Option1".to_string()),
        };
        match radio {
            WidgetFieldType::Radio { selected } => {
                assert_eq!(selected, Some("Option1".to_string()));
            },
            _ => panic!("Expected Radio"),
        }
    }

    #[test]
    fn test_widget_field_type_choice() {
        let choice = WidgetFieldType::Choice {
            options: vec!["A".to_string(), "B".to_string(), "C".to_string()],
            selected: Some("B".to_string()),
        };
        match choice {
            WidgetFieldType::Choice { options, selected } => {
                assert_eq!(options.len(), 3);
                assert_eq!(selected, Some("B".to_string()));
            },
            _ => panic!("Expected Choice"),
        }
    }

    #[test]
    fn test_widget_field_type_variants() {
        // Just verify construction works for all variants
        let _ = WidgetFieldType::Text;
        let _ = WidgetFieldType::Button;
        let _ = WidgetFieldType::Signature;
        let _ = WidgetFieldType::Unknown;
    }

    // =========================================================================
    // quad_points extended tests
    // =========================================================================

    // =========================================================================
    // Clone, Copy, Debug trait verification
    // =========================================================================

    #[test]
    fn test_annotation_subtype_clone_copy() {
        let subtype = AnnotationSubtype::Highlight;
        let cloned = subtype;
        assert_eq!(subtype, cloned); // Copy trait
    }

    #[test]
    fn test_annotation_subtype_debug() {
        let debug = format!("{:?}", AnnotationSubtype::ThreeD);
        assert!(debug.contains("ThreeD"));
    }

    #[test]
    fn test_annotation_subtype_hash() {
        use std::collections::HashSet;
        let mut set = HashSet::new();
        set.insert(AnnotationSubtype::Text);
        set.insert(AnnotationSubtype::Link);
        set.insert(AnnotationSubtype::Text); // Duplicate
        assert_eq!(set.len(), 2);
    }
}

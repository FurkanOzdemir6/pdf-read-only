//! AcroForm field extraction.
//!
//! Extracts form fields from PDF documents that use AcroForms (Interactive Forms).
//! See ISO 32000-1:2008, Section 12.7 - Interactive Forms.


/// Field flag constants from PDF Table 221.
pub mod field_flags {
    /// Text field is a password field (bit 14)
    pub const PASSWORD: u32 = 1 << 13;
    // Button field flags (PDF Table 226)
    /// Button is a push button (bit 17)
    pub const PUSH_BUTTON: u32 = 1 << 16;
}


#[cfg(test)]
mod tests {
    // === FormField construction tests ===

    // === FieldType tests ===

    // === FieldValue tests ===

    // === parse_field_value edge cases ===

    // === BorderStyle tests ===

    // === AppearanceCharacteristics tests ===

    // === parse_border_style tests ===

    // === field_flags tests ===

    // === decode_text_string tests ===

    // === FormField clone and debug tests ===

    // === FieldType and FieldValue parse tests ===

}

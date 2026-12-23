//! HTML output converter.
//!
//! Converts ordered text spans to HTML format with support for:
//! - **Layout Mode**: CSS absolute positioning to preserve spatial document layout
//! - **Semantic Mode**: HTML5 semantic elements (h1-h3, p, strong, em)
//! - **Style Preservation**: Font weight, italics, and color attributes
//! - **Proper Escaping**: XSS-safe HTML output

#[cfg(test)]
thread_local! {
    /// How many times this thread judged a run as a heading.
    pub(crate) static HEADINGS_JUDGED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}


#[cfg(test)]
mod plain_script_chars_tests {

}

#[cfg(test)]
mod tests {


    // ============================================================================
    // render_table_html() tests
    // ============================================================================

    // ============================================================================
    // convert_with_tables() tests
    // ============================================================================

    // ============================================================================
    // render_cell_html() tests — span-walking path
    // ============================================================================


}

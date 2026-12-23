//! The JSON form of [`ConversionOptions`] that the C ABI and the language
//! bindings pass to the Markdown, HTML and plain-text conversions.
//!
//! An object whose keys are option names; a key left out keeps its
//! [`ConversionOptions::default`] value. A key the library does not know, or
//! a value of the wrong type, is an error rather than ignored, so a misspelt
//! option cannot pass for one that took effect.
//!
//! | key | value |
//! |---|---|
//! | `preserve_layout` | bool |
//! | `detect_headings` | bool |
//! | `extract_tables` | bool |
//! | `table_mode` | `"full"`, `"ruled-only"` or `"off"` |
//! | `include_images` | bool |
//! | `image_output_dir` | string or `null` |
//! | `embed_images` | bool |
//! | `include_form_fields` | bool |
//! | `include_artifacts` | bool |
//! | `strip_running_headers_footers` | bool |
//! | `expand_ligatures` | bool |
//! | `max_image_pixels` | non-negative integer or `null` |
//! | `reading_order` | `"top_to_bottom"`, `"column_aware"` or `"structure"` |

use super::ConversionOptions;
impl ConversionOptions {

}

#[cfg(test)]
mod tests {

}

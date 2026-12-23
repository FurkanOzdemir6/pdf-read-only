//! Whitespace normalization and cleanup for markdown output.
//!
//! This module provides functions to clean up excessive whitespace in generated markdown,
//! ensuring consistent formatting and readability.

/// Normalize whitespace in markdown text by limiting consecutive blank lines.
///
/// This function reduces excessive blank lines to a maximum of 2 consecutive empty lines,
/// which improves readability while maintaining logical section separation.
///
/// # Arguments
///
/// * `text` - The markdown text to normalize
///
/// # Returns
///
/// Normalized text with at most 2 consecutive blank lines
///
/// # Examples
///
/// ```
/// use pdf_oxide::converters::whitespace::normalize_whitespace;
///
/// let input = "Line 1\n\n\n\n\n\nLine 2";
/// let output = normalize_whitespace(input);
/// assert_eq!(output, "Line 1\n\n\nLine 2");
/// ```
pub fn normalize_whitespace(text: &str) -> String {
    // 3 or more consecutive newlines become exactly 3 (2 blank lines), as
    // `\n{3,}` replaced by them did, without compiling the pattern.
    let mut out = String::with_capacity(text.len());
    let mut run = 0usize;
    for c in text.chars() {
        if c == '\n' {
            run += 1;
            continue;
        }
        out.extend(std::iter::repeat_n('\n', run.min(3)));
        run = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\n', run.min(3)));
    out
}

/// Normalize horizontal whitespace for plain text output.
///
/// Reduces excessive consecutive spaces while preserving intentional spacing:
/// - Reduces 2+ spaces to single space (except at start of lines for indentation)
/// - Preserves newlines and paragraph structure
/// - Preserves leading spaces on lines (indentation)
///
/// This is specifically designed for plain text extraction to improve readability
/// and match the quality of established industry tools.
///
/// # Arguments
///
/// * `text` - The plain text to normalize
///
/// # Returns
///
/// Text with normalized horizontal whitespace
///
/// # Examples
///
/// ```
/// use pdf_oxide::converters::whitespace::normalize_horizontal_whitespace;
///
/// let input = "The  quick    brown  fox";
/// let output = normalize_horizontal_whitespace(input);
/// assert_eq!(output, "The quick brown fox");
/// ```
pub fn normalize_horizontal_whitespace(text: &str) -> String {
    // Process line by line to preserve indentation at start of lines
    let mut result = String::with_capacity(text.len());

    for line in text.lines() {
        if !result.is_empty() {
            result.push('\n');
        }

        // For each line, preserve leading spaces but normalize internal spaces
        let trimmed_start = line.trim_start();
        let leading_spaces_count = line.len() - trimmed_start.len();

        // Add back the leading spaces (indentation)
        for _ in 0..leading_spaces_count {
            result.push(' ');
        }

        // Normalize internal spaces (2+ spaces -> 1 space), as ` {2,}`
        // replaced by one did: a space directly after a space is dropped.
        let mut after_space = false;
        for c in trimmed_start.chars() {
            if c == ' ' && after_space {
                continue;
            }
            after_space = c == ' ';
            result.push(c);
        }
    }

    result
}

/// [`cleanup_plain_text_with`], keeping the hyphen of a wrap that forms one
/// of the document's own hyphenated words (see
/// [`dehyphenate_line_breaks_with_words`]).
pub(crate) fn cleanup_plain_text_with_words(
    text: &str,
    hyphens_declared: bool,
    compounds: Option<&std::collections::HashSet<String>>,
) -> String {
    // Apply plain text cleanup pipeline:
    // 1. Dehyphenate line-broken words (B8)
    // 2. Normalize horizontal whitespace (reduce double spaces)
    // 3. Normalize vertical whitespace (limit excessive blank lines)
    let dehyphenated = dehyphenate_line_breaks_with_words(text, hyphens_declared, compounds);
    let horizontal_normalized = normalize_horizontal_whitespace(&dehyphenated);
    normalize_whitespace(&horizontal_normalized)
}

/// [`dehyphenate_line_breaks_with`], also keeping the hyphen of a wrap whose
/// two halves form a word in `compounds` — the hyphenated words the document
/// draws with the hyphen mid-line, its own spelling of them.
pub(crate) fn dehyphenate_line_breaks_with_words(
    text: &str,
    keep_hyphen: bool,
    compounds: Option<&std::collections::HashSet<String>>,
) -> String {
    // Pre-size: dehyphenation only removes bytes, never adds.
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0usize;
    // A number set between the halves of a joined word, written on its own
    // line after the line the word ends on.
    let mut set_aside: Option<&str> = None;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'\n' {
            if let Some(number) = set_aside.take() {
                out.push('\n');
                out.push_str(number);
            }
        }
        // Look for "<letter>-[ \t]*\n[ \t]*<letter>", both letters of one
        // script (see `wraps_one_word`). The hyphen and everything skipped after it are
        // ASCII, so `j` stays on a character boundary; the letters either
        // side are read as whole characters.
        let before = out.chars().next_back();
        if c == b'-' && before.is_some_and(crate::pipeline::converters::breaks_a_word) {
            let mut j = i + 1;
            let skip_ws = |j: &mut usize| {
                while *j < bytes.len() && (bytes[*j] == b' ' || bytes[*j] == b'\t') {
                    *j += 1;
                }
            };
            let skip_eol = |j: &mut usize| -> bool {
                if *j < bytes.len() && bytes[*j] == b'\r' {
                    *j += 1;
                }
                if *j < bytes.len() && bytes[*j] == b'\n' {
                    *j += 1;
                    true
                } else {
                    false
                }
            };
            // A journal superscript glued to the hyphen (`formu-58,59\n`) is
            // a citation list: integers separated by commas, starting and
            // ending with a digit. Only that shape is skipped in the seam.
            // A number that ends a clause carries the clause's punctuation
            // (`gpt-4,` / `which`, `covid-19,`) and a lone number may be the
            // text itself (`step-` / `2` / `below`, a compositor's line
            // number): skipping those deleted drawn digits.
            let skip_citation_list = |j: &mut usize| -> bool {
                let start = *j;
                let mut comma = false;
                while *j < bytes.len()
                    && (bytes[*j].is_ascii_digit() || bytes[*j] == b',' || bytes[*j] == b'.')
                {
                    if bytes[*j] == b',' {
                        comma = true;
                    }
                    *j += 1;
                }
                let run = &bytes[start..*j];
                // A quantity written in digit groups (`1,000,000`, `12,500`)
                // has exactly three digits after every comma; it is text,
                // not a list of note numbers.
                let digit_groups = run
                    .split(|&b| b == b',')
                    .skip(1)
                    .all(|group| group.len() == 3 && group.iter().all(u8::is_ascii_digit));
                let citation = comma
                    && !digit_groups
                    && run.first().is_some_and(u8::is_ascii_digit)
                    && run.last().is_some_and(u8::is_ascii_digit);
                if !citation {
                    *j = start;
                }
                citation
            };
            skip_ws(&mut j);
            skip_citation_list(&mut j);
            skip_ws(&mut j);
            if skip_eol(&mut j) {
                skip_ws(&mut j);
                // A citation list can sit on its own line between the two
                // halves (`formu-\n58,59\nlations`).
                let after_cite = j;
                if skip_citation_list(&mut j) {
                    skip_ws(&mut j);
                    if skip_eol(&mut j) {
                        skip_ws(&mut j);
                    } else {
                        j = after_cite;
                    }
                }
                // So can a lone number: a page number in a contents list, a
                // line or note number set in the margin. It is no part of
                // the word, whose halves are each a line of the paragraph:
                // the number is kept, on its own line after the joined one.
                // (A number in a compound, `step-2 below`, continues on the
                // next words' line and is left as it is.)
                let mut number: Option<&str> = None;
                if j == after_cite {
                    let start = j;
                    while j < bytes.len() && bytes[j].is_ascii_digit() {
                        j += 1;
                    }
                    let end = j;
                    skip_ws(&mut j);
                    if end > start && skip_eol(&mut j) {
                        skip_ws(&mut j);
                        number = Some(&text[start..end]);
                    } else {
                        j = after_cite;
                    }
                }
                let after = text[j..].chars().next();
                if after.is_some_and(crate::pipeline::converters::continues_a_wrapped_word) {
                    // Skip the hyphen, any in-seam citation, and the break.
                    // Across a change of script the hyphen is a compound's
                    // (`α-` / `synuclein`) and stays; see `wraps_one_word`.
                    let attested = compounds.is_some_and(|words| {
                        crate::pipeline::converters::compound_attested_at_wrap(
                            &out,
                            &text[j..],
                            words,
                        )
                    });
                    let one_word = before
                        .zip(after)
                        .is_some_and(|(b, a)| crate::pipeline::converters::wraps_one_word(b, a));
                    // A URL's or a path's hyphens are its own: a wrap inside
                    // an address keeps them (see `word_is_an_address`).
                    let address = out
                        .rsplit(char::is_whitespace)
                        .next()
                        .is_some_and(crate::pipeline::converters::word_is_an_address);
                    if keep_hyphen || attested || address || !one_word {
                        out.push('-');
                    }
                    if let Some(number) = number {
                        set_aside = Some(number);
                    }
                    i = j;
                    continue;
                }
            }
        }
        // ASCII fast path; otherwise re-decode the UTF-8 scalar at position i.
        if c.is_ascii() {
            out.push(c as char);
            i += 1;
        } else {
            // Multi-byte UTF-8: find the character boundary and push the full
            // scalar value, advancing i past its bytes.
            let rest = &text[i..];
            let ch = rest.chars().next().expect("bytes inside str");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    if let Some(number) = set_aside {
        out.push('\n');
        out.push_str(number);
    }
    out
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn test_normalize_whitespace_reduces_excessive_blanks() {
        let input = "Line 1\n\n\n\n\n\n\n\nLine 2";
        let output = normalize_whitespace(input);
        assert_eq!(output, "Line 1\n\n\nLine 2");
        assert!(!output.contains("\n\n\n\n")); // No 4+ consecutive newlines
    }

    #[test]
    fn test_normalize_whitespace_preserves_single_and_double_blanks() {
        let input = "A\nB\n\nC\n\n\nD";
        let output = normalize_whitespace(input);
        assert_eq!(output, "A\nB\n\nC\n\n\nD");
    }

    #[test]
    fn test_normalize_whitespace_handles_no_blanks() {
        let input = "Line 1\nLine 2\nLine 3";
        let output = normalize_whitespace(input);
        assert_eq!(output, input);
    }

}

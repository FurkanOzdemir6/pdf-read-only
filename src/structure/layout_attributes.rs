//! Typed standard structure attributes (ISO 32000-1:2008 §14.8.5.4, Tables
//! 343-346, and the PrintField attributes of Table 348).
//!
//! A structure element's raw attributes are in [`StructElem::attributes`]. This
//! module reads them into typed values with the specification's defaults, and
//! resolves the inheritable ones from the parent's resolved values, so a
//! consumer asks one question ("what is the writing mode here?") and gets the
//! answer the specification gives, whichever element states it.

use super::types::{StructElem, StructTreeRoot};
/// `TextAlign` (Table 344). Inheritable; default `Start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    /// Aligned with the start edge.
    Start,
    /// Centered.
    Center,
    /// Aligned with the end edge.
    End,
    /// Aligned with both edges.
    Justify,
}

/// `BlockAlign` (Table 344, table cells). Inheritable; default `Before`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockAlign {
    /// Before edge.
    Before,
    /// Centered.
    Middle,
    /// After edge.
    After,
    /// Spread over the cell.
    Justify,
}

/// `InlineAlign` (Table 344, table cells). Inheritable; default `Start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineAlign {
    /// Start edge.
    Start,
    /// Centered.
    Center,
    /// End edge.
    End,
}

/// `TextDecorationType` (Table 345). Not inheritable; default `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextDecoration {
    /// No decoration.
    #[default]
    None,
    /// Line below.
    Underline,
    /// Line above.
    Overline,
    /// Line through.
    LineThrough,
}

/// `Role` of a PrintField (Table 348).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintFieldRole {
    /// Radio button.
    RadioButton,
    /// Check box.
    CheckBox,
    /// Push button.
    PushButton,
    /// Text-value field.
    TextValue,
}

/// `checked` state of a PrintField radio button or check box (Table 348).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckedState {
    /// Selected.
    On,
    /// Not selected (the default).
    Off,
    /// Neither (a mixed state).
    Neutral,
}

/// The PrintField attributes of a form element (Table 348).
#[derive(Debug, Clone, PartialEq)]
pub struct PrintField {
    /// `Role`: what kind of field was printed.
    pub role: Option<PrintFieldRole>,
    /// `checked`: the state of a radio button or check box; default `Off`.
    pub checked: CheckedState,
    /// `Desc`: the field's description.
    pub description: Option<String>,
}

impl PrintField {
    /// The PrintField attributes of `elem`, None when it has none.
    pub fn of(elem: &StructElem) -> Option<Self> {
        let role = match elem.attributes.get("Role").and_then(|v| v.as_name()) {
            Some("rb") => Some(PrintFieldRole::RadioButton),
            Some("cb") => Some(PrintFieldRole::CheckBox),
            Some("pb") => Some(PrintFieldRole::PushButton),
            Some("tv") => Some(PrintFieldRole::TextValue),
            _ => None,
        };
        let checked = elem.attributes.get("checked").and_then(|v| v.as_name());
        let description = elem.attr_text("Desc");
        if role.is_none() && checked.is_none() && description.is_none() {
            return None;
        }
        Some(Self {
            role,
            checked: match checked {
                Some("on") => CheckedState::On,
                Some("neutral") => CheckedState::Neutral,
                Some("off") | None => CheckedState::Off,
                // Table 348 defines on, off and neutral only.
                Some(other) => {
                    log::warn!(
                        "PrintField /checked {other:?} is not on, off or neutral; read as off"
                    );
                    CheckedState::Off
                },
            },
            description,
        })
    }
}

impl StructTreeRoot {
}

#[cfg(test)]
mod tests {


}

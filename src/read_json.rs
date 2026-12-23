//! The document and page reads the language bindings reach as JSON: one
//! entry point, [`read_json`], that answers each by name, and the
//! serialisers the read modules' `Serialize` derives use for bytes and PDF
//! objects.
//!
//! Each read's JSON is its Rust type serialised with serde: a struct is an
//! object of its fields by their Rust names, `Option::None` is `null`, a
//! unit enum variant is its name (`"Dissolve"`) and a variant with data is
//! `{"Variant": data}`. Two encodings are fixed here:
//!
//! - a byte string (an embedded file, a 3D stream, an identifier) is
//!   base64, standard alphabet with padding (RFC 4648 §4);
//! - a PDF object kept as written is `null`, a boolean, a number,
//!   `{"name": "N"}`, `{"string": "text"}` (a text string decoded as
//!   §7.9.2.2 says), an array, `{"dict": {...}}`, `{"stream": {"dict":
//!   {...}, "length": n}}` or `{"ref": {"id", "gen"}}`.
//!
//! The names [`read_json`] answers, with the page argument each takes
//! (`-` none, `page` a page index, `page?` a page index or none for the
//! document) and the string argument (`arg`):
//!
//! | name | page | arg | answer |
//! |---|---|---|---|
//! | `effective_metadata` | - | - | the document information with the XMP metadata's precedence applied (§14.3.2) |
//! | `file_identifier` | - | - | the trailer `/ID` pair, or `null` |
//! | `optional_content` | - | - | `/OCProperties`, or `null` |
//! | `document_actions` | - | - | the catalog's `/AA`: `[{event, action}]` |
//! | `signature_field_constraints` | - | - | `/Lock` and `/SV` of each signature field |
//! | `extensions` | - | - | the catalog's `/Extensions` |
//! | `collection_items` | - | - | the portable collection's items |
//! | `alternate_presentations` | - | - | the slide shows |
//! | `related_files` | - | - | `/RF` arrays: `[{name, files: [{name, data}]}]` |
//! | `document_javascript` | - | - | `[{name, script}]` |
//! | `web_capture` | - | - | the web capture information, or `null` |
//! | `name_tree` | - | tree key (`Dests`, `AP`, `JavaScript`, `Pages`, `Templates`, `IDS`, `URLS`, `EmbeddedFiles`, `AlternatePresentations`, `Renditions`) | `[{name, value}]` |
//! | `structure_element` | - | the element's `/ID` | the element, or `null` |
//! | `associated_files` | page? | - | the `/AF` files of the page or the document |
//! | `piece_info` | page? | - | the `/PieceInfo` of the page or the document |
//! | `xmp_metadata` | page | - | the page's own XMP, or `null` |
//! | `thumbnail` | page | - | `{width, height, png}`, or `null` |
//! | `transition` | page | - | `/Trans`, or `null` |
//! | `user_unit` | page | - | `/UserUnit` (1 when absent) |
//! | `tab_order` | page | - | `/Tabs`, or `null` |
//! | `display_duration` | page | - | `/Dur`, or `null` |
//! | `last_modified` | page | - | `/LastModified`, or `null` |
//! | `font_descriptors` | page | - | the descriptors of the page's fonts |
//! | `viewports` | page | - | `/VP` |
//! | `separation_info` | page | - | `/SeparationInfo`, or `null` |
//! | `box_color_info` | page | - | `/BoxColorInfo`, or `null` |
//! | `page_actions` | page | - | the page's `/AA`: `[{event, action}]` |
//! | `three_d` | page | - | the page's 3D annotations |
//! | `rich_media` | page | - | the page's rich media annotations |

use crate::object::Object;
use serde::Serializer;
use serde_json::{json, Map, Value};

/// The JSON form of a PDF object (see the module documentation).
pub fn object_value(o: &Object) -> Value {
    match o {
        Object::Null => Value::Null,
        Object::Boolean(b) => Value::Bool(*b),
        Object::Integer(i) => json!(i),
        Object::Real(r) => json!(r),
        Object::String(bytes) => json!({ "string": crate::text_string::decode_text_string(bytes) }),
        Object::Name(n) => json!({ "name": n }),
        Object::Array(items) => Value::Array(items.iter().map(object_value).collect()),
        Object::Dictionary(d) => json!({ "dict": dict_value(d.iter()) }),
        Object::Stream { dict, data } => {
            json!({ "stream": { "dict": dict_value(dict.iter()), "length": data.len() } })
        },
        Object::Reference(r) => json!({ "ref": { "id": r.id, "gen": r.gen } }),
    }
}

fn dict_value<'a>(entries: impl Iterator<Item = (&'a String, &'a Object)>) -> Value {
    let mut sorted: Vec<_> = entries.collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    Value::Object(
        sorted
            .into_iter()
            .map(|(k, v)| (k.clone(), object_value(v)))
            .collect::<Map<String, Value>>(),
    )
}

/// Serialise an optional PDF object in its JSON form, or `null`.
pub(crate) fn object_opt<S: Serializer>(
    o: &Option<Object>,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    match o {
        Some(o) => serde::Serialize::serialize(&object_value(o), s),
        None => s.serialize_none(),
    }
}

/// Serialise an optional action in the shape of [`crate::action_json`], or
/// `null`.
pub(crate) fn link_action_opt<S: Serializer>(
    a: &Option<crate::annotations::LinkAction>,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    match a {
        Some(a) => serde::Serialize::serialize(&crate::action_json::action_value(a), s),
        None => s.serialize_none(),
    }
}


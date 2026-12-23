//! PDF document outline (bookmarks) support.
//!
//! Provides access to the PDF document outline, also known as bookmarks,
//! which allow users to navigate a PDF document.

use crate::document::PdfDocument;
use crate::object::Object;


impl PdfDocument {

}

/// A document's named destinations, read from its name tree once.
pub(crate) struct NamedDestIndex {
    /// The catalog's `/Dests` dictionary (PDF 1.1), read once.
    dests: Option<std::collections::HashMap<String, Object>>,
    /// Each key's value at the first occurrence the walk stops at (see
    /// [`flatten_node`]), or `None` when
    /// the tree is one whose guided walk ([`walk_name_tree`]) can answer
    /// otherwise than a full reading of it: a node reached twice, or a key
    /// outside the `/Limits` of a node above it (§7.9.6). Such a tree keeps
    /// the walk per lookup.
    names: Option<std::collections::HashMap<Vec<u8>, Object>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Objects 10 upward of an in-memory name tree, and a `resolve` over them.
    fn store(objects: Vec<Object>) -> impl Fn(crate::object::ObjectRef) -> Option<Object> {
        move |r: crate::object::ObjectRef| objects.get((r.id as usize).checked_sub(10)?).cloned()
    }

    fn dict(entries: Vec<(&str, Object)>) -> Object {
        Object::Dictionary(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }

    fn leaf(pairs: &[(&str, i64)], limits: Option<(&str, &str)>) -> Object {
        let mut names = Vec::new();
        for (k, page) in pairs {
            names.push(Object::String(k.as_bytes().to_vec()));
            names.push(Object::Array(vec![Object::Integer(*page), Object::Name("Fit".into())]));
        }
        let mut entries = vec![("Names", Object::Array(names))];
        if let Some((lo, hi)) = limits {
            entries.push((
                "Limits",
                Object::Array(vec![
                    Object::String(lo.as_bytes().to_vec()),
                    Object::String(hi.as_bytes().to_vec()),
                ]),
            ));
        }
        dict(entries)
    }

    fn kids(refs: &[u32]) -> Object {
        dict(vec![(
            "Kids",
            Object::Array(
                refs.iter()
                    .map(|&id| Object::Reference(crate::object::ObjectRef::new(id, 0)))
                    .collect(),
            ),
        )])
    }

    /// A document whose named destinations are keyed `A3` as written in
    /// UTF-16BE with a byte order mark, and `é1` in PDFDocEncoding; both go
    /// to page 2, the second with an /XYZ view.
    fn named_dest_doc() -> crate::document::PdfDocument {
        let utf16 = "FEFF00410033";
        let objects = [
            format!(
                "<< /Type /Catalog /Pages 2 0 R /Names << /Dests << /Names \
                 [<{utf16}> [4 0 R /Fit] <E931> [4 0 R /XYZ 10 null 2]] >> >> >>"
            ),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_string(),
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
        crate::document::PdfDocument::from_bytes(pdf).unwrap()
    }

    /// An outline whose two entries go to page 1: one to a position, one to
    /// a rectangle around an object.
    fn outline_doc() -> crate::document::PdfDocument {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R /Outlines 4 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            "<< /Type /Outlines /First 5 0 R /Last 6 0 R /Count 2 >>",
            "<< /Title (Scope) /Parent 4 0 R /Next 6 0 R /Dest [3 0 R /XYZ 0 90 0] >>",
            "<< /Title (R5) /Parent 4 0 R /Prev 5 0 R /Dest [3 0 R /FitR 10 10 20 20] >>",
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
        crate::document::PdfDocument::from_bytes(pdf).unwrap()
    }

    /// A document of `pages` pages whose outline has one bookmark per page,
    /// each going to its page by an explicit destination.
    fn one_bookmark_per_page_doc(pages: usize) -> crate::document::PdfDocument {
        let first_page = 4;
        let first_item = first_page + pages;
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R /Outlines 3 0 R >>".to_string(),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {pages} >>",
                (0..pages)
                    .map(|i| format!("{} 0 R", first_page + i))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            format!(
                "<< /Type /Outlines /First {first_item} 0 R /Last {} 0 R /Count {pages} >>",
                first_item + pages - 1
            ),
        ];
        for _ in 0..pages {
            objects.push("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_string());
        }
        for i in 0..pages {
            let next = if i + 1 < pages {
                format!(" /Next {} 0 R", first_item + i + 1)
            } else {
                String::new()
            };
            objects.push(format!(
                "<< /Title (Section {i}) /Parent 3 0 R{next} /Dest [{} 0 R /Fit] >>",
                first_page + i
            ));
        }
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
        crate::document::PdfDocument::from_bytes(pdf).unwrap()
    }

    fn s(b: &str) -> Object {
        Object::String(b.as_bytes().to_vec())
    }
    fn arr_dest(page_obj: u32) -> Object {
        Object::Array(vec![
            Object::Reference(crate::object::ObjectRef::new(page_obj, 0)),
            Object::Name("Fit".to_string()),
        ])
    }
    fn no_resolve() -> impl Fn(crate::object::ObjectRef) -> Option<Object> {
        |_r| None
    }

    // ---- pure named-destination resolver -------------------

    fn item_dict(entries: &[(&str, Object)]) -> std::collections::HashMap<String, Object> {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    fn action(kind: &str) -> Object {
        Object::Dictionary(item_dict(&[
            ("S", Object::Name(kind.to_string())),
            ("D", Object::String(b"intro".to_vec())),
        ]))
    }

}

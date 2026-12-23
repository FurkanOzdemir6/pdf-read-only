//! The changes a certified or field-locked document permits (ISO 32000-1:2008
//! §12.8.2.2–§12.8.2.4).
//!
//! A certification signature's DocMDP transform (`/Perms /DocMDP`, Table 254)
//! states a permission level `/P`: 1 permits no change, 2 filling in forms and
//! signing, 3 those and annotations. A FieldMDP transform (Table 256) on a
//! signed signature field — in the signature's `/Reference` or the field's
//! `/Lock` — locks the fields its `/Action` and `/Fields` name.

use crate::document::PdfDocument;
impl PdfDocument {
}

impl PdfDocument {

}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file whose catalog has `perms` and, when `field_sig`, a signature
    /// field whose `/V` is object 3 — the signature dictionary with a
    /// `/ByteRange`.
    fn signed(perms: &str, field_sig: bool) -> PdfDocument {
        let field = if field_sig {
            "/AcroForm << /Fields [<< /FT /Sig /T (s) /V 3 0 R >>] >>"
        } else {
            ""
        };
        let objects = [
            format!("<< /Type /Catalog /Pages 2 0 R {perms} {field} >>"),
            "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
            "<< /Type /Sig /ByteRange [0 10 20 10] /Contents <00> >>".to_string(),
        ];
        let mut pdf = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
        for off in &offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        PdfDocument::from_bytes(pdf).unwrap()
    }

    /// A one-page document whose catalog carries `perms`, and whose form
    /// has a signed signature field with signature `sig_reference`.
    fn doc(perms: &str, sig_reference: &str) -> PdfDocument {
        let objects = [
            format!("<< /Type /Catalog /Pages 2 0 R {perms} /AcroForm << /Fields [4 0 R] >> >>"),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>".to_string(),
            "<< /FT /Sig /T (s) /V 5 0 R >>".to_string(),
            format!("<< /Type /Sig {sig_reference} >>"),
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
        PdfDocument::from_bytes(pdf).unwrap()
    }

}

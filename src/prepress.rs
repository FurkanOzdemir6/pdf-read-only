//! Prepress data a page carries for preseparated output (ISO 32000-1 §14.11): its
//! separation dictionary, the colours a viewer draws page-boundary guidelines
//! in, the description of a printer's mark, a trap network's bookkeeping and the
//! OPI dictionary of an image proxy.
//!
//! Read-only. None of the box styles, marks, traps and OPI entries changes what a
//! page shows: a viewer uses the box styles to draw guides, a production tool uses
//! the rest to understand the file. An OPI dictionary names the high-resolution
//! image a workflow was meant to swap in for the proxy; this crate shows the proxy,
//! as the standard has a reader that does not run OPI do.

use crate::document::PdfDocument;
impl PdfDocument {
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdf_with_page_entries(page_extra: &str) -> Vec<u8> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] {page_extra} >>"),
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
        pdf
    }

    fn doc() -> PdfDocument {
        PdfDocument::from_bytes(pdf_with_page_entries("")).unwrap()
    }

}

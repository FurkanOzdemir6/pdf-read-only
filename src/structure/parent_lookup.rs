//! Reverse lookup through the parent tree: content to its structure element.
//!
//! A structure tree maps forward from elements to their marked content; the
//! parent tree (ISO 32000-1:2008 §14.7.4.4, a number tree) maps the other way.
//! A page's `/StructParents` key leads to an array indexed by MCID, and an
//! object that is content on its own (an annotation, an XObject) names its
//! element by its `/StructParent` key. The lookups are by key and visit a
//! bounded number of nodes, so a large or hostile tree costs nothing the
//! forward parse does not.

use crate::document::PdfDocument;
impl PdfDocument {

}

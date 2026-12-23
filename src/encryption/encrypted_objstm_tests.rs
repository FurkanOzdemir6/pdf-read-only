//! An encrypted object stream is decrypted before it is parsed.
//!
//! `load_compressed_object` parsed every object stream **without decryption
//! first** and only fell back to decrypting when that parse returned `Err`.
//! The comment justifying the order named the no-decryption path
//! "spec-compliant" and an encrypted object stream "non-standard". Both are
//! the wrong way round.
//!
//! ## The two clauses
//!
//! ISO 32000-1:2008 §7.5.7, Object Streams (`docs/spec/pdf.md:3799`):
//!
//! > In an encrypted file (i.e., entire object stream is encrypted), strings
//! > occurring anywhere in an object stream shall not be separately encrypted.
//!
//! The parenthetical is the point. The object stream **is** encrypted, as a
//! stream, like every other stream in the file; the rule being stated is that
//! the strings *inside* it must not be decrypted a second time. §7.6.2 says the
//! same thing from the exclusions side (`docs/spec/pdf.md:4488`) — encryption
//! is not applied to "any strings that are inside streams such as content
//! streams and compressed object streams, **which themselves are encrypted**".
//!
//! The exemption the old comment was reaching for exists, but it names a
//! different object — §7.5.8.2 (`docs/spec/pdf.md:4077`):
//!
//! > The cross-reference stream shall not be encrypted and strings appearing in
//! > the cross-reference stream dictionary shall not be encrypted.
//!
//! A cross-reference stream is exempt. An object stream is not. The old comment
//! applied the /XRef rule to /ObjStm.
//!
//! ## Why the fallback was not a guard
//!
//! `parse_object_stream_with_decryption` skips an object it cannot parse
//! (`continue`) and returns `Ok` with whatever it recovered, so feeding it
//! ciphertext does not reliably produce an `Err` — and only an `Err` reached
//! the decrypting fallback. The one thing standing between a document and total
//! loss was whether the *ciphertext* happened to fail the pairs-section scan.
//!
//! Under AESV3 the first sixteen bytes of an encrypted stream are the CBC
//! initialisation vector, which the producer chooses freely and which
//! constrains the plaintext not at all. `DIGIT_IV` below is such an IV, sixteen
//! bytes that read as eight integers. With it the undecrypted parse accepts the
//! pairs section, fails to parse any object, returns `Ok` with an empty map,
//! and every object in the stream — catalog, page tree, page — becomes Null.
//! `OPAQUE_IV` differs in those sixteen bytes alone and recovers. That is the
//! measurement: the guard was sixteen caller-chosen bytes wide.
//!
//! ## What is not claimed
//!
//! Reports 16 corpus documents losing 100% of their text to this. That
//! was checked and **is not reproduced**: every `/Encrypt` + `/ObjStm` document
//! in the local corpus that any engine can open extracts the same character
//! count as `pdftotext`, and the documents that yield nothing yield nothing to
//! poppler too (five use the `Adobe.PubSec` handler and need a recipient's
//! private key, three carry a real user password, one is genuinely empty, two
//! have a corrupt Flate stream). The defect asserted here is the one that can
//! be demonstrated: the order was inverted against the specification and its
//! only protection was accidental.
//!
//! ## Why this test lives in `src/`
//!
//! The fixture needs AES-256-CBC under a *chosen* IV, and both
//! `encryption::aes` and the R6 key-wrapping helpers are crate-private.
//! `EncryptionWriteHandler::encrypt_stream` generates its own random IV, so it
//! cannot express the fixture. Everything else here is ordinary synthetic
//! in-code PDF bytes (CONTRIBUTING §2).

/// The text on the page, which lives in a content stream referenced only from
/// an object inside the object stream.
const SECRET: &str = "OBJSTMSECRET";

/// Sixteen bytes that parse as eight integers, used as the CBC IV. Nothing in
/// the specification forbids them; a producer with a weak random source could
/// emit any sixteen bytes, and the point is precisely that the reader must not
/// care which.
const DIGIT_IV: &[u8; 16] = b"1 0 2 5 3 9 4 12";

/// Sixteen bytes that parse as nothing. The only difference from `DIGIT_IV`.
const OPAQUE_IV: &[u8; 16] = &[0xFF; 16];

/// `/First` — the offset of the objects section within the object stream, and
/// so the length of the pairs section that the undecrypted parse misreads.
const FIRST: usize = 16;

/// How the object stream's bytes are stored.
#[derive(Clone, Copy)]
enum ObjStmStorage {
    /// In clear text, which a non-conforming producer may do and which the
    /// reader must still handle.
    Clear,
    /// Encrypted as a stream, per §7.5.7, under this IV.
    Encrypted(&'static [u8; 16]),
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// The three objects that live inside the object stream: catalog, page tree,
/// page. Nothing outside the stream names them except the cross-reference
/// stream, so losing the stream loses the document.
fn objstm_members() -> [&'static [u8]; 3] {
    [
        b"<</Type/Catalog/Pages 2 0 R>>",
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]/Contents 5 0 R\
          /Resources<</Font<</F1 4 0 R>>>>>>",
    ]
}

/// The object stream's decoded payload: a `FIRST`-byte pairs section followed
/// by the objects.
fn objstm_payload() -> Vec<u8> {
    let mut body = Vec::new();
    let mut pairs = String::new();
    for (i, member) in objstm_members().iter().enumerate() {
        pairs.push_str(&format!("{} {} ", i + 1, body.len()));
        body.extend_from_slice(member);
        body.push(b' ');
    }
    let pairs = pairs.trim_end().to_string();
    assert!(
        pairs.len() <= FIRST,
        "the pairs section is {} bytes but /First is {FIRST}; the fixture would \
         truncate its own object table",
        pairs.len()
    );
    let mut payload = pairs.into_bytes();
    payload.resize(FIRST, b' ');
    payload.extend_from_slice(&body);
    payload
}

/// How the cross-reference stream describes the object stream's members.
#[derive(Clone, Copy, PartialEq)]
enum XrefMembers {
    /// Type 2 entries naming object 6, as §7.5.8.3 (Table 18) requires.
    Compressed,
    /// Type 0 (free) entries — a producer defect seen in the wild. Nothing but
    /// the reader's object-stream recovery sweep can then find objects 1–3.
    MarkedFree,
}


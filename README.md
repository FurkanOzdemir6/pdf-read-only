# pdf-text-reader

Reads the text of PDF files. Reading only: no writing, editing, converting or drawing.

This is a changed copy of [PDFOxide](https://github.com/yfedoseev/pdf_oxide), made from version 0.3.78. **It is not the official project** and its author does not support it. The history before our commits is the original one. To take over updates of the original: `git fetch https://github.com/yfedoseev/pdf_oxide.git main`.

## Changes

- Everything that is not needed to read text is removed, and the work reading did for it.
- A panic inside the library becomes an error code. Before, it ended the host process.
- Repaired: a panic on a damaged object header with a multi-byte character.

## Use

- C interface: `include/pdf_oxide_c/pdf_oxide.h`.
- Tests: `cargo test --lib`.
- The crate still has the original name inside `Cargo.toml`. The name is a trademark (see `TRADEMARKS.md`): rename the crate before this repository or a build of it is published.

## License

MIT or Apache-2.0, as the original: `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`.

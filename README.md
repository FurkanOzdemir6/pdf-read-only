# pdf-text-reader

Reads the text of PDF files. Reading only: no writing, editing or converting. With the feature `rendering` it also turns a page into a picture, so that a scanned page can go to OCR.

This is a changed copy of [PDFOxide](https://github.com/yfedoseev/pdf_oxide), made from version 0.3.78. **It is not the official project** and its author does not support it. The history before our commits is the original one. To take over updates of the original: `git fetch https://github.com/yfedoseev/pdf_oxide.git main`.

## Changes

- Everything that is not needed to read text is removed, and the work reading did for it.
- A panic inside the library becomes an error code. Before, it ended the host process.
- Repaired: a panic on a damaged object header with a multi-byte character.

## Use

- C interface: `include/pdf_oxide_c/pdf_oxide.h`.
- Pages as pictures: build with `--features rendering` (off by default, about 4 MB bigger). Then `pdf_render_page_raw`, `pdf_get_rendered_image_data`, `pdf_rendered_image_free` and `free_bytes` are in the library. The code is the original one of version 0.3.78, without the function that writes a PDF of pictures. An internal error gives an error code here too. There is no time limit: a damaged or very complex page can take seconds.
- Tests: `cargo test --lib`, and again with `--features rendering`.
- The crate still has the original name inside `Cargo.toml`. The name is a trademark (see `TRADEMARKS.md`): rename the crate before this repository or a build of it is published.

## License

MIT or Apache-2.0, as the original: `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`.

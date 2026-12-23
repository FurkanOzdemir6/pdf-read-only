# pdf-read-only

Reads the text of PDF files. Reading only: no writing, editing or converting. With the feature `rendering` it also turns a page into a picture, so that a scanned page can go to OCR.

This is a fork of [PDFOxide](https://github.com/yfedoseev/pdf_oxide), made from version 0.3.78. **It is not the official project** and its author does not support it. The branch `main` is the original, unchanged. Our changes are on the branch `read-only`.

## Changes

- Everything that is not needed to read text is removed, and the work reading did for it.
- A panic inside the library becomes an error code. Before, it ended the host process.
- Repaired: a panic on a damaged object header with a multi-byte character.

## Use

- C interface: `include/pdf_oxide_c/pdf_oxide.h`.
- Pages as pictures: build with `--features rendering` (off by default, about 4 MB bigger). Then `pdf_render_page_raw`, `pdf_get_rendered_image_data`, `pdf_rendered_image_free` and `free_bytes` are in the library. The code is the original one of version 0.3.78, without the function that writes a PDF of pictures. An internal error gives an error code here too. There is no time limit: a damaged or very complex page can take seconds.
- Tests: `cargo test --lib`, and again with `--features rendering`.
- The package is called `pdf-read-only`. The library inside keeps the name `pdf_oxide`, as in the source files and the C functions, so that updates of the original merge with little work. The name is a trademark of its owner (see `TRADEMARKS.md`).

## Take over updates of the original

1. Press "Sync fork" on the branch `main`.
2. Merge it: `git switch read-only && git merge origin/main`.
3. Git stops at files that this fork removed and the original changed. Keep them removed: `git status --short | sed -n 's/^DU //p' | xargs -d '\n' git rm -q`.
4. Solve the conflicts that are left, look for new files that reading does not need, and run the tests.

## License

MIT or Apache-2.0, as the original: `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`.

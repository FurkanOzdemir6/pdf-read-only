# pdf-read-only

Reads the text of PDF files. Reading only: no writing, editing or converting. With the feature `rendering` it also turns a page into a picture, so that a scanned page can go to OCR.

This is a fork of [PDFOxide](https://github.com/yfedoseev/pdf_oxide), made from version 0.3.79. **It is not the official project** and its author does not support it. The branch `main` is the original, unchanged. Our changes are on the branch `read-only`.

## Changes

- Everything that is not needed to read text is removed, and the work reading did for it.
- Text that a page hides behind a clip is in the result. The original leaves it out since version 0.3.79.

## Use

- C interface: `include/pdf_oxide_c/pdf_oxide.h`.
- Pages as pictures: build with `--features rendering` (off by default, makes the program bigger). Then `pdf_render_page_raw`, `pdf_get_rendered_image_data`, `pdf_rendered_image_free` and `free_bytes` are in the library. The code is the original one of version 0.3.79, without the function that writes a PDF of pictures. An internal error gives an error code here too. There is no time limit: a damaged or very complex page can take seconds.
- Tests: `cargo test --lib`, and again with `--features rendering`.
- The package is called `pdf-read-only`. The library inside keeps the name `pdf_oxide`, as in the source files and the C functions, so that updates of the original merge with little work. The name is a trademark of its owner (see `TRADEMARKS.md`).

## Take over updates of the original

The read-only version is not merged by hand. A tool cuts it out of the new original again: it asks the Rust compiler what is unused, removes that, and repeats until nothing is left. Take a released version, here `v0.3.80` as an example:

1. Get it: `git fetch --no-tags https://github.com/yfedoseev/pdf_oxide.git refs/tags/v0.3.80:refs/tags/v0.3.80`.
2. Unpack it: `mkdir ../original && git archive v0.3.80 | tar xf - -C ../original`.
3. Cut it: `python3 tools/cut/update.py ../original`. This takes about 15 minutes on two cores. It ends with `done`, or with a list of places where a person has to decide (mostly new code that only tests use).
4. Record the original as merged: `git merge -s ours --no-commit --allow-unrelated-histories v0.3.80`.
5. Replace `src`, `tests`, `Cargo.toml`, `Cargo.lock` and `build.rs` with those of `../original`. Take `CHANGELOG.md` and `NOTICE` from there too.
6. Run the tests, compare the text of your own files with the old version, and commit.

The C functions that stay are in the list `KEEP` of `tools/cut/update.py`. To get one more function of the original, add its name there, add it to the header, and cut again.

## License

MIT or Apache-2.0, as the original: `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`.

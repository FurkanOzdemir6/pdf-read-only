#!/usr/bin/env python3
"""Makes the read-only version from an unpacked original.

  git archive v0.3.79 | tar xf - -C ORIGINAL
  python3 tools/cut/update.py ORIGINAL

ORIGINAL is changed in place. When it ends with "done", its src, tests, Cargo.toml, Cargo.lock and build.rs
are the new ones for this repository. When it ends with "open", a person has to look at the places it names.
Needs cargo and the network (or a filled cargo cache). Takes about 15 minutes on two cores.
"""
import glob, os, re, shutil, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__)) + '/'
OURS = os.path.abspath(HERE + '../..') + '/'
W = os.path.abspath(sys.argv[1]) + '/'
TARGET = os.environ.get('CARGO_TARGET_DIR', HERE + 'target') + '/'
# the C functions that stay, with all that they need
KEEP = """free_string free_bytes pdf_document_open_from_bytes pdf_document_is_encrypted pdf_document_authenticate pdf_document_get_page_count pdf_document_extract_text pdf_document_free pdf_render_page_raw pdf_get_rendered_image_data pdf_rendered_image_free pdf_oxide_set_max_ops_per_stream""".split()
# left over by circles that neither the compiler nor the names show
BY_HAND = """src/editor/dom.rs src/editor/form_fields.rs src/editor/text_patch.rs src/editor/xmp_sync.rs src/writer/barcode.rs""".split()
# the check at the end needs `rustup target add x86_64-pc-windows-gnu`
BUILD = '--no-default-features --features legacy-crypto,rendering,icc'.split()
TESTS = '--profile test --no-default-features --features legacy-crypto,rendering'.split()
ENV = dict(os.environ, CARGO_TARGET_DIR=TARGET, CARGO_INCREMENTAL='0', CARGO_PROFILE_DEV_DEBUG='0', CARGO_PROFILE_TEST_DEBUG='0')


def read(name):
    return open(W + name).read()


def write(name, text):
    open(W + name, 'w').write(text)


def cut(*args, stdin=None):
    r = subprocess.run([TARGET + 'release/cut', *args], input=stdin, capture_output=True, text=True)
    if r.returncode not in (0, 3):
        sys.exit('cut %s failed: %s' % (args[0], r.stderr[-2000:]))
    return int(r.stdout or 0), [l for l in r.stderr.splitlines() if l.startswith('open')]


def check(args):
    """cargo check: its messages, and whether it compiles"""
    r = subprocess.run(['cargo', 'check', '--lib', '--message-format=json', *args], cwd=W, env=ENV, capture_output=True, text=True)
    if not r.stdout:
        sys.exit(r.stderr[-2000:])
    return r.stdout, r.returncode == 0


def other_systems():
    """removes methods for other systems that nothing names any more: the compiler does not see them here"""
    texts = {p: open(p).read() for p in glob.glob(W + 'src/**/*.rs', recursive=True)}
    n = 0
    for p, s in texts.items():
        for m in re.finditer(r'(?m)^(?:    ///.*\n)*    #\[cfg\(.*\b(?:unix|windows|target_os)\b.*\)\]\n    (?:pub(?:\([a-z]+\))? )?fn (\w+)(?:.*\n)*?    \}\n\n?', s):
            if sum(len(re.findall(r'\b%s\b' % m[1], t)) for t in texts.values()) == 1:
                write(p[len(W):], read(p[len(W):]).replace(m[0], ''))
                n += 1
    return n


def rounds(args, names):
    """compile and cut until nothing is left to cut"""
    while True:
        messages, good = check(args)
        n, places = cut('lint', W + 'src', stdin=messages)
        k = cut('keep', W + 'src', *KEEP)[0] + other_systems() if names and not n and not places else 0
        e = cut('empty', W + 'src')[0] if names else 0
        print('cuts %d, by name %d, empty files %d, open %d' % (n, k, e, len(places)), flush=True)
        if not n and not k and not e:
            if places:
                sys.exit('\n'.join(places + ['open']))
            return good


def prepare():
    """no other packages, no parts that stay out, nothing public, and no switch that hides unused code"""
    s = read('Cargo.toml')
    s = re.sub(r'(?m)^members = .*', 'members = ["."]', s)
    s = re.sub(r'(?ms)^exclude = \[.*?\]\n', '', s, count=1)
    write('Cargo.toml', ''.join(x for x in re.split(r'(?m)^(?=\[)', s) if not re.match(r'\[\[(bench|example|test|bin)\]\]', x)))
    cut('cfg', W + 'src')

    s = read('src/ffi.rs')
    i = s.index('\nffi_handles! {')
    j = s.index('\n}\n', i)
    s = s[:i] + '''
ffi_handles! {
    PdfDocument => "PdfDocument",
    FfiRenderedImage => "FfiRenderedImage",''' + s[j:]
    i = s.index('pub extern "C" fn pdf_document_open_from_bytes(')
    j = s.index('\n}\n', i)
    f = re.sub(r'Ok\(doc\) => \{\n( *)', r'''Ok(mut doc) => {
\1// text that a page hides behind a clip is text of the file: the reader keeps it
\1doc.set_page_read_options(PageReadOptions::default().with_clipped_text(ClippedText::Keep));
\1''', s[i:j], count=1)
    assert f != s[i:j], 'pdf_document_open_from_bytes looks different now'
    s = s[:i] + f + s[j:]
    s = s.replace('use crate::document::PdfDocument;', 'use crate::document::PdfDocument;\nuse crate::page_read_options::{ClippedText, PageReadOptions};', 1)
    write('src/ffi.rs', s)
    cut('keep', W + 'src/ffi.rs', *KEEP)

    s = read('src/lib.rs')
    s = re.sub(r'(?m)^pub (?=mod )', '', s)
    s = re.sub(r'(?m)^pub\(crate\) (?=mod )', '', s)
    s = re.sub(r'(?m)^pub use ', 'pub(crate) use ', s)
    write('src/lib.rs', re.sub(r'(?m)^pub ', '', s))
    # a public C function would keep every public method of the types it names
    s = re.sub(r'(?m)^pub (?=(struct|enum|type|const|static|fn|unsafe fn|use|trait|mod)\b)', '', read('src/ffi.rs'))
    write('src/ffi.rs', re.sub(r'(?m)^pub (unsafe )?extern "C" fn', r'\1extern "C" fn', s))
    for x in 'python.rs python wasm.rs wasm_bindgen_tests.rs signatures ocr bin'.split():
        p = W + 'src/' + x
        shutil.rmtree(p) if os.path.isdir(p) else os.path.exists(p) and os.remove(p)
    for p in glob.glob(W + 'src/**/*.rs', recursive=True):
        s = open(p).read()
        t = re.sub(r'(?m)^[ \t]*#!?\[allow\(dead_code\)\].*\n', '', s)
        t = re.sub(r'(?m)^[ \t]*#!?\[cfg_attr\((not\(feature = "(signatures|ocr|test-support)"\)|not\(test\)|target_arch = "wasm32"), allow\(dead_code\)\)\].*\n', '', t)
        if t != s:
            open(p, 'w').write(t)


def mod_lines():
    """removes `mod x;` lines without a file"""
    for p in glob.glob(W + 'src/**/*.rs', recursive=True):
        s = open(p).read()
        d = os.path.dirname(p) if os.path.basename(p) in ('mod.rs', 'lib.rs') else p[:-3]

        def fix(m):
            x = d + '/' + m['n']
            return m[0] if '#[path' in m[0] or os.path.exists(x + '.rs') or os.path.exists(x + '/mod.rs') else ''
        t = re.sub(r'(?m)^(?:///.*\n|#\[.*\]\n)*(?:pub(?:\([a-z]+\))? )?mod (?P<n>\w+);\n', fix, s)
        if t != s:
            open(p, 'w').write(t)


def unused_files():
    """removes the files that the compiler does not read, but not a test file named by `#[cfg(test)] mod x;`"""
    lists = TARGET + 'debug/deps/pdf_oxide-*.d'
    for d in glob.glob(lists):
        os.remove(d)
    os.utime(W + 'src/lib.rs')
    if not check(BUILD)[1]:
        sys.exit('does not compile')
    used = {x.rstrip(':') for d in glob.glob(lists) for x in open(d).read().split() if x.startswith('src/')}
    assert used, 'no list of files from the compiler'
    for r, _, names in os.walk(W + 'src'):
        for f in names:
            p = r + '/' + f
            if p[len(W):] in used:
                continue
            test = r'#\[cfg\((test|all\(test[^\n]*)\)\]\s*(#\[[^\n]*\]\s*)*(pub(\(crate\))? )?mod %s;' % os.path.splitext(f)[0]
            if not any(os.path.exists(q) and re.search(test, open(q).read()) for q in (r + '/mod.rs', r + '.rs', r + '/lib.rs')):
                os.remove(p)
    mod_lines()


def package(ours, new):
    """our package file with the versions of the new original; the C functions are public again"""
    def of(pattern, text):
        return re.search(pattern, text)[0]
    parts = ours[ours.index('[dependencies]'):ours.index('[profile.release]')]
    old_deps, old_dev = parts[:parts.index('[features]')].split('[dev-dependencies]')
    entry = r'(?ms)^([a-z][\w-]*) = (\{.*?\}|"[^"]*")[^\n]*\n'
    theirs = {}
    for m in re.finditer(entry, new[new.index('\n[dependencies]'):new.index("\n[target.'cfg(not(target_arch")]):
        theirs.setdefault(m[1], re.sub(r'(?<=\S)  +#', ' #', m[0]))
    dev = new[new.index('[dev-dependencies]'):]
    deps = ''.join(theirs[m[1]] for m in re.finditer(entry, old_deps))
    devs = ''.join(of(r'(?m)^%s = .*\n' % m[1], dev) for m in re.finditer(entry, old_dev))
    s = ours.replace(parts, '[dependencies]\n' + deps + '\n[dev-dependencies]\n' + devs + '\n' + parts[parts.index('[features]'):])
    for line in (r'(?m)^version = .*', r'(?m)^rust-version = .*'):
        s = s.replace(of(line, s), of(line, new), 1)
    write('Cargo.toml', s)

    s = re.sub(r'(?m)^(unsafe )?extern "C" fn', r'pub \1extern "C" fn', read('src/ffi.rs'))
    write('src/ffi.rs', re.sub(r'(?m)^struct FfiRenderedImage', 'pub struct FfiRenderedImage', s))
    s = re.sub(r'(?m)^mod ffi;', 'pub mod ffi;', read('src/lib.rs'))
    i = s.index('//! ')
    j = re.search(r'(?m)^(?!//!)', s[i:]).start() + i
    s = s[:i] + '''//! Reads the text of PDF files, and with the feature `rendering` turns a page into a picture.
//! A read-only fork of PDFOxide: see README.md. The interface is the C one in [`ffi`].
''' + s[j:]
    s = s.replace('// Allow unused for tests\n', '''// fields and enum cases that only the original uses; code that only `rendering` uses
#![allow(dead_code)]
#![cfg_attr(not(feature = "rendering"), allow(unused_imports))]
// Allow unused for tests
''').replace('#![cfg_attr(test, allow(dead_code))]\n', '')
    write('src/lib.rs', s.replace('assert_eq!(NAME, "pdf_oxide")', 'assert_eq!(NAME, "pdf-read-only")'))


def tests():
    """tests about all of the original do not fit; the sample files that the other tests name come along"""
    for f, name in (('document.rs', 'test_an_erase_while_spans_are_read_is_honoured_by_the_next_read'),
                    ('ffi.rs', 'test_every_export_with_an_array_or_buffer_output_resets_it_on_a_panic'),
                    ('parser_config.rs', 'test_every_option_the_parser_ignores_says_so')):
        write('src/' + f, re.sub(r'(?m)^(    ///.*\n)*    #\[test\]\n    fn %s\(\) \{\n(.*\n)*?    \}\n\n?' % name, '', read('src/' + f)))
    write('src/ffi.rs', read('src/ffi.rs').replace('assert!(total > 400,', 'assert!(total > 10,'))
    named = {m for p in glob.glob(W + 'src/**/*.rs', recursive=True) for m in re.findall(r'tests/fixtures/[\w./-]+', open(p).read())}
    for r, _, names in os.walk(W + 'tests'):
        for f in names:
            if (r + '/' + f)[len(W):] not in named:
                os.remove(r + '/' + f)
    for r, _, _ in os.walk(W + 'tests', topdown=False):
        if not os.listdir(r):
            os.rmdir(r)


subprocess.run(['cargo', 'build', '-q', '--release', '--manifest-path', HERE + 'Cargo.toml', '--target-dir', TARGET], check=True)
original = read('Cargo.toml')
prepare()
rounds(BUILD, True)
for f in BY_HAND:
    if os.path.exists(W + f):
        os.remove(W + f)
mod_lines()
rounds(BUILD, True)
unused_files()
package(open(OURS + 'Cargo.toml').read(), original)
rounds(TESTS, False)
tests()
if not check(TESTS)[1]:
    sys.exit('open: the tests do not compile')
if not check(TESTS[2:] + ['--target', 'x86_64-pc-windows-gnu'])[1]:
    sys.exit('open: does not compile for Windows')
print('done')

//! Cuts Rust sources down to what is used. The compiler says what that is.
//!
//!   cut cfg SRC            remove what stands behind a `cfg` that is never on here (list OFF)
//!   cut keep PATH NAME...  keep only the items NAME of a file or folder, and all that these name in turn
//!   cut lint SRC           read `cargo check --message-format=json` on stdin; remove unused items and
//!                          imports, and tests, imports and impls that name something removed
//!   cut empty SRC          remove files without any item left, and their `mod` lines
//!
//! `lint` prints the number of cuts; errors it must not solve by itself go to stderr (exit code 3).
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

/// Features and settings that the read-only library does not have.
const OFF: &[&str] = &[
    "python", "wasm", "wasm-ocr", "wasm-ml", "ocr", "ocr-tract", "ocr-ort", "ocr-model-tests", "ml", "gpu", "signatures",
    "tsa-client", "barcodes", "parallel", "office", "fips", "icc-lcms2", "dev-tools", "corpus-tests",
    "debug-span-merging", "cjk-form-fonts", "cjk-render-fallback", "logging", "test-support",
];

/// The places to cut in every file, and whether exactly so.
type Cuts = BTreeMap<PathBuf, Vec<(Range<usize>, bool)>>;

#[derive(Clone, PartialEq, Debug)]
enum Kind {
    Fn,
    Type(String),
    Impl(String),
    /// a trait implementation
    For(String),
    Use,
    Leaf,
    Mod,
    Macro,
    Other,
}

struct Found {
    range: Range<usize>,
    kind: Kind,
    test: bool,
    level: usize, // the list of items it stands in
}

struct Finder {
    found: Vec<Found>,
    off: Vec<Range<usize>>,
    test: bool,
    level: usize,
    levels: usize,
}

/// Without `tests`, `test` is off. Some(false): never on. Some(true): always on. None: depends on the build.
fn cfg(meta: &syn::Meta, tests: bool) -> Option<bool> {
    let list = |l: &syn::MetaList| -> Vec<Option<bool>> {
        l.parse_args_with(syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
            .map(|p| p.iter().map(|m| cfg(m, tests)).collect())
            .unwrap_or_default()
    };
    match meta {
        syn::Meta::Path(p) if p.is_ident("docsrs") || p.is_ident("doctest") => Some(false),
        syn::Meta::Path(p) if p.is_ident("test") && !tests => Some(false),
        syn::Meta::NameValue(nv) => {
            let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = &nv.value else { return None };
            let off = nv.path.is_ident("feature") && OFF.contains(&s.value().as_str())
                || nv.path.is_ident("target_arch") && s.value() == "wasm32";
            off.then_some(false)
        },
        syn::Meta::List(l) if l.path.is_ident("not") => list(l).first().copied().flatten().map(|b| !b),
        syn::Meta::List(l) if l.path.is_ident("all") => {
            let v = list(l);
            if v.contains(&Some(false)) { Some(false) } else if v.iter().all(|x| *x == Some(true)) { Some(true) } else { None }
        },
        syn::Meta::List(l) if l.path.is_ident("any") => {
            let v = list(l);
            if v.contains(&Some(true)) { Some(true) } else if v.iter().all(|x| *x == Some(false)) { Some(false) } else { None }
        },
        _ => None,
    }
}

fn attr_cfg(attrs: &[syn::Attribute]) -> impl Iterator<Item = syn::Meta> + '_ {
    attrs.iter().filter(|a| a.path().is_ident("cfg")).filter_map(|a| a.parse_args::<syn::Meta>().ok())
}

fn is_off(attrs: &[syn::Attribute]) -> bool {
    attr_cfg(attrs).any(|m| cfg(&m, true) == Some(false))
}

fn is_test(attrs: &[syn::Attribute]) -> bool {
    attr_cfg(attrs).any(|m| cfg(&m, false) == Some(false)) || attrs.iter().any(|a| a.path().is_ident("test"))
}

fn attrs(i: &syn::Item) -> &[syn::Attribute] {
    use syn::Item::*;
    match i {
        Fn(x) => &x.attrs,
        Struct(x) => &x.attrs,
        Enum(x) => &x.attrs,
        Union(x) => &x.attrs,
        Type(x) => &x.attrs,
        Trait(x) => &x.attrs,
        Impl(x) => &x.attrs,
        Use(x) => &x.attrs,
        Mod(x) => &x.attrs,
        Const(x) => &x.attrs,
        Static(x) => &x.attrs,
        Macro(x) => &x.attrs,
        ExternCrate(x) => &x.attrs,
        ForeignMod(x) => &x.attrs,
        _ => &[],
    }
}

fn last(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        syn::Type::Reference(r) => last(&r.elem),
        _ => String::new(),
    }
}

impl Finder {
    fn add(&mut self, node: &impl Spanned, attrs: &[syn::Attribute], kind: Kind) -> bool {
        let range = node.span().byte_range();
        if is_off(attrs) {
            self.off.push(range.clone());
        }
        let test = self.test || is_test(attrs);
        self.found.push(Found { range, kind, test, level: self.level });
        test
    }
    fn inside(&mut self, test: bool, f: impl FnOnce(&mut Self)) {
        let (t, l) = (self.test, self.level);
        self.levels += 1;
        self.level = self.levels;
        self.test = test;
        f(self);
        (self.test, self.level) = (t, l);
    }
    fn leaves(&mut self, tree: &syn::UseTree, in_group: bool) {
        match tree {
            syn::UseTree::Path(p) => {
                if in_group {
                    self.add(tree, &[], Kind::Leaf);
                }
                self.leaves(&p.tree, false)
            },
            syn::UseTree::Group(g) => g.items.iter().for_each(|t| self.leaves(t, true)),
            _ if in_group => {
                self.add(tree, &[], Kind::Leaf);
            },
            _ => {},
        }
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_item(&mut self, i: &'a syn::Item) {
        use syn::Item::*;
        let kind = match i {
            Fn(_) => Kind::Fn,
            Struct(x) => Kind::Type(x.ident.to_string()),
            Enum(x) => Kind::Type(x.ident.to_string()),
            Union(x) => Kind::Type(x.ident.to_string()),
            Impl(x) => if x.trait_.is_some() { Kind::For(last(&x.self_ty)) } else { Kind::Impl(last(&x.self_ty)) },
            Use(_) => Kind::Use,
            Mod(_) => Kind::Mod,
            Macro(_) => Kind::Macro,
            _ => Kind::Other,
        };
        let test = self.add(i, attrs(i), kind);
        if let Use(u) = i {
            self.leaves(&u.tree, false);
        }
        self.inside(test, |s| visit::visit_item(s, i));
    }
    fn visit_impl_item(&mut self, i: &'a syn::ImplItem) {
        let (attrs, kind) = match i {
            syn::ImplItem::Fn(x) => (&x.attrs[..], Kind::Fn),
            syn::ImplItem::Const(x) => (&x.attrs[..], Kind::Other),
            syn::ImplItem::Type(x) => (&x.attrs[..], Kind::Other),
            _ => (&[][..], Kind::Other),
        };
        let test = self.add(i, attrs, kind);
        self.inside(test, |s| visit::visit_impl_item(s, i));
    }
    fn visit_trait_item(&mut self, i: &'a syn::TraitItem) {
        let attrs = match i {
            syn::TraitItem::Fn(x) => &x.attrs[..],
            syn::TraitItem::Const(x) => &x.attrs[..],
            _ => &[][..],
        };
        let test = self.add(i, attrs, Kind::Fn);
        self.inside(test, |s| visit::visit_trait_item(s, i));
    }
    fn visit_stmt(&mut self, s: &'a syn::Stmt) {
        let attrs = match s {
            syn::Stmt::Local(l) => &l.attrs[..],
            syn::Stmt::Macro(m) => &m.attrs[..],
            syn::Stmt::Expr(e, _) => expr_attrs(e),
            _ => &[],
        };
        if is_off(attrs) {
            self.off.push(s.span().byte_range());
        } else if is_test(attrs) {
            self.add(s, attrs, Kind::Other);
        }
        visit::visit_stmt(self, s);
    }
    fn visit_field(&mut self, f: &'a syn::Field) {
        if is_off(&f.attrs) {
            self.off.push(f.span().byte_range());
        }
        visit::visit_field(self, f);
    }
    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        if is_off(&f.attrs) {
            self.off.push(f.span().byte_range());
        }
        visit::visit_field_value(self, f);
    }
    fn visit_variant(&mut self, f: &'a syn::Variant) {
        if is_off(&f.attrs) {
            self.off.push(f.span().byte_range());
        }
        visit::visit_variant(self, f);
    }
    fn visit_arm(&mut self, f: &'a syn::Arm) {
        if is_off(&f.attrs) {
            self.off.push(f.span().byte_range());
        }
        visit::visit_arm(self, f);
    }
}

fn expr_attrs(e: &syn::Expr) -> &[syn::Attribute] {
    use syn::Expr::*;
    match e {
        Block(x) => &x.attrs,
        If(x) => &x.attrs,
        Call(x) => &x.attrs,
        MethodCall(x) => &x.attrs,
        Return(x) => &x.attrs,
        ForLoop(x) => &x.attrs,
        Match(x) => &x.attrs,
        Assign(x) => &x.attrs,
        Unsafe(x) => &x.attrs,
        Macro(x) => &x.attrs,
        _ => &[],
    }
}

fn find(path: &Path) -> (String, Finder, syn::File) {
    find_in(path, false)
}

fn find_in(path: &Path, test: bool) -> (String, Finder, syn::File) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let file = syn::parse_file(&text).unwrap_or_else(|e| panic!("{path:?}: {e} at {:?}", e.span().start()));
    let mut f = Finder { found: vec![], off: vec![], test, level: 0, levels: 0 };
    f.visit_file(&file);
    (text, f, file)
}

/// The whole lines of the range, the comma after it, and the comment lines right above it.
fn widen(text: &str, r: &Range<usize>) -> Range<usize> {
    let b = text.as_bytes();
    let (mut s, mut e) = (r.start, r.end);
    let mut n = e;
    while n < b.len() && (b[n] == b' ' || b[n] == b'\n') {
        n += 1;
    }
    if n < b.len() && b[n] == b',' {
        e = n + 1;
    }
    let line = text[..s].rfind('\n').map_or(0, |p| p + 1);
    let end = text[e..].find('\n').map_or(text.len(), |p| e + p + 1);
    let rest = text[e..end].trim();
    if text[line..s].trim().is_empty() && (rest.is_empty() || rest.starts_with("//")) {
        (s, e) = (line, end);
        while s > 0 {
            let above = text[..s - 1].rfind('\n').map_or(0, |p| p + 1);
            let l = text[above..s].trim();
            if !l.starts_with("//") || l.starts_with("//!") {
                break;
            }
            s = above;
        }
        // one blank line is enough
        if text[..s].ends_with("\n\n") && text[e..].starts_with('\n') {
            e += 1;
        }
    }
    s..e
}

fn apply(cuts: Cuts) -> usize {
    let mut n = 0;
    for (path, ranges) in cuts {
        let text = std::fs::read_to_string(&path).unwrap();
        // what the compiler names inside an import list has no `;` and is cut as it is; all else goes with its lines
        let mut wide: Vec<_> = ranges.iter().map(|(r, exact)| if *exact && !text[r.clone()].contains(';') { r.clone() } else { widen(&text, r) }).collect();
        wide.sort_by_key(|r| (r.start, r.end));
        let (mut out, mut at) = (String::new(), 0);
        for r in wide {
            if r.start >= at {
                out.push_str(&text[at..r.start]);
                n += 1;
            }
            at = at.max(r.end);
        }
        out.push_str(&text[at..]);
        std::fs::write(&path, out).unwrap();
    }
    n
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    for p in names {
        if p.is_dir() {
            files(&p, out)
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p)
        }
    }
}

fn lint(src: &Path) -> i32 {
    let mut at: BTreeMap<PathBuf, BTreeSet<(usize, usize, &str, String)>> = BTreeMap::new();
    let mut cuts = Cuts::new();
    let mut inside = Cuts::new();
    let root = src.parent().unwrap();
    for line in std::io::stdin().lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line.unwrap()) else { continue };
        let m = &v["message"];
        if v["reason"] != "compiler-message" || !v["target"]["src_path"].as_str().is_some_and(|p| p.starts_with(src.to_str().unwrap())) {
            continue;
        }
        let text = m["message"].as_str().unwrap_or("").to_string();
        let what = match (m["level"].as_str(), m["code"]["code"].as_str()) {
            (Some("error"), Some("E0407" | "E0437" | "E0438")) => "member", // not in the trait any more
            (Some("error"), _) => "error",
            (_, Some("dead_code")) if !text.contains("never read") && !text.starts_with("variant") && !text.starts_with("multiple variants") => "dead",
            (_, Some("unused_macros")) => "dead",
            (_, Some("unused_imports")) => {
                for c in m["children"].as_array().unwrap() {
                    for s in c["spans"].as_array().unwrap() {
                        if s["suggested_replacement"] == "" {
                            let r = s["byte_start"].as_u64().unwrap() as usize..s["byte_end"].as_u64().unwrap() as usize;
                            cuts.entry(root.join(s["file_name"].as_str().unwrap())).or_default().push((r, true));
                        }
                    }
                }
                continue;
            },
            _ => continue,
        };
        for s in m["spans"].as_array().unwrap() {
            if what == "member" && s["expansion"]["span"].is_object() {
                // stands in the text of a macro, which is no item
                let r = s["byte_start"].as_u64().unwrap() as usize..s["byte_end"].as_u64().unwrap() as usize;
                inside.entry(root.join(s["file_name"].as_str().unwrap())).or_default().push((r, false));
                continue;
            }
            let mut s = s;
            while s["expansion"]["span"].is_object() {
                s = &s["expansion"]["span"]; // the place where a macro is used
            }
            if s["is_primary"] == true || what == "dead" && s["label"].is_null() {
                let r = (s["byte_start"].as_u64().unwrap() as usize, s["byte_end"].as_u64().unwrap() as usize);
                at.entry(root.join(s["file_name"].as_str().unwrap())).or_default().insert((r.0, r.1, what, text.clone()));
            }
        }
    }
    // errors first: what is unused is only sure when all compiles
    let broken = !inside.is_empty() || at.values().flatten().any(|x| x.2 != "dead");
    if broken {
        cuts.clear();
        at.values_mut().for_each(|v| v.retain(|x| x.2 != "dead"));
    }
    for (path, list) in inside {
        cuts.entry(path).or_default().extend(list);
    }
    let (mut all, mut tests) = (vec![], vec![]);
    files(src, &mut all);
    all.iter().for_each(|p| collect(p, &find(p).2.items, &mut vec![], &mut vec![], &mut tests));
    let mut open = 0;
    for (path, spots) in at {
        if !path.starts_with(src) {
            continue;
        }
        let (text, f, _) = find_in(&path, tests.iter().any(|t| path.with_extension("") == *t || path.starts_with(t)));
        let line = |p: usize| text[..p].matches('\n').count() + 1;
        // a method that its trait lost goes as a whole, whatever else is wrong in it
        let lost: Vec<_> = spots.iter().filter(|x| x.2 == "member").filter_map(|x| f.found.iter().filter(|y| y.kind == Kind::Fn && y.range.start <= x.0 && x.1 <= y.range.end).min_by_key(|y| y.range.len())).map(|y| y.range.clone()).collect();
        for (s, e, what, msg) in spots {
            if what == "error" && lost.iter().any(|r| r.start <= s && e <= r.end) {
                continue;
            }
            let mut around: Vec<&Found> = f.found.iter().filter(|x| x.range.start <= s && e <= x.range.end).collect();
            around.sort_by_key(|x| x.range.len());
            let hit = match what {
                "dead" | "member" => around.iter().find(|x| x.kind != Kind::Leaf),
                _ => around.iter().find(|x| x.kind == Kind::Leaf || x.kind == Kind::Use || x.kind == Kind::Mod || x.test || matches!(x.kind, Kind::Impl(_) | Kind::For(_) | Kind::Macro))
                    // Only what the compiler called unused was cut before, so a trait impl that breaks is unused too.
                    // Any other impl is cut only for an error in its head.
                    .filter(|x| x.test || !matches!(x.kind, Kind::Impl(_)) || around[0].range == x.range)
                    .filter(|x| x.kind != Kind::Mod || around[0].range == x.range),
            };
            let Some(hit) = hit else {
                eprintln!("open: {}:{}: {}", path.display(), line(s), msg.chars().take(150).collect::<String>());
                open += 1;
                continue;
            };
            if let (Kind::For(_) | Kind::Macro, "error") = (&hit.kind, what) {
                eprintln!("impl: {}:{}: {}", path.display(), line(s), msg.chars().take(110).collect::<String>());
            }
            let list = cuts.entry(path.clone()).or_default();
            list.push((hit.range.clone(), false));
            if let (Kind::Type(name), "dead") = (&hit.kind, what) {
                list.extend(f.found.iter().filter(|x| x.level == hit.level && (x.kind == Kind::Impl(name.clone()) || x.kind == Kind::For(name.clone()))).map(|x| (x.range.clone(), false)));
            }
        }
    }
    println!("{}", apply(cuts));
    if open > 0 { 3 } else { 0 }
}

fn empty(src: &Path) -> usize {
    let mut n = 0;
    loop {
        let mut all = vec![];
        files(src, &mut all);
        let mut gone = 0;
        for p in all {
            let (_, _, file) = find(&p);
            if p.file_name().unwrap() == "lib.rs" || file.items.iter().any(|i| match i {
                    syn::Item::Use(u) => !matches!(u.vis, syn::Visibility::Inherited),
                    syn::Item::Mod(m) => !(is_test(&m.attrs) && m.content.is_some()), // tests of code that is gone
                    _ => true,
                }) {
                continue;
            }
            let is_mod = p.file_name().unwrap() == "mod.rs";
            let me = if is_mod { p.parent().unwrap().to_path_buf() } else { p.with_extension("") };
            let (dir, name) = (me.parent().unwrap(), me.file_name().unwrap().to_str().unwrap());
            for parent in [dir.join("mod.rs"), dir.with_extension("rs"), dir.join("lib.rs")] {
                if !parent.exists() {
                    continue;
                }
                let (_, _, f) = find(&parent);
                let r = f.items.iter().find_map(|i| match i {
                    syn::Item::Mod(m) if m.ident == name && m.content.is_none() => Some(i.span().byte_range()),
                    _ => None,
                });
                if let Some(r) = r {
                    apply(Cuts::from([(parent, vec![(r, false)])]));
                    break;
                }
            }
            std::fs::remove_file(&p).unwrap();
            gone += 1;
        }
        n += gone;
        if gone == 0 {
            return n;
        }
    }
}

type Words = BTreeSet<String>;

fn words(t: proc_macro2::TokenStream, out: &mut Words) {
    for t in t {
        match t {
            proc_macro2::TokenTree::Ident(i) => drop(out.insert(i.to_string())),
            proc_macro2::TokenTree::Group(g) => words(g.stream(), out),
            proc_macro2::TokenTree::Literal(l) => {
                // `serialize_with = "path::function"` and `"{NAME}"` name something too
                let l = l.to_string();
                let is_word = |c: char| c.is_alphanumeric() || c == '_';
                if l.starts_with('"') && l.trim_matches('"').chars().all(|c| is_word(c) || c == ':') {
                    out.extend(l.trim_matches('"').split("::").map(str::to_string));
                }
                out.extend(l.split('{').skip(1).map(|p| p.chars().take_while(|c| is_word(*c)).collect::<String>()));
            },
            _ => {},
        }
    }
}

/// An item, the names it goes by (none: it always stays), and the words in it.
struct Named {
    file: PathBuf,
    range: Range<usize>,
    names: Vec<String>,
    words: Words,
}

fn renames(t: &syn::UseTree, out: &mut Vec<(String, String)>) {
    match t {
        syn::UseTree::Path(p) => renames(&p.tree, out),
        syn::UseTree::Group(g) => g.items.iter().for_each(|t| renames(t, out)),
        syn::UseTree::Rename(r) => out.push((r.rename.to_string(), r.ident.to_string())),
        _ => {},
    }
}

fn collect(file: &Path, items: &[syn::Item], out: &mut Vec<Named>, as_: &mut Vec<(String, String)>, tests: &mut Vec<PathBuf>) {
    use syn::Item::*;
    for i in items {
        let names = match i {
            Use(u) => {
                renames(&u.tree, as_);
                continue;
            },
            Mod(m) => {
                if is_test(&m.attrs) {
                    let dir = if matches!(file.file_name().unwrap().to_str(), Some("mod.rs" | "lib.rs")) { file.parent().unwrap().to_path_buf() } else { file.with_extension("") };
                    tests.push(dir.join(m.ident.to_string()));
                } else if let Some((_, items)) = &m.content {
                    collect(file, items, out, as_, tests);
                }
                continue;
            },
            _ if is_test(attrs(i)) => continue,
            Fn(x) => vec![x.sig.ident.to_string()],
            Struct(x) => vec![x.ident.to_string()],
            Enum(x) => vec![x.ident.to_string()],
            Union(x) => vec![x.ident.to_string()],
            Const(x) if x.ident != "_" => vec![x.ident.to_string()],
            Static(x) => vec![x.ident.to_string()],
            Type(x) => vec![x.ident.to_string()],
            Trait(x) => vec![x.ident.to_string()],
            Impl(x) => Some(last(&x.self_ty)).filter(|n| !n.is_empty()).into_iter().collect(),
            Macro(x) => match &x.ident {
                Some(n) => vec![n.to_string()],
                // thread_local! { static A: ..; static B: ..; }
                None => {
                    let t: Vec<_> = x.mac.tokens.clone().into_iter().map(|t| t.to_string()).collect();
                    t.windows(2).filter(|w| w[0] == "static").map(|w| w[1].clone()).collect()
                },
            },
            _ => vec![],
        };
        let mut w = Words::new();
        words(quote::ToTokens::to_token_stream(i), &mut w);
        out.push(Named { file: file.to_path_buf(), range: i.span().byte_range(), names, words: w });
    }
}

/// Cuts the items that neither the functions `keep` name, nor what these name, and so on.
fn unnamed(paths: &[PathBuf], keep: &[String]) -> usize {
    let (mut items, mut as_, mut tests) = (vec![], vec![], vec![]);
    for p in paths {
        collect(p, &find(p).2.items, &mut items, &mut as_, &mut tests);
    }
    items.retain(|i| !tests.iter().any(|t| i.file.with_extension("") == *t || i.file.starts_with(t)));
    let local: Words = items.iter().filter(|i| !i.names.is_empty()).flat_map(|i| i.names.clone()).collect();
    let mut seen: Words = keep.iter().cloned().collect();
    loop {
        let before = seen.len();
        items.retain(|i| {
            // `impl Trait for Vec<..>` has no item of that name here, so it stays
            let stays = i.names.is_empty() || i.names.iter().any(|n| seen.contains(n) || !local.contains(n));
            if stays {
                seen.extend(i.words.iter().cloned());
            }
            !stays
        });
        for (new, old) in &as_ {
            if seen.contains(new) {
                seen.insert(old.clone());
            }
        }
        if seen.len() == before {
            break;
        }
    }
    let mut cuts = Cuts::new();
    for i in items {
        cuts.entry(i.file).or_default().push((i.range, false));
    }
    apply(cuts)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = std::fs::canonicalize(&a[1]).unwrap();
    match a[0].as_str() {
        "cfg" => {
            let mut all = vec![];
            files(&path, &mut all);
            let cuts = all.into_iter().map(|p| (p.clone(), find(&p).1.off.into_iter().map(|r| (r, false)).collect::<Vec<_>>())).filter(|c| !c.1.is_empty()).collect();
            println!("{}", apply(cuts));
        },
        "keep" => {
            let mut all = vec![path.clone()];
            if path.is_dir() {
                all.clear();
                files(&path, &mut all);
            }
            println!("{}", unnamed(&all, &a[2..]));
        },
        "lint" => std::process::exit(lint(&path)),
        "empty" => println!("{}", empty(&path)),
        _ => std::process::exit(64),
    }
}

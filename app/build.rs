use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

use av_bundle::texts::{self, Catalog, Used};
use oxc::allocator::Allocator;
use oxc::codegen::{Codegen, CodegenOptions, CommentOptions};
use oxc::minifier::{Minifier, MinifierOptions};
use oxc::parser::Parser;
use oxc::span::SourceType;

// ----------------------------------------------------------------------------
/// The page's layers, lowest first: a module in one of these folders imports
/// only from its own layer or a lower one, and every module but an entry is
/// in one (`av_bundle::bundle`, `architecture.md#page`).
const LAYERS: &[&str] = &["core/", "editor/", "model/", "ui/", "features/"];

// ----------------------------------------------------------------------------
/// The app's own catalogs, each with every key English has
/// (`localization.md#catalogs`); a language from outside may lack some.
const OWN_LANGUAGES: &[&str] = &["en", "de", "es"];

// ----------------------------------------------------------------------------
/// The page source `path` under `static_dir`, ASCII-only
/// (`architecture.md#ascii`).
fn read_source(static_dir: &Path, path: &str) -> Result<String, String> {
    let text = fs::read_to_string(static_dir.join(path)).map_err(|e| e.to_string())?;
    for (row, line) in text.lines().enumerate() {
        if let Some((col, c)) = line.chars().enumerate().find(|(_, c)| !c.is_ascii()) {
            return Err(format!(
                "line {}, column {}: {c:?} (U+{:04X}) isn't ASCII; write it as an escape \
                 (architecture.md#ascii)",
                row + 1,
                col + 1,
                c as u32
            ));
        }
    }
    Ok(text)
}

// ----------------------------------------------------------------------------
/// `read_source` for a file the page can't do without: a problem fails the
/// build.
fn source(static_dir: &Path, path: &str) -> String {
    read_source(static_dir, path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

// ----------------------------------------------------------------------------
/// The bundle of the module `entry` under `static_dir` and the modules it
/// imports; a problem fails the build, each one listed.
fn bundle(static_dir: &Path, entry: &str) -> av_bundle::Bundle {
    av_bundle::bundle(entry, LAYERS, |path| read_source(static_dir, path))
        .unwrap_or_else(|problems| bundle_failed(&problems))
}

// ----------------------------------------------------------------------------
/// The page's modules' `problems`, listed; the build fails.
fn bundle_failed(problems: &[String]) -> ! {
    for problem in problems {
        eprintln!("{problem}");
    }
    panic!("the page's modules failed to bundle (development.md#the-bundled-page)");
}

// ----------------------------------------------------------------------------
/// `html` with its module script `tag` replaced by `js`, inlined. A
/// `</script` in `js` (in a string) would end the inline script early, so it
/// becomes `<\/script`, which means the same in a string.
fn inline_script(html: &str, tag: &str, js: &str) -> String {
    assert!(html.contains(tag), "the page has no {tag}");
    let js = js.replace("</script", r"<\/script");
    html.replace(tag, &format!("<script>\n{js}\n</script>"))
}

// ----------------------------------------------------------------------------
fn process_javascript(source: &str) -> String {
    let allocator = Allocator::default();

    // The bundle is a classic script, as the page includes it: parsed as a
    // module, the minifier drops 'use strict' and mangles top-level names on
    // the assumption that block-level functions stay in their blocks.
    let result = Parser::new(&allocator, source, SourceType::script()).parse();

    if !result.diagnostics.is_empty() {
        eprintln!("JavaScript syntax errors:");

        for diagnostic in &result.diagnostics {
            eprintln!("{diagnostic:?}");
        }

        panic!("JavaScript syntax check failed");
    }

    if result.fatal_error {
        panic!("JavaScript parser encountered a fatal error");
    }

    if env::var("PROFILE").as_deref() == Ok("release") {
        let mut program = result.program;

        let minifier = Minifier::new(MinifierOptions::default()).minify(&allocator, &mut program);

        Codegen::new()
            .with_options(CodegenOptions {
                minify: true,
                comments: CommentOptions::disabled(),
                ..Default::default()
            })
            .with_scoping(minifier.scoping)
            .build(&program)
            .code
    } else {
        source.to_owned()
    }
}

// ----------------------------------------------------------------------------
fn process_css(source: &str) -> String {
    if env::var("PROFILE").as_deref() == Ok("release") {
        av_bundle::css::minify(source)
    } else {
        source.to_owned()
    }
}

// ----------------------------------------------------------------------------
/// `html` with its stylesheet links replaced by one inlined `<style>` where
/// the first one was, with the CSS of the linked files in the order they
/// are linked: the cascade order (`architecture.md#css`).
fn inline_styles(static_dir: &Path, html: &str) -> String {
    let href_of = |line: &str| {
        line.trim()
            .strip_prefix("<link rel=\"stylesheet\" href=\"")?
            .strip_suffix("\">")
            .map(str::to_owned)
    };
    let mut css = String::new();
    let mut page = String::new();
    let mut style_at = None;
    for line in html.split_inclusive('\n') {
        match href_of(line) {
            Some(href) => {
                let text = source(static_dir, &href);
                if href != "css/tokens.css" {
                    let lines = av_bundle::css::color_literals(&text);
                    assert!(
                        lines.is_empty(),
                        "{href}: a color of its own on line {lines:?}; colors are the tokens' \
                         (architecture.md#css)"
                    );
                }
                css.push_str(&text);
                style_at.get_or_insert(page.len());
            }
            None => page.push_str(line),
        }
    }
    let at = style_at.expect("index.html links no stylesheet");
    page.insert_str(at, &format!("<style>\n{}\n</style>\n", process_css(&css)));
    page
}

// ----------------------------------------------------------------------------
/// The icons, `icons/*.svg` under `static_dir` (Fluent UI System Icons), as
/// one hidden SVG of symbols (`av_bundle::icons::sprite`); a problem with
/// them or with the references of `sources` fails the build.
fn icon_sprite(static_dir: &Path, sources: &[&str]) -> String {
    let mut files: Vec<PathBuf> = fs::read_dir(static_dir.join("icons"))
        .expect("app/static has no icons folder")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "svg"))
        .collect();
    files.sort();
    let icons: Vec<(String, String)> = files
        .iter()
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let svg = source(static_dir, &format!("icons/{name}.svg"));
            (name, svg)
        })
        .collect();
    av_bundle::icons::sprite(&icons, sources)
        .unwrap_or_else(|problems| panic!("{}", problems.join("\n")))
}

// ----------------------------------------------------------------------------
/// Write `bytes` to `out_dir` as `name`, compressed as zlib, for the exe to
/// embed (`embedded.rs`).
fn write_compressed(out_dir: &Path, name: &str, bytes: &[u8]) {
    let level = 10; // the most miniz_oxide has
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(bytes, level);
    fs::write(out_dir.join(name), compressed).unwrap();
}

// ----------------------------------------------------------------------------
/// The page, `index.html` with its CSS, its icons (those its sources and the
/// shipped blueprints name) and the bundle of `app.js` inlined, and what the
/// bundle's modules import (`page-deps.txt`); the catalogs the bundle's texts
/// come from (`build_texts`); and the markdown selftest with its own bundle
/// (`markdown.md#testing`), which opens from disk. All are written to
/// `out_dir`, the page also compressed (`index.html.z`), as the exe has it.
/// An export no module of the two bundles imports fails the build.
fn build_pages(root: &Path, out_dir: &Path) {
    let static_dir = root.join("static");

    let index = source(&static_dir, "index.html");
    let html = inline_styles(&static_dir, &index);

    let page = bundle(&static_dir, "app.js");
    fs::write(out_dir.join("page-deps.txt"), page.graph.to_string()).unwrap();
    let blueprints = blueprints(root);
    build_texts(root, out_dir, &index, &page.js, &blueprints);
    let mut sources = vec![index.as_str(), page.js.as_str()];
    sources.extend(blueprints.iter().map(String::as_str));
    let sprite = icon_sprite(&static_dir, &sources);
    assert!(html.contains("<body>\n"), "index.html has no <body>");
    let html = html.replacen("<body>\n", &format!("<body>\n{sprite}"), 1);
    let html = inline_script(
        &html,
        "<script type=\"module\" src=\"./app.js\"></script>",
        &process_javascript(&page.js),
    );
    write_compressed(out_dir, "index.html.z", html.as_bytes());
    fs::write(out_dir.join("index.html"), html).unwrap();

    let selftest = bundle(&static_dir, "editor/markdown.selftest.js");
    let html = source(&static_dir, "editor/markdown.selftest.html");
    let html = inline_script(
        &html,
        "<script type=\"module\" src=\"./markdown.selftest.js\"></script>",
        &process_javascript(&selftest.js),
    );
    fs::write(out_dir.join("markdown.selftest.html"), html).unwrap();

    let unused = av_bundle::unused_exports(&[&page.graph, &selftest.graph]);
    if !unused.is_empty() {
        bundle_failed(&unused);
    }
    println!("cargo:rerun-if-changed=static");
    println!("cargo:rerun-if-changed=blueprints");
}

// ----------------------------------------------------------------------------
/// How a catalog addresses the user, in its language's own word, and a
/// sentence in that form: what the host lists a language's forms by
/// (`texts.rs`).
const FORM: &str = "language.form";
const FORM_SAYS: &str = "language.form_says";

// ----------------------------------------------------------------------------
/// The catalogs (`app/texts/*.json`, `localization.md`), checked against the
/// keys the page's markup `html` and script `js`, the host's sources and the
/// shipped `blueprints` use; a problem fails the build, each one listed.
/// Written to `out_dir` as `texts.rs`, which `texts.rs` includes: each
/// language's texts over English's as JSON, compressed in a file of its own
/// (`de.json.z`), and of a formal catalog only its own, which the host lays
/// over its language's (`texts::read`).
fn build_texts(root: &Path, out_dir: &Path, html: &str, js: &str, blueprints: &[String]) {
    let (english, catalogs) = read_catalogs(root);
    check_texts(root, html, js, blueprints, &english, &catalogs);
    write_catalogs(out_dir, &english, &catalogs);
    println!("cargo:rerun-if-changed=texts");
    println!("cargo:rerun-if-changed=src");
}

// ----------------------------------------------------------------------------
/// English's catalog, and the others by their language; every one of
/// `OWN_LANGUAGES` is there.
fn read_catalogs(root: &Path) -> (Catalog, Vec<Catalog>) {
    let mut catalogs = Vec::new();
    for entry in fs::read_dir(root.join("texts")).expect("app has no texts folder") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let language = path.file_stem().unwrap().to_string_lossy().into_owned();
            let json = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            let catalog = Catalog::parse(&language, &json)
                .unwrap_or_else(|e| panic!("app/texts/{language}.json: {e}"));
            catalogs.push(catalog);
        }
    }
    catalogs.sort_by(|a, b| a.language.cmp(&b.language));
    for own in OWN_LANGUAGES {
        assert!(
            catalogs.iter().any(|catalog| catalog.language == *own),
            "app/texts has no {own}.json (localization.md#catalogs)"
        );
    }
    let at = catalogs.iter().position(|c| c.language == "en").unwrap();
    let english = catalogs.remove(at);
    (english, catalogs)
}

// ----------------------------------------------------------------------------
/// Check the catalogs against the keys used (`build_texts`), or fail the build.
fn check_texts(
    root: &Path,
    html: &str,
    js: &str,
    blueprints: &[String],
    english: &Catalog,
    catalogs: &[Catalog],
) {
    // The host fills the markup's marks in the whole page, the bundle in it
    // too (`page::html`).
    assert!(
        !js.contains(" data-t=") && !js.contains(" data-t-"),
        "the page's script has a data-t mark, which the host would fill in (localization.md#page)"
    );
    let mut page = texts::page_keys(js).unwrap_or_else(|problems| failed(&problems));
    page.extend(texts::html_keys(html).unwrap_or_else(|problems| failed(&problems)));
    let mut used = Used {
        page,
        host: BTreeSet::new(),
    };
    for path in rust_files(&root.join("src")) {
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let host = texts::host_keys(&text);
        used.page.extend(host.page);
        used.host.extend(host.host);
    }
    for yaml in blueprints {
        used.host.extend(texts::blueprint_keys(yaml));
    }
    used.host.extend([FORM, FORM_SAYS].map(str::to_string));
    let problems = texts::check(english, catalogs, OWN_LANGUAGES, &used);
    if !problems.is_empty() {
        failed(&problems);
    }
}

// ----------------------------------------------------------------------------
/// Write the catalogs to `out_dir`, compressed, and `texts.rs`, their table.
fn write_catalogs(out_dir: &Path, english: &Catalog, catalogs: &[Catalog]) {
    // A language's formal catalog (`de.formal.json`) holds the texts that
    // address the user; the rest are its language's.
    let mut rows = String::new();
    for catalog in std::iter::once(english).chain(catalogs) {
        let file = format!("app/texts/{}.json", catalog.language);
        let (language, formal) = match catalog.language.split_once('.') {
            Some((language, "formal")) => (language, true),
            Some(_) => {
                panic!("{file}: only a formal catalog is named so (localization.md#catalogs)")
            }
            None => (catalog.language.as_str(), false),
        };
        let base = catalogs.iter().find(|base| base.language == language);
        let whole = match (formal, base) {
            (false, _) => catalog.over(english),
            (true, Some(base)) => catalog.over(&base.over(english)),
            (true, None) => panic!("{file}: there is no app/texts/{language}.json"),
        };
        assert!(
            !formal || catalog.plain(FORM).is_some(),
            "{file}: no \"{FORM}\", what its language calls the formal address"
        );
        let embedded = if formal { catalog } else { &whole };
        let name = format!("{}.json.z", catalog.language);
        write_compressed(out_dir, &name, embedded.to_json().as_bytes());
        let json = format!("include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}\"))");
        rows.push_str(&format!(
            "    Catalog {{ language: {language:?}, formal: {formal}, form: {:?}, says: {:?}, json: {json} }},\n",
            whole.plain(FORM).unwrap_or_default(),
            whole.plain(FORM_SAYS).unwrap_or_default(),
        ));
    }
    let out = format!("pub static CATALOGS: &[Catalog] = &[\n{rows}];\n");
    fs::write(out_dir.join("texts.rs"), out).unwrap();
}

// ----------------------------------------------------------------------------
/// The catalogs' `problems`, listed; the build fails.
fn failed(problems: &[String]) -> ! {
    for problem in problems {
        eprintln!("{problem}");
    }
    panic!("the app's texts fail their check (localization.md#check)");
}

// ----------------------------------------------------------------------------
/// The `.rs` files under `dir`, its folders' too.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    files
}

// ----------------------------------------------------------------------------
/// The shipped blueprints' texts (`app/blueprints`), which name their icons.
fn blueprints(root: &Path) -> Vec<String> {
    let mut texts = Vec::new();
    for entry in fs::read_dir(root.join("blueprints")).expect("app has no blueprints folder") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "yaml") {
            texts.push(fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")));
        }
    }
    texts
}

// ----------------------------------------------------------------------------
/// The sample vault, the files of `app/sample` in one compressed file
/// (`sample.z`), each as `<length> <path>\n` and its bytes (`sample.rs`).
fn pack_sample(root: &Path, out_dir: &Path) {
    let sample = root.join("sample");
    let mut packed = Vec::new();
    for path in files_under(&sample) {
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let name = path.strip_prefix(&sample).unwrap();
        let name = name.to_str().unwrap().replace('\\', "/");
        packed.extend_from_slice(format!("{} {name}\n", bytes.len()).as_bytes());
        packed.extend_from_slice(&bytes);
    }
    write_compressed(out_dir, "sample.z", &packed);
    println!("cargo:rerun-if-changed=sample");
}

// ----------------------------------------------------------------------------
/// The files under `dir`, its folders' too, in the same order on every PC.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{dir:?}: {e}"))
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    let under = |path: PathBuf| {
        if path.is_dir() {
            files_under(&path)
        } else {
            vec![path]
        }
    };
    paths.into_iter().flat_map(under).collect()
}

// ----------------------------------------------------------------------------
/// The manifest's version (`res/avelor.exe.manifest`, `assemblyIdentity`),
/// which the resource compiler takes as it is: the workspace's with `.0`,
/// or the build fails (`development.md#ci`).
fn check_manifest(root: &Path) {
    let path = root.join("res/avelor.exe.manifest");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let identity = text
        .split_once("<assemblyIdentity")
        .and_then(|(_, rest)| rest.split_once("/>"))
        .map(|(identity, _)| identity)
        .expect("res/avelor.exe.manifest has no assemblyIdentity");
    let version = identity
        .split_once("version=\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(version, _)| version)
        .expect("res/avelor.exe.manifest's assemblyIdentity has no version");
    let want = format!("{}.0", env::var("CARGO_PKG_VERSION").unwrap());
    assert!(
        version == want,
        "res/avelor.exe.manifest: assemblyIdentity's version is {version}, not {want}, the \
         workspace's version (development.md#ci)"
    );
}

// ----------------------------------------------------------------------------
/// The resource compiler's macros for `avelor.rc`'s VERSIONINFO: the
/// version's numbers, and its text, which the compiler can't make of them.
fn version_macros() -> Vec<String> {
    let part = |name: &str| env::var(format!("CARGO_PKG_VERSION_{name}")).unwrap();
    vec![
        format!("VERSION_MAJOR={}", part("MAJOR")),
        format!("VERSION_MINOR={}", part("MINOR")),
        format!("VERSION_PATCH={}", part("PATCH")),
        format!(
            "VERSION_TEXT=\"{}\"",
            env::var("CARGO_PKG_VERSION").unwrap()
        ),
    ]
}

// ----------------------------------------------------------------------------
/// A release build for Linux links without unwind tables: a panic there ends
/// the process (`panic = "abort"`), so nothing reads them. The compiler's
/// `force-unwind-tables=no` doesn't do it: with `lto`, the standard library's
/// setting, which wants them, wins for the whole program.
fn drop_unwind_tables(root: &Path) {
    let release = env::var("PROFILE").as_deref() == Ok("release");
    if release && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        let script = root.join("res/no-unwind.ld");
        println!("cargo:rustc-link-arg-bins=-Wl,-T,{}", script.display());
    }
}

// ----------------------------------------------------------------------------
fn main() {
    println!("cargo:rerun-if-changed=avelor.rc");
    println!("cargo:rerun-if-changed=res");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    build_pages(&root, &out_dir);
    pack_sample(&root, &out_dir);
    check_manifest(&root);

    let _ = embed_resource::compile("avelor.rc", version_macros());
    static_vcruntime::metabuild();
    drop_unwind_tables(&root);
}

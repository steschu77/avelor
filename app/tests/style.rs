// A rule, `// ----`, above every function and type, tests too, so that each
// is seen where it begins (architecture.md#conventions). A function without a
// body and what stands inside a function have none. The sources are formatted
// (`cargo fmt`): what holds an item is indented less.

use std::fs;
use std::path::Path;

/// How far a rule goes, whatever its indentation.
const WIDTH: usize = 79;

// ----------------------------------------------------------------------------
#[test]
fn a_rule_is_above_every_function_and_type() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for dir in ["app/src", "app/tests", "crates"] {
        walk(root, dir, &mut files);
    }
    files.push("app/build.rs".to_string());
    files.sort();
    let mut found = Vec::new();
    for file in &files {
        let text = fs::read_to_string(root.join(file)).unwrap();
        let missing = missing(&text.replace("\r\n", "\n"));
        found.extend(missing.iter().map(|line| format!("{file}:{line}")));
    }
    assert!(files.len() > 100, "only {} sources found", files.len());
    assert!(
        found.is_empty(),
        "without a rule above, `// ` and dashes up to column {WIDTH}:\n{}",
        found.join("\n")
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_missing_rule_is_found() {
    let rule = format!("// {}\n", "-".repeat(WIDTH - 3));
    let inner = format!("    // {}\n", "-".repeat(WIDTH - 7));
    let cases = [
        ("fn a() {}\n".to_string(), vec![1]),
        (format!("{rule}fn a() {{}}\n"), vec![]),
        (
            format!("{rule}/// A.\n#[derive(\n    Debug,\n)]\nstruct A;\n"),
            vec![],
        ),
        (format!("{rule}\nfn a() {{}}\n"), vec![3]),
        ("// ----------------\nfn short() {}\n".to_string(), vec![2]),
        ("impl A {\n    fn a() {}\n}\n".to_string(), vec![2]),
        (format!("impl A {{\n{inner}    fn a() {{}}\n}}\n"), vec![]),
        (
            format!("{rule}fn a() {{\n    fn inside() {{}}\n}}\n"),
            vec![],
        ),
        (
            format!("{rule}fn a(\n    b: u8,\n) {{\n    struct Inside;\n}}\n"),
            vec![],
        ),
        (
            "impl<T> A<T>\nwhere\n    T: B,\n{\n    fn a() {}\n}\n".to_string(),
            vec![5],
        ),
        (
            "unsafe extern \"system\" {\n    fn a();\n}\n".to_string(),
            vec![],
        ),
        (
            "const A: &str = \"\nfn in_a_string() {}\n\";\n".to_string(),
            vec![],
        ),
        (
            "const A: &str = r#\"\"\nfn in_a_string() {}\n\"#;\n".to_string(),
            vec![],
        ),
    ];
    for (text, lines) in cases {
        assert_eq!(missing(&text), lines, "{text}");
    }
}

// ----------------------------------------------------------------------------
/// The lines, from 1, of the functions and types in `text` without a rule.
fn missing(text: &str) -> Vec<usize> {
    let quoted = in_strings(text);
    let lines: Vec<&str> = text.split('\n').collect();
    (0..lines.len())
        .filter(|&i| !quoted[i] && is_item(&lines, i) && held(&lines, &quoted, i))
        .filter(|&i| !ruled(&lines, i))
        .map(|i| i + 1)
        .collect()
}

// ----------------------------------------------------------------------------
/// Whether a function with a body or a type begins at line `i`.
fn is_item(lines: &[&str], i: usize) -> bool {
    match keyword(lines[i]) {
        "struct" | "enum" | "trait" => true,
        "fn" => lines[i..]
            .iter()
            .find(|line| line.ends_with(['{', '}', ';']))
            .is_some_and(|line| !line.ends_with(';')),
        _ => false,
    }
}

// ----------------------------------------------------------------------------
/// The word that says what the item on `line` is: what comes before it, `pub`
/// and the like, left out.
fn keyword(line: &str) -> &str {
    let mut words = line.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let before = match word {
            "async" | "unsafe" | "pub" => true,
            "const" => matches!(words.peek(), Some(&("fn" | "unsafe" | "async"))),
            "extern" => {
                words.next_if(|next| next.starts_with('"')).is_some() && {
                    matches!(words.peek(), Some(&"fn"))
                }
            }
            _ => word.starts_with("pub("),
        };
        if !before {
            let end = word.find(|c: char| !c.is_alphanumeric());
            return &word[..end.unwrap_or(word.len())];
        }
    }
    ""
}

// ----------------------------------------------------------------------------
/// Whether the item at line `i` stands in a file, a module, an impl or a
/// trait, not in a function.
fn held(lines: &[&str], quoted: &[bool], i: usize) -> bool {
    let code = |j: &usize| {
        let line = lines[*j].trim_start();
        !quoted[*j] && !line.is_empty() && !line.starts_with("//")
    };
    let inner = indent(lines[i]);
    let Some(opens) = (0..i)
        .rev()
        .filter(code)
        .find(|&j| indent(lines[j]) < inner)
    else {
        return true;
    };
    // A head of several lines ends in `{` or `) -> T {`: its first line.
    let ends_a_head = |line: &str| line == "{" || line.starts_with([')', '>']) || line == "where";
    let head = (0..=opens)
        .rev()
        .filter(code)
        .filter(|&j| indent(lines[j]) == indent(lines[opens]))
        .find(|&j| !ends_a_head(lines[j].trim_start()));
    head.is_some_and(|j| matches!(keyword(lines[j]), "impl" | "trait" | "mod" | "extern"))
}

// ----------------------------------------------------------------------------
/// Whether a rule is above the comments and attributes of the item at line
/// `i`.
fn ruled(lines: &[&str], i: usize) -> bool {
    let rule = format!(
        "{}// {}",
        " ".repeat(indent(lines[i])),
        "-".repeat(WIDTH - 3 - indent(lines[i]))
    );
    let mut in_attribute = false;
    for line in lines[..i].iter().rev() {
        if *line == rule {
            return true;
        }
        let text = line.trim_start();
        in_attribute = (in_attribute || matches!(text, ")]" | "]")) && !text.starts_with("#[");
        if !in_attribute && !text.starts_with("//") && !text.starts_with("#[") {
            return false;
        }
    }
    false
}

// ----------------------------------------------------------------------------
fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

// ----------------------------------------------------------------------------
/// For each line of `text`, whether it begins inside a string.
fn in_strings(text: &str) -> Vec<bool> {
    let mut lines = vec![false];
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let raw = rest.strip_prefix('r').map(|r| r.trim_start_matches('#'));
        let (len, string) = match raw {
            Some(quote) if quote.starts_with('"') => {
                let hashes = rest.len() - 1 - quote.len();
                let end = format!("\"{}", "#".repeat(hashes));
                let body = &quote[1..];
                let len = body.find(&end).map_or(body.len(), |at| at + end.len());
                (hashes + 2 + len, true)
            }
            _ if first == '"' => (quoted_len(rest, '"'), true),
            // A character, not a lifetime.
            _ if first == '\'' && is_char(rest) => (quoted_len(rest, '\''), false),
            _ if rest.starts_with("//") => (rest.find('\n').unwrap_or(rest.len()), false),
            // A whole word, so that no `r` at its end begins a raw string.
            _ if first.is_alphanumeric() || first == '_' => {
                let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
                (end.unwrap_or(rest.len()), false)
            }
            _ => (first.len_utf8(), false),
        };
        let breaks = rest[..len].matches('\n').count();
        lines.extend(std::iter::repeat_n(string, breaks));
        rest = &rest[len..];
    }
    lines
}

// ----------------------------------------------------------------------------
/// Whether the `'` that `rest` begins with is a character's.
fn is_char(rest: &str) -> bool {
    let mut chars = rest.chars().skip(1);
    chars.next() == Some('\\') || chars.next() == Some('\'')
}

// ----------------------------------------------------------------------------
/// How long the literal is that `rest` begins with, up to its `quote`.
fn quoted_len(rest: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, c) in rest.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return at + c.len_utf8();
        }
    }
    rest.len()
}

// ----------------------------------------------------------------------------
/// The sources below `dir` in `root`, by their paths from there.
fn walk(root: &Path, dir: &str, files: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(dir)).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{dir}/{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            walk(root, &path, files);
        } else if path.ends_with(".rs") {
            files.push(path);
        }
    }
}

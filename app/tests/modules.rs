// The host's modules form no cycle (architecture.md#ownership): a module of
// app/src, a file there with the folder of its name, uses another by a
// `crate::` path. Comments and tests don't count.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::Path;

/// `app` holds every feature's state, `commands` names every feature's
/// commands and `protocol` runs them, and the features use all three; `main` only declares the modules,
/// `testing` is for tests.
const HUBS: [&str; 5] = ["app", "commands", "protocol", "main", "testing"];

const TESTS: &str = "#[cfg(test)]\nmod tests {";

/// A module -> the modules it uses, each with the first file that does.
type Uses = BTreeMap<String, BTreeMap<String, String>>;

// ----------------------------------------------------------------------------
#[test]
fn the_hosts_modules_form_no_cycle() {
    let files = sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    let found = cycles(&uses(&files));
    assert!(
        found.is_empty(),
        "modules that use each other, each use with its file:\n{}",
        found.join("\n")
    );
}

// ----------------------------------------------------------------------------
#[test]
fn each_cycle_is_found() {
    let found = |files: &[(&str, &str)]| {
        let files: Vec<_> = files
            .iter()
            .map(|(file, text)| (file.to_string(), text.to_string()))
            .collect();
        cycles(&uses(&files))
    };

    let two = [
        ("bank.rs", "use crate::watches;\n"),
        ("watches.rs", "mod folders;\n"),
        (
            "watches/folders.rs",
            "fn a() {\n    crate::bank::read();\n}\n",
        ),
    ];
    assert_eq!(
        found(&two),
        ["bank -> watches (bank.rs) -> bank (watches/folders.rs)"]
    );

    let three = [
        ("a.rs", "use crate::{\n    x::{c, Y},\n    b::Z,\n};\n"),
        ("b.rs", "use crate::c::d;\n"),
        ("c.rs", "use crate::a;\n"),
        ("x.rs", ""),
    ];
    assert_eq!(found(&three), ["a -> b (a.rs) -> c (b.rs) -> a (c.rs)"]);

    let apart = [
        ("a.rs", "use crate::b;\nuse crate::c;\n"),
        ("b.rs", "use crate::a;\n"),
        ("c.rs", "use crate::a;\n"),
    ];
    assert_eq!(
        found(&apart),
        ["a -> b (a.rs) -> a (b.rs)", "c -> a (c.rs) -> c (a.rs)"]
    );

    let none = [
        ("a.rs", "use crate::b;\nuse crate::app::App;\n"),
        ("app.rs", "use crate::a;\n"),
        (
            "b.rs",
            "// crate::a\n/// `crate::a`\nuse crate::b::c;\n\n#[cfg(test)]\nmod tests {\n    use crate::a;\n}\n",
        ),
        ("b/tests.rs", "use crate::a;\n"),
    ];
    assert_eq!(found(&none), [""; 0]);
}

// ----------------------------------------------------------------------------
/// Every module's uses of another, the hubs left out.
fn uses(files: &[(String, String)]) -> Uses {
    let modules: BTreeSet<&str> = files
        .iter()
        .map(|(file, _)| module(file))
        .filter(|m| !HUBS.contains(m))
        .collect();
    let mut uses = Uses::new();
    for (file, text) in files {
        let own = module(file);
        if !modules.contains(own) || file.ends_with("/tests.rs") || file.contains("/tests/") {
            continue;
        }
        for name in named(&code(text)) {
            if name != own && modules.contains(name.as_str()) {
                uses.entry(own.to_string())
                    .or_default()
                    .entry(name)
                    .or_insert_with(|| file.clone());
            }
        }
    }
    uses
}

// ----------------------------------------------------------------------------
/// The shortest cycle of each module that is in none named before.
fn cycles(uses: &Uses) -> Vec<String> {
    let mut told = BTreeSet::new();
    let mut out = Vec::new();
    for start in uses.keys() {
        if told.contains(start) {
            continue;
        }
        if let Some(way) = way_round(uses, start) {
            let mut line = start.clone();
            for pair in way.windows(2) {
                line += &format!(" -> {} ({})", pair[1], uses[pair[0]][pair[1]]);
            }
            told.extend(way.into_iter().cloned());
            out.push(line);
        }
    }
    out
}

// ----------------------------------------------------------------------------
/// The shortest way from `start` along the uses back to it, both ends named.
fn way_round<'a>(uses: &'a Uses, start: &'a String) -> Option<Vec<&'a String>> {
    let mut from: BTreeMap<&String, &String> = BTreeMap::new();
    let mut todo = VecDeque::from([start]);
    while let Some(at) = todo.pop_front() {
        for next in uses.get(at).into_iter().flat_map(|used| used.keys()) {
            if next == start {
                let mut way = vec![start, at];
                while way[way.len() - 1] != start {
                    way.push(from[way[way.len() - 1]]);
                }
                way.reverse();
                return Some(way);
            }
            if !from.contains_key(next) {
                from.insert(next, at);
                todo.push_back(next);
            }
        }
    }
    None
}

// ----------------------------------------------------------------------------
/// `watches/folders.rs` and `watches.rs` are `watches`.
fn module(file: &str) -> &str {
    let first = file.split('/').next().unwrap_or(file);
    first.strip_suffix(".rs").unwrap_or(first)
}

// ----------------------------------------------------------------------------
/// `text` without its comments and its tests.
fn code(text: &str) -> String {
    let text = text.split(TESTS).next().unwrap_or(text);
    text.lines()
        .map(|line| line.split("//").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
}

// ----------------------------------------------------------------------------
/// The names right after `crate::`, each of a group's.
fn named(code: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for (at, path) in code.match_indices("crate::") {
        let rest = &code[at + path.len()..];
        if !rest.starts_with('{') {
            names.insert(word(rest));
            continue;
        }
        let mut depth = 0;
        for (i, c) in rest.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            if depth == 1 && (c == '{' || c == ',') {
                names.insert(word(rest[i + 1..].trim_start()));
            }
        }
    }
    names
}

// ----------------------------------------------------------------------------
fn word(text: &str) -> String {
    text.chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

// ----------------------------------------------------------------------------
/// Every source below `src`, its path from there and its text, in order.
fn sources(src: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    walk(src, "", &mut files);
    files.sort();
    files
}

// ----------------------------------------------------------------------------
fn walk(src: &Path, dir: &str, files: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(src.join(dir)).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{dir}{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            walk(src, &format!("{path}/"), files);
        } else if path.ends_with(".rs") {
            let text = fs::read_to_string(entry.path()).unwrap();
            files.push((path, text.replace("\r\n", "\n")));
        }
    }
}

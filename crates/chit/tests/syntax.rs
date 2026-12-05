//! The highlighting golden file: what chit's own reader makes of every chit
//! in the repo (`syntax::highlight`), kept in `tests/syntax/expected.json`.
//! Every highlighter (the CodeMirror editor, highlight.js for the book) is
//! tested against that file, so a change to the language makes this test
//! fail until the file is regenerated, and then theirs fail until they follow.
//!
//! The corpus is `tests/syntax/cases/` (every syntax form, written for this)
//! plus every `.chit` under `crates/` and `docs/`. After an intended change:
//! `INSTA_UPDATE=always cargo test -p chit --test syntax`, then run the
//! grammar tests (`tools/check-grammars.sh`).

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Every `.chit` under `dir`, as paths from the repo root.
fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        let name = e.file_name();
        if p.is_dir() {
            if !matches!(name.to_str(), Some("node_modules" | "target" | "pkg")) {
                walk(root, &p, out);
            }
        } else if p.extension().is_some_and(|x| x == "chit") {
            out.push(
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

fn corpus() -> Vec<String> {
    let root = repo();
    let mut files = Vec::new();
    walk(&root, &root.join("crates"), &mut files);
    walk(&root, &root.join("docs"), &mut files);
    files.sort();
    files
}

/// The golden file: `{ "path": [[line, [from, to, "kind"], …], …], … }`:
/// for each file, one row per source line that has tokens, so a diff shows
/// which lines changed. Lines count from 1, columns in UTF-16 units from 0.
fn golden() -> String {
    let root = repo();
    let mut s = String::from("{\n");
    let files = corpus();
    for (i, f) in files.iter().enumerate() {
        let src = std::fs::read_to_string(root.join(f)).unwrap();
        let toks = chit::highlight(&src);
        s += &format!("  {}: [", serde_json::to_string(f).unwrap());
        let mut line = 0;
        for h in &toks {
            if h.line != line {
                s += if line == 0 { "\n    [" } else { "],\n    [" };
                s += &h.line.to_string();
                line = h.line;
            }
            s += &format!(", [{}, {}, \"{}\"]", h.from, h.to, h.kind.as_str());
        }
        s += if toks.is_empty() { "]" } else { "]\n  ]" };
        s += if i + 1 < files.len() { ",\n" } else { "\n" };
    }
    s += "}\n";
    s
}

#[test]
fn highlighting_golden_is_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/syntax/expected.json");
    let new = golden();
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    if old == new {
        return;
    }
    if std::env::var("INSTA_UPDATE").is_ok_and(|v| v == "always") {
        std::fs::write(&path, new).unwrap();
        return;
    }
    let stale: Vec<String> = {
        let parse = |s: &str| {
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(s)
                .unwrap_or_default()
        };
        let (a, b) = (parse(&old), parse(&new));
        let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
        keys.sort();
        keys.dedup();
        keys.into_iter()
            .filter(|k| a.get(*k) != b.get(*k))
            .cloned()
            .collect()
    };
    panic!(
        "crates/chit/tests/syntax/expected.json is out of date for {stale:?}.\n\
         If the language changed on purpose: `INSTA_UPDATE=always cargo test -p chit --test syntax`, \
         review the diff, then make every highlighter follow (`tools/check-grammars.sh`)."
    );
}

#[test]
fn corpus_has_every_form() {
    // The hand-written cases must keep every kind in play.
    let golden = golden();
    for kind in [
        "comment",
        "angleBracket",
        "tagName",
        "attributeName",
        "operator",
        "string",
        "atom",
        "variableName",
        "escape",
    ] {
        assert!(
            golden.contains(&format!("\"{kind}\"")),
            "no `{kind}` anywhere in the corpus"
        );
    }
}

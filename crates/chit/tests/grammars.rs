//! Every highlighter (the CodeMirror editor's tokenizer, highlight.js for the
//! book, the VS Code extension's TextMate grammar) must agree with chit's
//! reader on every chit in the repo: their Node tests in
//! `crates/chit-wasm/editor` compare them with the golden file that
//! `tests/syntax.rs` keeps. Run here so `cargo test` can't forget them.
//!
//! Without `node` this warns and passes; with `node` but no `npm ci` in that
//! folder it fails. `tools/check-grammars.sh` installs and runs them, for CI.

use std::io::Write;
use std::path::Path;
use std::process::Command;

#[test]
fn grammars_follow_the_reader() {
    let editor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../chit-wasm/editor");
    if Command::new("node").arg("--version").output().is_err() {
        // Straight to stderr, past the test harness's capture, so it's seen.
        let _ = writeln!(
            std::io::stderr(),
            "warning: `node` isn't installed, so the highlighters (CodeMirror, highlight.js, TextMate) weren't checked \
             against chit's reader. Install Node and run tools/check-grammars.sh."
        );
        return;
    }
    // Every dev dependency installed, or the tests can't run.
    let package: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(editor.join("package.json")).unwrap())
            .unwrap();
    let missing: Vec<&String> = package["devDependencies"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|name| {
            !editor
                .join("node_modules")
                .join(name)
                .join("package.json")
                .is_file()
        })
        .collect();
    assert!(
        missing.is_empty(),
        "the highlighter tests need their packages: run `npm ci` in crates/chit-wasm/editor \
         (or tools/check-grammars.sh). Missing: {missing:?}"
    );
    let out = Command::new("node")
        .args(["--test", "tests/"])
        .current_dir(&editor)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "a highlighter disagrees with chit's reader (crates/chit-wasm/editor: `npm test`):\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

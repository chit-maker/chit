//! What the generated summary pages must be: `summary.html` opens from disk with nothing from
//! elsewhere and links only to pages the book builds, and `language.md` is plain Markdown that
//! links only to pages that are there.
//! Whether the committed docs match the code is `chit docs --check` (`just lint book`), not a test.

use std::path::Path;

#[test]
fn summary_is_self_contained() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let page = crate::docs::summary::page(&docs, &crate::Options::default());
    // No fonts, scripts or pictures from elsewhere: it's opened from disk.
    for bad in ["<script", "<link", "@import", "url(", "src=\"http"] {
        assert!(!page.contains(bad), "summary.html has `{bad}`");
    }
    // Every relative link goes to a page the book builds: `x.html` from an
    // `x.md` that's there and in the book's sidebar.
    let sidebar = std::fs::read_to_string(docs.join("SUMMARY.md")).unwrap();
    for href in page
        .split("href=\"")
        .skip(1)
        .map(|h| &h[..h.find('"').unwrap()])
    {
        if let Some(id) = href.strip_prefix('#') {
            assert!(page.contains(&format!("id=\"{id}\"")), "no section {href}");
            continue;
        }
        let file = href.split('#').next().unwrap();
        let source = file
            .strip_suffix(".html")
            .map(|f| format!("{f}.md"))
            .unwrap_or_else(|| panic!("summary.html links to `{href}`, not a page of the book"));
        assert!(
            docs.join(&source).exists() && sidebar.contains(&format!("]({source})")),
            "summary.html links to `{href}`, which the book doesn't build"
        );
    }
}

#[test]
fn plain_summary_is_plain() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let page = crate::docs::plain::page(&docs, &crate::Options::default());
    // Markdown only: no HTML tags outside code, and no pictures.
    let mut in_code = false;
    for line in page.lines().skip(1) {
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        let prose: String = line.split('`').step_by(2).collect();
        assert!(
            in_code
                || !(prose.contains("<div")
                    || prose.contains("<img")
                    || prose.contains("<a ")
                    || prose.contains("![")),
            "language.md has HTML or a picture: {line}"
        );
    }
    // Every relative link goes to a page that's there.
    for link in page.split("](").skip(1).map(|l| &l[..l.find(')').unwrap()]) {
        if link.starts_with("http") {
            continue;
        }
        let file = link.split('#').next().unwrap();
        assert!(
            docs.join(file).exists(),
            "language.md links to `{link}`, which isn't there"
        );
    }
}

/// Each feature's reference text (`<name>.md` in its folder) isn't empty,
/// has only the sections the reference reads, and each option heading in
/// them names one of its options, so no detail is written and then never
/// shown.
#[test]
fn feature_texts_name_their_options() {
    for f in crate::features::Registry::v1().all() {
        let doc = f.doc();
        assert!(
            !doc.trim().is_empty(),
            "{}.md is empty: its reference page would say nothing",
            f.name()
        );
        let mut section = "";
        for line in doc.lines() {
            if let Some(t) = line.strip_prefix("## ") {
                assert!(
                    [
                        "Options in detail",
                        "Options for other tags",
                        "Native or raster"
                    ]
                    .contains(&t),
                    "{}.md has a section `{t}` the reference doesn't read",
                    f.name()
                );
                section = t;
            } else if let Some(n) = line.strip_prefix("### ") {
                let known = match section {
                    "Options in detail" => f.options().iter().any(|o| o.name == n),
                    "Options for other tags" => f.provides().iter().any(|p| p.opt.name == n),
                    _ => false,
                };
                assert!(
                    known,
                    "{}.md has `### {n}` under `{section}`, which isn't one of its options there",
                    f.name()
                );
            }
        }
    }
}

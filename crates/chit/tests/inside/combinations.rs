//! Every feature's examples, placed inside every kind of container, to catch
//! problems that come from features meeting rather than from any one of
//! them: crashes, the same problem reported twice, and output wider than
//! the paper. New features are covered automatically through their examples.
//!
//! The snapshot is one line per combination: what printed native and raster,
//! and any problems the combination adds over the example on its own.
//! A problem here usually belongs to the core (how blocks measure, nest or
//! seal); fix it there and add a core test.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use crate::layout::Piece;
use crate::{Files, Options};

/// Where an example can be put. `@@` is replaced by the example.
const CONTAINERS: &[(&str, &str)] = &[
    ("alone", "@@"),
    ("box", "{box}\n@@\n{/box}"),
    ("narrow-box", "{box width=16}\n@@\n{/box}"),
    (
        "auto-cell",
        "{table auto|1}\n{row}{cell}@@{/cell}{cell}x{/cell}{/row}\n{/table}",
    ),
    (
        "share-cell",
        "{table 1|1 border=single lines=all}\n{row}{cell}x{/cell}{cell}@@{/cell}{/row}\n{/table}",
    ),
    ("row", "{row 1|1}{cell}@@{/cell}{cell}x{/cell}{/row}"),
    (
        "layered-box",
        "{box}{front}{draw line x1=0 y1=0 x2=100% y2=100%}{/front}\n@@\n{/box}",
    ),
    ("center", "{center}\n@@\n{/center}"),
    ("big", "{big}\n@@\n{/big}"),
    ("wrap-justify", "{wrap justify}\n@@\n{/wrap}"),
    (
        "macro-body",
        "{def holder &body}{box border=rounded}\n{$body}\n{/box}{/def}\n{holder}\n@@\n{/holder}",
    ),
    (
        "nested",
        "{box}\n{table 1|1}\n{row}{cell}@@{/cell}{cell}x{/cell}{/row}\n{/table}\n{/box}",
    ),
];

fn examples() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/features");
    let mut folders: Vec<&str> = crate::features::Registry::v1()
        .all()
        .iter()
        .map(|f| f.folder())
        .collect();
    folders.sort();
    folders.dedup();
    let mut out = Vec::new();
    for f in folders {
        let dir = root.join(f).join("examples");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|x| x == "chit"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for p in files {
            out.push((
                format!("{f}/{}", p.file_stem().unwrap().to_string_lossy()),
                p,
            ));
        }
    }
    out
}

/// The options for an example in `dir`, with its feature's `printer.toml`
/// if it has one, as its own tests use.
fn options(dir: &Path) -> Options {
    let mut o = Options {
        now: Some(chrono::DateTime::parse_from_rfc3339("2026-11-23T19:05:00+09:30").unwrap()),
        files: Files::anywhere(Some(dir.to_path_buf())),
        ..Options::default()
    };
    let own = dir.parent().unwrap().join("printer.toml");
    if own.is_file() {
        o.printer = crate::Printer::load(&own).unwrap();
    }
    o
}

#[test]
fn every_example_in_every_container() {
    let mut report = String::new();
    let mut failures = Vec::new();
    for (name, path) in examples() {
        let src = std::fs::read_to_string(&path).unwrap();
        let mut opts = options(path.parent().unwrap());
        opts.params = crate::features::example_params(&path).unwrap();
        let width = opts.printer.width_dots;
        // Problems the example has on its own aren't the combination's.
        let alone: BTreeMap<String, usize> = codes(&crate::compile(&src, &opts).diags);
        report += &format!("{name}\n");
        for (cname, tmpl) in CONTAINERS {
            let chit_src = tmpl.replace("@@", src.trim_end());
            let what = format!("{name} in {cname}");
            let out = match catch_unwind(AssertUnwindSafe(|| crate::compile(&chit_src, &opts))) {
                Ok(o) => o,
                Err(e) => {
                    let msg = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    failures.push(format!("{what}: crashed: {msg}"));
                    report += &format!("  {cname:<12} CRASH\n");
                    continue;
                }
            };
            // The same problem, at the same place, reported twice.
            let mut seen = BTreeMap::new();
            for d in &out.diags {
                let key = (d.code.id, d.span.line, d.span.col, d.message.clone());
                if seen.insert(key, ()).is_some() {
                    failures.push(format!(
                        "{what}: reported twice: {} {}",
                        d.code.id, d.message
                    ));
                }
            }
            // Nothing wider than the paper.
            for p in &out.pieces {
                let w = match p {
                    Piece::Line(l) => l.content_width(),
                    Piece::Pic { bmp, .. } => bmp.w,
                    Piece::Native(n) => n.fallback.w,
                    _ => 0,
                };
                if w > width {
                    failures.push(format!("{what}: {w} dots wide, paper is {width}"));
                }
            }
            let native = out.plan.iter().filter(|s| s.how == "native").count();
            let raster = out.plan.iter().filter(|s| s.how == "raster").count();
            let mut added: Vec<String> = Vec::new();
            for (code, n) in codes(&out.diags) {
                let before = alone.get(&code).copied().unwrap_or(0);
                if n > before {
                    added.push(if n - before > 1 {
                        format!("{code}×{}", n - before)
                    } else {
                        code
                    });
                }
            }
            report += &format!(
                "  {cname:<12} {native} native, {raster} raster{}\n",
                if added.is_empty() {
                    String::new()
                } else {
                    format!("; adds {}", added.join(" "))
                }
            );
        }
    }
    insta::with_settings!({ snapshot_path => concat!(env!("CARGO_MANIFEST_DIR"), "/tests/combinations"), prepend_module_to_snapshot => false }, {
        insta::assert_snapshot!("combinations", report);
    });
    assert!(
        failures.is_empty(),
        "{} problem(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn codes(diags: &[crate::diag::Diag]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for d in diags {
        *m.entry(format!("{}:{}", d.level.as_str(), d.code.id))
            .or_insert(0) += 1;
    }
    m
}

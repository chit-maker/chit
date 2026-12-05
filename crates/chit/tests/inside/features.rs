//! Every feature's `examples/` and `tests/` chits, compiled and checked
//! against two snapshots kept next to them in `snapshots/`: a readable
//! listing of the ESC/POS bytes (with the plan and any problems), and a PNG
//! of the printout.
//!
//! After an intended change: `INSTA_UPDATE=always cargo test`, then review
//! the snapshot diffs.

use std::path::{Path, PathBuf};

use crate::{Config, PrinterFrom};

fn chits(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "chit"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// The caller's settings for a test, as `chit compile` would get them: the
/// time fixed; printer settings `<name>.toml` next to the chit, else the
/// folder's `printer.toml`, else the default printer; parameters from
/// `<name>.json`, as `--param` would give them; and the switches in
/// `<name>.switches`, written as the command line writes them (`--safe
/// --files pics --raw --strict`), folders relative to the test. URLs stay
/// off, as the library has them: a test never fetches.
fn config(chit: &Path, feature_dir: &Path) -> Config {
    let dir = chit.parent().unwrap();
    let own = chit.with_extension("toml");
    let shared = feature_dir.join("printer.toml");
    let mut c = Config {
        printer: [own, shared]
            .into_iter()
            .find(|p| p.is_file())
            .map_or(PrinterFrom::Default, PrinterFrom::Path),
        base: Some(dir.to_path_buf()),
        now: Some("2026-11-23T19:05:00+09:30".into()),
        params: crate::features::example_params(chit).unwrap(),
        ..Config::default()
    };
    let text = std::fs::read_to_string(chit.with_extension("switches")).unwrap_or_default();
    let mut words = text.split_whitespace();
    while let Some(w) = words.next() {
        match w {
            "--safe" => c.safe = true,
            "--strict" => c.strict = true,
            "--strictest" => c.strictest = true,
            "--raw" | "--no-raw" => c.raw = Some(w == "--raw"),
            "--urls" | "--no-urls" => c.urls = Some(w == "--urls"),
            "--param-sources" | "--no-param-sources" => {
                c.param_sources = Some(w == "--param-sources")
            }
            "--no-files" => c.folders = Some(Vec::new()),
            "--files" => c
                .folders
                .get_or_insert_with(Vec::new)
                .push(dir.join(words.next().expect("--files needs a folder"))),
            _ => panic!("{}: unknown switch `{w}`", chit.display()),
        }
    }
    c
}

fn run_folder(feature_dir: &Path) -> usize {
    let mut n = 0;
    for kind in ["examples", "tests"] {
        let dir = feature_dir.join(kind);
        for path in chits(&dir) {
            let name = format!("{}-{}", kind, path.file_stem().unwrap().to_string_lossy());
            let src = std::fs::read_to_string(&path).unwrap();
            let opts = config(&path, feature_dir)
                .options()
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let out = crate::compile(&src, &opts);
            let mut report = String::new();
            report += "== plan\n";
            for s in &out.plan {
                report += &format!(
                    "{} {}{}\n",
                    s.how,
                    s.what,
                    if s.why().is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", s.why())
                    }
                );
            }
            report += "== problems\n";
            for d in &out.diags {
                // The same text `chit check` prints, so hints and positions are reviewed too.
                // Paths are shown relative to the test, so snapshots don't depend on where the repo is.
                let mut d = d.clone();
                if let Some(f) = &d.span.file {
                    if let Ok(rel) = Path::new(f).strip_prefix(&dir) {
                        d.span.file = Some(rel.to_string_lossy().into_owned());
                    }
                }
                report += &d.render(if d.span.file.is_none() {
                    Some(&src)
                } else {
                    None
                });
            }
            report += "== bytes\n";
            report += &crate::disasm::describe_for(&out.bytes, &opts.printer);
            report += "\n";
            // No blank lead at the top (`preview_lead`), so the pictures start at the first line.
            let png = crate::preview::png(
                &out.bytes,
                &crate::Printer {
                    preview_lead: false,
                    ..opts.printer.clone()
                },
            );
            insta::with_settings!({
                snapshot_path => feature_dir.join("snapshots"),
                prepend_module_to_snapshot => false,
                omit_expression => true,
                input_file => &path,
            }, {
                insta::assert_snapshot!(name.clone(), report);
                insta::assert_binary_snapshot!(&format!("{name}-png.png"), png);
            });
            n += 1;
        }
    }
    n
}

#[test]
fn every_feature() {
    // Each feature says which folder it lives in; features that are part of
    // another share its folder.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/features");
    let mut folders: Vec<&str> = crate::features::Registry::v1()
        .all()
        .iter()
        .map(|f| f.folder())
        .collect();
    folders.sort();
    folders.dedup();
    let mut total = 0;
    for f in &folders {
        let dir = root.join(f);
        assert!(dir.join("mod.rs").is_file(), "no feature folder `{f}`");
        total += run_folder(&dir);
    }
    assert!(total > 0, "no feature examples found");
    // And every folder belongs to a feature, so none is skipped.
    for e in std::fs::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
    {
        let name = e.file_name().to_string_lossy().into_owned();
        assert!(
            folders.contains(&name.as_str()),
            "`src/features/{name}` isn't any feature's folder"
        );
    }
}

#[test]
fn modes() {
    // The modes with a reference page of their own, each in its folder in
    // `src/modes/`; and every folder there is one of them.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/modes");
    let mut folders: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    folders.sort();
    for name in &folders {
        assert!(
            run_folder(&root.join(name)) > 0,
            "no examples or tests in `src/modes/{name}`"
        );
    }
    // The pages are the generator's, so only it knows them.
    #[cfg(feature = "docs")]
    {
        let mut pages: Vec<&str> = crate::modes::MODE_PAGES.iter().map(|p| p.name).collect();
        pages.sort();
        assert_eq!(
            pages, folders,
            "the mode pages and the folders in `src/modes/`"
        );
    }
}

#[test]
fn core() {
    // The core's own tests don't depend on any feature.
    run_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/core"));
}

#[test]
fn fonts() {
    // Outline fonts from the printer settings (`tests/fonts/printer.toml`,
    // pointing at the repo's `fonts/`).
    run_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fonts"));
}

#[test]
fn languages() {
    // Right-to-left and joined writing, with the repo's Hebrew and Arabic
    // fonts (`tests/languages/printer.toml`).
    run_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/languages"));
}

#[test]
fn codepages() {
    // Code pages from the printer settings (`tests/codepages/printer.toml`,
    // or a test's own `.toml`).
    run_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/codepages"));
}

#[test]
fn doublebyte() {
    // The printer's own Chinese, Japanese and Korean characters, from the
    // printer settings' `double_byte` (`tests/doublebyte/printer.toml`, or
    // a test's own `.toml`).
    run_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/doublebyte"));
}

#[test]
fn showcase() {
    // Whole chits that use many features together.
    run_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/showcase"));
}

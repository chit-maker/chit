//! The example printer settings in the repo's `printers/`: each loads with
//! no problems, every font it names is there, and a small chit compiles
//! with it without a word.

use std::path::{Path, PathBuf};

use chit::FontSource;
use chit::{Options, Printer};

fn printers() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../printers");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no settings files in {}", dir.display());
    files
}

/// A bit of everything a receipt has: a drawn font, a drawn box (a native
/// one warns on a printer whose lines don't join), a leader, a code page
/// character, a barcode and a QR code, a cut; and the printer's own
/// Chinese or Japanese where it has some.
fn chit_for(p: &Printer) -> String {
    let cjk = match p.double_byte.map(|d| d.name()) {
        Some("gbk") => "奶茶{leader}¥18\n",
        Some("shift_jis") => "ラーメン{leader}¥980\n",
        _ => "",
    };
    format!(
        "{{center}}{{font=display}}Corner Cafe{{/font}}{{/center}}\n\
         {{box raster=always title=\"Table 4\"}}\nFlat white{{leader}}€4.50\n{cjk}{{/box}}\n\
         {{barcode CC-117}}\n{{qr https://example.com}}\n{{cut}}\n"
    )
}

#[test]
fn every_example_printer_loads_and_compiles_a_chit() {
    for path in printers() {
        let name = path.file_name().unwrap().to_string_lossy();
        let p = Printer::load(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(p.notes.is_empty(), "{name}: {:?}", p.notes);
        assert!(
            !p.fonts.fallback.is_empty() || !p.fonts.faces.is_empty(),
            "{name}: no fonts"
        );
        let dir = path.parent().unwrap();
        for (font, src) in &p.fonts.faces {
            let files = match src {
                FontSource::Path(f) => vec![f],
                FontSource::Files { regular, bold } => {
                    std::iter::once(regular).chain(bold).collect()
                }
            };
            for f in files {
                assert!(
                    dir.join(f).is_file(),
                    "{name}: font `{font}`: no file {}",
                    f.display()
                );
            }
        }
        let src = chit_for(&p);
        let out = chit::compile(
            &src,
            &Options {
                printer: p,
                ..Options::default()
            },
        );
        assert!(out.diags.is_empty(), "{name}: {:?}", out.diags);
        assert!(!out.bytes.is_empty(), "{name}");
    }
}

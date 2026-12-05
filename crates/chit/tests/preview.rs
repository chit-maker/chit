//! The preview read straight from ESC/POS, as the proxy shows other
//! senders' bytes: each `tests/preview/tests/*.bin` is a `{-- sentence --}`
//! line saying what it checks, then the bytes, read with
//! `tests/preview/printer.toml` or the test's own `<name>.toml`. Two snapshots in
//! `tests/preview/snapshots/`: the preview's notes and a listing of the
//! bytes, and the PNG.
//!
//! After an intended change: `INSTA_UPDATE=always cargo test --test preview`,
//! then review the snapshot diffs.

use std::path::Path;

#[test]
fn preview() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/preview");
    // No blank lead at the top (`preview_lead`), so the pictures start at the first line.
    let printer = chit::Printer {
        preview_lead: false,
        ..chit::Printer::load(&root.join("printer.toml")).unwrap()
    };
    let mut files: Vec<_> = std::fs::read_dir(root.join("tests"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "bin"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no preview tests found");
    for path in files {
        let all = std::fs::read(&path).unwrap();
        let start = all
            .iter()
            .position(|&b| b == b'\n')
            .expect("a `{-- sentence --}` line first")
            + 1;
        assert!(
            all.starts_with(b"{--"),
            "{}: the first line must be `{{-- sentence --}}`",
            path.display()
        );
        let data = &all[start..];
        // A test's own `<name>.toml` replaces the folder's printer settings.
        let own = path.with_extension("toml");
        let own = own.is_file().then(|| chit::Printer {
            preview_lead: false,
            ..chit::Printer::load(&own).unwrap()
        });
        let printer = own.as_ref().unwrap_or(&printer);
        let preview = chit::preview(data, printer);
        let mut report = String::from("== notes\n");
        for d in &preview.notes {
            report += &d.render(None);
        }
        report += "== bytes\n";
        report += &chit::disassemble(data, printer);
        report += "\n";
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        insta::with_settings!({
            snapshot_path => root.join("snapshots"),
            prepend_module_to_snapshot => false,
            omit_expression => true,
            input_file => &path,
        }, {
            insta::assert_snapshot!(name.clone(), report);
            insta::assert_binary_snapshot!(&format!("{name}-png.png"), preview.png());
        });
    }
}

/// The DataMatrix symbols the preview draws from `datamatrix.bin` decode
/// to the data that was sent.
#[test]
fn datamatrix_decodes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/preview");
    let printer = chit::Printer::load(&root.join("printer.toml")).unwrap();
    let all = std::fs::read(root.join("tests/datamatrix.bin")).unwrap();
    let start = all.iter().position(|&b| b == b'\n').unwrap() + 1;
    let image = chit::preview(&all[start..], &printer).image;
    let got: Vec<String> = symbols(&image)
        .iter()
        .map(|s| String::from_utf8(decode_matrix(s)).unwrap())
        .collect();
    assert_eq!(
        got,
        ["chit DataMatrix 2026", "chit", "ABC-123", "0123456789"]
    );
}

/// Each run of inked rows in `image`, cropped to its ink.
fn symbols(image: &chit::Bitmap) -> Vec<chit::Bitmap> {
    let inked = |y: usize| (0..image.w).any(|x| image.get(x, y));
    let mut out = Vec::new();
    let mut y = 0;
    while y < image.h {
        if !inked(y) {
            y += 1;
            continue;
        }
        let top = y;
        while y < image.h && inked(y) {
            y += 1;
        }
        let band = image.crop(0, top, image.w, y - top);
        let (x0, y0, w, h) = band.ink_bounds().unwrap();
        out.push(band.crop(x0, y0, w, h));
    }
    out
}

/// A DataMatrix's data, read back from its dots: the module size is the
/// first black run of its top row (the dotted edge starts black, one module).
fn decode_matrix(b: &chit::Bitmap) -> Vec<u8> {
    let m = (0..b.w).take_while(|&x| b.get(x, 0)).count();
    let (cols, rows) = (b.w / m, b.h / m);
    let pixels: Vec<bool> = (0..rows)
        .flat_map(|r| (0..cols).map(move |c| (r, c)))
        .map(|(r, c)| b.get(c * m + m / 2, r * m + m / 2))
        .collect();
    datamatrix::DataMatrix::decode(&pixels, cols).expect("decodes")
}

/// Text, cut, text, cut: each piece starts with `blade_gap_mm` of blank
/// (14 mm, 112 dots), and the paper ends at the last cut. With
/// `preview_lead` off, as the docs and the other tests draw, there's none.
#[test]
fn blade_gap_lead() {
    let data = b"\x1b@A\n\x1dVB\x00A\n\x1dVB\x00";
    let lead = chit::preview(data, &chit::Printer::default());
    let tight = chit::preview(
        data,
        &chit::Printer {
            preview_lead: false,
            ..chit::Printer::default()
        },
    );
    let line = tight.cuts[0];
    assert_eq!(tight.cuts, [line, 2 * line]);
    assert_eq!(lead.cuts, [112 + line, 2 * (112 + line)]);
    assert_eq!(lead.image.h, lead.cuts[1]);
}

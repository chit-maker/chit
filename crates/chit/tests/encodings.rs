//! Chit files, includes and printer settings written in any encoding or
//! with any line ends read as the same chit: the same bytes as the UTF-8
//! file with LF, and a warning only where chit had to guess.

use chit::{codes, Encoding, Files, Options, Printer, Source, Strictness};

/// A chit with letters outside ASCII, blank lines and a `{br}`, so line
/// ends and letters both show in the bytes.
const MENU: &str =
    "{center}{bold}Café{/bold}{/center}\nTea{leader}€4.50\n\n\nCake{br}Crème\n{rule}\n";

fn utf16(s: &str, be: bool, bom: bool) -> Vec<u8> {
    let mut v = Vec::new();
    for u in bom.then_some(0xFEFF).into_iter().chain(s.encode_utf16()) {
        v.extend(if be { u.to_be_bytes() } else { u.to_le_bytes() });
    }
    v
}

fn windows_1252(s: &str) -> Vec<u8> {
    let (b, _, bad) = encoding_rs::WINDOWS_1252.encode(s);
    assert!(!bad);
    b.into_owned()
}

/// Every way of writing `text` that chit reads without a word.
fn certain(text: &str) -> Vec<(&'static str, Vec<u8>)> {
    let crlf = text.replace('\n', "\r\n");
    let cr = text.replace('\n', "\r");
    vec![
        ("UTF-8", text.as_bytes().to_vec()),
        (
            "UTF-8 with a BOM",
            [b"\xEF\xBB\xBF", text.as_bytes()].concat(),
        ),
        ("CRLF", crlf.clone().into_bytes()),
        ("CR", cr.into_bytes()),
        ("UTF-16LE with a BOM", utf16(text, false, true)),
        ("UTF-16BE with a BOM", utf16(text, true, true)),
        ("UTF-16LE", utf16(text, false, false)),
        ("UTF-16BE", utf16(text, true, false)),
        ("UTF-16LE CRLF", utf16(&crlf, false, true)),
    ]
}

fn compile_bytes(bytes: &[u8], mut opts: Options) -> chit::Output {
    let src = opts.read_chit(bytes);
    chit::compile(&src, &opts)
}

#[test]
fn every_certain_way_of_writing_a_chit_prints_the_same() {
    let want = chit::compile(MENU, &Options::default());
    assert!(want.diags.is_empty(), "{:?}", want.diags);
    for (how, bytes) in certain(MENU) {
        let out = compile_bytes(&bytes, Options::default());
        assert!(out.diags.is_empty(), "{how}: {:?}", out.diags);
        assert_eq!(out.bytes, want.bytes, "{how}");
    }
}

#[test]
fn text_given_as_a_string_with_lone_crs_prints_the_same() {
    let want = chit::compile(MENU, &Options::default());
    let out = chit::compile(&MENU.replace('\n', "\r"), &Options::default());
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    assert_eq!(out.bytes, want.bytes);
}

#[test]
fn windows_1252_is_read_with_a_warning_where_it_starts() {
    let want = chit::compile(MENU, &Options::default());
    let opts = Options {
        file_name: Some("menu.chit".into()),
        ..Options::default()
    };
    let out = compile_bytes(&windows_1252(MENU), opts.clone());
    assert_eq!(out.bytes, want.bytes);
    let [d] = &out.diags[..] else {
        panic!("{:?}", out.diags)
    };
    assert_eq!(
        (d.code, d.span.file.as_deref(), d.span.line, d.span.col),
        (codes::NOT_UTF8, Some("menu.chit"), 1, 18)
    );
    // It's a warning, so the strictest caller refuses it.
    let strictest = compile_bytes(
        &windows_1252(MENU),
        Options {
            strictness: Strictness::Strictest,
            ..opts
        },
    );
    assert!(strictest.refused && strictest.bytes.is_empty());
}

#[test]
fn problems_keep_their_places_whatever_the_line_ends() {
    let src = "a\n\n{centre}x{/centre}\n";
    for (how, bytes) in certain(src) {
        let out = compile_bytes(&bytes, Options::default());
        let d = out
            .diags
            .iter()
            .find(|d| d.code == codes::UNKNOWN_TAG)
            .unwrap_or_else(|| panic!("{how}: {:?}", out.diags));
        assert_eq!((d.span.line, d.span.col), (3, 1), "{how}");
    }
}

#[test]
fn an_encoding_given_reads_the_chit_and_its_includes_without_a_word() {
    let cyrillic = "Привет{br}{include part.chit}\n";
    let part = "Чай{leader}4.50\n";
    let utf8 = Options {
        files: Files::anywhere(Some(".".into())),
        source: Source::memory([("part.chit", part.as_bytes().to_vec())]),
        ..Options::default()
    };
    let want = chit::compile(cyrillic, &utf8);
    assert!(want.diags.is_empty(), "{:?}", want.diags);
    let cp1251 = |s: &str| encoding_rs::WINDOWS_1251.encode(s).0.into_owned();
    let opts = Options {
        encoding: Some(Encoding::for_label("cp1251").unwrap()),
        source: Source::memory([("part.chit", cp1251(part))]),
        ..utf8.clone()
    };
    let out = compile_bytes(&cp1251(cyrillic), opts);
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    assert_eq!(out.bytes, want.bytes);
    // A UTF-16 include is still found from its mark when an encoding is given.
    let opts = Options {
        encoding: Some(Encoding::for_label("cp1251").unwrap()),
        source: Source::memory([("part.chit", utf16(part, false, true))]),
        ..utf8
    };
    assert_eq!(compile_bytes(&cp1251(cyrillic), opts).bytes, want.bytes);
}

#[test]
fn shift_jis_given() {
    let jp = "{center}こんにちは{/center}\n";
    let want = chit::compile(jp, &Options::default());
    let sjis = encoding_rs::SHIFT_JIS.encode(jp).0.into_owned();
    let out = compile_bytes(
        &sjis,
        Options {
            encoding: Some(Encoding::for_label("shift_jis").unwrap()),
            ..Options::default()
        },
    );
    assert_eq!(out.bytes, want.bytes);
    assert!(
        out.diags
            .iter()
            .all(|d| d.code != codes::NOT_UTF8 && d.code != codes::MALFORMED_TEXT),
        "{:?}",
        out.diags
    );
}

/// A UTF-8 chit including files written every way: the same bytes as all
/// UTF-8, and a warning naming the include that had to be guessed.
#[test]
fn includes_in_other_encodings() {
    let main = "{include a.chit}\n{include b.chit}\n";
    let (a, b) = ("Café{leader}€4.50\n", "Crème\n\nTea\n");
    let files = |a: Vec<u8>, b: Vec<u8>| Options {
        files: Files::anywhere(Some(".".into())),
        source: Source::memory([("a.chit", a), ("b.chit", b)]),
        ..Options::default()
    };
    let want = chit::compile(main, &files(a.as_bytes().to_vec(), b.as_bytes().to_vec()));
    assert!(want.diags.is_empty(), "{:?}", want.diags);
    for (how, bytes) in certain(a) {
        let out = chit::compile(main, &files(bytes, b.replace('\n', "\r").into_bytes()));
        assert!(out.diags.is_empty(), "{how}: {:?}", out.diags);
        assert_eq!(out.bytes, want.bytes, "{how}");
    }
    let out = chit::compile(main, &files(utf16(a, false, false), windows_1252(b)));
    assert_eq!(out.bytes, want.bytes);
    let [d] = &out.diags[..] else {
        panic!("{:?}", out.diags)
    };
    assert_eq!(
        (d.code, d.span.file.as_deref(), d.span.line, d.span.col),
        (codes::NOT_UTF8, Some("b.chit"), 1, 3)
    );
}

#[test]
fn printer_settings_in_other_encodings() {
    let toml = "# Café's printer\nname = \"kitchen\"\nwidth_dots = 384\n";
    let want = Printer::from_toml(toml).unwrap();
    let path = std::path::Path::new("kitchen.toml");
    for (how, bytes) in certain(toml) {
        let p = Printer::from_toml_bytes(&bytes, path).unwrap_or_else(|e| panic!("{how}: {e}"));
        assert!(p.notes.is_empty(), "{how}: {:?}", p.notes);
        assert_eq!(p.width_dots, want.width_dots, "{how}");
    }
    // Windows-1252: read, with a warning naming the file, reported with
    // each compile and once for a stream.
    let printer = Printer::from_toml_bytes(&windows_1252(toml), path).unwrap();
    assert_eq!(printer.width_dots, 384);
    let opts = Options {
        printer,
        ..Options::default()
    };
    let out = chit::compile("Tea\n", &opts);
    let [d] = &out.diags[..] else {
        panic!("{:?}", out.diags)
    };
    assert_eq!(
        (d.code, d.span.file.as_deref(), d.span.line, d.span.col),
        (codes::NOT_UTF8, Some("kitchen.toml"), 1, 6)
    );
    let stream = chit::filter(b"\x1c{\x01Tea\n\x1c}\x1c{\x01Cake\n\x1c}", &opts);
    assert_eq!(
        stream
            .diags
            .iter()
            .filter(|d| d.code == codes::NOT_UTF8)
            .count(),
        1,
        "{:?}",
        stream.diags
    );
}

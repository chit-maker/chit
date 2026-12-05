//! Files in any encoding and with any line ends, as Windows and old Macs
//! write them, through the `chit` command: chit files, includes, printer
//! settings and stdin, with `--encoding` and without.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const CHIT: &str = env!("CARGO_BIN_EXE_chit");

/// A temporary folder for one test, removed when it ends.
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("chit-enc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p.to_str().unwrap().to_owned()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn chit(args: &[&str]) -> Output {
    Command::new(CHIT).args(args).output().unwrap()
}

fn chit_stdin(args: &[&str], input: &[u8]) -> Output {
    let mut c = Command::new(CHIT)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(input).unwrap();
    c.wait_with_output().unwrap()
}

/// `chit compile`'s bytes and what it said, failing on a non-zero exit.
fn compile(args: &[&str]) -> (Vec<u8>, String) {
    let out = chit(&[&["compile", "--hints"], args].concat());
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "chit compile {args:?}: {err}");
    (out.stdout, err)
}

/// `chit check --format json`'s problems.
fn problems(args: &[&str]) -> Vec<serde_json::Value> {
    let out = chit(&[&["check", "--format", "json"], args].concat());
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

fn utf16(s: &str, be: bool, bom: bool) -> Vec<u8> {
    let mut v = Vec::new();
    for u in bom.then_some(0xFEFF).into_iter().chain(s.encode_utf16()) {
        v.extend(if be { u.to_be_bytes() } else { u.to_le_bytes() });
    }
    v
}

fn encode(label: &str, s: &str) -> Vec<u8> {
    let (b, _, bad) = encoding_rs::Encoding::for_label(label.as_bytes())
        .unwrap()
        .encode(s);
    assert!(!bad, "{s:?} isn't all {label}");
    b.into_owned()
}

const MENU: &str =
    "{center}{bold}Café{/bold}{/center}\nTea{leader}€4.50\n\n\nCake{br}Crème\n{rule}\n";

/// Every way of writing `text` that chit reads without a word.
fn certain(text: &str) -> Vec<(&'static str, Vec<u8>)> {
    let crlf = text.replace('\n', "\r\n");
    vec![
        ("utf8", text.as_bytes().to_vec()),
        ("utf8-bom", [b"\xEF\xBB\xBF", text.as_bytes()].concat()),
        ("crlf", crlf.clone().into_bytes()),
        ("cr", text.replace('\n', "\r").into_bytes()),
        ("utf16le-bom", utf16(&crlf, false, true)),
        ("utf16be-bom", utf16(text, true, true)),
        ("utf16le", utf16(&crlf, false, false)),
        ("utf16be", utf16(text, true, false)),
    ]
}

#[test]
fn every_certain_encoding_and_line_end_gives_the_same_bytes() {
    let d = Dir::new("certain");
    let (want, _) = compile(&[&d.file("menu.chit", MENU.as_bytes())]);
    let want_png = chit(&["preview", &d.file("menu.chit", MENU.as_bytes()), "-o", "-"]).stdout;
    for (how, bytes) in certain(MENU) {
        let f = d.file(&format!("{how}.chit"), &bytes);
        let (got, said) = compile(&[&f]);
        assert_eq!(got, want, "{how}");
        assert!(said.is_empty(), "{how}: {said}");
        assert!(problems(&[&f]).is_empty(), "{how}");
        // The preview takes UTF-16 for a chit, not for ESC/POS.
        assert_eq!(chit(&["preview", &f, "-o", "-"]).stdout, want_png, "{how}");
        // So does stdin.
        let out = chit_stdin(&["compile", "-"], &bytes);
        assert_eq!(out.stdout, want, "{how} from stdin");
        assert!(
            out.stderr.is_empty(),
            "{how}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn windows_1252_gives_the_same_bytes_with_a_warning_at_the_first_letter() {
    let d = Dir::new("ansi");
    let (want, _) = compile(&[&d.file("utf8.chit", MENU.as_bytes())]);
    let f = d.file(
        "ansi.chit",
        &encode("windows-1252", &MENU.replace('\n', "\r\n")),
    );
    let (got, said) = compile(&[&f]);
    assert_eq!(got, want);
    assert!(
        said.contains("warning[C054 not-utf8]: not UTF-8: read as Windows-1252, so byte E9 is `é`"),
        "{said}"
    );
    assert!(said.contains(&format!("--> {f}:1:18")), "{said}");
    assert!(said.contains("help: if letters look wrong, save the file as UTF-8, or give its encoding with `--encoding`"), "{said}");
    let p = problems(&[&f]);
    assert_eq!(p.len(), 1);
    assert_eq!(
        (
            p[0]["code"].as_str(),
            p[0]["file"].as_str(),
            p[0]["line"].as_u64(),
            p[0]["column"].as_u64()
        ),
        (Some("C054"), Some(f.as_str()), Some(1), Some(18))
    );
    // `--strictest` refuses it, as any warning.
    assert!(!chit(&["compile", &f, "--strictest"]).status.success());
    // Given its encoding, nothing to say.
    let (got, said) = compile(&[&f, "--encoding", "windows-1252"]);
    assert_eq!(got, want);
    assert!(said.is_empty(), "{said}");
    // From stdin, the warning has no file.
    let out = chit_stdin(
        &["check", "--format", "json", "-"],
        &encode("windows-1252", MENU),
    );
    let p: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (
            p[0]["code"].as_str(),
            p[0]["file"].as_str(),
            p[0]["line"].as_u64()
        ),
        (Some("C054"), None, Some(1))
    );
}

#[test]
fn problems_are_placed_right_whatever_the_line_ends() {
    let d = Dir::new("places");
    let src = "Tea\n\n{centre}x{/centre}\n";
    for (how, bytes) in certain(src)
        .into_iter()
        .chain([("ansi", encode("windows-1252", &src.replace("Tea", "Thé")))])
    {
        let p = problems(&[&d.file(&format!("{how}.chit"), &bytes)]);
        let tag = p
            .iter()
            .find(|p| p["code"] == "C001")
            .unwrap_or_else(|| panic!("{how}: {p:?}"));
        assert_eq!(
            (tag["line"].as_u64(), tag["column"].as_u64()),
            (Some(3), Some(1)),
            "{how}"
        );
    }
}

#[test]
fn encoding_given() {
    let d = Dir::new("given");
    for (label, text) in [
        ("cp1251", "{center}Привет{/center}\nЧай{leader}4.50\n"),
        (
            "shift_jis",
            "{center}こんにちは{/center}\nお茶{leader}450円\n",
        ),
        ("gbk", "茶{leader}4.50\n"),
    ] {
        let (want, _) = compile(&[&d.file("utf8.chit", text.as_bytes())]);
        let f = d.file(&format!("{label}.chit"), &encode(label, text));
        let (got, said) = compile(&[&f, "--encoding", label]);
        assert_eq!(got, want, "{label}");
        assert!(
            !said.contains("C054") && !said.contains("C055"),
            "{label}: {said}"
        );
        // Not given, it's read as Windows-1252, and said so.
        assert!(compile(&[&f]).1.contains("C054"), "{label}");
    }
    // A DOS code page, as `cmd`'s `echo` writes: `encoding_rs` hasn't it, chit has.
    let (want, _) = compile(&[&d.file("box.chit", "Café ╔═╗\n".as_bytes())]);
    let (got, said) = compile(&[
        &d.file("cp437.chit", b"Caf\x82 \xc9\xcd\xbb\r\n"),
        "--encoding",
        "cp437",
    ]);
    assert_eq!(got, want);
    assert!(said.is_empty(), "{said}");
    // A UTF-16 file's mark wins over the encoding given.
    let (got, _) = compile(&[
        &d.file("u16.chit", &utf16("Café ╔═╗\n", false, true)),
        "--encoding",
        "cp1251",
    ]);
    assert_eq!(got, want);
    // Bytes the encoding given hasn't: printed as �, with a warning where.
    let (_, said) = compile(&[
        &d.file("bad.chit", b"ok\nab\x81\n"),
        "--encoding",
        "shift_jis",
    ]);
    assert!(
        said.contains("warning[C055 malformed-text]") && said.contains("bad.chit:2:3"),
        "{said}"
    );
}

#[test]
fn a_bad_encoding_is_refused() {
    let d = Dir::new("bad-label");
    let f = d.file("a.chit", b"x\n");
    for cmd in ["compile", "check", "explain", "preview"] {
        let out = chit(&[cmd, &f, "--encoding", "klingon"]);
        assert_eq!(out.status.code(), Some(2), "{cmd}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("chit: --encoding: `klingon` isn't an encoding chit knows"),
            "{cmd}: {err}"
        );
    }
}

#[test]
fn includes_in_any_encoding() {
    let d = Dir::new("includes");
    let main = "{include a.chit}\n{include b.chit}\n{include c.chit}\n";
    let (a, b, c) = ("Café{leader}€4.50\n", "Crème\n\nTea\n", "{rule}\nEnd\n");
    d.file("a.chit", a.as_bytes());
    d.file("b.chit", b.as_bytes());
    d.file("c.chit", c.as_bytes());
    let (want, said) = compile(&[&d.file("main.chit", main.as_bytes())]);
    assert!(said.is_empty(), "{said}");
    // A UTF-16 include in a UTF-8 chit, one with lone CRs, one in UTF-8 with
    // a BOM, from a UTF-16BE chit: the same, and nothing to say.
    d.file("a.chit", &utf16(a, false, true));
    d.file("b.chit", b.replace('\n', "\r").as_bytes());
    d.file("c.chit", &[b"\xEF\xBB\xBF", c.as_bytes()].concat());
    assert_eq!(
        compile(&[&d.file("main.chit", main.as_bytes())]),
        (want.clone(), String::new())
    );
    assert_eq!(
        compile(&[&d.file("main.chit", &utf16(main, true, false))]),
        (want.clone(), String::new())
    );
    // A Windows-1252 include: the same bytes, and a warning naming it.
    d.file("b.chit", &encode("windows-1252", b));
    let m = d.file("main.chit", main.as_bytes());
    let (got, said) = compile(&[&m]);
    assert_eq!(got, want);
    assert!(
        said.contains("C054") && said.contains("b.chit:1:3"),
        "{said}"
    );
    // `--encoding` reads the includes in it too.
    d.file("b.chit", &encode("windows-1252", b));
    d.file("a.chit", &encode("windows-1252", a));
    d.file("c.chit", c.as_bytes());
    let (got, said) = compile(&[
        &d.file("main.chit", &encode("windows-1252", main)),
        "--encoding",
        "cp1252",
    ]);
    assert_eq!(got, want);
    assert!(said.is_empty(), "{said}");
}

#[test]
fn printer_settings_in_any_encoding() {
    let d = Dir::new("settings");
    let toml = "# Café's printer\nname = \"kitchen\"\nwidth_dots = 384\n";
    let chit_file = d.file("menu.chit", MENU.as_bytes());
    let (want, _) = compile(&[&chit_file, "--printer", &d.file("p.toml", toml.as_bytes())]);
    for (how, bytes) in certain(toml) {
        let p = d.file(&format!("{how}.toml"), &bytes);
        let (got, said) = compile(&[&chit_file, "--printer", &p]);
        assert_eq!(got, want, "{how}");
        assert!(said.is_empty(), "{how}: {said}");
    }
    let p = d.file("ansi.toml", &encode("windows-1252", toml));
    let (got, said) = compile(&[&chit_file, "--printer", &p]);
    assert_eq!(got, want);
    assert!(
        said.contains("C054") && said.contains(&format!("{p}:1:6")),
        "{said}"
    );
    let json = problems(&[&chit_file, "--printer", &p]);
    assert_eq!(json[0]["file"].as_str(), Some(p.as_str()));
    // `--encoding` is for the chit, not the settings: they're still found from their bytes.
    // (The chit has a mark, so `--encoding` doesn't change it.)
    let chit_file = d.file("bom.chit", &[b"\xEF\xBB\xBF", MENU.as_bytes()].concat());
    let (_, said) = compile(&[
        &chit_file,
        "--printer",
        &d.file("u16.toml", &utf16(toml, false, false)),
        "--encoding",
        "cp1251",
    ]);
    assert!(said.is_empty(), "{said}");
}

#[test]
fn an_escpos_stream_is_still_one() {
    // Bytes with ESC in them that aren't UTF-16 are ESC/POS, whatever else they hold.
    let d = Dir::new("escpos");
    let f = d.file("x.bin", b"\x1b@Caf\x82\n\x1dV\x00");
    let out = chit(&[
        "preview",
        &f,
        "-o",
        Path::new(&d.0).join("x.png").to_str().unwrap(),
    ]);
    assert!(out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("C054"));
}

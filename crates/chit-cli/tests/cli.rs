//! The `chit` command's flags, run as a user runs them: the built binary,
//! files in a temporary folder, and what it writes and says.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHIT: &str = env!("CARGO_BIN_EXE_chit");

/// A temporary folder for one test, removed when it ends.
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("chit-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn file(&self, name: &str, text: &str) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Run chit, without the environment's `CHIT_TO` and `CHIT_PRINTER`.
fn chit(args: &[&str]) -> Output {
    Command::new(CHIT)
        .args(args)
        .env_remove("CHIT_TO")
        .env_remove("CHIT_PRINTER")
        .output()
        .unwrap()
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// Compile and return the bytes, failing on a non-zero exit.
fn compile(args: &[&str]) -> Vec<u8> {
    let out = chit(&[&["compile"], args].concat());
    assert!(
        out.status.success(),
        "chit compile {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

#[test]
fn other_markers_give_the_same_bytes() {
    let d = Dir::new("markers");
    let plain = d.file("plain.chit", "{params name=Jo}{-- a note --}\n{center}{bold}Hi {$name}{/bold}{/center}\nTea{leader}4.50\n");
    let angle = d.file("angle.chit", "<<params name=Jo>><<-- a note -->>\n<<center>><<bold>>Hi <<$name>><</bold>><</center>>\nTea<<leader>>4.50\n");
    let tilde = d.file(
        "tilde.chit",
        "<<center>><<bold>>Hi Jo<</bold>><</center>>\n~<<literal>>\n",
    );
    let want = compile(&[path(&plain)]);
    assert_eq!(compile(&[path(&angle), "--tags", "<< >>"]), want);
    // With an escape of its own, `~<<` prints `<<`.
    let bytes = compile(&[path(&tilde), "--tags", "<< >>", "--escape", "~"]);
    assert!(String::from_utf8_lossy(&bytes).contains("<<literal>>"));
    // check and preview take the same flags.
    let check = chit(&["check", path(&angle), "--tags", "<< >>"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let png = d.0.join("angle.png");
    let preview = chit(&["preview", path(&angle), "--tags", "<< >>", "-o", path(&png)]);
    assert!(preview.status.success() && std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn bad_markers_are_refused() {
    let d = Dir::new("bad-markers");
    let f = d.file("a.chit", "x\n");
    for (flags, want) in [
        (&["--tags", "<<"][..], "two words"),
        (&["--tags", "<< >>", "--escape", "<"][..], "overlap"),
        (&["--escape", "}"][..], "overlap the closer"),
        (
            &["--tags", "<< >>", "--escape", "~<"][..],
            "where they meet",
        ),
        (&["--tags", "< <<"][..], "inside the other"),
    ] {
        let out = chit(&[&["compile", path(&f)], flags].concat());
        assert!(!out.status.success(), "{flags:?} was accepted");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(want), "{flags:?}: {err}");
    }
}

#[test]
fn params_from_the_command_line() {
    let d = Dir::new("params");
    let f = d.file(
        "badge.chit",
        "{params name role=Volunteer}\n{$name}\n{$role}\n",
    );
    let a = compile(&[
        path(&f),
        "--param",
        "name=Jordan Example",
        "--param",
        "role=Quizmaster",
    ]);
    let b = compile(&[
        path(&f),
        "--params",
        "name=Jordan Example",
        "--params",
        "role=Quizmaster",
    ]);
    assert_eq!(a, b, "--params is another name for --param");
    let text = String::from_utf8_lossy(&a);
    assert!(text.contains("Jordan Example") && text.contains("Quizmaster"));
    // A newline in a value breaks the line, as {br} does.
    let addr = d.file("addr.chit", "{params addr}\n{$addr}\n");
    let br = d.file("br.chit", "12 Smith St{br}Darwin\n");
    assert_eq!(
        compile(&[path(&addr), "--param", "addr=12 Smith St\nDarwin"]),
        compile(&[path(&br)])
    );
    // A missing value is an error, with a non-zero exit under --strict.
    let out = chit(&["compile", path(&f), "--strict"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("missing-required"));
    // A flag without `=` is refused.
    let out = chit(&["compile", path(&f), "--param", "name"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("NAME=VALUE"));
}

#[test]
fn compile_reset() {
    let d = Dir::new("reset");
    let f = d.file("hi.chit", "Hi\n");
    let plain = compile(&[path(&f)]);
    let reset = compile(&[path(&f), "--reset"]);
    assert!(!plain.starts_with(b"\x1b@"));
    assert_eq!(reset, [&b"\x1b@"[..], &plain].concat());
}

#[test]
fn print_resets_first() {
    // A file stands in for the printer: `--to` takes a device file.
    let d = Dir::new("print");
    let f = d.file("hi.chit", "Hi\n");
    let printer = d.file("printer.bin", "");
    let saved = d.0.join("sent.bin");
    let out = chit(&[
        "print",
        path(&f),
        "--to",
        path(&printer),
        "--copies",
        "2",
        "--save",
        path(&saved),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let sent = std::fs::read(&printer).unwrap();
    let one = compile(&[path(&f)]);
    assert_eq!(
        sent,
        [&b"\x1b@"[..], &one, &one].concat(),
        "one reset, then each copy"
    );
    assert_eq!(
        std::fs::read(&saved).unwrap(),
        sent,
        "--save keeps what was sent"
    );
}

#[test]
fn check_as_json() {
    let d = Dir::new("json");
    let f = d.file("typo.chit", "{cetner}x{/center}\n");
    let out = chit(&["check", path(&f), "--format", "json"]);
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.trim_start().starts_with('['), "{json}");
    assert!(
        json.contains("\"code\":\"C001\"") && json.contains("\"line\":1"),
        "{json}"
    );
}

/// `chit explain --format json`: each step with how, why as values and
/// sentence, and where it was written.
#[test]
fn explain_as_json() {
    let d = Dir::new("explain-json");
    let f = d.file(
        "menu.chit",
        "Tea{leader}4.50\n{italic}Cake{/italic}\n{cut}\n",
    );
    let out = chit(&["explain", path(&f), "--format", "json"]);
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    let steps = v["plan"].as_array().unwrap();
    let brief: Vec<_> = steps
        .iter()
        .map(|s| {
            (
                s["how"].as_str().unwrap(),
                s["kind"].as_str().unwrap(),
                s["line"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        brief,
        [
            ("native", "text", 1),
            ("raster", "text", 2),
            ("native", "cut", 3)
        ]
    );
    assert_eq!(steps[1]["what"], "Cake");
    assert_eq!(steps[1]["why"], "italic");
    assert_eq!(
        steps[1]["reasons"],
        serde_json::json!([{ "code": "italic", "text": "italic" }])
    );
    assert_eq!(steps[1]["file"], path(&f));
    assert_eq!(steps[0]["reasons"], serde_json::json!([]));
    // The text form says the same.
    let text = String::from_utf8(chit(&["explain", path(&f)]).stdout).unwrap();
    assert!(text.contains("raster  Cake  (italic)"), "{text}");
}

/// `chit compile --format json`: the bytes, preview, problems and plan of
/// one compile, each as the other commands give it.
#[test]
fn compile_as_json() {
    use base64::Engine;
    let b64 = |v: &serde_json::Value| {
        base64::engine::general_purpose::STANDARD
            .decode(v.as_str().unwrap())
            .unwrap()
    };
    let d = Dir::new("compile-json");
    let f = d.file("hi.chit", "Hi{nope}\n{status}\n");
    let out = chit(&["compile", path(&f), "--format", "json", "--reset"]);
    assert!(out.status.success());
    assert!(
        out.stderr.is_empty(),
        "the problems are in the JSON, not on stderr"
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 7, "{keys:?}");
    let bytes = b64(&v["bytes"]);
    assert_eq!(bytes, compile(&[path(&f), "--reset"]));
    let png = d.0.join("hi.png");
    assert!(chit(&["preview", path(&f), "-o", path(&png)])
        .status
        .success());
    assert_eq!(b64(&v["png"]), std::fs::read(&png).unwrap());
    let check = chit(&["check", path(&f), "--format", "json"]);
    let problems: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(v["problems"], problems);
    let explain = chit(&["explain", path(&f), "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_slice(&explain.stdout).unwrap();
    assert_eq!(v["plan"], plan["plan"]);
    assert_eq!(v["refused"], false);
    // `asked` counts the reset: where the status question is in `bytes`.
    let at = v["asked"][0].as_u64().unwrap() as usize;
    assert_eq!(&bytes[at..at + 3], b"\x10\x04\x01");

    // Refused: the JSON says so, and the command fails.
    let out = chit(&["compile", path(&f), "--format", "json", "--strict"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (&v["refused"], &v["bytes"]),
        (&serde_json::json!(true), &serde_json::json!(""))
    );
}

/// A settings error of several lines (where, the line, a caret) reads as
/// lines; a control character from the file is still escaped.
#[test]
fn settings_errors_keep_their_lines() {
    let d = Dir::new("settings-error");
    let chit_file = d.file("hi.chit", "Hi\n");
    let bad = d.file(
        "bad.toml",
        "name = \"k\"\r\nwidth_dots = \"wide\x1b[2J\"\r\n",
    );
    let out = chit(&["check", path(&chit_file), "--printer", path(&bad)]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(!err.contains("\\x0a") && !err.contains("\\x0d"), "{err}");
    assert!(
        err.lines()
            .any(|l| l.starts_with("2 | width_dots = \"wide\\x1b[2J\"")),
        "{err}"
    );
    assert!(
        !err.contains('\x1b') && err.ends_with("\n") && !err.ends_with("\n\n"),
        "{err}"
    );
}

/// The problem codes `chit check` finds, in order.
fn codes(args: &[&str]) -> Vec<String> {
    let out = chit(&[&["check", "--format", "json"], args].concat());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    json.as_array()
        .unwrap()
        .iter()
        .map(|p| p["code"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn safe_and_its_switches() {
    let d = Dir::new("safe");
    std::fs::create_dir_all(d.0.join("logos")).unwrap();
    std::fs::create_dir_all(d.0.join("more")).unwrap();
    d.file("logos/part.chit", "from logos");
    d.file("more/part.chit", "from more");
    d.file("more/extra.chit", "extra");
    d.file("secret.chit", "secret");
    let f = d.file(
        "job.chit",
        "{params p=secret.chit}\n{include part.chit}\n{include extra.chit}\n{raw 1b 40}\n{include $p}\n",
    );
    let f = path(&f);
    // Normal: files beside the chit, raw bytes and `$param` paths all allowed.
    assert_eq!(codes(&[f, "--hints"]), ["C013", "C013", "C023"]);
    // Safe: each refused, saying which switch allows it.
    assert_eq!(codes(&[f, "--safe"]), ["C028", "C028", "C024", "C062"]);
    // Each switch turns its own back on; `--files` once for each folder,
    // looked in in order.
    let logos = d.0.join("logos");
    let more = d.0.join("more");
    let both = [
        f,
        "--safe",
        "--raw",
        "--files",
        path(&logos),
        "--files",
        path(&more),
    ];
    assert_eq!(codes(&both), ["C062"]);
    let out = chit(&[&["compile"], &both[..]].concat());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("from logos") && text.contains("extra"),
        "{text}"
    );
    assert!(
        !text.contains("from more") && !text.contains("secret"),
        "{text}"
    );
    assert_eq!(
        codes(&[&both[..], &["--param-sources"]].concat()),
        ["C063"],
        "the chit's own folder isn't one of them"
    );
    // Without --safe each switch works alone.
    assert_eq!(codes(&[f, "--no-raw", "--hints"]), ["C013", "C013", "C024"]);
    assert_eq!(
        codes(&[f, "--no-param-sources", "--hints"]),
        ["C013", "C013", "C023", "C062"]
    );
    assert_eq!(codes(&[f, "--no-files"]), ["C028", "C028", "C028"]);
}

#[test]
fn files_stay_inside_their_folders() {
    let d = Dir::new("confine");
    std::fs::create_dir_all(d.0.join("logos")).unwrap();
    d.file("secret.chit", "secret");
    // A link inside the folder to a file outside it.
    #[cfg(unix)]
    std::os::unix::fs::symlink(d.0.join("secret.chit"), d.0.join("logos/link.chit")).unwrap();
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let f = d.file(
        "logos/job.chit",
        &format!(
            "{{include ../secret.chit}}\n{{include {}/secret.chit}}\n{{include {home}/.profile}}\n{{include link.chit missing=ignore}}\n",
            path(&d.0)
        ),
    );
    let logos = d.0.join("logos");
    let out = chit(&["compile", path(&f), "--files", path(&logos)]);
    assert!(!String::from_utf8_lossy(&out.stdout).contains("secret"));
    assert_eq!(
        codes(&[path(&f), "--files", path(&logos)]),
        ["C063", "C063", "C063"]
    );
}

#[test]
fn switches_that_disagree_are_refused() {
    let d = Dir::new("disagree");
    let f = d.file("a.chit", "x");
    for both in [
        ["--raw", "--no-raw"],
        ["--urls", "--no-urls"],
        ["--param-sources", "--no-param-sources"],
    ] {
        let out = chit(&[&["check", path(&f)], &both[..]].concat());
        assert!(!out.status.success(), "{both:?}");
    }
    let out = chit(&["check", path(&f), "--files", "/no/such/folder"]);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--files: /no/such/folder isn't a folder")
    );
}

/// `chit printer new` writes a file without asking, given --width; with no
/// terminal and no --width it stops and says to give one.
#[test]
fn printer_new_needs_a_width_without_a_terminal() {
    let d = Dir::new("printer-new");
    let f = d.0.join("kitchen.toml");
    let out = Command::new(CHIT)
        .args(["printer", "new", path(&f)])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("--width 80mm or --width 58mm"), "{said}");
    assert!(!f.exists());
    let out = chit(&["printer", "new", path(&f), "--width", "58mm"]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("a 58 mm printer, with safe settings"),
        "{said}"
    );
    assert!(
        said.contains(&format!("chit printer check {}", f.display())),
        "{said}"
    );
    let toml = std::fs::read_to_string(&f).unwrap();
    assert!(
        toml.contains("width_dots = 384") && toml.contains("native_qr = false"),
        "{toml}"
    );
    // It never writes over a file.
    let out = chit(&["printer", "new", path(&f), "--width", "80mm"]);
    assert!(!out.status.success());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), toml);
}

/// `--to` only checks the printer answers: nothing is sent.
#[test]
fn printer_new_checks_the_printer_answers() {
    let d = Dir::new("printer-new-to");
    let f = d.0.join("kitchen.toml");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap().to_string();
    let got = std::thread::spawn(move || {
        let (mut c, _) = listener.accept().unwrap();
        let mut v = Vec::new();
        std::io::Read::read_to_end(&mut c, &mut v).unwrap();
        v
    });
    let out = chit(&["printer", "new", path(&f), "--to", &at, "--width", "80mm"]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains(&format!("Looking for the printer at {at}... found it.")),
        "{said}"
    );
    // It writes the address, so the next command needn't say it.
    assert!(said.contains(&format!("80 mm printer at {at},")), "{said}");
    assert!(
        said.contains("  chit printer check ") && !said.contains("--to"),
        "{said}"
    );
    let text = std::fs::read_to_string(&f).unwrap();
    assert!(text.contains(&format!("\naddress = \"{at}\"")), "{text}");
    assert!(got.join().unwrap().is_empty());
}

#[test]
fn printer_set_records_answers_and_settings() {
    let d = Dir::new("printer-set");
    let f = d.0.join("kitchen.toml");
    assert!(chit(&["printer", "new", path(&f), "--width", "80mm"])
        .status
        .success());
    let out = chit(&[
        "printer",
        "set",
        path(&f),
        "T1=yes",
        "t4=no",
        "T9=C",
        "raster_font=spleen",
    ]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("set T1: native_qr = true"), "{said}");
    assert!(said.contains("set T9: feed_before_cut_mm = 5.0"), "{said}");
    let toml = std::fs::read_to_string(&f).unwrap();
    assert!(
        toml.contains("has_cutter = false") && toml.contains("\nfeed_before_cut_mm = 5.0 "),
        "{toml}"
    );
    let out = chit(&["printer", "set", path(&f), "T13=A"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no test `T13`: the tests are T1,"));
    // What's in effect, and where from.
    let out = chit(&["printer", "show", path(&f)]);
    let shown = String::from_utf8_lossy(&out.stdout);
    assert!(
        shown.contains("native_qr                true           file  T1"),
        "{shown}"
    );
    assert!(
        shown.contains("bar_shave_dots           1              default  T6"),
        "{shown}"
    );
}

#[test]
fn printer_tests_list_and_print() {
    let d = Dir::new("printer-test");
    let f = d.0.join("kitchen.toml");
    let out = chit(&["printer", "test"]);
    let list = String::from_utf8_lossy(&out.stdout);
    assert!(
        list.starts_with("Quick check: chit printer check FILE\n"),
        "{list}"
    );
    assert!(list.contains("  T10  Upside-down text"), "{list}");
    assert!(chit(&["printer", "new", path(&f), "--width", "80mm"])
        .status
        .success());
    // A test's foot has the command, with the file and its code.
    let out = chit(&["printer", "test", path(&f), "T7"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("T7=_"));
    let out = chit(&["printer", "check", path(&f)]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("T1=yes T2=yes T3=yes T4=yes"));
    // T5 for one page, or an error naming the file's pages.
    let out = chit(&["printer", "test", path(&f), "T5", "cp437"]);
    assert!(out.status.success());
    let out = chit(&["printer", "test", path(&f), "T5", "cp1252"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no code page `cp1252`: its pages are"));
    let out = chit(&["printer", "test", "T6"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("give the printer's settings file first"));
    let out = chit(&["printer", "check", path(&d.0.join("none.toml"))]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("make one with `chit printer new"));
}

//! The limits on one job (`crate::limits`): the paper limits, which the
//! printer settings and the run raise, and the engine's fixed guards, which
//! turn a hang, a stack overflow or a failed allocation into an error. Going
//! over either refuses the whole job, strict or not. The guards' chits are
//! the red-team inputs that once hung or crashed chit; each test runs in a
//! moment, or the guard comes too late.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chit::{codes, Code, Config, Output, PrinterFrom, Source};

fn run(src: &str, c: Config) -> Output {
    chit::compile(src, &c.options().unwrap())
}

fn plain(src: &str) -> Output {
    run(src, Config::default())
}

/// Settings with `[limits]` as written.
fn settings(limits: &str) -> Config {
    Config {
        printer: PrinterFrom::Toml(format!("[limits]\n{limits}\n")),
        ..Config::default()
    }
}

/// Limits raised for the run, `--limit key=value`.
fn raised(key: &str, value: &str) -> Config {
    Config {
        limits: BTreeMap::from([(key.to_owned(), value.to_owned())]),
        ..Config::default()
    }
}

fn codes(out: &Output) -> Vec<Code> {
    out.diags.iter().map(|d| d.code).collect()
}

/// It printed, with nothing to say.
fn prints(out: &Output) {
    assert!(!out.refused && !out.bytes.is_empty(), "{:?}", out.diags);
    assert!(out.diags.is_empty(), "{:?}", out.diags);
}

/// It was refused for `code`, with no bytes, though the caller is lenient.
fn refused(out: &Output, code: Code) {
    assert!(out.refused, "not refused: {:?}", out.diags);
    assert!(out.bytes.is_empty());
    assert!(
        codes(out).contains(&code),
        "no {}: {:?}",
        code.id,
        out.diags
    );
}

// ---- the paper limits ------------------------------------------------------

/// Five feeds of 40 cm are the 2 m a job may use; a dot more is over.
#[test]
fn a_job_is_2_m_of_paper() {
    let two_m = "{feed 400mm}".repeat(5);
    prints(&plain(&two_m));
    let over = format!("{two_m}{{feed 1dots}}");
    let out = plain(&over);
    refused(&out, codes::JOB_TOO_LONG);
    let d = &out.diags[0];
    assert!(d.message.contains("2 m"), "{}", d.message);
    let help = d.help.as_deref().unwrap();
    assert!(
        help.contains("job = \"2001mm\"") && help.contains("--limit job=2001mm"),
        "{help}"
    );
    prints(&run(&over, settings("job = \"3000mm\"")));
    prints(&run(&over, raised("job", "2001mm")));
    // The run wins over the settings.
    let both = Config {
        limits: BTreeMap::from([("job".into(), "2000mm".into())]),
        ..settings("job = \"3000mm\"")
    };
    refused(&run(&over, both), codes::JOB_TOO_LONG);
}

/// Lines count as far as they move the paper: 30 dots each here.
#[test]
fn lines_count_toward_the_job() {
    let lines = "x\n".repeat(533);
    prints(&plain(&lines));
    refused(&plain(&format!("{lines}x\n")), codes::JOB_TOO_LONG);
}

#[test]
fn a_job_cuts_20_times() {
    let twenty = "x{cut}".repeat(20);
    prints(&plain(&twenty));
    let over = format!("{twenty}x{{cut}}");
    let out = plain(&over);
    refused(&out, codes::TOO_MANY_CUTS);
    assert!(out.diags[0]
        .help
        .as_deref()
        .unwrap()
        .contains("--limit cuts=21"));
    prints(&run(&over, settings("cuts = 21")));
    prints(&run(&over, raised("cuts", "21")));
}

#[test]
fn a_feed_is_50_cm() {
    prints(&plain("{feed 500mm}"));
    let out = plain("{feed 501mm}");
    refused(&out, codes::FEED_TOO_LONG);
    assert_eq!(out.diags[0].span.col, 7, "points at the length");
    prints(&run("{feed 501mm}", settings("feed = \"600mm\"")));
    prints(&run("{feed 501mm}", raised("feed", "4008dots")));
}

#[test]
fn a_picture_is_1_m_tall() {
    let canvas = |mm: u32| {
        format!("{{canvas height={mm}mm}}{{draw line x1=0 y1=0 x2=10 y2=100%/}}{{/canvas}}")
    };
    prints(&plain(&canvas(1000)));
    let out = plain(&canvas(1001));
    refused(&out, codes::PICTURE_TOO_TALL);
    prints(&run(&canvas(1001), settings("picture = \"1001mm\"")));
    prints(&run(&canvas(1001), raised("picture", "1001mm")));
}

/// Strictness doesn't matter: a limit refuses either way, and `check`
/// still reports it.
#[test]
fn a_limit_refuses_whatever_the_strictness() {
    let strict = Config {
        strict: true,
        ..Config::default()
    };
    refused(&run("{feed 600mm}", strict), codes::FEED_TOO_LONG);
    let problems = chit::check("{feed 600mm}", &Config::default().options().unwrap());
    assert_eq!(problems[0].code, codes::FEED_TOO_LONG);
}

/// A stream's other blocks, and its own bytes, still go through.
#[test]
fn a_stream_drops_only_the_block_over() {
    let mut stream = b"before".to_vec();
    stream.extend(b"\x1c{1{feed 600mm}\x1c}");
    stream.extend(b"\x1c{1ok\x1c}after");
    let out = chit::filter(&stream, &Config::default().options().unwrap());
    let text = String::from_utf8_lossy(&out.bytes);
    assert!(text.starts_with("before") && text.contains("ok") && text.ends_with("after"));
    assert!(
        out.replies[0].starts_with("error: refused"),
        "{:?}",
        out.replies
    );
    assert_eq!(out.replies[1], "ok");
}

#[test]
fn bad_limits_are_the_callers_mistake() {
    let e = raised("job", "5m").options().unwrap_err();
    assert!(e.to_string().contains("limits: job: `5m`"), "{e}");
    assert!(raised("paper", "1mm").options().is_err());
    assert!(raised("cuts", "many").options().is_err());
    let e = settings("job = \"lots\"").options().unwrap_err();
    assert!(e.to_string().contains("[limits] job"), "{e}");
    assert!(settings("pages = 3").options().is_err());
}

// ---- the engine's guards ----------------------------------------------------

/// T115: twenty bytes that once expanded 2^64 times.
#[test]
fn expansions_stop_at_a_million() {
    // It goes 256 deep before a million, and the nesting guard stops it.
    let out = plain("{def m}{m}{m}{/def}{m}");
    refused(&out, codes::NESTED_TOO_DEEP);
    assert_eq!(out.diags.len(), 1, "{:?}", out.diags);
    // Fan-out without recursion: ten macros each using the last ten times.
    let mut src = "{def m0}x{/def}".to_owned();
    for i in 1..10 {
        src += &format!(
            "{{def m{i}}}{}{{/def}}",
            format!("{{m{}}}", i - 1).repeat(10)
        );
    }
    src += "{m9}";
    refused(&plain(&src), codes::TOO_MANY_EXPANSIONS);
}

/// T116: blocks nested thousands deep overflowed the stack.
#[test]
fn nesting_stops_at_256() {
    for (open, close) in [("{box}", "{/box}"), ("{turn 180}", "{/turn}")] {
        let src = format!("{}x{}", open.repeat(5000), close.repeat(5000));
        refused(&plain(&src), codes::NESTED_TOO_DEEP);
    }
    let body = format!(
        "{{def w &body}}[{{$body}}]{{/def}}{}x{}",
        "{w}".repeat(5000),
        "{/w}".repeat(5000)
    );
    refused(&plain(&body), codes::NESTED_TOO_DEEP);
    // A macro that uses itself is stopped by the same guard.
    refused(&plain("{def m}x{m}{/def}{m}"), codes::NESTED_TOO_DEEP);
    // Tables nested 300 deep: three levels each (table, row, cell).
    let (open, close) = ("{table}{row}{cell}", "{/cell}{/row}{/table}");
    let tables = |n: usize| format!("{}x{}", open.repeat(n), close.repeat(n));
    refused(&plain(&tables(300)), codes::NESTED_TOO_DEEP);
    // Forty deep, each table measured once: done in a moment.
    let out = plain(&tables(40));
    assert!(!codes(&out).contains(&codes::NESTED_TOO_DEEP));
    // Just within it, nothing overflows, even on a test's small stack.
    for (open, close) in [
        ("{box}", "{/box}"),
        ("{turn 180}", "{/turn}"),
        ("{w}", "{/w}"),
    ] {
        let src = format!(
            "{{def w &body}}[{{$body}}]{{/def}}{}x{}",
            open.repeat(250),
            close.repeat(250)
        );
        let out = plain(&src);
        assert!(!codes(&out).contains(&codes::NESTED_TOO_DEEP), "{open}");
    }
}

/// T117: lengths and numbers that took gigabytes, or aborted.
#[test]
fn lengths_and_numbers_have_a_ceiling() {
    for src in [
        "{feed 4294967296}",
        "{box pad=1,42949672960}x{/box}",
        "{canvas height=99999999}{draw circle r=3/}{/canvas}",
        "{canvas}{draw circle r=99999999/}{/canvas}",
        "{feed 11000mm}",
        "{spacing=20000mm}x{/spacing}",
        "{canvas}{draw circle r=900000% fill=black/}{/canvas}",
        "{rule width=999999ch}",
    ] {
        refused(&plain(src), codes::VALUE_TOO_LARGE);
    }
}

/// A length over the guard points at what gave it: the spacing, the shape.
#[test]
fn a_length_over_the_guard_says_where() {
    let at = |src: &str| {
        let out = plain(src);
        let d = out
            .diags
            .iter()
            .find(|d| d.code == codes::VALUE_TOO_LARGE)
            .expect("value-too-large");
        (d.span.line, d.span.col)
    };
    assert_eq!(at("x\nab {spacing=20000mm}y{/spacing}"), (2, 4));
    assert_eq!(
        at("{canvas}\n{draw line x1=0 y1=0 x2=900000% y2=1/}\n{/canvas}"),
        (2, 1)
    );
}

/// T117: a shape far bigger than its picture is drawn only where it shows,
/// and an arc goes round once at most.
#[test]
fn drawing_is_clipped_to_the_picture() {
    let big = "{canvas height=20mm}{draw circle x=50% y=50% r=9000mm fill=black/}{/canvas}";
    assert!(!plain(big).refused);
    let line =
        "{canvas height=20mm}{draw line x1=-9000mm y1=0 x2=9000mm y2=20mm style=wavy/}{/canvas}";
    assert!(!plain(line).refused);
    let arc = "{canvas height=20mm}{draw arc x=50% y=50% r=8mm from=0 to=999999/}{/canvas}";
    let once = "{canvas height=20mm}{draw arc x=50% y=50% r=8mm from=0 to=360/}{/canvas}";
    assert_eq!(plain(arc).bytes, plain(once).bytes);
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chit-limits-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// T118: `{image /dev/zero}` read until memory ran out.
#[cfg(unix)]
#[test]
fn only_regular_files_are_read() {
    refused(&plain("{image /dev/zero}"), codes::FILE_TOO_LARGE);
    let dir = folder("fifo");
    let fifo = dir.join("pipe.png");
    let _ = std::fs::remove_file(&fifo);
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let c = Config {
        base: Some(dir.clone()),
        ..Config::default()
    };
    refused(&run("{image pipe.png}", c), codes::FILE_TOO_LARGE);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn files_are_32_mb_at_most() {
    let dir = folder("big");
    let big = std::fs::File::create(dir.join("big.png")).unwrap();
    big.set_len(32 * 1024 * 1024 + 1).unwrap();
    std::fs::copy(dir.join("big.png"), dir.join("big.chit")).unwrap();
    let c = || Config {
        base: Some(dir.clone()),
        ..Config::default()
    };
    refused(&run("{image big.png}", c()), codes::FILE_TOO_LARGE);
    let out = run("{include big.chit}", c());
    refused(&out, codes::FILE_TOO_LARGE);
    assert_eq!(out.diags.len(), 1, "said once: {:?}", out.diags);
    std::fs::remove_dir_all(dir).unwrap();
    // Files given in memory are held to it too.
    let memory = Config {
        source: Source::memory([("big.png", vec![0u8; 32 * 1024 * 1024 + 1])]),
        ..Config::default()
    };
    refused(&run("{image big.png}", memory), codes::FILE_TOO_LARGE);
}

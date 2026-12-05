//! Setting a printer up: the settings file `chit printer new` writes, the
//! printed tests (the quick check, T1 to T4, and the troubleshooting tests,
//! T5 to T10, one at a time), and the answers `chit printer set` writes
//! back into the file.
//!
//! Each test explains itself on the paper: why it's there, what chit
//! changes, what differs between its samples, what to look for, and what
//! to answer, even when they all look the same. Each sample is made with
//! the setting its answer would write, so it shows what that answer means.

pub use crate::settings::edit::SettingsFile;
use crate::settings::Printer;
use crate::{compile, Options};

/// One printed test.
#[derive(Debug)]
pub struct Test {
    /// What a person calls it: `T1`. A test keeps its code for good, and
    /// a code is never given to another test.
    pub code: &'static str,
    pub title: &'static str,
    /// What its answer sets, as the list shows it.
    pub setting: &'static str,
    /// On the quick check, rather than a troubleshooting test printed on
    /// its own.
    pub quick: bool,
    /// When you'd want it: the question it answers (quick check), or the
    /// fault it's for (troubleshooting).
    pub when: &'static str,
    /// The Troubleshooting page's question about that fault: its heading.
    pub question: &'static str,
    answer: Answer,
}

/// What a test's answers are, and what each writes.
#[derive(Debug)]
enum Answer {
    /// `yes` sets the key `true`; `no`, `false`.
    YesNo(&'static str),
    /// A letter for each sample: (letter, value written to the key, what
    /// it means).
    Letters(
        &'static str,
        &'static [(&'static str, &'static str, &'static str)],
    ),
    /// `same`, or the bytes that differ, by page: `cp1252:A4,B5`.
    CodePages,
}

pub const TESTS: &[Test] = &[
    Test {
        code: "T1",
        title: "QR codes",
        setting: "native_qr",
        quick: true,
        when: "does the printer make QR codes itself?",
        question: "",
        answer: Answer::YesNo("native_qr"),
    },
    Test {
        code: "T2",
        title: "Barcodes",
        setting: "native_barcode",
        quick: true,
        when: "does it make barcodes itself?",
        question: "",
        answer: Answer::YesNo("native_barcode"),
    },
    Test {
        code: "T3",
        title: "Box borders",
        setting: "native_box_lines",
        quick: true,
        when: "do its box lines join, or leave gaps?",
        question: "",
        answer: Answer::YesNo("native_box_lines"),
    },
    Test {
        code: "T4",
        title: "Cutter",
        setting: "has_cutter",
        quick: true,
        when: "is there a cutter?",
        question: "",
        answer: Answer::YesNo("has_cutter"),
    },
    Test {
        code: "T5",
        title: "Code pages",
        setting: "[codepages] changes",
        quick: false,
        when: "some characters print as the wrong ones",
        question: "Some characters print as the wrong ones",
        answer: Answer::CodePages,
    },
    Test {
        code: "T6",
        title: "Sideways barcodes",
        setting: "bar_shave_dots",
        quick: false,
        when: "a barcode on its side won't scan",
        question: "A barcode printed on its side won't scan",
        answer: Answer::Letters(
            "bar_shave_dots",
            &[
                ("A", "0", "bars as drawn"),
                ("B", "1", "1 dot off each bar"),
                ("C", "2", "2 dots off each bar"),
            ],
        ),
    },
    Test {
        code: "T7",
        title: "Drawn text height",
        setting: "raster_baseline_offset",
        quick: false,
        when: "drawn lines sit higher or lower than printed ones",
        question: "Drawn words sit higher or lower than the printer's own",
        answer: Answer::Letters(
            "raster_baseline_offset",
            &[
                ("A", "0", "drawn words not moved"),
                ("B", "2", "drawn words 2 dots lower"),
                ("C", "4", "drawn words 4 dots lower"),
            ],
        ),
    },
    Test {
        code: "T8",
        title: "Smallest text",
        setting: "smallest_text_mm",
        quick: false,
        when: "shrunk text is too small to read",
        question: "Text shrunk to fit is too small to read",
        answer: Answer::Letters(
            "smallest_text_mm",
            &[
                ("A", "2.1", "text no smaller than 2.1 mm"),
                ("B", "2.0", "text no smaller than 2.0 mm"),
                ("C", "1.5", "text no smaller than 1.5 mm"),
            ],
        ),
    },
    Test {
        code: "T9",
        title: "Space before a cut",
        setting: "feed_before_cut_mm",
        quick: false,
        when: "the cut clips the text, or wastes paper",
        question: "The cut clips the last line, or leaves too much blank paper",
        answer: Answer::Letters(
            "feed_before_cut_mm",
            &[
                ("A", "2.0", "2 mm of blank paper before a cut"),
                ("B", "3.0", "3 mm of blank paper before a cut"),
                ("C", "5.0", "5 mm of blank paper before a cut"),
            ],
        ),
    },
    Test {
        code: "T10",
        title: "Upside-down text",
        setting: "native_upside_down",
        quick: false,
        when: "turned blocks could print crisper and quicker",
        question: "Upside-down blocks print slowly, or not as crisp as the rest",
        answer: Answer::YesNo("native_upside_down"),
    },
];

/// The test `name` refers to: its code, in any case (`T1`, `t1`).
pub fn find(name: &str) -> Result<&'static Test, String> {
    TESTS
        .iter()
        .find(|t| t.code.eq_ignore_ascii_case(name))
        .ok_or_else(|| {
            let all: Vec<&str> = TESTS.iter().map(|t| t.code).collect();
            format!("no test `{name}`: the tests are {}", all.join(", "))
        })
}

/// What `chit printer test` lists: every test, its setting and when you'd
/// want it, with the commands for `file`.
pub fn list(file: &str) -> String {
    let row = |t: &Test| {
        format!(
            "  {:<4} {:<19} {:<22} {}\n",
            t.code, t.title, t.setting, t.when
        )
    };
    let mut s = format!("Quick check: chit printer check {file}\n");
    TESTS.iter().filter(|t| t.quick).for_each(|t| s += &row(t));
    s += &format!("When something looks wrong: chit printer test {file} T5\n");
    TESTS.iter().filter(|t| !t.quick).for_each(|t| s += &row(t));
    s += &format!("Answer a test: chit printer set {file} T5=same\n");
    s += &format!("Set anything:  chit printer set {file} feed_before_cut_mm=4\n");
    s
}

/// The same list for the book, as a table, each fault linking to its
/// question on the Troubleshooting page (`troubleshooting`, the page's
/// path from where the table goes).
pub(crate) fn table(troubleshooting: &str) -> String {
    let mut s = String::from("| Test | | Sets | When you'd want it |\n|---|---|---|---|\n");
    for t in TESTS {
        let when = match t.quick {
            true => t.when.to_owned(),
            false => format!("[{}]({troubleshooting}#{})", t.when, anchor(t.question)),
        };
        s += &format!("| {} | {} | `{}` | {when} |\n", t.code, t.title, t.setting);
    }
    s
}

/// Text that prints as given, with any `{` escaped.
fn lit(s: &str) -> String {
    s.replace('{', "{lb}")
}

/// One piece of a sheet: chit, and the change to the printer's settings
/// it's compiled with (a sample shows what its answer would set).
struct Part {
    src: String,
    set: Box<dyn Fn(&mut Printer)>,
}

fn part(src: impl Into<String>, set: impl Fn(&mut Printer) + 'static) -> Part {
    Part {
        src: src.into(),
        set: Box::new(set),
    }
}

/// Text compiled with the printer's own settings.
fn text(src: impl Into<String>) -> Part {
    part(src, |_| {})
}

/// The sheet's bytes: each part compiled with its own settings.
fn bytes(p: &Printer, parts: &[Part]) -> Vec<u8> {
    parts
        .iter()
        .flat_map(|x| {
            let mut o = Options {
                printer: p.clone(),
                ..Options::default()
            };
            (x.set)(&mut o.printer);
            compile(&x.src, &o).bytes
        })
        .collect()
}

/// About how much paper `bytes` take, in cm, to the nearest 10.
fn paper_cm(p: &Printer, bytes: &[u8]) -> usize {
    let dots = crate::preview::render(bytes, p).h as f64;
    let cm = dots / p.dots_per_mm / 10.0;
    ((cm / 10.0).round() as usize).max(1) * 10
}

/// The quick check, T1 to T4, for the printer `p` whose settings are in
/// `file`: its bytes.
pub fn quick_check(p: &Printer, file: &str) -> Vec<u8> {
    quick_sheet(p, file, quick_check_cm(p, file))
}

/// About how much paper the quick check takes, in cm.
pub fn quick_check_cm(p: &Printer, file: &str) -> usize {
    // Measured as printed: its head's own measure doesn't change its length.
    paper_cm(p, &quick_sheet(p, file, 10))
}

fn quick_sheet(p: &Printer, file: &str, cm: usize) -> Vec<u8> {
    let mut parts = vec![text(quick_head(file, cm))];
    for t in TESTS.iter().filter(|t| t.quick) {
        parts.extend(test_parts(p, t));
    }
    parts.push(text(quick_foot(file)));
    bytes(p, &parts)
}

/// One test, on its own, as `chit printer test FILE T6` prints it: T5
/// for just the code page `page` (by its name in the settings) when one is
/// given. Only T5 takes a page; a page the settings
/// don't list is an error naming those they do.
pub fn one_test_page(
    p: &Printer,
    file: &str,
    code: &str,
    page: Option<&str>,
) -> Result<Vec<u8>, String> {
    let t = find(code)?;
    if let Some(name) = page {
        if t.code != "T5" {
            return Err(format!(
                "{name}: only T5 prints one code page; {} takes no page",
                t.code
            ));
        }
        if !p.codepages.iter().any(|c| c.name == name) {
            let names: Vec<&str> = p.codepages.iter().map(|c| c.name.as_str()).collect();
            return Err(format!(
                "{file} has no code page `{name}`: its pages are {}",
                names.join(", ")
            ));
        }
    }
    let mut parts = test_parts_for(p, t, page);
    parts.push(text(one_foot(file, t)));
    Ok(bytes(p, &parts))
}

fn quick_head(file: &str, cm: usize) -> String {
    let n = TESTS.iter().filter(|t| t.quick).count();
    format!(
        "{{center}}{{big}}{{bold}}Quick check{{/bold}}{{/big}}
{} · {n} tests · about {cm} cm of paper{{/center}}

{n} tests of what your printer can do itself. Look at each, then type the answers it shows: the command is at the end. Skip any you're not sure of: its setting stays as it is, which on a new settings file is the safe one.
{{rule}}
",
        lit(file)
    )
}

fn quick_foot(file: &str) -> String {
    let answers: Vec<String> = TESTS
        .iter()
        .filter(|t| t.quick)
        .map(|t| format!("{}=yes", t.code))
        .collect();
    format!(
        "{{center}}{{bold}}Then type:{{/bold}}{{/center}}
chit printer set {}
  {}
Change any you saw differently, and leave out any you're not sure of. Every test, and when you'd want each:
chit printer test {}
{{cut}}
",
        lit(file),
        answers.join(" "),
        lit(file)
    )
}

fn one_foot(file: &str, t: &Test) -> String {
    format!(
        "
{{center}}{{bold}}Then type{{/bold}} your answer in place of the _:{{/center}}
chit printer set {} {}=_
{{cut}}
",
        lit(file),
        t.code
    )
}

/// A test's heading.
fn heading(t: &Test) -> String {
    format!("{{big}}{{bold}}{} {}{{/bold}}{{/big}}\n", t.code, t.title)
}

/// The answers to a yes-or-no test: what each means, then what to answer
/// if you're not sure.
fn yes_no(t: &Test, yes: &str, no: &str, unsure: &str) -> String {
    format!(
        "
Answer, one of:
{{bold}}{c}=yes{{/bold}} · {yes}
{{bold}}{c}=no{{/bold}} · {no}
{unsure}
",
        c = t.code
    )
}

/// The answers to a lettered test, then what to answer if they look the
/// same.
fn letters(t: &Test, same: &str) -> String {
    let all: Vec<String> = match &t.answer {
        Answer::Letters(_, v) => v
            .iter()
            .map(|(l, _, _)| format!("{{bold}}{}={l}{{/bold}}", t.code))
            .collect(),
        _ => Vec::new(),
    };
    format!("Answer, one of:\n{}\n{same}\n", all.join(" · "))
}

/// What a test prints: its heading, why it's there, its samples (each
/// made with the setting its answer writes), and its answers.
fn test_parts(p: &Printer, t: &Test) -> Vec<Part> {
    test_parts_for(p, t, None)
}

/// A test's parts; T5 for just the code page `page` if given.
fn test_parts_for(p: &Printer, t: &Test, page: Option<&str>) -> Vec<Part> {
    let mut out = vec![text(heading(t))];
    match t.code {
        "T1" => qr(t, &mut out),
        "T2" => barcode(t, &mut out),
        "T3" => box_borders(t, &mut out),
        "T4" => cutter(t, &mut out),
        "T5" => codepages(p, t, page, &mut out),
        "T6" => sideways(t, &mut out),
        "T7" => baseline(t, &mut out),
        "T8" => smallest(t, &mut out),
        "T9" => cut_gap(t, &mut out),
        _ => upside_down(t, &mut out),
    }
    out
}

fn qr(t: &Test, out: &mut Vec<Part>) {
    out.push(text("Most printers can make a QR code themselves, quickly and sharply, from just its text. Some can't, and print nothing, odd characters or a broken code. Until you say yours can, chit draws each QR code as a picture, which works on every printer.

Below, between the dotted lines, the printer has been asked to make a QR code itself.

{bold}Look for:{/bold} a square of black and white blocks between the lines. A phone's camera should read it as CHIT T1.
{rule dotted}
"));
    out.push(part("{-- Some printers lose a code sent straight after a picture, as the dotted line above is: this line of text between clears it. --}\n{center}The printer's own QR code:{/center}\n{center}{qr CHIT T1 size=4}{/center}\n", |q| {
        q.native_qr = true
    }));
    out.push(text(format!(
        "{{rule dotted}}\n{}{{rule}}\n",
        yes_no(
            t,
            "there's a square code",
            "blank, odd characters, or a broken code",
            "If you're not sure, answer no: chit keeps drawing QR codes, which always works."
        )
    )));
}

fn barcode(t: &Test, out: &mut Vec<Part>) {
    out.push(text("Most printers can make a barcode themselves, quickly and sharply, from just its text. Some can't, and print nothing, odd characters or broken bars. Until you say yours can, chit draws each barcode as a picture, which works on every printer.

Below, between the dotted lines, the printer has been asked to make a barcode itself.

{bold}Look for:{/bold} black bars of different widths between the lines, with CHIT-T2 printed under them.
{rule dotted}
"));
    out.push(part(
        "{-- Some printers lose a code sent straight after a picture, as the dotted line above is: this line of text between clears it. --}\n{center}The printer's own barcode:{/center}\n{center}{barcode CHIT-T2 height=60}{/center}\n",
        |q| q.native_barcode = true,
    ));
    out.push(text(format!(
        "{{rule dotted}}\n{}{{rule}}\n",
        yes_no(
            t,
            "there are bars, with CHIT-T2 under them",
            "blank, odd characters, or broken bars",
            "If you're not sure, answer no: chit keeps drawing barcodes, which always works."
        )
    )));
}

fn box_borders(t: &Test, out: &mut Vec<Part>) {
    out.push(text("Printers have characters for drawing boxes: lines, corners and joins. Printed one row under another, they should meet in an unbroken border. On some printers each row sits a little apart from the next, so a box's sides show white gaps between the rows. Until you say yours joins them, chit draws box and table lines as pictures, which always join.

Below is a box made of the printer's own characters, three rows of text tall.

{bold}Look for:{/bold} the box's left and right sides. Do they run unbroken from top to bottom, or are there thin white gaps where one row meets the next?
"));
    out.push(part("{box width=24}One\nTwo\nThree{/box}\n", |q| {
        q.native_box_lines = true;
        q.min_line_dots = crate::plan::BOX_PITCH;
    }));
    out.push(text(format!(
        "{}{{rule}}\n",
        yes_no(
            t,
            "the sides are unbroken",
            "there are gaps in the sides",
            "If you're not sure, answer no: chit keeps drawing box lines, which always join."
        )
    )));
}

fn cutter(t: &Test, out: &mut Vec<Part>) {
    out.push(text(format!(
        "Most receipt printers have a blade that cuts the paper after each receipt; some have only a toothed edge to tear it against. Chit needs to know which: without a cutter, a cut instead feeds the paper up so you can tear it off below the last line.

The printer has been asked to cut the paper just below the ▲ line at the end of this test. The cut may go right through, or leave a strip holding the paper together.

{{bold}}Look for:{{/bold}} a cut across the paper below the ▲ line.
{}",
        yes_no(
            t,
            "the paper was cut, through or nearly",
            "no cut: the paper runs on whole",
            "If you're not sure, answer no: a cut then feeds the paper up to tear off, which works on every printer."
        )
    )));
    out.push(part(
        "▲ the cut comes below this line\n{cut partial}\n",
        |q| q.has_cutter = true,
    ));
}

/// T5: each row of each code page printed by the printer, then drawn.
fn codepages(p: &Printer, t: &Test, only: Option<&str>, out: &mut Vec<Part>) {
    let shown = || {
        p.codepages
            .iter()
            .filter(|c| only.is_none_or(|o| c.name == o))
    };
    out.push(text("Printers keep their characters in code pages: tables of 256, one character for each byte. Chit picks the page that has each character you write and sends its byte. But some printers' pages differ from the standard ones, so a byte prints a different character from the one chit meant.

Below, each row of a page is printed twice: first by the printer, from its own page, then drawn by chit underneath, showing what that page should have. Each pair is followed by a gap.

{bold}Look for:{/bold} a character in a printed row that differs from the one drawn under it. Each row is labelled 8x to Fx, and the columns 0 to F, so a character's name is its row and column: A4 is row Ax, column 4.
"));
    for cp in shown() {
        out.push(text(format!(
            "\n{{bold}}Page {}{{/bold}}, selected as number {}\n{{space 3}}0 1 2 3 4 5 6 7 8 9 A B C D E F\n",
            lit(&cp.name),
            cp.page
        )));
        for hi in 8..16u8 {
            out.push(text(codepage_row(cp, hi)));
        }
    }
    let pages: Vec<&str> = shown().map(|c| c.name.as_str()).collect();
    let two = match pages.as_slice() {
        [a, b, ..] => format!(" ({}:A4,B5,{}:9B for two pages)", lit(a), lit(b)),
        _ => String::new(),
    };
    out.push(text(format!(
        "
Answer, one of:
{{bold}}{c}=same{{/bold}} · every printed row matches
{{bold}}{c}={first}:A4,B5{{/bold}} · the characters that differ, after their page's name{two}
Chit then draws those characters as pictures, so they print as you wrote them. If you're not sure whether two match, list it: a drawn character always prints right.
",
        c = t.code,
        first = lit(pages.first().copied().unwrap_or("cp437")),
    )));
}

/// One row of a code page: bytes `hi`0 to `hi`F, sent as they are (`{raw}`,
/// so each prints whatever the printer has), then the characters the page
/// should have there, drawn, then a gap.
fn codepage_row(cp: &crate::codepage::CodePage, hi: u8) -> String {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let mut raw = vec![0x1B, b't', cp.page];
    raw.extend(format!("{hi:X}x ").bytes());
    let mut drawn = format!("{hi:X}x ");
    for lo in 0..16u8 {
        let b = hi << 4 | lo;
        // A byte the page leaves empty is sent as a space, as it's drawn.
        let c = cp.decode(b).filter(|c| !c.is_control() && *c != '\u{AD}');
        raw.extend([if c.is_some() { b } else { b' ' }, b' ']);
        drawn.push(c.unwrap_or(' '));
        drawn.push(' ');
    }
    raw.push(b'\n');
    format!(
        "{{raw {}}}\n{{raster=always}}{}{{/raster}}\n{{feed 1mm}}\n",
        hex(&raw),
        lit(drawn.trim_end())
    )
}

fn sideways(t: &Test, out: &mut Vec<Part>) {
    out.push(text("A barcode printed on its side has its bars running across the paper. The print head heats each bar's dots as the paper moves past, and that heat spreads along the paper, so bars running across come out slightly thicker than they should. Thick bars can make a barcode hard to scan. Chit can make each bar thinner by a dot or two to make up for it.

Below are three barcodes, all on their side, all with the same data. Each has its bars thinned by a different amount.

{bold}Look for:{/bold} scan each with a barcode scanner or a scanning app. Which scans first time, most easily?
"));
    lettered(
        t,
        out,
        |l, label| {
            format!("\n{{bold}}Barcode {l}:{{/bold}} {label}\n{{turn 90}}{{barcode SIDE-{l} width=3 height=60 text=none}}{{/turn}}\n")
        },
        |q, v| q.bar_shave_dots = v.parse().unwrap(),
    );
    out.push(text(format!("\n{}", letters(t, "If they all scan equally well, answer B, the middle one, which leaves room either way. If none scans, answer B too: the barcode may be too small, so use a wider one (width=3 or more) on your receipts."))));
}

fn baseline(t: &Test, out: &mut Vec<Part>) {
    out.push(text("Chit prints most lines in the printer's own font, but draws some as pictures (outline fonts, emoji, some languages). A drawn line's words must sit where the printer would put its own words in that line. If they sit too high, the gap above the drawn line looks smaller than the gap below it; too low, and it's the other way round. Printers place their letters slightly differently, so chit can move its drawn words down a dot or two to match.

Below are three blocks. Each has three lines: printed, drawn, printed. In each block the drawn words are moved down by a different amount.

{bold}Look for:{/bold} the block where the gap above the drawn line matches the gap below it.
"));
    lettered(
        t,
        out,
        |l, label| {
            format!("\n{{bold}}Block {l}:{{/bold}} {label}\nPrinted Hxg Hxg Hxg\n{{raster=always}}Drawn Hxg Hxg Hxg{{/raster}}\nPrinted Hxg Hxg Hxg\n")
        },
        |q, v| q.raster_baseline_offset = v.parse().unwrap(),
    );
    out.push(text(format!("\n{}", letters(t, "If more than one looks even, answer the first of them: the drawn words are moved no more than they need. If none does, answer the nearest."))));
}

fn smallest(t: &Test, out: &mut Vec<Part>) {
    out.push(text("When a line is too long for the paper, chit can shrink it to fit instead of wrapping it. The smaller the text, the more fits, but at some size it gets hard to read. Chit needs to know how small it may go on your printer. Printers differ: on some, small text blurs; on others it stays crisp.

Below are three blocks. Each has the same sentence, shrunk to a different size.

{bold}Look for:{/bold} the smallest block you'd still be happy for a customer to read.
"));
    let long = "The quick brown fox jumps over the lazy dog. 0123456789 ";
    lettered(
        t,
        out,
        move |l, _| {
            match l {
            "A" => format!("\n{{bold}}Block A:{{/bold}} 2.1 mm tall, the printer's small font\n{{small}}{}{{/small}}\n", &long[..48]),
            "B" => format!("\n{{bold}}Block B:{{/bold}} 2.0 mm tall, drawn\n{{overflow=fit}}{long}{}{{/overflow}}\n", &long[..16]),
            _ => format!("\n{{bold}}Block C:{{/bold}} 1.5 mm tall, drawn\n{{overflow=fit}}{long}{}{{/overflow}}\n", &long[..30]),
        }
        },
        |q, v| q.smallest_text_mm = v.parse().unwrap(),
    );
    out.push(text(format!("\n{}", letters(t, "If all are easy to read, answer C. If even A is hard to read, answer A, the largest: with it, chit shrinks text no further than the printer's small font."))));
}

fn cut_gap(t: &Test, out: &mut Vec<Part>) {
    out.push(text("When chit cuts the paper, it first feeds a little blank paper past the last line, so the cut doesn't go through the text. Too little, and the cut can clip the bottom of the letters; too much wastes paper on every receipt. Printers feed and cut slightly differently, so chit needs to know how much is right on yours.

Below are three blocks. Each ends with a partial cut, a slit that leaves the paper attached, after a different amount of blank paper.

{bold}Look for:{/bold} the block whose cut sits just below its last line, without touching the letters.
"));
    lettered(
        t,
        out,
        |l, _| {
            let mm = match l {
                "A" => 2,
                "B" => 3,
                _ => 5,
            };
            // After a cut, the blade's gap is space enough.
            let gap = if l == "A" { "\n" } else { "" };
            format!("{gap}{{bold}}Block {l}:{{/bold}} {mm} mm of blank paper\nThe last line of Block {l} Hxg\n{{cut partial}}\n")
        },
        |q, v| {
            q.feed_before_cut_mm = v.parse().unwrap();
            q.has_cutter = true;
        },
    );
    out.push(text(letters(t, "If all are clear of the letters, answer A: it uses the least paper. If even C's cut touches the letters, answer C.")));
}

fn upside_down(t: &Test, out: &mut Vec<Part>) {
    out.push(text("A chit can turn a block upside down, so it reads the right way up from the other side of the counter. Chit can turn it two ways. It can draw the whole block as a picture, which works on every printer. Or it can ask the printer to turn its own text, which is crisper and quicker, but not every printer can do it. Chit only asks the printer when you say it can.

Below are two blocks with the same lines. Turn the paper round to read them.

{bold}Look for:{/bold} whether Block A reads the same as Block B: the same lines, in the same order, each at the same side of the paper.
"));
    let block = "{center}{turn 180}\n{big}TABLE 4{/big}\n{left}At the left{/left}\nCentred\n{right}At the right{/right}\n{/turn}{/center}\n";
    out.push(text("\n{bold}Block A:{/bold} turned by the printer\n"));
    out.push(part(block, |q| q.native_upside_down = true));
    out.push(text("\n{bold}Block B:{/bold} drawn by chit\n"));
    out.push(part(block, |q| q.native_upside_down = false));
    out.push(text(yes_no(
        t,
        "they read the same",
        "Block A is the right way up, garbled, or different",
        "If you're not sure, answer no: chit keeps drawing turned blocks, which always works.",
    )));
}

/// Each lettered sample of `t`: `src` gives its chit from its letter and
/// what it means, and `set` puts its value in the settings it's made with.
fn lettered(
    t: &Test,
    out: &mut Vec<Part>,
    src: impl Fn(&str, &str) -> String,
    set: fn(&mut Printer, &str),
) {
    let Answer::Letters(_, variants) = &t.answer else {
        return;
    };
    for (l, v, label) in variants.iter() {
        out.push(part(src(l, label), move |q| set(q, v)));
    }
}

/// `chit printer set`'s answers and settings, `T1=yes` or `key=value`,
/// written into `f`, changing only those values. Each line of the result
/// says what was set.
pub fn set(f: &mut SettingsFile, given: &[String]) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    for kv in given {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| format!("give a test's answer, like T1=yes, or a setting, like has_cutter=false, not `{kv}`"))?;
        let (k, v) = (k.trim(), v.trim());
        let looks_like_test =
            k.len() > 1 && k.starts_with(['T', 't']) && k[1..].chars().all(|c| c.is_ascii_digit());
        match looks_like_test {
            true => done.push(answer(f, find(k)?, v)?),
            false => done.push(setting(f, k, v)?),
        }
    }
    // What the file now says must load.
    Printer::from_toml(&f.text())?;
    Ok(done)
}

/// Write the answer `v` to the test `t`.
fn answer(f: &mut SettingsFile, t: &Test, v: &str) -> Result<String, String> {
    let code = t.code;
    match &t.answer {
        Answer::YesNo(key) => {
            let on = match v.to_ascii_lowercase().as_str() {
                "yes" => true,
                "no" => false,
                _ => {
                    return Err(format!(
                        "`{v}` isn't an answer to {code}: answer {code}=yes or {code}=no"
                    ))
                }
            };
            f.set(key, on);
            Ok(format!("{code}: {key} = {on}"))
        }
        Answer::Letters(key, variants) => {
            let (_, value, label) = variants
                .iter()
                .find(|(l, _, _)| l.eq_ignore_ascii_case(v))
                .ok_or_else(|| {
                    let all: Vec<String> =
                        variants.iter().map(|x| format!("{code}={}", x.0)).collect();
                    format!("`{v}` isn't an answer to {code}: answer {}", all.join(", "))
                })?;
            let item = value.parse::<toml_edit::Value>().unwrap();
            f.set(key, item);
            Ok(format!("{code}: {key} = {value} ({label})"))
        }
        Answer::CodePages => codepage_answer(f, code, v),
    }
}

/// T5's answer: `same`, or the bytes that differ, each list after its
/// page's name (`cp1252:A4,B5,cp437:9B`), each marked in that page's
/// `changes` as having nothing usable.
fn codepage_answer(f: &mut SettingsFile, code: &str, v: &str) -> Result<String, String> {
    if v.eq_ignore_ascii_case("same") {
        return Ok(format!(
            "{code}: every code page matches: nothing to change"
        ));
    }
    let p = Printer::from_toml(&f.text())?;
    let mut page: Option<String> = None;
    let mut marked: Vec<String> = Vec::new();
    for item in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let byte = match item.split_once(':') {
            Some((name, b)) => {
                if !p.codepages.iter().any(|c| c.name == name) {
                    let all: Vec<&str> = p.codepages.iter().map(|c| c.name.as_str()).collect();
                    return Err(format!(
                        "{code}: this printer has no page `{name}`: its pages are {}",
                        all.join(", ")
                    ));
                }
                page = Some(name.to_owned());
                b
            }
            None => item,
        };
        let Some(name) = &page else {
            return Err(format!(
                "{code}: say which page first, like {code}=cp437:{item}"
            ));
        };
        let hex = byte.trim_start_matches("0x").trim_start_matches("0X");
        let b = u8::from_str_radix(hex, 16)
            .ok()
            .filter(|b| hex.len() == 2 && *b >= 0x20)
            .ok_or_else(|| {
                format!(
                    "{code}: `{byte}` isn't a character's name: give its row and column, like A4"
                )
            })?;
        f.set_codepage_change(name, &p, b);
        marked.push(format!("{name} {b:02X}"));
    }
    if marked.is_empty() {
        return Err(format!("`{v}` isn't an answer to {code}: answer {code}=same, or the characters that differ, like {code}=cp437:A4,B5"));
    }
    Ok(format!(
        "{code}: drawn from now on: {} (`changes` = \"\")",
        marked.join(", ")
    ))
}

/// Any top-level setting, `key=value`: the value as TOML (`true`, `4`,
/// `["GS ( L"]`), or else as text.
fn setting(f: &mut SettingsFile, k: &str, v: &str) -> Result<String, String> {
    if TABLES.contains(&k) {
        return Err(format!("`{k}` is a table: edit it in the file"));
    }
    if !keys().any(|x| x == k) {
        let near = crate::diag::did_you_mean(k, keys());
        let hint = near
            .map(|n| format!(": did you mean `{n}`?"))
            .unwrap_or_default();
        return Err(format!("no setting is called `{k}`{hint}"));
    }
    let value = v
        .parse::<toml_edit::Value>()
        .unwrap_or_else(|_| toml_edit::Value::from(v));
    let shown = value.to_string().trim().to_owned();
    let mut trial = SettingsFile::parse(std::path::Path::new("check.toml"), &f.text())?;
    trial.set(k, value.clone());
    Printer::from_toml(&trial.text()).map_err(|e| format!("{k} = {shown}: {e}"))?;
    f.set(k, value);
    Ok(format!("{k} = {shown}"))
}

/// The settings file `chit printer new` writes for a printer `width_dots`
/// wide, named for its file, `file`: made on `date`. The quick check's
/// settings are there with their safe values; the troubleshooting tests'
/// are there commented out, at their defaults, to set when needed. The
/// printer's `address` is written if given, else shown commented out.
pub fn new_file(file: &str, width_dots: usize, date: &str, address: Option<&str>) -> String {
    let name = std::path::Path::new(file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "printer".into());
    let d = Printer::default();
    let paper = match width_dots {
        576 => "80 mm paper".to_owned(),
        384 => "58 mm paper".to_owned(),
        w => format!("{} mm printed across", w as f64 / d.dots_per_mm),
    };
    let named = toml_edit::Value::from(name.as_str()).to_string();
    let line = |setting: String, note: &str| format!("{setting:<27} # {note}\n");
    let mut s = format!(
        "# {file}: settings for one printer. Made by chit printer new, {date}.
# Every setting is in the book: Printers > The settings file.
# Change one: chit printer set {file} has_cutter=false
name = {}
{}{}# Found by the quick check (chit printer check {file}):
",
        named.trim(),
        line(format!("width_dots = {width_dots}"), &paper),
        match address {
            Some(a) => line(
                format!("address = {}", toml_edit::Value::from(a).to_string().trim()),
                "where chit sends, unless --to or CHIT_TO says",
            ),
            None => format!(
                "{:<29} where chit sends, unless --to or CHIT_TO says\n",
                "# address = \"kitchen:9100\""
            ),
        },
    );
    let quick = [
        (
            "native_qr",
            d.native_qr,
            "T1: does the printer make QR codes? false: chit draws them",
        ),
        (
            "native_barcode",
            d.native_barcode,
            "T2: does it make barcodes? false: chit draws them",
        ),
        (
            "native_box_lines",
            d.native_box_lines,
            "T3: do its box lines join? false: chit draws them",
        ),
        (
            "has_cutter",
            d.has_cutter,
            "T4: is there a cutter? false: a cut feeds the paper to tear off",
        ),
    ];
    for (k, v, note) in quick {
        s += &line(format!("{k} = {v}"), note);
    }
    s += &format!(
        "# Troubleshooting tests set these, if you need them (chit printer test {file}):\n"
    );
    let fixes: [(&str, String); 5] = [
        ("bar_shave_dots", d.bar_shave_dots.to_string()),
        (
            "raster_baseline_offset",
            d.raster_baseline_offset.to_string(),
        ),
        ("smallest_text_mm", format!("{:?}", d.smallest_text_mm)),
        ("feed_before_cut_mm", format!("{:?}", d.feed_before_cut_mm)),
        ("native_upside_down", d.native_upside_down.to_string()),
    ];
    for (k, v) in fixes {
        let code = TESTS.iter().find(|t| t.setting == k).map_or("", |t| t.code);
        s += &format!("{:<29} {code}\n", format!("# {k} = {v}"));
    }
    s
}

/// What `chit printer show` says: each setting in effect, and whether the
/// file gives it or it's chit's default, with the test that sets it.
pub fn show(file_text: &str, p: &Printer) -> String {
    let given: toml::Table = toml::from_str(file_text).unwrap_or_default();
    let all = toml::Table::try_from(p).unwrap_or_default();
    let mut s = String::new();
    for k in keys() {
        let value = match (all.get(k), k) {
            (Some(v), _) => inline(v),
            (None, "codepages") => "cp437 only, as page 0".into(),
            (None, _) if TABLES.contains(&k) => "none".into(),
            (None, "lacks") => "[]".into(),
            (None, _) => "unset".into(),
        };
        let from = match given.contains_key(k) {
            true => "file",
            false => "default",
        };
        let test = TESTS
            .iter()
            .find(|t| t.setting.trim_start_matches('[').starts_with(k))
            .map_or(String::new(), |t| format!("  {}", t.code));
        s += &format!("{k:<24} {value:<14} {from}{test}\n");
    }
    s
}

/// The settings that are tables, set in the file itself.
const TABLES: &[&str] = &["codepages", "fonts", "logos", "limits"];

/// Every setting's key, in the book's order.
fn keys() -> impl Iterator<Item = &'static str> + Clone {
    SETTING_GROUPS
        .iter()
        .flat_map(|(_, keys)| keys.iter().copied())
}

/// A value on one line, as TOML writes it inline.
fn inline(v: &toml::Value) -> String {
    let mut t = toml::Table::new();
    t.insert("v".into(), v.clone());
    let text = toml::to_string(&t).unwrap_or_default();
    match text.strip_prefix("v = ") {
        Some(one) if !one.trim_end().contains('\n') => one.trim_end().to_owned(),
        _ => match v {
            toml::Value::Table(t) => format!("{} entries", t.len()),
            other => other.to_string(),
        },
    }
}

/// A heading's anchor, as GitHub and mdBook make it.
pub(crate) fn anchor(title: &str) -> String {
    let t: String = title
        .chars()
        .filter(|c| !matches!(c, '`' | '*'))
        .collect::<String>()
        .trim()
        .to_lowercase();
    t.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The printer settings in groups, in the book's order. The summary page
/// fails if a setting isn't in one, so a new setting can't be left out of
/// the pages.
pub(crate) const SETTING_GROUPS: &[(&str, &[&str])] = &[
    (
        "the paper",
        &[
            "name",
            "address",
            "width_dots",
            "left_offset_dots",
            "dots_per_mm",
        ],
    ),
    (
        "text",
        &[
            "line_pitch_dots",
            "raster_baseline_offset",
            "merge_raster",
            "raster_font",
            "smallest_text_mm",
            "min_line_dots",
            "native_box_lines",
            "native_upside_down",
        ],
    ),
    (
        "characters",
        &["codepages", "double_byte", "double_byte_size"],
    ),
    ("codes", &["native_qr", "native_barcode", "bar_shave_dots"]),
    (
        "cutting",
        &["has_cutter", "feed_before_cut_mm", "blade_gap_mm"],
    ),
    (
        "the rest",
        &[
            "quirks",
            "lacks",
            "fonts",
            "logos",
            "logo_max_bytes",
            "limits",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn file(src: &str) -> SettingsFile {
        SettingsFile::parse(Path::new("k.toml"), src).unwrap()
    }

    fn given(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// The whole chit of each sheet, its parts together.
    fn chit_of(parts: &[Part]) -> String {
        parts.iter().map(|x| x.src.as_str()).collect()
    }

    /// Codes are fixed: T1 to T4 on the quick check, T5 to T10 one at a time.
    #[test]
    fn codes_are_fixed() {
        let codes: Vec<&str> = TESTS.iter().map(|t| t.code).collect();
        assert_eq!(
            codes,
            ["T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8", "T9", "T10"]
        );
        let quick: Vec<&str> = TESTS.iter().filter(|t| t.quick).map(|t| t.code).collect();
        assert_eq!(quick, ["T1", "T2", "T3", "T4"]);
        assert!(TESTS.iter().all(|t| t.quick == t.question.is_empty()));
        assert!(find("t10").is_ok());
        let e = find("T11").unwrap_err();
        assert!(e.contains("T1, T2") && e.contains("T10"), "{e}");
    }

    #[test]
    fn the_list() {
        insta::assert_snapshot!(list("kitchen.toml"));
    }

    /// Each test's chit, with what it explains and its answers.
    #[test]
    fn each_test() {
        let p = Printer::from_toml("[codepages]\ncp437 = 0\ncp1252 = 16\n").unwrap();
        for t in TESTS {
            let mut parts = test_parts(&p, t);
            parts.push(text(one_foot("kitchen.toml", t)));
            insta::assert_snapshot!(t.code, chit_of(&parts));
        }
        insta::assert_snapshot!(
            "quick",
            format!(
                "{}{}",
                quick_head("kitchen.toml", 40),
                quick_foot("kitchen.toml")
            )
        );
    }

    /// Every sheet compiles without a problem, for the default printer and
    /// for one with every setting the other way.
    #[test]
    fn sheets_compile_cleanly() {
        let other = Printer::from_toml("native_qr = true\nnative_barcode = true\nnative_box_lines = true\nhas_cutter = false\nmin_line_dots = 27\nnative_upside_down = true\n[codepages]\ncp437 = 0\ncp1252 = { page = 16, changes = { 0xA4 = \"\" } }\n").unwrap();
        for p in [Printer::default(), other] {
            for t in TESTS {
                for x in test_parts(&p, t) {
                    let mut o = Options {
                        printer: p.clone(),
                        ..Options::default()
                    };
                    (x.set)(&mut o.printer);
                    let out = compile(&x.src, &o);
                    let problems: Vec<_> = out
                        .diags
                        .iter()
                        .filter(|d| d.level != crate::diag::Level::Hint)
                        .collect();
                    assert!(problems.is_empty(), "{}: {}\n{problems:?}", t.code, x.src);
                }
            }
            assert!(quick_check(&p, "k.toml").len() > 1000);
        }
    }

    /// No sheet sends a code straight after a picture, which some printers
    /// lose (`codes_lost_after_picture`): each previews the same with that
    /// quirk as without, so the tests work before the quirks are known.
    #[test]
    fn no_code_straight_after_a_picture() {
        let other = Printer::from_toml("native_qr = true\nnative_barcode = true\nnative_box_lines = true\nnative_upside_down = true\n").unwrap();
        for p in [Printer::default(), other] {
            let lossy = Printer {
                quirks: vec![crate::emit::CODES_LOST_AFTER_PICTURE.into()],
                ..p.clone()
            };
            let mut sheets = vec![("quick", quick_check(&p, "k.toml"))];
            for t in TESTS {
                sheets.push((t.code, one_test_page(&p, "k.toml", t.code, None).unwrap()));
            }
            for (name, b) in sheets {
                assert!(
                    crate::preview::read(&b, &p).png() == crate::preview::read(&b, &lossy).png(),
                    "{name}: a code straight after a picture"
                );
            }
        }
    }

    /// Each sample is made with the setting its answer writes.
    #[test]
    fn samples_show_their_answers() {
        let p = Printer::default();
        let b = |code: &str| one_test_page(&p, "k.toml", code, None).unwrap();
        let has = |b: &[u8], w: &[u8]| b.windows(w.len()).any(|x| x == w);
        // T1, T2: the printer's own codes, though the settings draw them.
        assert!(has(&quick_check(&p, "k.toml"), b"\x1d(k"));
        assert!(has(&quick_check(&p, "k.toml"), b"\x1dk"));
        // T3: the box in the printer's own characters.
        let parts = test_parts(&p, find("T3").unwrap());
        assert!(has(&bytes(&p, &parts), &[0xDA, 0xC4]));
        // T10: one block turned by the printer, the other drawn.
        assert!(has(&b("T10"), b"\x1b{\x01"));
        // T5: each page's bytes as they are.
        assert!((0x80..=0xFF_u8).all(|x| b("T5").contains(&x)));
    }

    #[test]
    fn answers_write_their_settings() {
        let mut f = file("name = \"k\"\n");
        let done = set(
            &mut f,
            &given(&["T1=yes", "t3=No", "T6=c", "T8=B", "T10=yes"]),
        )
        .unwrap();
        assert_eq!(
            done,
            [
                "T1: native_qr = true",
                "T3: native_box_lines = false",
                "T6: bar_shave_dots = 2 (2 dots off each bar)",
                "T8: smallest_text_mm = 2.0 (text no smaller than 2.0 mm)",
                "T10: native_upside_down = true",
            ]
        );
        let p = Printer::from_toml(&f.text()).unwrap();
        assert!(p.native_qr && !p.native_box_lines && p.native_upside_down);
        assert_eq!((p.bar_shave_dots, p.smallest_text_mm), (2, 2.0));
        let e = set(&mut f, &given(&["T6=Z"])).unwrap_err();
        assert!(e.contains("T6=A, T6=B, T6=C"), "{e}");
        let e = set(&mut f, &given(&["T1=maybe"])).unwrap_err();
        assert!(e.contains("T1=yes or T1=no"), "{e}");
        assert!(set(&mut f, &given(&["T12=yes"]))
            .unwrap_err()
            .starts_with("no test `T12`"));
    }

    #[test]
    fn any_setting_can_be_set() {
        let mut f = file("name = \"k\"\n");
        let done = set(
            &mut f,
            &given(&[
                "feed_before_cut_mm=4",
                "lacks=[\"GS ( L\"]",
                "raster_font=spleen",
            ]),
        )
        .unwrap();
        assert_eq!(
            done,
            [
                "feed_before_cut_mm = 4",
                "lacks = [\"GS ( L\"]",
                "raster_font = \"spleen\""
            ]
        );
        let e = set(&mut f, &given(&["feed_befor_cut_mm=4"])).unwrap_err();
        assert!(e.contains("did you mean `feed_before_cut_mm`?"), "{e}");
        let e = set(&mut f, &given(&["min_line_dots=20"])).unwrap_err();
        assert!(e.contains("less than a line of text"), "{e}");
        assert!(set(&mut f, &given(&["codepages=1"]))
            .unwrap_err()
            .contains("is a table"));
        // Nothing wrong was written.
        assert!(!f.text().contains("min_line_dots"));
    }

    /// T5 prints one page when it's named; a page not listed, or a page
    /// for another test, is an error.
    #[test]
    fn code_page_test_for_one_page() {
        let p = Printer::from_toml("[codepages]\ncp437 = 0\ncp1252 = 16\n").unwrap();
        let has = |b: &[u8], w: &[u8]| b.windows(w.len()).any(|x| x == w);
        let all = one_test_page(&p, "k.toml", "T5", None).unwrap();
        assert!(has(&all, b"\x1bt\x008x") && has(&all, b"\x1bt\x108x"));
        let one = one_test_page(&p, "k.toml", "T5", Some("cp1252")).unwrap();
        assert!(!has(&one, b"\x1bt\x008x") && has(&one, b"\x1bt\x108x"));
        assert_eq!(
            one_test_page(&p, "k.toml", "T5", Some("cp850")).unwrap_err(),
            "k.toml has no code page `cp850`: its pages are cp437, cp1252"
        );
        assert!(one_test_page(&p, "k.toml", "T6", Some("cp1252"))
            .unwrap_err()
            .contains("only T5"));
    }

    /// T5's answer marks the bytes that differ, page by page.
    #[test]
    fn code_page_answers() {
        let mut f = file(
            "name = \"k\"\n\n[codepages]\ncp437 = 0   # box drawing\ncp1252 = { page = 16 }\n",
        );
        let done = set(&mut f, &given(&["T5=cp437:9B,0xA4,cp1252:80"])).unwrap();
        assert_eq!(
            done,
            ["T5: drawn from now on: cp437 9B, cp437 A4, cp1252 80 (`changes` = \"\")"]
        );
        let p = Printer::from_toml(&f.text()).unwrap();
        assert_eq!(p.codepages.get(0).unwrap().decode(0x9B), None);
        assert_eq!(p.codepages.get(0).unwrap().decode(0x80), Some('Ç'));
        assert_eq!(p.codepages.get(16).unwrap().decode(0x80), None);
        assert!(f.text().contains("# box drawing"), "{}", f.text());
        assert_eq!(
            set(&mut f, &given(&["T5=same"])).unwrap(),
            ["T5: every code page matches: nothing to change"]
        );
        assert!(set(&mut f, &given(&["T5=A4"]))
            .unwrap_err()
            .contains("say which page first"));
        assert!(set(&mut f, &given(&["T5=cp850:A4"]))
            .unwrap_err()
            .contains("no page `cp850`"));
        assert!(set(&mut f, &given(&["T5=cp437:G4"]))
            .unwrap_err()
            .contains("isn't a character's name"));
        // With no `[codepages]`, the default page is written out with its change.
        let mut f = file("name = \"k\"\n");
        set(&mut f, &given(&["T5=cp437:9B"])).unwrap();
        let p = Printer::from_toml(&f.text()).unwrap();
        assert_eq!(p.codepages.get(0).unwrap().decode(0x9B), None);
    }

    /// A new file: the quick check's settings at their safe values, and the
    /// troubleshooting tests' commented out; each set in place.
    #[test]
    fn a_new_file() {
        let text = new_file("kitchen.toml", 576, "2026-12-04", None);
        insta::assert_snapshot!(text);
        let p = Printer::from_toml(&text).unwrap();
        assert_eq!(p.name, "kitchen");
        assert!(!p.native_qr && !p.native_barcode && !p.native_box_lines && p.has_cutter);
        let mut f = file(&text);
        set(
            &mut f,
            &given(&[
                "T9=C",
                "T1=yes",
                "native_upside_down=true",
                "address=kitchen:9100",
            ]),
        )
        .unwrap();
        let after = f.text();
        assert!(
            after.contains("\nfeed_before_cut_mm = 5.0      # T9\n"),
            "{after}"
        );
        assert!(
            after.contains("\nnative_upside_down = true     # T10\n"),
            "{after}"
        );
        assert!(
            after.contains("\nnative_qr = true            # T1:"),
            "{after}"
        );
        assert!(
            after.contains("\naddress = \"kitchen:9100\"      # where chit sends"),
            "{after}"
        );
        assert_eq!(after.matches("feed_before_cut_mm").count(), 1);
        assert!(new_file("bar.toml", 384, "x", None)
            .contains("width_dots = 384            # 58 mm paper"));
        let at = new_file("bar.toml", 384, "x", Some("10.0.0.5:9100"));
        assert!(
            at.contains("\naddress = \"10.0.0.5:9100\"   # where chit sends"),
            "{at}"
        );
        assert_eq!(
            Printer::from_toml(&at).unwrap().address.as_deref(),
            Some("10.0.0.5:9100")
        );
    }

    #[test]
    fn show_says_where_each_comes_from() {
        let src = "name = \"k\"\nnative_qr = true\n";
        let s = show(src, &Printer::from_toml(src).unwrap());
        assert!(
            s.contains("native_qr                true           file  T1\n"),
            "{s}"
        );
        assert!(
            s.contains("native_barcode           false          default  T2\n"),
            "{s}"
        );
        assert!(s.contains("codepages"), "{s}");
    }
}

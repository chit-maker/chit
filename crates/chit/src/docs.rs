//! The generated reference: one Markdown page per feature, from its schema,
//! with each example in the feature's `examples/` folder rendered to PNG.

use std::path::Path;
use std::sync::LazyLock;

pub mod plain;
pub mod summary;

use crate::diag::ALL as ALL_CODES;
use crate::features::example_params;
use crate::features::{Applies, Feature, Kind, Opt, Registry, Ty};
use crate::modes::{mode_def, ModePage, MODES, MODE_PAGES};
use crate::setup::anchor;
use crate::Options;

// The fixed text of the generated pages, in Markdown, a file each in
// `src/docs/text`: `{{name}}` marks where `fill` puts what's read from the
// library.
const BOOK_SUMMARY: &str = include_str!("docs/text/book-summary.md");
const REFERENCE_INDEX: &str = include_str!("docs/text/reference-index.md");
const PRINTERS_WRONG: &str = include_str!("docs/text/printers-that-get-things-wrong.md");
const SYNTAX_PAGE: &str = include_str!("docs/text/syntax.md");
/// The Syntax page's part on changing the tag markers.
const CHANGING_MARKERS: &str = include_str!("docs/text/changing-markers.md");
const MODES_PAGE: &str = include_str!("docs/text/modes.md");
const OUTLINE_FONTS: &str = include_str!("docs/text/outline-fonts.md");
const CODE_PAGES: &str = include_str!("docs/text/code-pages.md");
const LANGUAGES: &str = include_str!("docs/text/languages.md");
const STORED_LOGOS: &str = include_str!("docs/text/stored-logos.md");
const BUILT_IN_MACROS: &str = include_str!("docs/text/built-in-macros.md");
const DIAGNOSTIC_CODES: &str = include_str!("docs/text/diagnostic-codes.md");
const PLAN_REASONS: &str = include_str!("docs/text/plan-reasons.md");
const PREVIEW: &str = include_str!("docs/text/preview.md");
const PRINTER_TESTS: &str = include_str!("docs/text/printer-tests.md");
/// What the `{def}` and `{params}` pages have after their forms.
const DEF_MORE: &str = include_str!("docs/text/def.md");
const PARAMS_MORE: &str = include_str!("docs/text/params.md");

/// `template` with each `{{name}}` in `values` replaced by its value. Each
/// is in the template once, every one in the template has a value, and
/// nothing else in it changes.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    // Looked for in the template, not the page, so a value that happens to
    // hold `{{…}}` isn't taken for one.
    if let Some(left) = placeholders(template).find(|p| values.iter().all(|(n, _)| n != p)) {
        panic!("docs: `{{{{{left}}}}}` is in its page but has no value");
    }
    let mut s = template.to_owned();
    for (name, value) in values {
        let key = format!("{{{{{name}}}}}");
        assert_eq!(
            s.matches(&key).count(),
            1,
            "docs: `{key}` isn't in its page once"
        );
        s = s.replacen(&key, value, 1);
    }
    s
}

/// The names of the `{{name}}` placeholders in `s`, the form [`fill`]
/// fills: lower-case letters, digits and hyphens, no spaces.
fn placeholders(s: &str) -> impl Iterator<Item = &str> {
    s.split("{{").skip(1).filter_map(|rest| {
        let (name, _) = rest.split_once("}}")?;
        let ok = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        ok.then_some(name)
    })
}

/// `s` without one newline at its start and one at its end, for a
/// `{{name}}` on a line of its own.
fn lines_of(s: &str) -> &str {
    let s = s.strip_prefix('\n').unwrap_or(s);
    s.strip_suffix('\n').unwrap_or(s)
}

/// A built-in definition in the prelude: its name, and what the comment
/// just above it says, split into what it does and its `Example:` line.
#[derive(Debug, PartialEq)]
pub(crate) struct Builtin {
    pub name: String,
    pub about: String,
    pub example: String,
}

/// The definitions in prelude source, in order, each with the comment
/// just above it (empty if it has none).
pub(crate) fn builtins(src: &str) -> Vec<Builtin> {
    let mut out = Vec::new();
    let mut comment: Option<&str> = None;
    let mut rest = src;
    while let Some(at) = rest.find('{') {
        let gap = &rest[..at];
        if !gap.trim().is_empty() {
            comment = None;
        }
        rest = &rest[at..];
        if let Some(body) = rest.strip_prefix("{--") {
            let end = body.find("--}").unwrap_or(body.len());
            comment = Some(&body[..end]);
            rest = body.get(end + 3..).unwrap_or("");
        } else if let Some(def) = rest.strip_prefix("{def ") {
            let name: String = def
                .trim_start()
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != '}' && *c != '/')
                .collect();
            let text = comment
                .take()
                .unwrap_or("")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let (about, example) = match text.split_once("Example:") {
                Some((a, e)) => (a.trim().to_owned(), e.trim().to_owned()),
                None => (text, String::new()),
            };
            out.push(Builtin {
                name,
                about,
                example,
            });
            rest = &rest[1..];
        } else {
            comment = None;
            rest = &rest[1..];
        }
    }
    out
}

/// Text for a Markdown table cell.
fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

/// The reference page for one feature, linking to `images/<name>-<example>.png`,
/// and, for each option naming definitions (`{icon tick}`), the built-in
/// ones, each with its picture at `images/<prefix>/<name>.png`.
pub(crate) fn feature_page(
    reg: &Registry,
    f: &dyn Feature,
    examples: &[(String, String)],
    defs: &[(&str, Vec<String>)],
) -> String {
    let head = format!(
        "<!-- Generated by `chit docs`: don't edit by hand. -->\n# `{{{}}}`\n\n{}\n\n",
        f.name(),
        f.summary()
    );
    let body = feature_body(reg, f, examples, defs);
    format!("{head}{}{body}", on_this_page(&body))
}

/// Everything on a feature's page after its title and summary, a section
/// at a time. The examples: `glance` first, for a quick sense of the tag;
/// one named after an option goes with that option's detail; the rest show
/// it in use.
fn feature_body(
    reg: &Registry,
    f: &dyn Feature,
    examples: &[(String, String)],
    defs: &[(&str, Vec<String>)],
) -> String {
    let mut s = String::new();
    if !f.about().is_empty() {
        s += f.about();
        s += "\n\n";
    }
    let kind = match f.kind() {
        Kind::Item => "an item: no body, no closing tag".to_owned(),
        Kind::Block => format!("a block: `{{{0}}}…{{/{0}}}`", f.name()),
        Kind::BodyOptional(k) => format!("a block when `{k}` isn't given, otherwise an item"),
        Kind::BodyIf(_) => "an item, or a block for some shapes".to_owned(),
    };
    s += &format!("- **Kind:** {kind}\n- **Since:** {}\n\n", f.since());
    s += &options_table(f);
    s += &options_from_others(reg, f);
    s += &options_for_others(f);
    if let Some((_, src)) = examples.iter().find(|(n, _)| n == "glance") {
        s += "## At a glance\n\n";
        s += &example_md(f.name(), "glance", src, false);
    }
    s += &options_in_detail(f, examples);
    if !f.native().is_empty() {
        s += "## Native or raster\n\n";
        s += f.native();
        s += "\n\n";
    }
    if let Some(h) = f.part_of() {
        s += &format!("See [`{{{h}}}`]({h}.md) for examples.\n\n");
    }
    s += &builtin_defs(defs);
    let in_use: Vec<&(String, String)> = examples
        .iter()
        .filter(|(n, _)| n != "glance" && !f.options().iter().any(|o| o.name == n))
        .collect();
    if !in_use.is_empty() {
        s += "## In use\n\n";
        for (name, src) in in_use {
            s += &example_md(f.name(), name, src, true);
        }
    }
    s
}

/// The table of a tag's own options, if it has any.
fn options_table(f: &dyn Feature) -> String {
    if f.options().is_empty() {
        return String::new();
    }
    let mut s = String::from("## Options\n\n| Option | Values | Default | |\n|---|---|---|---|\n");
    for o in f.options() {
        let vals = o
            .shows
            .map_or_else(|| values(o.ty), |v| v.replace('|', "\\|"));
        let name = if o.positional {
            format!("`{}` (or first bare value)", o.name)
        } else {
            format!("`{}`", o.name)
        };
        let def = o
            .default
            .map(|d| format!("`{}`", d.replace('|', "\\|")))
            .unwrap_or_default(); // `|` would split the table cell
        s += &format!(
            "| {} | {} | {} | {} |\n",
            name,
            vals,
            def,
            o.doc.replace('|', "\\|")
        );
    }
    s += "\n";
    s
}

/// The table of the options other features give this tag, with what they
/// do here, if there are any.
fn options_from_others(reg: &Registry, f: &dyn Feature) -> String {
    let block = match f.kind() {
        Kind::Item => Some(false),
        Kind::Block => Some(true),
        _ => None,
    };
    let also: Vec<String> = reg
        .provided_to(f, block)
        .map(|(p, o)| {
            let home = p.part_of().unwrap_or(p.name());
            format!(
                "| `{}` | [`{{{home}}}`]({home}.md) | {} |\n",
                o.opt.name,
                o.opt.doc.replace('|', "\\|")
            )
        })
        .collect();
    if also.is_empty() {
        return String::new();
    }
    format!(
        "**Options from other tags:**\n\n| Option | From | |\n|---|---|---|\n{}\n",
        also.concat()
    )
}

/// The table of the options this tag gives other tags, if it gives any.
fn options_for_others(f: &dyn Feature) -> String {
    if f.provides().is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "## Options for other tags\n\n| Option | Values | On | |\n|---|---|---|---|\n",
    );
    for p in f.provides() {
        let on = match p.on {
            Applies::Blocks => "any block",
            Applies::Text => "any tag that holds text",
        };
        s += &format!(
            "| `{}` | {} | {} | {} |\n",
            p.opt.name,
            p.opt
                .shows
                .map_or_else(|| values(p.opt.ty), |v| v.replace('|', "\\|")),
            on,
            p.opt.doc.replace('|', "\\|")
        );
    }
    s += "\nA tag's own option of the same name wins.\n\n";
    s
}

/// A section for each option with more to say: its `detail`, and the
/// example named after it.
fn options_in_detail(f: &dyn Feature, examples: &[(String, String)]) -> String {
    let detailed: Vec<&Opt> = f
        .options()
        .iter()
        .filter(|o| f.detail(o.name).is_some() || examples.iter().any(|(n, _)| n == o.name))
        .collect();
    if detailed.is_empty() {
        return String::new();
    }
    let mut s = String::from("## Options in detail\n\n");
    for o in detailed {
        // The name as a plain heading (code in a heading prints small),
        // then its values and default, so the section stands on its own.
        s += &format!("### {}\n\n", o.name);
        // Not in a table here, so no `\|` escapes.
        let vals = o
            .shows
            .map_or_else(|| values(o.ty), str::to_owned)
            .replace("\\|", "|");
        let def = o
            .default
            .map(|d| format!(" · **Default:** `{d}`"))
            .unwrap_or_default();
        s += &format!("`{}=` · **Values:** {vals}{def}\n\n", o.name);
        if let Some(d) = f.detail(o.name) {
            s += d;
            s += "\n\n";
        }
        if let Some((n, src)) = examples.iter().find(|(n, _)| n == o.name) {
            s += &example_md(f.name(), n, src, false);
        }
    }
    s
}

/// A table of pictures for each kind of built-in definition a tag's option
/// names (`{icon tick}`): `defs` is each kind's prefix and names.
fn builtin_defs(defs: &[(&str, Vec<String>)]) -> String {
    let mut s = String::new();
    for (prefix, names) in defs {
        if names.is_empty() {
            continue;
        }
        s += &format!("## Built-in {prefix}s\n\nDefined in the prelude as `{prefix}.name`, so your own `{{def {prefix}.name}}` replaces one.\n\n");
        const ACROSS: usize = 3;
        let mut head = prefix.to_string();
        head[..1].make_ascii_uppercase();
        s += &format!("| {head} | Name ").repeat(ACROSS);
        s += "|\n";
        s += &"|---|---".repeat(ACROSS);
        s += "|\n";
        for row in names.chunks(ACROSS) {
            for n in row {
                s += &format!("| ![{n}](images/{prefix}/{n}.png) | `{n}` ");
            }
            s += &"| | ".repeat(ACROSS - row.len());
            s += "|\n";
        }
        s += "\n";
    }
    s
}

/// An example on a page: the chit and its picture,
/// `images/<page>-<name>.png`, under a heading made of its name if asked.
fn example_md(page: &str, name: &str, src: &str, heading: bool) -> String {
    let h = if heading {
        format!("### {}\n\n", name.replace('-', " "))
    } else {
        String::new()
    };
    format!(
        "{h}{}\n",
        side_by_side(src, name, &format!("images/{page}-{name}.png"))
    )
}

/// The reference page for a mode with a page of its own, laid out as a
/// tag's: its values for options, `glance` first, the example named after
/// each value with it, each section's example with it, the rest in use.
pub(crate) fn mode_page(p: &ModePage, examples: &[(String, String)]) -> String {
    let m = mode_def(p.name)
        .unwrap_or_else(|| panic!("reference: `{}` has a page but isn't a mode", p.name));
    assert!(
        p.values
            .iter()
            .map(|v| v.value)
            .eq(m.values.iter().copied()),
        "reference: `{}`'s page lists other values than the mode",
        p.name
    );
    let head = format!(
        "<!-- Generated by `chit docs`: don't edit by hand. -->\n# `{{{}}}`\n\n{}\n\n",
        p.name, p.summary
    );
    let find = |n: &str| examples.iter().find(|(e, _)| e == n);
    let mut s = format!("{}\n\n", p.about);
    s += &format!(
        "- **Kind:** a mode, on until changed: `{{{0}=…}}…{{/{0}}}`, or on a block's opening tag\n- **Start:** `{1}`\n- **Since:** {2}\n\n",
        p.name, m.start, p.since
    );
    s += "## Values\n\n| Value | |\n|---|---|\n";
    for v in p.values {
        let start = if v.value == m.start {
            " (the start)"
        } else {
            ""
        };
        s += &format!("| `{}`{start} | {} |\n", v.value, cell(v.doc));
    }
    s += "\n";
    if let Some((_, src)) = find("glance") {
        s += "## At a glance\n\n";
        s += &example_md(p.name, "glance", src, false);
    }
    s += "## Values in detail\n\n";
    for v in p.values {
        s += &format!("### {}\n\n{}\n\n", v.value, v.detail);
        if let Some((n, src)) = find(v.value) {
            s += &example_md(p.name, n, src, false);
        }
    }
    for (title, text, ex) in p.sections {
        s += &format!("## {title}\n\n{text}\n\n");
        if let Some((n, src)) = find(ex) {
            s += &example_md(p.name, n, src, false);
        }
    }
    let placed = |n: &str| {
        n == "glance"
            || p.values.iter().any(|v| v.value == n)
            || p.sections.iter().any(|(_, _, e)| *e == n)
    };
    let in_use: Vec<&(String, String)> = examples.iter().filter(|(n, _)| !placed(n)).collect();
    if !in_use.is_empty() {
        s += "## In use\n\n";
        for (name, src) in in_use {
            s += &example_md(p.name, name, src, true);
        }
    }
    format!("{head}{}{s}", on_this_page(&s))
}

/// A name in [`TAG_GROUPS`], a tag or a mode with a page of its own: its
/// summary, for the index.
fn grouped_summary(reg: &Registry, n: &str) -> &'static str {
    match (reg.get(n), MODE_PAGES.iter().find(|p| p.name == n)) {
        (Some(f), _) => f.summary(),
        (None, Some(p)) => p.summary,
        _ => panic!("reference: `{n}` in TAG_GROUPS isn't a tag or a mode with a page"),
    }
}

/// One of the language's own forms: (name, what it is, what it takes, an
/// example with «» round the part it shows). What it takes is Markdown:
/// each piece of syntax in code, any explanation in prose.
pub(crate) type Form = (&'static str, &'static str, &'static str, &'static str);

/// The language's own forms, beyond the tags, written in `text/forms.md`.
/// Shown on the summary page and as the reference's Syntax and Definitions
/// pages.
pub(crate) static SYNTAX: LazyLock<Vec<Form>> = LazyLock::new(|| read_forms("Syntax"));

/// `{def}`, `{params}`, `{include}` and `{import}`: as [`SYNTAX`].
pub(crate) static DEFINITIONS: LazyLock<Vec<Form>> = LazyLock::new(|| read_forms("Definitions"));

/// The forms under `## {heading}` in `text/forms.md`: each a `### ` heading
/// with the form in code, a paragraph saying what it is, a `**Takes:**`
/// paragraph if it takes anything, and its example in a `chit` block.
fn read_forms(heading: &str) -> Vec<Form> {
    const FORMS: &str = include_str!("docs/text/forms.md");
    let at = FORMS
        .find(&format!("\n## {heading}\n"))
        .unwrap_or_else(|| panic!("forms.md has no `## {heading}`"));
    let part = FORMS[at + 1..].split("\n## ").next().unwrap_or_default();
    part.split("\n### `")
        .skip(1)
        .map(|entry| {
            let bad = format!("forms.md: `{entry}` isn't a form");
            let (name, rest) = entry.split_once("`\n").expect(&bad);
            let (text, ex) = rest.split_once("```chit\n").expect(&bad);
            let ex = ex.split_once("\n```").expect(&bad).0;
            let mut paras = text.trim().split("\n\n");
            let what = paras.next().expect(&bad);
            let takes = paras
                .next()
                .map_or("", |p| p.strip_prefix("**Takes:** ").expect(&bad));
            (name, what, takes, ex)
        })
        .collect()
}

/// A chit and what it prints, side by side where there's room (the book's
/// `chit.css` lays `.chit-example` out; elsewhere, such as GitHub, they
/// stack). The blank lines let the Markdown inside the HTML be read.
fn side_by_side(src: &str, img_alt: &str, img: &str) -> String {
    format!(
        "<div class=\"chit-example\">\n<div class=\"chit-src\">\n\n```chit\n{}\n```\n\n</div>\n\
         <div class=\"chit-out\">\n\n![{img_alt}]({img})\n\n</div>\n</div>\n",
        src.trim_end()
    )
}

/// What a language form's example prints, if it prints on its own: a
/// complete chit with no errors and some ink (not the envelope, or one that
/// names files that aren't there). The picture's file name, and the PNG.
fn form_png(ex: &str) -> Option<(String, Vec<u8>)> {
    let src = ex.replace(['«', '»'], "");
    if src.contains("ESC @") {
        return None;
    }
    let mut o = Options::default();
    o.printer.preview_lead = false;
    o.now = chrono::DateTime::parse_from_rfc3339("2026-11-23T19:05:00+09:30").ok();
    o.files.allowed = false;
    let res = crate::compile(&src, &o);
    if res
        .diags
        .iter()
        .any(|d| d.level >= crate::diag::Level::Error)
        || res.bytes.is_empty()
    {
        return None;
    }
    let pic = crate::preview::read(&res.bytes, &o.printer);
    pic.image.ink_bounds()?;
    // Named by the example's text, so a changed example gets a new picture.
    let sum = src.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    Some((format!("form-{:08x}.png", sum as u32), pic.png()))
}

/// The markdown for a form's example: the chit, and what it prints if it can.
fn form_example(ex: &str) -> String {
    let src = ex.replace(['«', '»'], "");
    match form_png(ex) {
        Some((file, _)) => format!(
            "\n{}",
            side_by_side(&src, "What it prints", &format!("images/{file}"))
        ),
        None => format!("\n```chit\n{src}\n```\n"),
    }
}

/// The language forms on a page: each one's name, what it is, what it
/// takes and its example (without the «» marks).
fn forms(list: &[(&str, &str, &str, &str)]) -> String {
    let mut s = String::new();
    for (name, what, args, ex) in list {
        s += &format!("\n### `{name}`\n\n{what}\n");
        if !args.is_empty() {
            s += &format!("\n**Takes:** {args}\n");
        }
        s += &form_example(ex);
    }
    s
}

/// The language's own tags for reuse and templates, each a reference page
/// like a feature's: (name, summary, the [`DEFINITIONS`] entries it shows).
pub(crate) const TEMPLATE_TAGS: &[(&str, &str, &[&str])] = &[
    (
        "def",
        "Your own style or macro: a bundle of modes, or a piece of chit with parameters.",
        &["{def name/}", "{def name}…{/def}", "&body"],
    ),
    (
        "import",
        "Only another chit's definitions: a house style shared by every chit.",
        &["{import}"],
    ),
    ("include", "Another chit's content, here.", &["{include}"]),
    (
        "params",
        "Values whoever sends the chit fills in: a name, a seat, an order number.",
        &["{params}"],
    ),
];

/// The `{params}` page's worked example: a chit, the values given on the
/// command line, and what prints.
const PARAMS_EXAMPLE: &str = "{params name role=Volunteer event=\"Trivia Night\"}
{center}{font=mono}{big}{bold}{$name}{/bold}{/big}
{$role}
{rule dashed}
{$event}{/center}
{cut}";
const PARAMS_GIVEN: &[(&str, &str)] = &[("name", "Jordan Example"), ("role", "Quizmaster")];

/// One of the `{def}` page's worked examples, each drawn by `chit docs`.
struct DefExample {
    heading: &'static str,
    /// What it shows.
    about: &'static str,
    chit: &'static str,
    /// Other files it reads, as (name, content).
    files: &'static [(&'static str, &'static str)],
}

/// The `{def}` page's worked examples.
const DEF_EXAMPLES: &[DefExample] = &[
    DefExample {
        heading: "A style",
        about: "A bundle of modes with a name. `{heading}` turns them all on, and `{/heading}` puts them all back.",
        chit: "{def heading center big bold/}\n{heading}Corner Cafe{/heading}\n12 Mitchell St, Darwin",
        files: &[],
    },
    DefExample {
        heading: "A macro with parameters",
        about: "A piece of chit with values filled in. `price` has a default; `name` must be given. \
                Each use is on its own line, as the line it makes is.",
        chit: "{def item name price=0.00}{$name}{leader}{$price}{/def}\n\
               {item name=\"Flat white\" price=4.50/}\n{item name=\"Banana bread\" price=5.20/}\n\
               {item name=\"Tap water\"/}",
        files: &[],
    },
    DefExample {
        heading: "A body",
        about: "A parameter marked `&` takes what's written between the opening and closing tags.",
        chit: "{def card title &body}\n  {box border=rounded title=$title}{$body}{/box}\n{/def}\n\
               {card title=\"Your table\"}Table 4, by the window{/card}",
        files: &[],
    },
    DefExample {
        heading: "Breaking up a complex chit",
        about: "Name the pieces and the chit reads like an outline: the receipt at the top, the pieces below. \
Definitions can come after their first use, so the details can sit at the end.",
        chit: "{header}\n{item name=\"Flat white\" price=4.50/}\n{item name=\"Banana bread\" price=5.20/}\n{total amount=9.70/}\n{footer}\n\
{-- The pieces --}\n{def header}\n{center}{big}{bold}Corner Cafe{/bold}{/big}\n12 Mitchell St{/center}\n{rule}\n{/def}\n\
{def item name price}{$name}{leader}{$price}{/def}\n{def total amount}{rule dashed}{bold}TOTAL{leader}{$amount}{/bold}{/def}\n\
{def footer}{center}Thank you!{/center}{/def}",
        files: &[],
    },
    DefExample {
        heading: "Pieces in their own file",
        about: "Pieces shared by several chits go in a file of their own. `{include}` puts that file's \
                content here, and its definitions come along; `{import}` brings only the definitions. \
                Here `cafe.chit` holds the header and the item macro.",
        chit: "{include cafe.chit}\n{item name=\"Flat white\" price=4.50/}\n{item name=\"Scone\" price=4.00/}",
        files: &[(
            "cafe.chit",
            "{def item name price}{$name}{leader}{$price}{/def}\n{center}{big}{bold}Corner Cafe{/bold}{/big}\n12 Mitchell St{/center}\n{rule}",
        )],
    },
];

/// What the template tags are, on each of their pages.
const TEMPLATES_ABOUT: &str = "Part of the language itself rather than a feature: it's read before anything is laid out. \
Chit has no loops or conditions, on purpose: generate a chit with the templating you already use, and use these for reuse.";

/// A reference page for one of [`TEMPLATE_TAGS`].
fn template_page(name: &str, summary: &str, entries: &[&str]) -> String {
    let mut s = format!("<!-- Generated by `chit docs`: don't edit by hand. -->\n# `{{{name}}}`\n\n{summary}\n\n{TEMPLATES_ABOUT}\n");
    let list: Vec<_> = DEFINITIONS
        .iter()
        .filter(|d| entries.contains(&d.0))
        .copied()
        .collect();
    for (form, what, args, ex) in list {
        s += &format!("\n## `{form}`\n\n{what}\n");
        if !args.is_empty() {
            s += &format!("\n**Takes:** {args}\n");
        }
        s += &form_example(ex);
    }
    if name == "def" {
        let mut examples = String::new();
        for (i, ex) in DEF_EXAMPLES.iter().enumerate() {
            let (title, src) = (ex.heading, ex.chit);
            examples += &format!("\n### {title}\n\n{}\n", ex.about);
            for (file, content) in ex.files {
                examples += &format!("\n`{file}`:\n\n```chit\n{content}\n```\n\nThe chit:\n");
            }
            examples += &format!(
                "\n{}",
                side_by_side(src, title, &format!("images/def-{}.png", i + 1))
            );
        }
        s += "\n";
        s += &fill(DEF_MORE, &[("examples", &examples)]);
    }
    if name == "params" {
        let flags: String = PARAMS_GIVEN
            .iter()
            .map(|(k, v)| format!(" --param {k}=\"{v}\""))
            .collect();
        s += "\n";
        s += &fill(PARAMS_MORE, &[("chit", PARAMS_EXAMPLE), ("flags", &flags)]);
    }
    s
}

/// The reference index, cut into the index itself (its intro, the tags and
/// a list of the other pages) and those pages, by `## ` section: (file
/// stem, page).
fn split_index(full: &str) -> (String, Vec<(String, String)>) {
    let mut parts = full.split("\n## ");
    let mut index = parts.next().unwrap_or_default().to_owned();
    let mut pages = Vec::new();
    let mut links = vec!["- [The preview](preview.md)".to_owned()];
    for sec in parts {
        let (title, body) = sec.split_once('\n').unwrap_or((sec, ""));
        match title {
            "Tags" => index += &format!("\n## {sec}"),
            _ => {
                let slug = anchor(title);
                links.push(format!("- [{title}]({slug}.md)"));
                pages.push((
                    slug,
                    format!(
                        "<!-- Generated by `chit docs`: don't edit by hand. -->\n# {title}\n{body}"
                    ),
                ));
            }
        }
    }
    index = index.trim_end().to_owned();
    index += "\n\n## More\n\n";
    index += &links.join("\n");
    index += "\n";
    (index, pages)
}

/// A contents list of a page's sections, with the entries under "Options in
/// detail" and "In use" nested, for pages with more than one section.
fn on_this_page(page: &str) -> String {
    let mut out = String::new();
    let mut sections = 0;
    let mut in_code = false;
    for line in page.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(t) = line.strip_prefix("## ") {
            sections += 1;
            out += &format!("- [{t}](#{})\n", anchor(t));
        } else if let Some(t) = line.strip_prefix("### ") {
            out += &format!("  - [{}](#{})\n", t.replace('`', ""), anchor(t));
        }
    }
    if sections < 2 {
        return String::new();
    }
    format!("**On this page**\n\n{out}\n")
}

/// The book's sidebar (`docs/SUMMARY.md` for mdBook): the hand-written
/// guide pages, the generated reference grouped as the index groups it, a
/// page per command, and the placeholders still to write.
pub fn book_summary() -> String {
    let reg = Registry::v1();
    let mut tags = String::new();
    for (group, names) in TAG_GROUPS {
        tags += &format!("- [{group}]()\n");
        let mut names = names.to_vec();
        names.sort_unstable();
        for n in names {
            grouped_summary(reg, n);
            tags += &format!("  - [{{{n}}}](reference/{n}.md)\n");
        }
    }
    let mut templates = String::new();
    for (name, _, _) in TEMPLATE_TAGS {
        templates += &format!("  - [{{{name}}}](reference/{name}.md)\n");
    }
    let mut commands = String::new();
    for (name, _, _) in summary::COMMANDS {
        commands += &format!("- [chit {name}](commands/{name}.md)\n");
        if *name == "serve" {
            commands += "  - [The proxy protocol](proxy.md)\n";
        }
    }
    fill(
        BOOK_SUMMARY,
        &[
            ("tags", lines_of(&tags)),
            ("templates", lines_of(&templates)),
            ("commands", lines_of(&commands)),
        ],
    )
}

/// The reference's tags, grouped by what they're for (listed alphabetically
/// within each group), with the modes that have a page of their own beside
/// the tags they're used with.
const TAG_GROUPS: &[(&str, &[&str])] = &[
    (
        "Text and lines",
        &["rule", "leader", "field", "space", "now", "br", "dir"],
    ),
    ("Blocks", &["box", "table", "row", "cell", "turn"]),
    (
        "Codes and pictures",
        &["qr", "barcode", "image", "logo", "icon"],
    ),
    ("Drawing", &["canvas", "draw", "behind", "front"]),
    ("The printer", &["cut", "feed", "raw"]),
];

pub(crate) fn index_page(reg: &Registry) -> String {
    let mut tags = String::new();
    for (group, names) in TAG_GROUPS {
        tags += &format!("**{group}**\n\n");
        let mut names = names.to_vec();
        names.sort_unstable();
        for n in names {
            tags += &format!("- [`{{{n}}}`]({n}.md): {}\n", grouped_summary(reg, n));
        }
        tags += "\n";
    }
    tags += "**Templates**\n\n";
    for (name, summary, _) in TEMPLATE_TAGS {
        tags += &format!("- [`{{{name}}}`]({name}.md): {summary}\n");
    }
    for n in reg.names().chain(MODE_PAGES.iter().map(|p| p.name)) {
        assert!(
            TAG_GROUPS.iter().any(|(_, g)| g.contains(&n)),
            "reference: put `{n}` in a group in TAG_GROUPS"
        );
    }
    // Every quirk chit knows, from the list it checks the settings against.
    let quirks = crate::emit::QUIRKS
        .iter()
        .map(|q| format!("`{q}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut modes = String::new();
    for m in MODES {
        let vals = if m.values.is_empty() {
            "see notes".to_owned()
        } else {
            m.values
                .iter()
                .map(|v| format!("`{v}`"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        modes += &format!("| `{}` | {} | `{}` | {} |\n", m.name, vals, m.start, m.doc);
    }
    let languages = fill(
        LANGUAGES,
        &[
            (
                "all-languages",
                &side_by_side(
                    LANGUAGES_ALL,
                    "Thank you in each language",
                    "images/languages-all.png",
                ),
            ),
            (
                "menu-right-to-left",
                &side_by_side(
                    LANGUAGES_RTL,
                    "The menu, item at the right and price at the left",
                    "images/languages-rtl.png",
                ),
            ),
            (
                "example",
                &side_by_side(LANGUAGES_EXAMPLE, "What it prints", "images/languages.png"),
            ),
        ],
    );
    let mut macros = String::new();
    for b in builtins(crate::expand::PRELUDE)
        .iter()
        .filter(|b| !b.name.contains('.'))
    {
        let ex = if b.example.is_empty() {
            String::new()
        } else {
            format!("`{}`", cell(&b.example))
        };
        macros += &format!("| `{{{}}}` | {} | {} |\n", b.name, cell(&b.about), ex);
    }
    let mut codes = String::new();
    for c in ALL_CODES {
        codes += &format!("| `{}` | `{}` | {} |\n", c.id, c.name, cell(c.about));
    }
    let mut reasons = String::new();
    for c in crate::plan::why::ALL {
        reasons += &format!("| `{}` | {} |\n", c.code, cell(c.about));
    }
    // The index, then each section that becomes a page of its own
    // ([`split_index`]), a blank line between.
    [
        fill(REFERENCE_INDEX, &[("tags", &tags)]),
        fill(PRINTERS_WRONG, &[("quirks", &quirks)]),
        fill(SYNTAX_PAGE, &[("forms", lines_of(&forms(&SYNTAX)))]),
        CHANGING_MARKERS.to_owned(),
        fill(MODES_PAGE, &[("modes", lines_of(&modes))]),
        OUTLINE_FONTS.to_owned(),
        CODE_PAGES.to_owned(),
        languages,
        STORED_LOGOS.to_owned(),
        fill(BUILT_IN_MACROS, &[("macros", lines_of(&macros))]),
        fill(DIAGNOSTIC_CODES, &[("codes", lines_of(&codes))]),
        fill(PLAN_REASONS, &[("reasons", lines_of(&reasons))]),
    ]
    .join("\n")
}

/// The Languages page's right-to-left menu, written item then price.
const LANGUAGES_RTL: &str = "{center}{bold}בית קפה{/bold}{/center}
הפוך גדול{leader}14.00
עוגת גבינה{leader}18.50
{table 1|auto|auto border=single lines=all}
{row header}{cell}מנה{/cell}{cell}כמות{/cell}{cell}מחיר{/cell}{/row}
{row}{cell}הפוך גדול{/cell}{cell}1{/cell}{cell}14.00{/cell}{/row}
{row}{cell}עוגת גבינה{/cell}{cell}1{/cell}{cell}18.50{/cell}{/row}
{/table}
{dir=rtl}{bold}Total{leader}32.50{/bold}{/dir}
";

/// The Languages page's example, printed with the repo's fonts.
const LANGUAGES_EXAMPLE: &str = "{center}{bold}בית קפה{/bold}{/center}
הפוך גדול{leader}14.00
עוגת גבינה (פרוסה){leader}18.50
{bold}סה״כ{leader}₪ 32.50{/bold}
{rule}
{center}{bold}مقهى{/bold}{/center}
قهوة عربية{leader}4.00
شاي بالنعناع{leader}3.50
{rule}
{center}{bold}चाय की दुकान{/bold}{/center}
मसाला चाय{leader}₹ 20.00
समोसा{leader}₹ 15.00
{rule}
{center}{bold}ร้านข้าวแกง{/bold}{/center}
ข้าวผัดกุ้ง{leader}฿60
{rule}
Thank you · תודה · धन्यवाद
";

/// The Languages page's opening example: every language chit has fonts or
/// code pages for, in a table.
const LANGUAGES_ALL: &str =
    "{center}{bold}Thank you, in every language chit has a font for{/bold}{/center}

{table auto|auto|1}
{row}{cell}English{/cell}{cell}English{/cell}{cell}Thank you{/cell}{/row}
{row}{cell}French{/cell}{cell}Français{/cell}{cell}Merci beaucoup{/cell}{/row}
{row}{cell}German{/cell}{cell}Deutsch{/cell}{cell}Vielen Dank{/cell}{/row}
{row}{cell}Spanish{/cell}{cell}Español{/cell}{cell}¡Muchas gracias!{/cell}{/row}
{row}{cell}Greek{/cell}{cell}Ελληνικά{/cell}{cell}Ευχαριστώ{/cell}{/row}
{row}{cell}Russian{/cell}{cell}Русский{/cell}{cell}Спасибо{/cell}{/row}
{row}{cell}Hebrew{/cell}{cell}עברית{/cell}{cell}תודה רבה{/cell}{/row}
{row}{cell}Arabic{/cell}{cell}العربية{/cell}{cell}شكرا جزيلا{/cell}{/row}
{row}{cell}Persian{/cell}{cell}فارسی{/cell}{cell}خیلی ممنون{/cell}{/row}
{row}{cell}Urdu{/cell}{cell}اردو{/cell}{cell}بہت شکریہ{/cell}{/row}
{row}{cell}Hindi{/cell}{cell}हिन्दी{/cell}{cell}धन्यवाद{/cell}{/row}
{row}{cell}Marathi{/cell}{cell}मराठी{/cell}{cell}धन्यवाद{/cell}{/row}
{row}{cell}Nepali{/cell}{cell}नेपाली{/cell}{cell}धन्यवाद{/cell}{/row}
{row}{cell}Thai{/cell}{cell}ภาษาไทย{/cell}{cell}ขอบคุณครับ{/cell}{/row}
{row}{cell}Chinese{/cell}{cell}中文{/cell}{cell}谢谢{/cell}{/row}
{row}{cell}Japanese{/cell}{cell}にほんご{/cell}{cell}ありがとうございました{/cell}{/row}
{/table}";

/// The printer settings the Languages example is printed with: the repo's
/// fonts, found from the features folder.
const LANGUAGES_PRINTER: &str = "double_byte = \"gbk\"

[fonts]
jp = \"NotoSansJP-Bold-subset.ttf\"
hebrew = \"NotoSansHebrew-Bold-subset.ttf\"
arabic = \"NotoSansArabic-Bold-subset.ttf\"
thai = \"NotoSansThai-Bold-subset.ttf\"
hindi = \"NotoSansDevanagari-Bold-subset.ttf\"
sc = \"NotoSansSC-Bold-subset.ttf\"
fallback = [\"jp\", \"sc\", \"hebrew\", \"arabic\", \"thai\", \"hindi\"]

[codepages]
cp437 = 0
cp1252 = 16
cp866 = 17
cp1253 = 47
";

/// The printer tests' page, from their list: the same table
/// `chit printer test` prints, each fault linking to its question in
/// Troubleshooting.
pub(crate) fn printer_tests_page() -> String {
    fill(
        PRINTER_TESTS,
        &[(
            "tests",
            &crate::setup::table("../problems/troubleshooting.md"),
        )],
    )
}

/// The preview's page, from its command table: every command it knows,
/// by section, and what it does with each.
pub(crate) fn preview_page() -> String {
    use crate::preview::commands::{Command, Effect, Group, TABLE};
    let mut s = String::new();
    // What a row covers past its prefix: `fn 69`, `cn 49, fn 82`, or
    // `other fn` for the row after ones that pick by a byte.
    let sub = |k: usize, c: &Command| -> String {
        if !c.when.is_empty() {
            return c
                .when
                .iter()
                .map(|w| {
                    format!(
                        "{} {}",
                        w.label,
                        w.any
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })
                .collect::<Vec<_>>()
                .join("; ");
        }
        match TABLE[..k].iter().rev().find(|o| o.prefix == c.prefix) {
            Some(o) => format!("other {}", o.when.first().map_or("", |w| w.label)),
            None => String::new(),
        }
    };
    let form = |c: &Command| match c.prefix {
        [b'\n'] => "LF".to_owned(),
        [b'\t'] => "HT".to_owned(),
        [0x00] => "NUL".to_owned(),
        [b'\r'] => "CR".to_owned(),
        [0x0C] => "FF".to_owned(),
        [0x18] => "CAN".to_owned(),
        _ => c.form(),
    };
    for g in Group::ALL {
        s += &format!(
            "\n### {}\n\n| Command | Name | The preview |\n|---|---|---|\n",
            g.title()
        );
        // Neighbouring rows alike but for their command share a line.
        let mut lines: Vec<(Vec<String>, &str, Effect, bool)> = Vec::new();
        for (k, c) in TABLE.iter().enumerate().filter(|(_, c)| c.group == g) {
            let sub = sub(k, c);
            let plain = sub.is_empty();
            let cmd = if plain {
                format!("`{}`", form(c))
            } else {
                format!("`{}` ({sub})", form(c))
            };
            match lines.last_mut() {
                Some((cmds, name, effect, true))
                    if plain && *name == c.name && *effect == c.effect =>
                {
                    cmds.push(cmd)
                }
                _ => lines.push((vec![cmd], c.name, c.effect, plain)),
            }
        }
        for (cmds, name, effect, _) in lines {
            let what = match effect {
                Effect::Drawn => "drawn".to_owned(),
                Effect::Quiet => "skipped quietly".to_owned(),
                Effect::Noted(why) => format!("noted: {why}"),
            };
            s += &format!(
                "| {} | {} | {} |\n",
                cell(&cmds.join(" ")),
                cell(name),
                cell(&what)
            );
        }
    }
    fill(PREVIEW, &[("commands", &s)])
}

/// The files a run of the generator writes, under `dir`.
struct Output<'a> {
    dir: &'a Path,
    /// Every file's path, written or already there.
    written: Vec<String>,
}

impl Output<'_> {
    /// Write `bytes` to `path`, unless that's what's there already.
    fn put(&mut self, path: std::path::PathBuf, bytes: &[u8]) -> std::io::Result<()> {
        if std::fs::read(&path).ok().as_deref() != Some(bytes) {
            std::fs::write(&path, bytes)?;
        }
        self.written.push(path.display().to_string());
        Ok(())
    }
}

/// The examples in a feature's or a mode's folder (`examples/*.chit`), in
/// name order, each compiled as its tests are, with the folder's own
/// `printer.toml` if it has one (`{logo}` needs its `[logos]`), and its
/// picture put at `images/<page>-<name>.png`: (name, source).
fn page_examples(
    folder: &Path,
    page: &str,
    opts: &Options,
    out: &mut Output,
) -> std::io::Result<Vec<(String, String)>> {
    let dir = folder.join("examples");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut paths: Vec<_> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "chit"))
        .collect();
    paths.sort();
    let mut examples = Vec::new();
    for p in paths {
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        let src = std::fs::read_to_string(&p)?;
        let mut o = opts.clone();
        // A fixed time, so `{now}` examples don't change every run.
        o.now = o
            .now
            .or_else(|| chrono::DateTime::parse_from_rfc3339("2026-11-23T19:05:00+09:30").ok());
        o.files.base = Some(dir.clone());
        o.files.allowed = true;
        let own = folder.join("printer.toml");
        if own.is_file() {
            o.printer = crate::settings::Printer {
                preview_lead: false,
                ..crate::settings::Printer::load(&own).map_err(std::io::Error::other)?
            };
        }
        o.params.extend(example_params(&p)?);
        let res = crate::compile(&src, &o);
        out.put(
            out.dir.join("images").join(format!("{page}-{name}.png")),
            &crate::preview::png(&res.bytes, &o.printer),
        )?;
        examples.push((name, src));
    }
    Ok(examples)
}

/// The reference, written to `out`: a page for each feature and each mode
/// with a page, with the examples from their folders (`features` is the
/// `src/features` folder; the modes' are in `src/modes`), and the index
/// and the pages split from it. Returns the files written.
pub fn generate(features: &Path, out: &Path, opts: &Options) -> std::io::Result<Vec<String>> {
    // The pictures start at the first line, without the printer's blank lead.
    let mut opts = opts.clone();
    opts.printer.preview_lead = false;
    let opts = &opts;
    let reg = Registry::v1();
    std::fs::create_dir_all(out.join("images"))?;
    let mut out = Output {
        dir: out,
        written: Vec::new(),
    };
    for f in reg.all() {
        feature_files(reg, *f, features, opts, &mut out)?;
    }
    for p in MODE_PAGES {
        let folder = features.join("../modes").join(p.name);
        let examples = page_examples(&folder, p.name, opts, &mut out)?;
        out.put(
            out.dir.join(format!("{}.md", p.name)),
            mode_page(p, &examples).as_bytes(),
        )?;
    }
    index_files(reg, &mut out)?;
    language_pictures(features, opts, &mut out)?;
    params_picture(opts, &mut out)?;
    def_pictures(opts, &mut out)?;
    Ok(out.written)
}

/// A feature's page, the pictures of its examples, and a picture of each
/// built-in definition its options name.
fn feature_files(
    reg: &Registry,
    f: &'static dyn Feature,
    features: &Path,
    opts: &Options,
    out: &mut Output,
) -> std::io::Result<()> {
    // A feature that's part of another shows its examples there.
    let examples = if f.part_of().is_none() {
        page_examples(&features.join(f.folder()), f.name(), opts, out)?
    } else {
        Vec::new()
    };
    // Options naming definitions (`{icon tick}`): a picture of each built-in one.
    let mut defs = Vec::new();
    // On the feature's own page only: `{rule icon=…}` names icons too.
    for o in f.options() {
        let Some(prefix) = o.def.filter(|p| *p == f.name()) else {
            continue;
        };
        let dot = format!("{prefix}.");
        let names: Vec<String> = builtins(crate::expand::PRELUDE)
            .into_iter()
            .filter_map(|b| b.name.strip_prefix(&dot).map(str::to_owned))
            .collect();
        std::fs::create_dir_all(out.dir.join("images").join(prefix))?;
        for n in &names {
            let call = if o.positional {
                format!("{{{} {n}}}", f.name())
            } else {
                format!("{{{} {}={n}}}", f.name(), o.name)
            };
            out.put(
                out.dir.join("images").join(prefix).join(format!("{n}.png")),
                &builtin_png(&call, opts),
            )?;
        }
        defs.push((prefix, names));
    }
    out.put(
        out.dir.join(format!("{}.md", f.name())),
        feature_page(reg, f, &examples, &defs).as_bytes(),
    )
}

/// The index and the pages that go with it: its sections after the tags,
/// as pages of their own, so a book's sidebar can reach each one (the
/// index links to them); the preview's page; the template tags' pages; and
/// the pictures of the forms the syntax and definitions sections show.
fn index_files(reg: &Registry, out: &mut Output) -> std::io::Result<()> {
    let (index, pages) = split_index(&index_page(reg));
    out.put(out.dir.join("README.md"), index.as_bytes())?;
    for (slug, page) in &pages {
        out.put(out.dir.join(format!("{slug}.md")), page.as_bytes())?;
    }
    out.put(out.dir.join("preview.md"), preview_page().as_bytes())?;
    out.put(
        out.dir.join("printer-tests.md"),
        printer_tests_page().as_bytes(),
    )?;
    for (name, summary, entries) in TEMPLATE_TAGS {
        out.put(
            out.dir.join(format!("{name}.md")),
            template_page(name, summary, entries).as_bytes(),
        )?;
    }
    for (_, _, _, ex) in SYNTAX.iter().chain(DEFINITIONS.iter()) {
        if let Some((file, png)) = form_png(ex) {
            out.put(out.dir.join("images").join(file), &png)?;
        }
    }
    Ok(())
}

/// The picture of one of the reference's own examples, `what`. It must
/// compile cleanly: with no problems at all, or if `hints`, none above a
/// hint.
fn clean_png(src: &str, o: &Options, what: &str, hints: bool) -> Vec<u8> {
    let res = crate::compile(src, o);
    let clean = if hints {
        res.diags
            .iter()
            .all(|d| d.level < crate::diag::Level::Warning)
    } else {
        res.diags.is_empty()
    };
    assert!(clean, "the {what} has problems: {:?}", res.diags);
    crate::preview::png(&res.bytes, &o.printer)
}

/// The pictures for the languages page, printed with the fonts in the
/// repository's `fonts` folder.
fn language_pictures(features: &Path, opts: &Options, out: &mut Output) -> std::io::Result<()> {
    let mut o = opts.clone();
    let mut p =
        crate::settings::Printer::from_toml(LANGUAGES_PRINTER).map_err(std::io::Error::other)?;
    p.dir = Some(features.join("../../../../fonts"));
    o.printer = crate::settings::Printer {
        preview_lead: false,
        ..p
    };
    for (file, src, what) in [
        (
            "images/languages.png",
            LANGUAGES_EXAMPLE,
            "languages example",
        ),
        (
            "images/languages-all.png",
            LANGUAGES_ALL,
            "all-languages example",
        ),
        (
            "images/languages-rtl.png",
            LANGUAGES_RTL,
            "right-to-left example",
        ),
    ] {
        out.put(out.dir.join(file), &clean_png(src, &o, what, false))?;
    }
    Ok(())
}

/// The picture of the `{params}` example, with its values given.
fn params_picture(opts: &Options, out: &mut Output) -> std::io::Result<()> {
    let mut o = opts.clone();
    o.now = chrono::DateTime::parse_from_rfc3339("2026-11-23T19:05:00+09:30").ok();
    o.params = PARAMS_GIVEN
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    out.put(
        out.dir.join("images/params-example.png"),
        &clean_png(PARAMS_EXAMPLE, &o, "params example", true),
    )
}

/// The folders of hand-written pages whose example chits are pictured, under
/// `docs`, and whether their pictures start with the printer's blank lead,
/// as `chit preview` draws it (the first chit's page explains the lead).
pub(crate) const PICTURED: &[(&str, bool)] = &[("start", true), ("guide/examples", false)];

/// The pictures of the hand-written pages' examples: each `.chit` in
/// `docs/start` or `docs/guide/examples`, drawn to a `.png` beside it. Each
/// is compiled as the parity tests compile it: with its own `<name>.toml` or the folder's
/// `printer.toml`, the values in `<name>.json`, the files in its folder
/// and a fixed time. It must compile with nothing above a hint.
pub fn page_pictures(docs: &Path) -> std::io::Result<Vec<(std::path::PathBuf, Vec<u8>)>> {
    let mut out = Vec::new();
    for (folder, lead) in PICTURED {
        let dir = docs.join(folder);
        let mut chits: Vec<_> = std::fs::read_dir(&dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "chit"))
            .collect();
        chits.sort();
        for chit in chits {
            let mut o = Options::default();
            let printer = [chit.with_extension("toml"), dir.join("printer.toml")]
                .into_iter()
                .find(|p| p.is_file());
            if let Some(p) = printer {
                o.printer = crate::settings::Printer::load(&p).map_err(std::io::Error::other)?;
            }
            o.printer.preview_lead = *lead;
            o.now = chrono::DateTime::parse_from_rfc3339("2026-11-23T19:05:00+09:30").ok();
            o.files = crate::Files::anywhere(Some(dir.clone()));
            o.params = example_params(&chit)?;
            let src = std::fs::read_to_string(&chit)?;
            let what = format!("example {}", chit.display());
            out.push((chit.with_extension("png"), clean_png(&src, &o, &what, true)));
        }
    }
    Ok(out)
}

/// The pictures of the definitions' examples, each with the files it
/// includes held in memory.
fn def_pictures(opts: &Options, out: &mut Output) -> std::io::Result<()> {
    for (i, ex) in DEF_EXAMPLES.iter().enumerate() {
        let (title, src) = (ex.heading, ex.chit);
        let mut o = opts.clone();
        o.files.allowed = true;
        o.source = crate::Source::memory(ex.files.iter().map(|(f, c)| (*f, c.as_bytes().to_vec())));
        out.put(
            out.dir.join(format!("images/def-{}.png", i + 1)),
            &clean_png(src, &o, &format!("def example `{title}`"), true),
        )?;
    }
    Ok(())
}

/// A small picture of a built-in definition in use, at double size (one
/// line is 48 dots then): the top line, cut to its ink across.
fn builtin_png(call: &str, opts: &Options) -> Vec<u8> {
    let res = crate::compile(&format!("{{big}}{call}{{/big}}"), opts);
    let page = crate::preview::render(&res.bytes, &opts.printer);
    let right = page.ink_bounds().map_or(48, |(x, _, w, _)| x + w);
    page.crop(0, 0, right.div_ceil(48) * 48, 48.min(page.h))
        .to_png(4)
}

/// How the reference describes what an option accepts: every form its type
/// reads, so none is left out. `|` is escaped: it usually sits in a
/// Markdown table.
fn values(ty: Ty) -> String {
    match ty {
        Ty::Choice(c) => c.iter().map(|v| format!("`{v}`")).collect::<Vec<_>>().join(" "),
        // The units every length takes, across or down; which others an
        // option takes (`ch`, lines, `%`), and what a bare number is, its
        // line says.
        Ty::Length => "a length: `2mm`, `16dots`".into(),
        Ty::Pad => "`1`, `0,2`, `1,2,0`, `0,1,0,2`, or lengths: `2mm`, `16dots` (top and bottom in whole lines when native; exact when drawn)".into(),
        Ty::PerColumn(inner) => {
            // An example of two columns: for words, the first and third
            // (`left|right`).
            let each = match *inner {
                Ty::Choice(c) => format!("{}\\|{}", c[0], c[c.len().min(3) - 1]),
                Ty::Pad => "0\\|0,2".into(),
                _ => "a\\|b".into(),
            };
            format!("{}, per column `{each}`", values(*inner))
        }
        Ty::Int => "a whole number".into(),
        Ty::Text => "text".into(),
        Ty::Flag => "flag".into(),
        Ty::List => "`a\\|b\\|…`".into(),
    }
}

/// The first sentence of some prose: up to the first full stop that ends
/// one (outside code, followed by a space and a capital or a code span,
/// and not `e.g.`), or to the end of the first paragraph.
fn first_sentence(text: &str) -> &str {
    let t = text.trim();
    let b = t.as_bytes();
    let mut code = false;
    for (i, &c) in b.iter().enumerate() {
        match c {
            b'\n' => return t[..i].trim_end(),
            b'`' => code = !code,
            b'.' if !code && b.get(i + 1).is_none_or(u8::is_ascii_whitespace) => {
                let next = t[i + 1..].trim_start().chars().next();
                let abbrev = t[..i].ends_with("e.g") || t[..i].ends_with("i.e");
                if !abbrev && next.is_none_or(|n| n.is_uppercase() || n == '`') {
                    return &t[..=i];
                }
            }
            _ => {}
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_fills_only_its_own_placeholders() {
        let page = "{{a}} and {{ shop.name }}";
        assert_eq!(
            fill(page, &[("a", "one {{b}}")]),
            "one {{b}} and {{ shop.name }}"
        );
    }

    #[test]
    #[should_panic(expected = "`{{b}}` is in its page but has no value")]
    fn fill_fails_on_a_placeholder_left_over() {
        fill("{{a}} {{b}}", &[("a", "one")]);
    }

    #[test]
    fn builtins_read_the_comment_above_each_def() {
        let src = "{-- head --}\n\n{-- Centre lines.\n    Example: {center}Hi{/center} --}\n\
                   {def center align=center/}\n{def bare}x{/def}\n{-- loose --}\ntext\n{def after}y{/def}";
        let b = builtins(src);
        assert_eq!(
            b.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(),
            ["center", "bare", "after"]
        );
        assert_eq!(
            (b[0].about.as_str(), b[0].example.as_str()),
            ("Centre lines.", "{center}Hi{/center}")
        );
        assert!(b[1].about.is_empty() && b[2].about.is_empty());
    }

    #[test]
    fn printers_that_get_things_wrong_names_every_quirk() {
        let page = index_page(Registry::v1());
        let (_, rest) = page
            .split_once("## Printers that get things wrong")
            .unwrap();
        let list = rest.split_once("`lacks`").unwrap().0;
        for q in crate::emit::QUIRKS {
            assert!(list.contains(&format!("`{q}`")), "{q} isn't in the list");
        }
    }

    #[test]
    fn every_prelude_macro_is_documented() {
        for b in builtins(crate::expand::PRELUDE)
            .iter()
            .filter(|b| !b.name.contains('.'))
        {
            assert!(
                !b.about.is_empty() && !b.example.is_empty(),
                "`{{{}}}` needs a comment with an `Example:` line in prelude.chit",
                b.name
            );
        }
    }
}

//! `docs/summary.html`, "chit, at a glance": the language on one page.
//!
//! Most of it is read out of the library: the tags and their options from
//! the registry, the modes, the built-in macros and icons
//! from the prelude, the problem codes, and the printer settings. Every
//! picture is rendered here, and every native-or-raster dot is what the
//! plan does with that row's example. The rest (the receipt's labels,
//! how things are grouped, a line for each command, setting and code) is
//! written below, and generation stops if something new has no line.
//!
//! Its links go to the pages as the book (`docs/book.toml`) builds them,
//! `reference/tag.html`, since the book is where it's read: mdBook
//! copies the file as it is, and a link to the `.md` source would break
//! there.

use std::fmt::Write as _;
use std::path::Path;

use base64::Engine as _;

use super::{builtin_png, builtins};
use super::{DEFINITIONS, SYNTAX};
use crate::diag::ALL as ALL_CODES;
use crate::features::{Applies, Feature, Kind, Registry, Ty};
use crate::modes::{BUILTIN_FONTS, MODES, MODE_PAGES};
use crate::setup::SETTING_GROUPS;
use crate::{Options, Printer};

const MODE: &str = "#2d6a9f";
const BLOCK: &str = "#1a7f5a";
const ITEM: &str = "#a8620a";
const NATIVE: &str = "#1a7f5a";
const RASTER: &str = "#7d3cb5";
const DEPENDS: &str = "#b8860b";

/// The `chit` commands, each with one line and an example. A test in
/// `chit-cli` checks this names every subcommand.
pub const COMMANDS: &[(&str, &str, &str)] = &[
    (
        "compile",
        "chit text to ESC/POS bytes",
        "chit compile menu.chit -o menu.bin",
    ),
    (
        "filter",
        "a stream with chit blocks in it to plain ESC/POS: what the proxy does",
        "pos-app | chit filter - | nc kitchen 9100",
    ),
    (
        "check",
        "problems, with hints; `--format json` for tools",
        "chit check menu.chit",
    ),
    (
        "explain",
        "which lines print native and which raster, and why",
        "chit explain menu.chit",
    ),
    (
        "preview",
        "a PNG of what will print, from chit or from ESC/POS",
        "chit preview menu.chit -o menu.png",
    ),
    (
        "print",
        "compile and send, with a PNG and the bytes kept if you like",
        "chit print menu.chit --to kitchen:9100",
    ),
    (
        "usb",
        "the printers plugged in by USB, each with the address to print to",
        "chit usb",
    ),
    (
        "printer",
        "set a printer up: a settings file, its tests, and their answers",
        "chit printer set kitchen.toml T1=yes T2=yes T3=no T4=yes",
    ),
    (
        "logo",
        "store, delete or list the logos a printer holds, keeping its settings in step",
        "chit logo upload shop.png --key A1 --to kitchen:9100 --printer kitchen.toml",
    ),
    (
        "serve",
        "the proxy: the POS app prints to it, and it prints to the printer",
        "chit serve --to kitchen:9100 --printer kitchen.toml",
    ),
    ("docs", "this page, and the reference", "chit docs"),
];

/// The page, reading the fonts for its pictures from
/// `docs/readme/printer.toml` (`docs` is the `docs` folder).
pub fn page(docs: &Path, opts: &Options) -> String {
    let o = page_options(docs, opts);
    let reg = Registry::v1();
    let mut v = Vec::new();
    receipt(&mut v, &o);
    kinds(&mut v, reg);
    writing(&mut v, reg);
    measuring(&mut v, &o);
    matrix(&mut v, &o);
    built_in(&mut v, &o);
    around(&mut v);
    let v: Vec<(&str, &str)> = v.iter().map(|(k, s)| (*k, s.as_str())).collect();
    super::fill(PAGE, &v)
}

/// The page's own text and layout, with `{{name}}` where [`page`] puts
/// what it reads from the library.
const PAGE: &str = include_str!("text/summary.html");

/// What goes in the page's `{{name}}`s: (name, HTML).
type Filled = Vec<(&'static str, String)>;

/// The options the summary compiles its examples with: the printer in
/// `docs/readme/printer.toml`, a fixed time, and no files or URLs.
pub(super) fn page_options(docs: &Path, opts: &Options) -> Options {
    let mut o = opts.clone();
    o.printer = Printer {
        preview_lead: false,
        ..Printer::load(&docs.join("readme/printer.toml")).unwrap_or_else(|e| panic!("{e}"))
    };
    o.now = chrono::DateTime::parse_from_rfc3339("2026-11-23T19:05:00+09:30").ok();
    o.files.allowed = false;
    o.urls.allowed = false;
    o
}

// ---------------------------------------------------------------- receipt

#[derive(Clone, Copy, PartialEq)]
enum K {
    Mode,
    Block,
    Item,
    Note,
}

impl K {
    fn colour(self) -> &'static str {
        match self {
            K::Mode => MODE,
            K::Block => BLOCK,
            K::Item => ITEM,
            K::Note => "#9aa3ab",
        }
    }
}

/// The receipt, a line at a time: the line, the kind of tag it's about,
/// and what to say. Native or raster comes from the plan.
const RECEIPT: &[(&str, K, &str)] = &[
    (
        "{-- Corner Cafe, table 4 --}",
        K::Note,
        "a comment: prints nothing",
    ),
    (
        "{center}{font=display}{huge}Corner Cafe{/huge}{/font}",
        K::Mode,
        "modes: an outline font, three times the size",
    ),
    (
        "12 Smith St, Darwin · {now format=\"%-d %b, %H:%M\"}{/center}",
        K::Item,
        "an item, in the modes still on",
    ),
    (
        "{rule dashed}",
        K::Item,
        "an item: a bare choice word picks its option",
    ),
    (
        "2 Flat white{leader}9.00",
        K::Item,
        "an item, filling the line",
    ),
    ("1 Banana bread{leader}6.50", K::Item, "the same"),
    (
        "{icon star} Muffin of the day{leader}5.00",
        K::Item,
        "an item: a picture in the line",
    ),
    ("{rule}", K::Item, "an item: solid, so the printer's ─"),
    (
        "{big}{bold}TOTAL{leader}20.50{/bold}{/big}",
        K::Mode,
        "modes: double size and bold",
    ),
    (
        "{box double title=Wi-Fi}cafe-guest · flatwhite{/box}",
        K::Block,
        "a block: opens and closes",
    ),
    (
        "{center}{qr https://example.com/cafe size=4}",
        K::Item,
        "an item: native where the printer has QR",
    ),
    (
        "Tip {field width=12ch}{/center}",
        K::Item,
        "an item: a box to write in",
    ),
    ("{cut}", K::Item, "an item: a printer action"),
];

fn receipt(v: &mut Filled, o: &Options) {
    let src: String = RECEIPT.iter().map(|r| r.0).collect::<Vec<_>>().join("\n");
    let out = crate::compile(&src, o);
    assert!(
        out.diags
            .iter()
            .all(|d| d.level < crate::diag::Level::Warning),
        "the summary's receipt has problems: {:?}",
        out.diags
    );
    // Native or raster for each source line: what the plan gains when
    // the line is added.
    let mut how: Vec<Vec<&str>> = vec![Vec::new()];
    let mut before = 0;
    for n in 1..=RECEIPT.len() {
        let part: Vec<&str> = RECEIPT[..n].iter().map(|r| r.0).collect();
        let plan = crate::compile(&part.join("\n"), o).plan;
        how.push(
            plan[before.min(plan.len())..]
                .iter()
                .map(|st| st.how)
                .collect(),
        );
        before = plan.len();
    }
    let png = crate::preview::png(&out.bytes, &o.printer);
    let mut s = String::new();
    for (i, (line, k, label)) in RECEIPT.iter().enumerate() {
        let h = how[i + 1].as_slice();
        let pill = if h.is_empty() {
            assert!(
                *k == K::Note,
                "the summary's receipt: nothing printed for line {}",
                i + 1
            );
            ""
        } else if h.contains(&"raster") {
            "raster"
        } else {
            "native"
        };
        let dot = if *k == K::Note {
            "transparent"
        } else {
            k.colour()
        };
        let _ = write!(
            s,
            "<div class=\"wl\"><span class=\"ln\">{}</span><span class=\"wd\" \
            style=\"background:{dot}\"></span><code{}>{}</code>",
            i + 1,
            if *k == K::Note { " class=\"cm\"" } else { "" },
            tagged(line)
        );
        match pill {
            "" => s.push_str("<span></span>"),
            p => {
                let c = if p == "native" { NATIVE } else { RASTER };
                let _ = write!(s, "<span class=\"pill\" style=\"--c:{c}\">{p}</span>");
            }
        }
        let _ = write!(
            s,
            "<span class=\"wg\" style=\"color:{}\">{}</span></div>",
            k.colour(),
            esc(label)
        );
    }
    v.push(("receipt", s));
    v.push(("receipt-picture", uri(&png)));
}

/// A line of chit with its tags picked out.
fn tagged(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(at) = rest.find('{') {
        out += &esc(&rest[..at]);
        let end = rest[at..].find('}').map_or(rest.len(), |e| at + e + 1);
        let _ = write!(out, "<b>{}</b>", esc(&rest[at..end]));
        rest = &rest[end..];
    }
    out + &esc(rest)
}

// ---------------------------------------------------------------- kinds

pub(super) const MODE_GROUPS: &[(&str, &[&str])] = &[
    (
        "text style",
        &["bold", "underline", "inverse", "italic", "strike"],
    ),
    ("font and size", &["font", "size"]),
    ("layout", &["align", "dir", "valign", "vpos", "spacing"]),
    (
        "how the source is read",
        &[
            "wrap",
            "hyphenate",
            "lang",
            "blanklines",
            "indent",
            "spaces",
            "overflow",
        ],
    ),
    ("output", &["raster"]),
];

pub(super) const BLOCK_GROUPS: &[(&str, &[&str])] = &[
    ("tables and boxes", &["box", "table", "row", "cell"]),
    ("drawing", &["canvas", "behind", "front"]),
    ("turned", &["turn"]),
];

pub(super) const ITEM_GROUPS: &[(&str, &[&str])] = &[
    (
        "in the line",
        &["br", "leader", "field", "space", "now", "icon"],
    ),
    ("across the paper", &["rule", "feed"]),
    ("codes and pictures", &["qr", "barcode", "image", "logo"]),
    ("drawing", &["draw"]),
    ("printer actions", &["cut", "raw"]),
];

/// A tag is a block if it always has a body; one with a body only
/// sometimes (`{qr}…{/qr}`, `{draw text}…{/draw}`) is an item.
fn is_block(f: &dyn Feature) -> bool {
    matches!(f.kind(), Kind::Block)
}

/// The prelude's macros that are only modes (`{def big size=2x/}`), and
/// those that are only raw bytes (`{def beep}{raw …}{/def}`).
pub(super) fn prelude_macros(style: bool) -> Vec<super::Builtin> {
    let src = crate::expand::PRELUDE;
    builtins(src)
        .into_iter()
        .filter(|b| !b.name.contains('.'))
        .filter(|b| {
            let def = format!("{{def {} ", b.name);
            let raw = format!("{{def {}}}{{raw ", b.name);
            if style {
                src.lines()
                    .any(|l| l.starts_with(&def) && l.trim_end().ends_with("/}"))
            } else {
                src.lines().any(|l| l.starts_with(&raw))
            }
        })
        .collect()
}

/// What a mode is, on the summary's card for them.
pub(super) const MODES_ABOUT: &str =
    "On until changed: `{bold}` turns one on and `{/bold}` puts back what was there before. \
`{size=default}` returns one to its start, and `{reset}` all of them.";
/// What a block is.
pub(super) const BLOCKS_ABOUT: &str = "Open and close round their content: `{box}…{/box}`. \
    Sealed: any mode changed inside is put back at the close. \
    Modes go on the opening tag too: `{box wrap small}`.";
/// What an item is.
pub(super) const ITEMS_ABOUT: &str =
    "Do one thing where they stand, with no closing tag. A few take \
    their data as a body instead of an option: `{qr}https://…{/qr}`.";
/// What the mode shortcuts are.
pub(super) const SHORTCUTS_ABOUT: &str =
    "Built-in macros that only set modes, so each closes like one: `{center}…{/center}`.";

/// The mode shortcuts: (name, what it does, the modes it sets).
pub(super) fn shortcuts() -> Vec<(String, String, String)> {
    prelude_macros(true)
        .into_iter()
        .map(|b| {
            let about = b
                .about
                .split(" (`")
                .next()
                .unwrap_or(&b.about)
                .trim_end_matches('.')
                .to_owned();
            let set = b
                .about
                .split_once("(`")
                .and_then(|(_, r)| r.split_once("`)"))
                .map_or(String::new(), |(m, _)| m.to_owned());
            (b.name, about, set)
        })
        .collect()
}

fn kinds(v: &mut Filled, reg: &Registry) {
    let mut s = String::from("<div class=\"stack\">");

    // Modes.
    let _ = write!(
        s,
        "<section class=\"card\" style=\"--accent:{MODE}\"><h2>modes</h2><p class=\"cs\">{}</p>",
        md(MODES_ABOUT)
    );
    let mut seen = 0;
    for (g, names) in MODE_GROUPS {
        let _ = write!(s, "<div class=\"g\">{g}</div>");
        for n in *names {
            let m = MODES
                .iter()
                .find(|m| m.name == *n)
                .unwrap_or_else(|| panic!("summary: no mode `{n}`"));
            seen += 1;
            let vals = if m.values.is_empty() || m.values == ["on", "off"] {
                String::new()
            } else {
                format!(
                    "<i>{}</i>",
                    m.values
                        .iter()
                        .map(|v| esc(v))
                        .collect::<Vec<_>>()
                        .join(" · ")
                )
            };
            let doc = if m.doc.len() <= 110 {
                m.doc
            } else {
                first_sentence(m.doc)
            };
            // A mode with a page of its own links there, the rest to the Modes table.
            let page = if MODE_PAGES.iter().any(|p| p.name == *n) {
                *n
            } else {
                "modes"
            };
            let _ = write!(s, "<div class=\"m\"><a href=\"reference/{page}.html\"><code>{n}</code></a><span>{}{vals}</span></div>", md(doc));
        }
    }
    assert_eq!(
        seen,
        MODES.len(),
        "summary: a mode is missing from MODE_GROUPS"
    );
    s.push_str("</section>\n</div>\n");

    // Blocks and items.
    let mut placed = 0;
    for (block, groups, colour, title, about) in [
        (true, BLOCK_GROUPS, BLOCK, "blocks", BLOCKS_ABOUT),
        (false, ITEM_GROUPS, ITEM, "items", ITEMS_ABOUT),
    ] {
        let _ = write!(
            s,
            "<div class=\"stack\"><section class=\"card\" \
            style=\"--accent:{colour}\"><h2>{title}</h2><p class=\"cs\">{}</p>",
            md(about)
        );
        for (g, names) in groups {
            let _ = write!(s, "<div class=\"g\">{g}</div>");
            for n in *names {
                let f = reg
                    .get(n)
                    .unwrap_or_else(|| panic!("summary: no tag `{n}`"));
                assert_eq!(is_block(f), block, "summary: `{n}` is on the wrong card");
                placed += 1;
                let _ = write!(s, "<div class=\"m\"><a href=\"reference/{n}.html\"><code>{{{n}}}</code></a><span>{}</span></div>", md(f.summary()));
            }
        }
        if !block {
            let _ = write!(
                s,
                "<div class=\"g\">printer actions, as built-in macros</div>"
            );
            for b in prelude_macros(false) {
                let _ = write!(s, "<div class=\"m\"><a \
                    href=\"reference/built-in-macros.html\"><code>{{{}}}</code></a><span>{}</span></div>", esc(&b.name), md(&b.about));
            }
        }
        s.push_str("</section>\n");
        if block {
            // The shortcuts for modes, under the blocks, where there's room.
            let _ = write!(s, "<section class=\"card\" style=\"--accent:{MODE}\"><h2>mode shortcuts</h2><p class=\"cs\">{}</p>", md(SHORTCUTS_ABOUT));
            for (name, about, set) in shortcuts() {
                let set = if set.is_empty() {
                    String::new()
                } else {
                    format!("<i>{}</i>", esc(&set))
                };
                let _ = write!(s, "<div class=\"m\"><a \
                    href=\"reference/built-in-macros.html\"><code>{{{}}}</code></a><span>{}{set}</span></div>", esc(&name), md(&about));
            }
            s.push_str("</section>\n");
        }
        s.push_str("</div>\n");
    }
    assert_eq!(
        placed,
        reg.all().len(),
        "summary: a tag is missing from BLOCK_GROUPS or ITEM_GROUPS"
    );
    v.push(("kinds", s));
}

// ---------------------------------------------------------------- writing

/// A row of a panel: a name, what it is, its arguments, and an example
/// (`«…»` is picked out).
fn dec(s: &mut String, name: &str, what: &str, args: &str, ex: &str) {
    let _ = write!(
        s,
        "<div class=\"dec dec3\"><code>{}</code><div><span class=\"what\">{}</span>",
        esc(name),
        md(what)
    );
    if !args.is_empty() {
        let _ = write!(s, "<span class=\"args\">{}</span>", md(args));
    }
    let _ = write!(
        s,
        "</div><pre class=\"ex small\">{}</pre></div>",
        marked(ex)
    );
}

/// [`dec`], with a row of short examples under what it is.
fn dec_chips(s: &mut String, name: &str, what: &str, chips: &str, ex: &str) {
    let _ = write!(s, "<div class=\"dec dec3\"><code>{}</code><div><span \
        class=\"what\">{}</span><div class=\"chips\">{chips}</div></div><pre class=\"ex small\">{}</pre></div>", esc(name), md(what), marked(ex));
}

fn marked(ex: &str) -> String {
    esc(ex).replace('«', "<b>").replace('»', "</b>")
}

/// What a chit is, at the head of "Writing it".
pub(super) const WRITING_ABOUT: &str =
    "A chit is text with tags in it, sent inside an ordinary ESC/POS stream. \
There are no loops or conditions: whatever generates the chit (a Jinja template, say) does that.";

/// The short ways of writing an option: (name, what it is, an example
/// with «» round the part it shows). The first three list instances read
/// from the schemas ([`short_forms`]).
pub(super) const SHORT_FORMS: [(&str, &str, &str); 4] = [
    (
        "a choice word",
        "A bare word that's one of an option's choices sets that option.",
        "{rule «dashed»}\n{rule «style=dashed»}",
    ),
    (
        "a flag",
        "An option that's on or off is on when it's named.",
        "{cut «partial»}\n{cut «partial=on»}",
    ),
    (
        "the first bare value",
        "Anything else bare goes to the tag's main option.",
        "{qr «https://example.com»}\n{qr «data=»https://example.com}",
    ),
    (
        "modes on a tag",
        "A mode, or a style macro, on a block's opening tag applies inside it; a mode \
        tag can carry more.",
        "{box «wrap small»}…{/box}\n{center «big»}TITLE{/center}",
    ),
];

/// The short forms, read from the schemas ([`short_forms`]).
pub(super) struct ShortForms {
    /// A choice word for each tag with one, and what it sets:
    /// (`{rule dashed}`, `style=dashed`).
    pub(super) choice: Vec<(String, String)>,
    /// Every flag: `{cut partial}`.
    pub(super) flags: Vec<String>,
    /// Each tag's main option, which takes the first bare value, as (tag,
    /// option).
    pub(super) first: Vec<(&'static str, &'static str)>,
}

/// The short forms, read from the schemas: a choice word for each tag
/// with one (`{rule dashed}`, `style=dashed`), every flag (`{cut partial}`),
/// and each tag's main option, which takes the first bare value.
pub(super) fn short_forms(reg: &Registry) -> ShortForms {
    let mut choice = Vec::new();
    let mut flags = Vec::new();
    let mut first = Vec::new();
    for f in reg.all() {
        for o in f.options() {
            match o.ty {
                Ty::Choice(c)
                    if !o.positional
                        && c.len() > 1
                        && o.default.is_some()
                        && !choice.iter().any(|(n, _): &(String, String)| {
                            n.starts_with(&format!("{{{} ", f.name()))
                        }) =>
                {
                    let v = c.iter().find(|v| Some(**v) != o.default).unwrap();
                    choice.push((format!("{{{} {v}}}", f.name()), format!("{}={v}", o.name)));
                }
                Ty::Flag => flags.push(format!("{{{} {}}}", f.name(), o.name)),
                _ if o.positional => first.push((f.name(), o.name)),
                _ => {}
            }
        }
    }
    ShortForms {
        choice,
        flags,
        first,
    }
}

/// What a provided option is on.
pub(super) fn applies(a: Applies) -> &'static str {
    match a {
        Applies::Blocks => "on any block",
        Applies::Text => "on any tag that holds text",
    }
}

fn writing(v: &mut Filled, reg: &Registry) {
    v.push(("writing-about", md(WRITING_ABOUT)));
    for (name, list) in [("syntax", &SYNTAX), ("definitions", &DEFINITIONS)] {
        let mut s = String::new();
        for (name, what, args, ex) in list.iter() {
            dec(&mut s, name, what, args, ex);
        }
        v.push((name, s));
    }

    let ShortForms {
        choice,
        flags,
        first,
    } = short_forms(reg);
    let mut s = String::new();
    let chips = |v: Vec<String>| {
        v.iter()
            .map(|c| format!("<code class=\"chip\">{}</code>", esc(c)))
            .collect::<String>()
    };
    let [c, fl, fi, m] = SHORT_FORMS;
    dec_chips(
        &mut s,
        c.0,
        c.1,
        &chips(choice.iter().map(|(a, b)| format!("{a} = {b}")).collect()),
        c.2,
    );
    dec_chips(&mut s, fl.0, fl.1, &chips(flags), fl.2);
    dec_chips(
        &mut s,
        fi.0,
        fi.1,
        &chips(
            first
                .iter()
                .map(|(t, o)| format!("{{{t} …}} = {o}="))
                .collect(),
        ),
        fi.2,
    );
    dec(&mut s, m.0, m.1, "", m.2);
    v.push(("short-forms", s));

    // Options one feature gives every tag of a sort.
    let mut s = String::new();
    for f in reg.all() {
        for p in f.provides() {
            let on = applies(p.on);
            let ex = match p.opt.name {
                "icon" => "{now «icon=clock»}\n{box «icon=warning»}Mind the step{/box}",
                "behind" => "{box border=none «behind=torn»}…{/box}",
                "front" => {
                    "{def paid}{draw text x=50% y=50% size=3x text=PAID/}{/def}\n\
                            {box «front=paid»}Table 4{leader}20.50{/box}"
                }
                n => panic!("summary: no example for the provided option `{n}=`"),
            };
            dec(
                &mut s,
                &format!("{}=", p.opt.name),
                &format!(
                    "{} From [`{{{}}}`]({}.md), {on}.",
                    p.opt.doc,
                    f.part_of().unwrap_or(f.name()),
                    f.part_of().unwrap_or(f.name())
                ),
                "",
                ex,
            );
        }
    }
    v.push(("provided", s));
}

// ---------------------------------------------------------------- measuring

/// How lengths are measured, for printer `p`.
pub(super) fn measuring_about(p: &Printer) -> String {
    format!(
        "In the text, lengths are on the grid of the printer's own font, so what's measured \
stays native. The numbers here are for an 80 mm printer at 203 dpi, as the default settings have it: {} dots across, \
{} columns of `mono`.",
        p.width_dots,
        p.columns()
    )
}

/// The units, for printer `p`: (unit, what it is, an example).
pub(super) fn units(p: &Printer) -> [(&'static str, String, &'static str); 5] {
    [
        ("ch", format!("one `mono` character across: {} dots. Always `mono`, whatever the font or \
            size now is.", p.ch_dots()), "{space «4ch»}  {rule width=«20ch»}"),
        ("line", format!("one line pitch down: {} dots (`line_pitch_dots`).", p.line_pitch_dots), "{feed «2line»}"),
        ("mm", format!("{} dots each (`dots_per_mm`).", p.dots_per_mm), "{feed «5mm»}  {canvas height=«22mm»}"),
        ("dots", "the printer's own dots, exactly.".into(), "{spacing=«22dots»}"),
        ("%", "of what holds it: the line, box or cell for a width; the canvas, or the block a layer \
            is on, in a drawing.".into(), "{rule width=«50%»}"),
    ]
}

/// What a number with no unit means: (where, what it means, an example).
pub(super) const BARE_NUMBERS: [(&str, &str, &str); 9] = [
    (
        "across, in the text",
        "`ch`",
        "{space «4»}  {rule width=«20»}",
    ),
    ("down, in the text", "`line`", "{feed «2»}"),
    ("in a canvas", "`mm`", "{draw circle x=«20» y=«5» r=«3»}"),
    (
        "in a layer: `behind=`, `front=`",
        "`mm`, and `%` is of the block",
        "{draw line x1=«1» y1=0 x2=«1» y2=100%}",
    ),
    (
        "`spacing=`",
        "times the line's natural height",
        "{spacing=«1.5»}",
    ),
    (
        "`size=`",
        "times the font's size",
        "{size=«3»}  is  {size=3x}",
    ),
    (
        "table `widths=`",
        "a share of what's left",
        "{table «1|3|auto»}",
    ),
    (
        "`pad=` on a box or table",
        "lines top and bottom, `ch` at the sides",
        "{box pad=«1,2»}",
    ),
    ("`qr size=`, barcode `height=`", "dots", "{qr «…» size=«6»}"),
];

/// Sizes, spacing, padding and line weight: (name, what it is, values).
pub(super) const SIZES: [(&str, &str, &str); 5] = [
    (
        "size=",
        "Whole sizes, `1x` to `8x`, or width × height like `2x1`. The printer's own fonts \
        print these natively. Outline fonts also take fractions to two places, from `0.5x`; on the \
        printer's fonts a fraction rounds to the nearest whole size, with a warning.",
        "1x … 8x  2x1  1x2  2.4x  1.5x2.25",
    ),
    (
        "{big} {huge}",
        "`2x` and `3x`. `{wide}` is `2x1`, `{tall}` is `1x2`, and `{small}` is the \
        printer's small font, since nothing prints below `1x`.",
        "",
    ),
    (
        "spacing=",
        "Baseline to baseline: a length, or a multiple of the line's natural height. Never \
        closer than the text is tall, which is widened to with a warning.",
        "1  0.8  1.5  22dots  3mm",
    ),
    (
        "pad=",
        "CSS shorthand, top right bottom left: one value for all sides, two for top and bottom \
        then the sides, three for top, sides, bottom. `0,1` to start. Inside a box's border; in a \
        table round each cell (per column with `|`, and on a row or cell), the sides only beside a \
        line or in a filled cell.",
        "pad=1  pad=0,2  pad=1,2,0  pad=0,1,0,2",
    ),
    (
        "stroke=",
        "Line weight, for `{draw}` (2 dots to start: about the least that reads) and for a \
        `{rule}`, which is then drawn at exactly that.",
        "stroke=4dots  stroke=1mm",
    ),
];

fn measuring(v: &mut Filled, o: &Options) {
    let p = &o.printer;
    v.push(("measuring-about", md(&measuring_about(p))));
    let mut s = String::new();
    for (n, what, ex) in &units(p) {
        let _ = write!(
            s,
            "<div class=\"dec dec2\"><code>{n}</code><span class=\"what\">{}</span>\
             <pre class=\"ex small\">{}</pre></div>",
            md(what),
            marked(ex)
        );
    }
    v.push(("units", s));
    let mut s = String::new();
    for (w, m, ex) in BARE_NUMBERS {
        let _ = write!(
            s,
            "<tr><td>{}</td><td>{}</td><td><pre class=\"ex\">{}</pre></td></tr>",
            md(w),
            md(m),
            marked(ex)
        );
    }
    v.push(("bare-numbers", s));

    // Sizes, with a picture.
    let sizes = "1x {big}2x{/big} {huge}3x{/huge} {size=4x}4x{/size}\n\
                 {font=display}1x {size=1.5x}1.5x{/size} {size=2.4x}2.4x{/size} {size=3x}3x{/size}{/font}";
    let mut s = String::new();
    for (n, what, args) in SIZES {
        let _ = write!(
            s,
            "<div class=\"dec\"><code>{}</code><div><span class=\"what\">{}</span>{}</div></div>",
            esc(n),
            md(what),
            if args.is_empty() {
                String::new()
            } else {
                format!("<code class=\"args\">{}</code>", esc(args))
            }
        );
    }
    v.push(("sizes", s));
    v.push(("sizes-chit", tagged(sizes).replace('\n', "<br>")));
    v.push(("sizes-picture", uri(&snap(sizes, o))));
}

// ---------------------------------------------------------------- native or raster

/// A row of the matrix: what it is, a note, the example shown, the
/// example compiled (if it needs more than it shows), and why; and the
/// printer settings it needs, where the summary's printer lacks them.
pub(super) struct Row {
    pub(super) name: &'static str,
    pub(super) sub: &'static str,
    pub(super) show: &'static str,
    src: Option<&'static str>,
    pub(super) why: &'static str,
    with: Option<fn(&mut Printer)>,
}

const fn row(name: &'static str, sub: &'static str, show: &'static str, why: &'static str) -> Row {
    Row {
        name,
        sub,
        show,
        src: None,
        why,
        with: None,
    }
}

const DEF_PAID: &str = "{def paid}{draw text x=50% y=50% size=2x text=PAID/}{/def}\n";

pub(super) fn rows(tick: &'static str) -> Vec<(&'static str, Vec<Row>)> {
    vec![
        (
            "text",
            vec![
                row("plain text", "in the printer's character set", "Two flat whites, to go", "the printer's own font: ESC/POS text"),
                row("bold, underline, inverse", "", "{bold}TOTAL{/bold} {underline}paid{/underline} \
                    {inverse} 4 {/inverse}", "the printer has them: ESC E, ESC -, GS B"),
                row("italic, strike", "", "{italic}today only{/italic}", "the printer has neither"),
                row("whole sizes", "1x to 8x, {big}, {huge}, {wide}, {tall}", "{big}TOTAL{/big} \
                    {size=4x}7{/size}", "the printer scales its own font: GS !"),
                row("mono-small", "the printer's Font B: {small}", "{small}Prices include GST{/small}", "the printer's second font"),
                row("spleen", "the raster font", "{font=spleen}Order 117{/font}", "it isn't in the printer"),
                row("outline fonts", "from the printer settings", "{font=display}Corner Cafe{/font}", "any TrueType or OpenType font, drawn"),
                row("fractional sizes", "outline fonts \
                    only", "{font=display}{size=2.4x}Cafe{/size}{/font}", "drawn exactly; on the \
                    printer's fonts a fraction rounds to a whole size, natively"),
                row("vpos", "middle or top", "{big}Fish{/big}{size=1x vpos=middle} & \
                    {/size}{big}Chips{/big}", "the printer lines everything up on the baseline"),
                row("characters outside the code page", "CP437 is what the printer has", "DRW → ASP  \
                    寿司", "drawn from the fallback fonts, or a box if none has it"),
                Row {
                    name: "double-byte text",
                    sub: "Chinese, Japanese, Korean",
                    show: "寿司 ありがとう",
                    src: None,
                    why: "the printer's own double_byte set (FS &), two cells a character; \
                        half-width katakana from a code page that has it; anything outside the set is drawn",
                    with: Some(|p| p.double_byte = Some(crate::codepage::DoubleByte::ShiftJis)),
                },
                row("emoji", "", "Flight ✈️ DRW", "drawn from the emoji font"),
                row("{now}", "", "Printed {now}", "it's text"),
                row("spacing=", "", "{spacing=1.5}Line one{/spacing}", "ESC 3: the printer's own line spacing"),
            ],
        ),
        (
            "lines and boxes",
            vec![
                row("{rule} solid, double, char=", "", "{rule}\n{rule double}\n{rule char=-=}", "repeated characters the printer has: ─ ═"),
                row("{rule} dashed, dotted, thick, wavy, zigzag", "or stroke=, or icon=", "{rule dashed}", "drawn as a line, so dashes are exact"),
                row("{leader}", "", "Flat white{leader}4.50", "the gap is filled with repeated characters"),
                row("{field}", "", "Name {field}", "the printer can't draw a box round blank space; with raster=never it's _ instead"),
                row("{box} single, double", "round native text", "{box double}Wi-Fi: \
                    cafe-guest{/box}", "CP437 box-drawing characters where the printer's lines join (native_box_lines); drawn otherwise"),
                row("{box} other borders, or a fill", "thick, rounded, dashed, dotted", "{box \
                    rounded}Wi-Fi: cafe-guest{/box}", "the printer has no such characters"),
                row("tables of text", "single or double lines", "{table 1|auto border=single \
                    lines=cols}{row}{cell}Flat white{/cell}{cell}4.50{/cell}{/row}{/table}", "laid \
                    out with spaces, lines with CP437 joins where the printer's lines join (native_box_lines); drawn otherwise"),
                row("a table with a picture or a turned cell", "", "{table 1|auto}{row}{cell \
                    rotate=90}A{/cell}{cell}Flat white{/cell}{/row}{/table}", "the whole table is drawn as one"),
            ],
        ),
        (
            "pictures and codes",
            vec![
                row("{icon}", "", "{icon phone} 8981 0000", "taught to the printer as defined \
                    characters (ESC &), when the rest of the line is native"),
                row("{qr}", "", "{qr https://example.com}", "GS ( k where the settings say native_qr; drawn otherwise"),
                row("{barcode}", "", "{barcode 4006381333931 type=ean13}", "GS k where the settings say native_barcode; drawn otherwise"),
                row("a code inside something drawn", "", "{box rounded}{qr https://example.com}{/box}", "it's part of the image"),
                Row { name: "{image}", sub: "a file, a URL or data", show: "{image \
                    data=iVBORw0KGgo…}", src: Some(tick), why: "pictures are always drawn", with: None },
                row("{canvas} and {draw}", "", "{canvas height=12mm}{draw circle x=6 y=6 r=4}{/canvas}", "shapes are always drawn"),
                row("{turn 90}, {turn 270}", "a block sideways", "{turn 90}{big}ADMIT ONE{/big}{/turn}", "the turned block is drawn as one image"),
                Row {
                    name: "{turn 180}",
                    sub: "a block upside down",
                    show: "{turn 180}{big}ADMIT ONE{/big}{/turn}",
                    src: None,
                    why: "the printer's upside-down mode (ESC {) where the settings say \
                        native_upside_down, its lines sent last first, pictures and codes in it drawn turned; one image otherwise",
                    with: Some(|p| p.native_upside_down = true),
                },
                Row { name: "behind=, front=", sub: "layers on a block", show: "{box \
                    front=paid}Table 4{leader}20.50{/box}", src: Some(""), why: "a block with a layer is drawn as one image", with: None },
            ],
        ),
        (
            "printer actions",
            vec![
                row("{feed}, {cut}", "", "{feed 2}\n{cut}", "ESC J, GS V"),
                row("{raw}, {beep}, {drawer}", "", "{raw 1b 70 00 19 fa}", "the bytes are sent as they are"),
            ],
        ),
    ]
}

/// How a chit prints: (any of it raster, why the first raster piece is).
fn how(src: &str, o: &Options) -> (bool, String) {
    let out = crate::compile(src, o);
    let why = out.plan.iter().find(|s| s.how == "raster").map(|s| s.why());
    (why.is_some(), why.unwrap_or_default())
}

/// Native and raster, in a line each.
pub(super) const NATIVE_ABOUT: &str = "Native is the printer's own text and codes: fast, sharp, and small to send. \
Raster is an image chit draws, a band at a time; nearly as fast and a little less crisp, but it can be anything.";
/// How far one raster piece reaches.
pub(super) const RASTER_SPREADS: &str = "One raster piece makes its whole line raster, and one in a box or table makes the whole block raster.";
/// The `raster` mode's two forced settings.
pub(super) const RASTER_FORCED: &str =
    "`raster=always` draws everything, and `raster=never` prints \
    the nearest native thing instead, with a warning.";

impl Row {
    /// Where the row's example prints with options `o` (and the settings
    /// the row needs), and with `plain` ([`matrix_options`]): 0 native,
    /// 1 raster, 2 depends on the settings; and why the first raster piece
    /// is, as `chit explain` says.
    pub(super) fn prints(&self, o: &Options, plain: &Options) -> (usize, String) {
        let src = match self.src {
            Some("") => format!("{DEF_PAID}{}", self.show),
            Some(x) => x.to_owned(),
            None => self.show.to_owned(),
        };
        let mut o = o.clone();
        if let Some(with) = self.with {
            with(&mut o.printer);
        }
        let (raster, why) = how(&src, &o);
        let (raster_off, _) = how(&src, plain);
        let col = if raster != raster_off {
            2
        } else if raster {
            1
        } else {
            0
        };
        (col, why)
    }
}

/// The matrix's options: the summary's on a printer whose own codes and
/// box lines work, and the same without them or a double-byte set; and
/// the picture its `{image}` row uses.
pub(super) fn matrix_options(o: &Options) -> (Options, Options, &'static str) {
    let tick: &'static str =
        Box::leak(format!("{{image data={}}}", builtin_data("tick")).into_boxed_str());
    let mut rich = o.clone();
    rich.printer.native_qr = true;
    rich.printer.native_barcode = true;
    rich.printer.native_box_lines = true;
    let mut plain = o.clone();
    plain.printer.native_qr = false;
    plain.printer.native_barcode = false;
    plain.printer.native_box_lines = false;
    plain.printer.double_byte = None;
    (rich, plain, tick)
}

fn matrix(v: &mut Filled, o: &Options) {
    let (o, plain, tick) = matrix_options(o);
    let o = &o;
    v.push(("native-about", md(NATIVE_ABOUT)));
    v.push(("raster-spreads", md(RASTER_SPREADS)));
    v.push(("raster-forced", md(RASTER_FORCED)));
    let mut s = String::new();
    for (group, rs) in rows(tick) {
        let _ = write!(s, "<tr class=\"sec\"><th colspan=\"6\">{group}</th></tr>");
        for r in rs {
            let (col, why) = r.prints(o, &plain);
            let _ = write!(
                s,
                "<tr><th><span class=\"sn\">{}</span>{}</th>",
                esc(r.name),
                if r.sub.is_empty() {
                    String::new()
                } else {
                    format!("<span class=\"sw\">{}</span>", esc(r.sub))
                }
            );
            for c in 0..3 {
                let (glyph, colour) = match (c == col, c) {
                    (true, 0) => ("●", NATIVE),
                    (true, 1) => ("●", RASTER),
                    (true, _) => ("◐", DEPENDS),
                    _ => ("", "transparent"),
                };
                let _ = write!(s, "<td><div class=\"cell\"><span class=\"dot\" style=\"color:{colour}\">{glyph}</span></div></td>");
            }
            let said = if why.is_empty() {
                String::new()
            } else {
                format!("<span class=\"said\">explain: {}</span>", esc(&why))
            };
            let _ = write!(s, "<td class=\"res\">{said}<span>{}</span></td><td class=\"code\"><pre>{}</pre></td></tr>", esc(r.why), tagged(r.show));
        }
    }
    v.push(("matrix", s));
}

// ---------------------------------------------------------------- built in

/// A built-in icon's embedded picture, as base64.
fn builtin_data(name: &str) -> String {
    let src = crate::expand::PRELUDE;
    let at = src
        .find(&format!("{{def icon.{name}}}{{image}}"))
        .unwrap_or_else(|| panic!("summary: no icon `{name}`"));
    let body = &src[at..];
    let start = body.find("{image}").unwrap() + 7;
    let end = body.find("{/image}").unwrap();
    body[start..end].split_whitespace().collect()
}

/// Where the built-in macros and icons come from.
pub(super) const BUILTIN_ABOUT: &str = "The macros and icons are defined in the prelude, in chit, and your own definition of the same \
name wins: `{def icon.tick}` replaces the tick.";

/// A line for each of the [`BUILTIN_FONTS`].
pub(super) fn font_about(n: &str) -> &'static str {
    match n {
        "mono" => "the printer's Font A, 12 × 24 dots: 48 columns",
        "mono-small" => "its Font B, 9 × 17: 64 columns. `{small}`",
        "spleen" => "a raster font in chit, the same size as `mono`",
        _ => panic!("summary: no line for the font `{n}`"),
    }
}

/// The built-in icons' names.
pub(super) fn icon_names() -> Vec<String> {
    builtins(crate::expand::PRELUDE)
        .into_iter()
        .filter_map(|b| b.name.strip_prefix("icon.").map(str::to_owned))
        .collect()
}

fn built_in(v: &mut Filled, o: &Options) {
    v.push(("builtin-about", md(BUILTIN_ABOUT)));

    // Macros.
    let mut s = String::new();
    for b in builtins(crate::expand::PRELUDE)
        .iter()
        .filter(|b| !b.name.contains('.'))
    {
        let _ = write!(
            s,
            "<div class=\"mx2\"><code>{{{}}}</code><span>{}</span><pre class=\"ex\">{}</pre></div>",
            esc(&b.name),
            md(&b.about),
            tagged(&b.example)
        );
    }
    v.push(("macros", s));

    // Icons.
    let mut s = String::new();
    for n in &icon_names() {
        let _ = write!(
            s,
            "<figure><img alt=\"{n}\" src=\"{}\"><figcaption>{n}</figcaption></figure>",
            uri(&builtin_png(&format!("{{icon {n}}}"), o))
        );
    }
    v.push(("icons", s));

    // Fonts.
    let mut s = String::new();
    for n in BUILTIN_FONTS {
        let _ = write!(
            s,
            "<div class=\"tile\"><div class=\"g\">every printer</div><code>{n}</code><span>{}</span>\
             <img alt=\"{n}\" src=\"{}\"></div>",
            md(font_about(n)),
            uri(&snap(&format!("{{font={n}}}Corner Cafe 4.50{{/font}}"), o))
        );
    }
    let mut faces: Vec<&String> = o.printer.fonts.faces.keys().collect();
    faces.sort_by_key(|n| n.as_str() != "display");
    for n in faces {
        let (text, about) = if n == "jp" {
            (
                "寿司 ありがとう",
                "Noto Sans JP, and first in <code>fallback</code>",
            )
        } else {
            ("Corner Cafe 4.50", "a display face, with a bold file")
        };
        let _ = write!(
            s,
            "<div class=\"tile\"><div class=\"g\">from the settings</div><code>{}</code><span>{about}</span>\
             <img alt=\"{}\" src=\"{}\"></div>",
            esc(n),
            esc(n),
            uri(&snap(&format!("{{font={n}}}{text}{{/font}}"), o))
        );
    }
    v.push(("font-tiles", s));
}

// ---------------------------------------------------------------- around it

/// A printer setting, as the [`Printer`] struct has it.
#[derive(Clone)]
pub(super) struct Setting {
    pub(super) key: String,
    /// As a settings file writes it; `None` when it's unset unless given.
    pub(super) default: Option<String>,
    /// The first sentence of its doc comment, and the values its type takes
    /// where the comment doesn't list them.
    pub(super) about: String,
}

/// Every printer setting, in [`SETTING_GROUPS`]: read from the `Printer`
/// struct in `settings.rs`, each field serde reads with its doc comment
/// and its default.
pub(super) fn settings() -> Vec<(&'static str, Vec<Setting>)> {
    let src = include_str!("../settings.rs");
    let body = &src[src
        .find("pub struct Printer {")
        .expect("settings.rs has `pub struct Printer`")..];
    let body = &body[..body.find("\n}\n").expect("the end of `Printer`")];
    let toml = Printer::default().to_toml();
    let written: Vec<(&str, &str)> = toml
        .lines()
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once(" = "))
        .collect();
    let mut all = Vec::new();
    let (mut doc, mut skip) = (Vec::new(), false);
    for line in body.lines().skip(1) {
        let l = line.trim();
        if let Some(d) = l.strip_prefix("///") {
            doc.push(d.trim());
        } else if l.starts_with("#[") {
            skip |= l == "#[serde(skip)]";
        } else if let Some((key, ty)) = l
            .strip_prefix("pub ")
            .and_then(|f| f.trim_end_matches(',').split_once(": "))
        {
            if !skip {
                all.push(setting(key, ty, &doc.join(" "), &written));
            }
            doc.clear();
            skip = false;
        }
    }
    let find = |k: &str| {
        all.iter()
            .find(|s| s.key == k)
            .cloned()
            .unwrap_or_else(|| panic!("summary: no printer setting `{k}`"))
    };
    let groups: Vec<(&'static str, Vec<Setting>)> = SETTING_GROUPS
        .iter()
        .map(|(g, keys)| (*g, keys.iter().map(|k| find(k)).collect()))
        .collect();
    for s in &all {
        assert!(
            SETTING_GROUPS
                .iter()
                .any(|(_, keys)| keys.contains(&s.key.as_str())),
            "summary: the printer setting `{}` isn't in SETTING_GROUPS",
            s.key
        );
    }
    groups
}

/// One setting from its field: its key, its type as written, its doc
/// comment, and the defaults the settings file writes.
fn setting(key: &str, ty: &str, doc: &str, written: &[(&str, &str)]) -> Setting {
    use crate::codepage::double::{CellSize, OLD_GBK};
    use crate::codepage::DoubleByte;
    // Serde leaves a setting out when it's empty or the default: it's
    // shown as the file would write it.
    let default = match written.iter().find(|(k, _)| *k == key) {
        Some((_, v)) => Some((*v).to_owned()),
        None if ty.starts_with("Option<") => None,
        None if ty.starts_with("Vec<") => Some("[]".into()),
        None => Some(match ty {
            "CellSize" => format!("\"{}\"", CellSize::default()),
            "FontTable" | "CodePages" | "Logos" | "LimitTable" => format!("[{key}]"),
            _ => panic!("summary: how is the printer setting `{key}`'s default ({ty}) written?"),
        }),
    };
    let values = match ty {
        "Option<DoubleByte>" => format!(
            " One of {}; `{OLD_GBK}` is read as `{}`, with a warning.",
            DoubleByte::ALL
                .iter()
                .map(|d| format!("`{}`", d.name()))
                .collect::<Vec<_>>()
                .join(", "),
            DoubleByte::Gbk.name()
        ),
        _ => String::new(),
    };
    let about = format!("{}{values}", super::first_sentence(doc));
    assert!(
        !about.is_empty(),
        "summary: the printer setting `{key}` needs a doc comment in settings.rs"
    );
    assert!(
        !about.contains("]("),
        "summary: the printer setting `{key}`'s first sentence has a link: {about}"
    );
    Setting {
        key: key.to_owned(),
        default,
        about,
    }
}

/// What every command reads and writes, and the options they share.
pub(super) const COMMON_OPTIONS: &str =
    "Each reads a file, or `-` for stdin, and writes to stdout unless given `-o`. \
Common options: `--printer FILE.toml` `--param name=value` `--strict` `--strictest` \
`--tags '<< >>'` `--limit job=5000mm`; and what a chit may reach: `--safe` (for chits or values you don't trust) \
`--files DIR` `--raw` `--urls` `--param-sources`, and `--no-files` `--no-raw` `--no-urls` `--no-param-sources`. \
Those that send take `--to ADDRESS`. Without them, `CHIT_PRINTER` names the settings file and `CHIT_TO` the printer, \
and then the settings' `address`.";
/// What the printer settings are.
pub(super) const SETTINGS_ABOUT: &str = "A TOML file per printer, made by `chit printer new` and \
    filled in by its tests. The language never holds a printer fact; these do.";
/// What a problem is, and how strict to be.
pub(super) const PROBLEMS_ABOUT: &str = "Every problem has a code that never changes meaning, and a name for people. \
How strict to be is the caller's choice: lenient prints anyway, `--strict` refuses on an error, and \
`--strictest` on a warning too. Going over a paper limit or one of the engine's guards (C065 to C073) refuses the job whatever the strictness.";

fn around(v: &mut Filled) {
    let mut s = String::new();
    for (n, what, ex) in COMMANDS {
        let _ = write!(
            s,
            "<div class=\"dec dec2\"><code>chit {n}</code><span class=\"what\">{}</span>\
             <pre class=\"ex small\">{}</pre></div>",
            md(what),
            esc(ex)
        );
    }
    v.push(("commands", s));
    v.push(("common-options", md(COMMON_OPTIONS)));
    v.push(("settings-about", md(SETTINGS_ABOUT)));
    let mut s = String::new();
    for (g, set) in settings() {
        let _ = write!(s, "<div class=\"g\">{g}</div>");
        for k in set {
            let v = k.default.as_deref().unwrap_or("unset");
            let _ = write!(
                s,
                "<div class=\"set\"><code>{}</code><code class=\"v\">{}</code><span>{}</span></div>",
                esc(&k.key),
                esc(v),
                md(&k.about)
            );
        }
    }
    v.push(("settings", s));
    v.push(("problems-about", md(PROBLEMS_ABOUT)));
    v.push(("code-rows", ALL_CODES.len().div_ceil(3).to_string()));
    let mut s = String::new();
    for c in ALL_CODES {
        let _ = write!(
            s,
            "<div class=\"code\"><code class=\"id\">{}</code><code>{}</code><span>{}</span></div>",
            c.id,
            c.name,
            md(c.about)
        );
    }
    v.push(("codes", s));
}

// ---------------------------------------------------------------- helpers

/// A chit rendered and cut to its ink, as a PNG.
fn snap(src: &str, o: &Options) -> Vec<u8> {
    let res = crate::compile(src, o);
    let page = crate::preview::render(&res.bytes, &o.printer);
    match page.ink_bounds() {
        Some((x, y, w, h)) => page.crop(x, y, w, h).to_png(6),
        None => page.to_png(0),
    }
}

fn uri(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Up to the first full stop that ends a sentence.
pub(super) fn first_sentence(s: &str) -> &str {
    let mut tick = false;
    for (i, c) in s.char_indices() {
        if c == '`' {
            tick = !tick;
        }
        if c == '.' && !tick && s[i + 1..].starts_with(' ') {
            return &s[..=i];
        }
    }
    s
}

/// The Markdown the library's text uses, inline: `code`, **bold** and
/// [links](page.md), which point into the reference as the book serves it
/// (`page.html`), like every link on the page.
fn md(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['`', '[', '*']) {
        out += &esc(&rest[..i]);
        let tail = &rest[i..];
        if let Some(t) = tail.strip_prefix('`') {
            if let Some(e) = t.find('`') {
                let _ = write!(out, "<code>{}</code>", esc(&t[..e]));
                rest = &t[e + 1..];
                continue;
            }
        } else if let Some(t) = tail.strip_prefix("**") {
            if let Some(e) = t.find("**") {
                let _ = write!(out, "<b>{}</b>", md(&t[..e]));
                rest = &t[e + 2..];
                continue;
            }
        } else if let Some(t) = tail.strip_prefix('[') {
            if let Some((text, after)) = t.split_once("](") {
                if let Some(e) = after.find(')') {
                    let href = &after[..e];
                    let href = if let Some(a) = href.strip_prefix('#') {
                        format!("reference/{a}.html")
                    } else {
                        format!("reference/{}", href.replacen(".md", ".html", 1))
                    };
                    let _ = write!(out, "<a href=\"{}\">{}</a>", esc(&href), md(text));
                    rest = &after[e + 1..];
                    continue;
                }
            }
        }
        out += &esc(&tail[..1]);
        rest = &tail[1..];
    }
    out + &esc(rest)
}

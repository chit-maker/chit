//! Features: the tags beyond the core (rule, box, table, qr, …).
//!
//! Each feature is a plug-in: a type implementing [`Feature`], in its own
//! folder with its own examples and tests. The core never names a feature;
//! it looks them up in the [`Registry`]. A feature declares its options as
//! a schema, which drives validation, the generated reference and
//! versioning.

use std::collections::{BTreeMap, BTreeSet};

use crate::diag::{self, did_you_mean, Diag, Span};
use crate::layout::{Cx, Item};
use crate::modes::mode_def;
use crate::raster::Bitmap;
use crate::syntax::Tag;

pub mod barcode;
pub mod boxes;
pub mod br;
pub mod canvas;
pub mod cut;
pub mod feed;
pub mod field;
pub mod icon;
pub mod image;
pub mod layer;
pub mod leader;
pub mod logo;
pub mod now;
pub mod qr;
pub mod raw;
pub mod rule;
pub mod table;
pub mod turn;

/// How a tag sits in the source.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// No body: `{rule}`, `{cut}`.
    Item,
    /// Always has a body and a closing tag: `{box}…{/box}`.
    Block,
    /// Has a body unless the named option (or a positional value) is given:
    /// `{qr https://…}` or `{qr}https://…{/qr}`.
    BodyOptional(&'static str),
    /// Has a body when this says so, e.g. only `{draw text …}`.
    BodyIf(fn(&Tag) -> bool),
}

/// Which layer of its block a `{behind}`/`{front}`-style feature draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// Under the block's ink, kept clear of it.
    Behind,
    /// Over the block.
    Front,
}

/// Draws one call onto a bitmap: in a canvas or a layer.
pub type DrawFn = fn(&Call, &mut Bitmap, &mut Cx);

/// What an option accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    /// One of these words. A bare word matching one of them selects it, so
    /// `{rule dashed}` means `{rule style=dashed}`.
    Choice(&'static [&'static str]),
    /// A length: `ch`, `line`, `mm`, `dots`, `%`, or a bare number.
    Length,
    /// Padding, CSS-style: one to four values (`1`, `0,2`, `1,2,0`,
    /// `0,1,0,2`), each lines down and `ch` across, or a length (`2mm`,
    /// `16dots`). Read and checked by [`crate::layout::pad_arg`].
    Pad,
    /// One value of the inner type for every column, or one per column
    /// separated by `|`: a table's `align` and `pad`. The feature reads
    /// and checks it.
    PerColumn(&'static Ty),
    Int,
    Text,
    /// On if present: `{row header}`.
    Flag,
    /// A `|`-separated list, e.g. widths `1|auto`.
    List,
}

#[cfg_attr(
    not(feature = "docs"),
    expect(
        dead_code,
        reason = "an option's `doc` is read only by the docs generator, the `docs` feature"
    )
)]
#[derive(Clone, Copy, Debug)]
pub struct Opt {
    pub name: &'static str,
    pub ty: Ty,
    pub default: Option<&'static str>,
    pub doc: &'static str,
    /// Takes the first bare value that isn't a choice word or a mode:
    /// `{image photo.jpg}`, `{qr https://…}`.
    pub positional: bool,
    /// The value names a definition, `<def>.<value>`, and its expanded body
    /// becomes the call's children: `{icon tick}` gets `icon.tick`.
    pub def: Option<&'static str>,
    /// How the reference shows the values, when the type alone says too
    /// little: ``"`2`, `1|1`"`` for a padding.
    pub shows: Option<&'static str>,
}

impl Opt {
    /// How the reference shows the values (see [`Opt::shows`]).
    pub const fn shows(mut self, values: &'static str) -> Opt {
        self.shows = Some(values);
        self
    }
    /// The value names a definition `<prefix>.<value>` (see [`Opt::def`]).
    pub const fn def(mut self, prefix: &'static str) -> Opt {
        self.def = Some(prefix);
        self
    }
}

pub const fn opt(
    name: &'static str,
    ty: Ty,
    default: Option<&'static str>,
    doc: &'static str,
) -> Opt {
    Opt {
        name,
        ty,
        default,
        doc,
        positional: false,
        def: None,
        shows: None,
    }
}

pub const fn pos(name: &'static str, ty: Ty, doc: &'static str) -> Opt {
    Opt {
        name,
        ty,
        default: None,
        doc,
        positional: true,
        def: None,
        shows: None,
    }
}

/// An option a feature handles on tags it doesn't own: `behind=` on any
/// block, `icon=` on any tag.
#[derive(Clone, Copy, Debug)]
pub struct Provided {
    /// Its name, type and doc, as for a tag's own option.
    pub opt: Opt,
    pub on: Applies,
    pub how: How,
}

/// Which tags a provided option applies to. A tag's own option of the same
/// name always wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applies {
    Blocks,
    /// Any tag that holds text: every item, and blocks other than
    /// containers such as table, row and canvas.
    Text,
}

/// How a provided option is applied, when the chit is expanded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Each `|`-separated entry is a macro call, and becomes a call of the
    /// providing feature added to the block's children:
    /// `{box behind=torn}` gets a `{behind}{torn/}{/behind}` child.
    Child,
    /// A call of the providing feature, with the value as its first bare
    /// value, put before the content: first in a block, or just before an
    /// item. `{now icon=clock}` is `{icon clock}{now}`.
    Before,
}

/// A feature call after validation.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub name: &'static str,
    pub args: Args,
    pub children: Vec<Item>,
    /// The body, as source text, for features whose body is data
    /// (`{qr}…{/qr}`, `{image}…{/image}`).
    pub body_text: Option<String>,
    pub span: Span,
}

/// Why a mode written on a block's tag (`{box align=…}`) can't take its
/// value, if it can't: found as the tag is read, so the problem points at
/// the value. A font that isn't built in is looked for when it's used.
fn bad_mode(name: &str, value: Option<&str>) -> Option<String> {
    if name == "font"
        && value.is_some_and(|v| v != "default" && !crate::modes::BUILTIN_FONTS.contains(&v))
    {
        return None;
    }
    let start = crate::modes::Style::default();
    start.clone().set(name, value, &start).err()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    pub map: BTreeMap<&'static str, String>,
    /// Modes written on a block's opening tag: `{box wrap small}`.
    pub modes: Vec<(String, Option<String>)>,
    /// Options other features provide, as (feature, option, value). The
    /// expander hands them over; the tag's own feature never sees them.
    pub provided: Vec<(&'static str, &'static str, String)>,
    /// Where each option's value was written, for problems found later.
    pub at: BTreeMap<&'static str, Span>,
    /// Options given a value that was reported as bad, and left out.
    pub bad: Vec<&'static str>,
    /// Options whose value is, or holds, a `$param`'s value: text from
    /// outside the chit, which the caller may refuse as a file name, a URL
    /// or raw bytes (see [`crate::syntax::Value::Given`]).
    pub given: BTreeSet<&'static str>,
}

impl Args {
    /// Set option `name` to `v`, written at `at`; `given` if the value is
    /// a `$param`'s.
    fn set(&mut self, name: &'static str, v: String, at: Span, given: bool) {
        self.at.insert(name, at);
        self.map.insert(name, v);
        if given {
            self.given.insert(name);
        }
    }

    /// Set option `o` to `v` as [`Args::set`] does if it's a value `o`
    /// can take; else report the problem and leave `o` out as bad.
    fn accept(&mut self, o: &Opt, v: String, at: Span, given: bool, diags: &mut Vec<Diag>) {
        match value_problem(o, &v, &at) {
            Some(d) => {
                diags.push(d);
                self.bad.push(o.name);
            }
            None => self.set(o.name, v, at, given),
        }
    }

    /// Where option `k` was written, or `tag` if it wasn't (a default).
    pub fn span(&self, k: &str, tag: &Span) -> Span {
        self.at.get(k).cloned().unwrap_or_else(|| tag.clone())
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.map.get(k).map(String::as_str)
    }
    pub fn flag(&self, k: &str) -> bool {
        matches!(self.get(k), Some(v) if v != "off" && v != "no" && v != "false")
    }
    pub fn has(&self, k: &str) -> bool {
        self.map.contains_key(k)
    }
}

/// The values an example or test is given, as `--param` would give them:
/// a JSON object of strings in `<name>.json` next to `<name>.chit`, if
/// there is one.
#[cfg(any(test, feature = "docs"))]
pub fn example_params(
    chit: &std::path::Path,
) -> std::io::Result<std::collections::BTreeMap<String, String>> {
    let path = chit.with_extension("json");
    if !path.is_file() {
        return Ok(Default::default());
    }
    serde_json::from_str(&std::fs::read_to_string(&path)?)
        .map_err(|e| std::io::Error::other(format!("{}: {e}", path.display())))
}

#[cfg(feature = "docs")]
/// Reading a feature's reference text ([`Feature::doc`]).
mod doc {
    /// The text before the first `## ` heading, after the opening comment.
    pub fn about(doc: &'static str) -> &'static str {
        let doc = match doc.trim_start().strip_prefix("<!--") {
            Some(rest) => rest.split_once("-->").map_or("", |(_, r)| r),
            None => doc,
        };
        let end = doc.find("\n## ").unwrap_or(doc.len());
        doc[..end].trim_matches('\n')
    }

    /// The text under `## {title}`, up to the next `## ` heading: empty
    /// if there's no such heading.
    pub fn section(doc: &'static str, title: &str) -> &'static str {
        let head = format!("\n## {title}\n");
        let Some(at) = doc.find(&head) else {
            return "";
        };
        let rest = &doc[at + head.len()..];
        rest[..rest.find("\n## ").unwrap_or(rest.len())].trim_matches('\n')
    }

    /// The text under `### {name}` in section `title`, up to the next
    /// heading.
    pub fn entry(doc: &'static str, title: &str, name: &str) -> Option<&'static str> {
        let sec = section(doc, title);
        let head = format!("### {name}\n");
        let at = if sec.starts_with(&head) {
            0
        } else {
            sec.find(&format!("\n{head}"))? + 1
        };
        let rest = &sec[at + head.len()..];
        Some(rest[..rest.find("\n### ").unwrap_or(rest.len())].trim_matches('\n'))
    }
}

#[cfg_attr(
    not(feature = "docs"),
    expect(
        dead_code,
        reason = "a feature's reference text, and when and where it was added, is read only by the docs generator, the `docs` feature"
    )
)]
pub trait Feature: Sync {
    fn name(&self) -> &'static str;
    fn kind(&self) -> Kind;
    /// One line, for the reference.
    fn summary(&self) -> &'static str;
    /// Its reference text, in Markdown, from `<name>.md` in its folder:
    /// what it is ([`Feature::about`]), then `## Options in detail` and
    /// `## Options for other tags`, each option under its own `### name`
    /// ([`Feature::detail`]), and `## Native or raster`
    /// ([`Feature::native`]).
    fn doc(&self) -> &'static str;
    #[cfg(feature = "docs")]
    /// Longer prose for the reference page: [`Feature::doc`] up to its
    /// first section.
    fn about(&self) -> &'static str {
        doc::about(self.doc())
    }
    #[cfg(feature = "docs")]
    /// Notes on when it prints natively and when it goes raster.
    fn native(&self) -> &'static str {
        doc::section(self.doc(), "Native or raster")
    }
    #[cfg(feature = "docs")]
    /// More about its option `name` than the table line can hold: a few
    /// sentences under the option's own heading in "Options in detail",
    /// with the example named after the option (`examples/<option>.chit`),
    /// if there is one.
    fn detail(&self, name: &str) -> Option<&'static str> {
        doc::entry(self.doc(), "Options in detail", name)
    }
    #[cfg(feature = "docs")]
    /// More about an option it gives other tags ([`Feature::provides`]),
    /// as [`Feature::detail`].
    fn provided_detail(&self, name: &str) -> Option<&'static str> {
        doc::entry(self.doc(), "Options for other tags", name)
    }
    fn options(&self) -> &'static [Opt];
    /// The interpreter version that added it.
    fn since(&self) -> &'static str {
        "0.5.0"
    }
    /// The folder in `src/features/` this feature lives in.
    fn folder(&self) -> &'static str {
        self.name()
    }
    /// The feature this one is part of (`row` is part of `table`). Its
    /// examples live with that feature, and its reference page points there.
    fn part_of(&self) -> Option<&'static str> {
        None
    }
    /// False for a block whose children are only other tags (table, row,
    /// canvas), and for a tag with no content of its own to go before
    /// (`{cut}`, `{feed}`, `{space}`, `{raw}`, `{behind}`), so options for
    /// text, like `icon=`, aren't offered on it.
    fn holds_text(&self) -> bool {
        true
    }
    /// For a feature that's a layer of the block it sits in. The core takes
    /// such calls out of every block and draws them over the finished block.
    fn layer(&self) -> Option<Layer> {
        None
    }
    /// Options this feature handles on other tags (see [`Provided`]).
    fn provides(&self) -> &'static [Provided] {
        &[]
    }
    /// For a feature that can be drawn in a canvas or a layer: how.
    fn drawer(&self) -> Option<DrawFn> {
        None
    }
    /// What the item stands for where only text is wanted: in a data body
    /// (`{qr}…{/qr}`) or an option's value. `{br}` is a line end.
    fn text(&self) -> Option<&'static str> {
        None
    }
    /// Lay the call out into `cx`.
    fn layout(&self, call: &Call, cx: &mut Cx);
}

/// All the features, keyed by language version.
pub struct Registry {
    features: Vec<&'static dyn Feature>,
}

impl Registry {
    /// The features of language version 1.
    pub fn v1() -> &'static Registry {
        static R: std::sync::OnceLock<Registry> = std::sync::OnceLock::new();
        R.get_or_init(|| Registry {
            features: vec![
                &rule::Rule,
                &br::Br,
                &leader::Leader,
                &field::Field,
                &cut::Cut,
                &raw::Raw,
                &feed::Feed,
                &feed::Space,
                &now::Now,
                &boxes::Boxed,
                &table::Table,
                &table::Row,
                &table::Cell,
                &qr::Qr,
                &barcode::Barcode,
                &image::Image,
                &logo::Logo,
                &icon::Icon,
                &canvas::Canvas,
                &canvas::Draw,
                &layer::Behind,
                &layer::Front,
                &turn::Turn,
            ],
        })
    }

    /// The registry for a language version, if it's one we know.
    pub fn for_version(v: u8) -> Option<&'static Registry> {
        (v == 1).then(Registry::v1)
    }

    pub fn get(&self, name: &str) -> Option<&'static dyn Feature> {
        self.features.iter().copied().find(|f| f.name() == name)
    }

    pub fn all(&self) -> &[&'static dyn Feature] {
        &self.features
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.features.iter().map(|f| f.name())
    }

    /// Does this tag open a block?
    pub fn opens_block(&self, tag: &Tag) -> bool {
        match self.get(&tag.name).map(|f| f.kind()) {
            Some(Kind::Block) => true,
            Some(Kind::BodyOptional(k)) => {
                tag.get(k).is_none() && tag.positional().next().is_none()
            }
            Some(Kind::BodyIf(f)) => f(tag),
            _ => false,
        }
    }

    /// The feature that provides option `name` to tag `f`, if `f` has no
    /// option of its own by that name. `block` says whether this use of the
    /// tag is a block.
    pub fn provider(
        &self,
        f: &dyn Feature,
        name: &str,
        block: bool,
    ) -> Option<(&'static dyn Feature, &'static Provided)> {
        if f.options().iter().any(|o| o.name == name) {
            return None;
        }
        self.provided_to(f, block).find(|(_, p)| p.opt.name == name)
    }

    /// Every option other features provide to tag `f`. `block` is whether
    /// it's used as a block; `None` means either (for the reference). A
    /// feature doesn't provide options to its own family (`{behind}` takes
    /// no `front=`).
    pub fn provided_to<'s>(
        &'s self,
        f: &'s dyn Feature,
        block: impl Into<Option<bool>>,
    ) -> impl Iterator<Item = (&'static dyn Feature, &'static Provided)> + 's {
        let block = block.into();
        // Drawing items (`{draw …}`) are parts of a picture, not tags with text or a body of their own.
        self.features
            .iter()
            .copied()
            .filter(move |p| p.folder() != f.folder() && f.drawer().is_none())
            .flat_map(|p| p.provides().iter().map(move |o| (p, o)))
            .filter(move |(_, o)| {
                let applies = match (o.on, block) {
                    (Applies::Text, _) => f.holds_text(),
                    (Applies::Blocks, None) => true,
                    (Applies::Blocks, Some(b)) => b,
                };
                applies && !f.options().iter().any(|own| own.name == o.opt.name)
            })
    }

    /// The problem with option `k` written at `span`, which `f` doesn't
    /// have, nor any feature provide to it.
    fn unknown_option(&self, f: &dyn Feature, k: &str, block: bool, span: &Span) -> Diag {
        let opts = f.options();
        let names = opts
            .iter()
            .map(|o| o.name)
            .chain(self.provided_to(f, block).map(|(_, p)| p.opt.name));
        let d = Diag::error(
            diag::UNKNOWN_OPTION,
            span.clone(),
            format!("`{}` has no option `{k}`", f.name()),
        );
        match did_you_mean(k, names) {
            Some(s) => d.help(format!("did you mean `{s}`?")),
            None if opts.is_empty() => d.help(format!("`{}` takes no options", f.name())),
            None => d.help(format!(
                "options: {}",
                opts.iter().map(|o| o.name).collect::<Vec<_>>().join(", ")
            )),
        }
    }

    /// Check a tag's arguments against the feature's schema, and the options
    /// other features provide to it.
    pub fn validate(
        &self,
        f: &dyn Feature,
        tag: &Tag,
        is_style: &dyn Fn(&str) -> bool,
        diags: &mut Vec<Diag>,
    ) -> Args {
        let opts = f.options();
        let mut args = Args::default();
        let span = &tag.span;
        let block = self.opens_block(tag);
        for a in &tag.args {
            let v = a.value.as_str().to_owned();
            // Problems with this argument point at it (an unknown option
            // at its name, a bad value at the value), not at the tag.
            let here = Span {
                col: span.col + a.col,
                ..span.clone()
            };
            let value = a.value_span(span);
            let span = &here;
            match &a.key {
                Some(k) => {
                    if let Some(o) = opts.iter().find(|o| o.name == k) {
                        args.accept(o, v, value, a.value.is_given(), diags);
                    } else if let Some((p, o)) = self.provider(f, k, block) {
                        if let Some(d) = value_problem(&o.opt, &v, &value) {
                            diags.push(d);
                            continue;
                        }
                        args.provided.push((p.name(), o.opt.name, v));
                    } else if mode_def(k).is_some() && !matches!(f.kind(), Kind::Item) {
                        if let Some(e) = bad_mode(k, Some(&v)) {
                            diags.push(Diag::error(diag::BAD_VALUE, value, e));
                            continue;
                        }
                        args.modes.push((k.clone(), Some(v)));
                    } else {
                        diags.push(self.unknown_option(f, k, block, span));
                    }
                }
                None => {
                    // A choice word selects its option; a flag name sets it;
                    // a mode (on a block) applies inside; else positional.
                    if let Some(o) = opts.iter().find(|o| {
                        matches!(o.ty, Ty::Choice(c) if c.contains(&v.as_str()))
                            && !args.map.contains_key(o.name)
                    }) {
                        args.set(o.name, v, span.clone(), a.value.is_given());
                    } else if let Some(o) = opts.iter().find(|o| o.ty == Ty::Flag && o.name == v) {
                        args.at.insert(o.name, span.clone());
                        args.map.insert(o.name, "on".into());
                    } else if !matches!(f.kind(), Kind::Item)
                        && (mode_def(&v).is_some() || is_style(&v))
                    {
                        if let Some(e) = mode_def(&v).and_then(|_| bad_mode(&v, None)) {
                            diags.push(Diag::error(diag::BAD_VALUE, span.clone(), e));
                            continue;
                        }
                        args.modes.push((v, None));
                    } else if let Some(o) = opts
                        .iter()
                        .find(|o| o.positional && o.ty == Ty::Text && args.map.contains_key(o.name))
                    {
                        // Free text takes every remaining word: `{raw 1b 2d 01}`.
                        let cur = args.map.get_mut(o.name).unwrap();
                        cur.push(' ');
                        cur.push_str(&v);
                        if a.value.is_given() {
                            args.given.insert(o.name);
                        }
                    } else if let Some(o) = opts
                        .iter()
                        .find(|o| o.positional && !args.map.contains_key(o.name))
                    {
                        args.accept(o, v, span.clone(), a.value.is_given(), diags);
                    } else {
                        diags.push(stray_word(f, &v, span));
                    }
                }
            }
        }
        for o in opts {
            if let (Some(d), false) = (o.default, args.map.contains_key(o.name)) {
                args.map.insert(o.name, d.to_owned());
            }
        }
        args
    }
}

/// The problem with a bare word `v` that no option or mode of `f` takes:
/// it sets an option already set, or it means nothing to `f`.
fn stray_word(f: &dyn Feature, v: &str, span: &Span) -> Diag {
    let opts = f.options();
    let choices = opts.iter().flat_map(|o| match o.ty {
        Ty::Choice(c) => c.to_vec(),
        Ty::Flag => vec![o.name],
        _ => vec![],
    });
    if let Some(o) = opts
        .iter()
        .find(|o| matches!(o.ty, Ty::Choice(c) if c.contains(&v)))
    {
        return Diag::error(
            diag::SET_TWICE,
            span.clone(),
            format!("`{v}` sets `{}`, which is already set", o.name),
        );
    }
    let d = Diag::error(
        diag::UNKNOWN_OPTION,
        span.clone(),
        format!("`{v}` means nothing to `{}`", f.name()),
    );
    if let Some(s) = did_you_mean(v, choices) {
        d.help(format!("did you mean `{s}`?"))
    } else if opts.is_empty() {
        d.help(format!("`{0}` takes nothing: write `{{{0}}}`", f.name()))
    } else {
        d
    }
}

/// What's wrong with `v` as a value for `o`, written at `at`: a number
/// over the guard's million, or a value the option can't take.
fn value_problem(o: &Opt, v: &str, at: &Span) -> Option<Diag> {
    too_large(o, v, at)
        .or_else(|| check_value(o, v).map(|msg| Diag::error(diag::BAD_VALUE, at.clone(), msg)))
}

/// A number in a value over the guard's million ([`crate::limits::too_many`]):
/// lengths, paddings, whole numbers and lists, not text.
fn too_large(o: &Opt, v: &str, at: &Span) -> Option<Diag> {
    let numeric = match o.ty {
        Ty::Length | Ty::Pad | Ty::Int | Ty::List => true,
        Ty::PerColumn(inner) => matches!(inner, Ty::Length | Ty::Pad | Ty::Int),
        Ty::Choice(_) | Ty::Text | Ty::Flag => false,
    };
    let n = crate::limits::too_many(v).filter(|_| numeric)?;
    Some(crate::limits::too_many_at(at.clone(), o.name, n))
}

fn check_value(o: &Opt, v: &str) -> Option<String> {
    match o.ty {
        Ty::Choice(c) if !c.contains(&v) => Some(match did_you_mean(v, c.iter().copied()) {
            Some(s) => format!(
                "`{v}` is not a value for `{}`: did you mean `{s}`? (allowed: {})",
                o.name,
                c.join(", ")
            ),
            None => format!(
                "`{v}` is not a value for `{}` (allowed: {})",
                o.name,
                c.join(", ")
            ),
        }),
        Ty::Int if v.parse::<i64>().is_err() => {
            Some(format!("`{}` needs a whole number, not `{v}`", o.name))
        }
        Ty::Length if crate::layout::parse_length(v).is_none() => Some(format!(
            "`{v}` is not a length for `{}`: use a number with `ch`, `line`, `mm`, `dots` or `%`",
            o.name
        )),
        // One entry per column; an empty one leaves that column be.
        Ty::PerColumn(inner) => v
            .split('|')
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .find_map(|e| check_value(&Opt { ty: *inner, ..*o }, e)),
        _ => None,
    }
}

/// A whole-number option held to `lo..=hi`, or `default` if it isn't given
/// (or isn't a number, which was reported already). A value outside the
/// range is clamped with a warning: nothing written is changed silently.
pub fn int_in(call: &Call, cx: &mut Cx, name: &str, default: i64, lo: i64, hi: i64) -> i64 {
    let Some(v) = call.args.get(name).and_then(|s| s.parse::<i64>().ok()) else {
        return default;
    };
    let n = v.clamp(lo, hi);
    if n != v && !cx.measuring {
        cx.diag(
            Diag::warning(
                diag::BAD_VALUE,
                call.args.span(name, &call.span),
                format!("`{name}={v}` is out of range: it's taken as {n}"),
            )
            .help(format!("use {lo}-{hi}")),
        );
    }
    n
}

//! The reader: chit text to tokens.
//!
//! There is one reader, and the delimiters are its arguments. The prelude,
//! a chit and anything it includes are all read by this same code; only the
//! [`Delimiters`] passed in may differ.

use crate::diag::{self, Diag, Span};

/// The base delimiters. Everything else is derived from them: a closing tag
/// is `open + "/"`, a self-closing tag ends `"/" + close`, a parameter in
/// text is `open + "$"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delimiters {
    pub open: String,
    pub close: String,
    /// Comment openers. The defaults accept `{--` and `{—` (an em dash, as
    /// autocorrect makes of `--`).
    pub comment_open: Vec<String>,
    pub comment_close: Vec<String>,
    /// Before `open`, makes it literal: `\{` prints `{`.
    pub escape: String,
}

impl Default for Delimiters {
    fn default() -> Self {
        Delimiters::with_tags("{", "}")
    }
}

impl Delimiters {
    /// Delimiters from a caller's choice: `tags` as two words, the opener
    /// and the closer (`"<< >>"`), and the escape that makes an opener
    /// literal (default `\`). Comments follow the tags (`<<-- … -->>`).
    /// Markers a chit could be read two ways with are refused.
    pub fn parse(tags: Option<&str>, escape: Option<&str>) -> Result<Delimiters, String> {
        let mut d = match tags {
            None => Delimiters::default(),
            Some(t) => {
                let words: Vec<&str> = t.split_whitespace().collect();
                let [open, close] = words[..] else {
                    return Err(format!("tag markers are two words, the opener and the closer, like `<< >>`, not `{t}`"));
                };
                Delimiters::with_tags(open, close)
            }
        };
        if let Some(e) = escape {
            if e.is_empty() || e.chars().any(char::is_whitespace) {
                return Err(format!(
                    "the escape is one or more characters with no spaces, not `{e}`"
                ));
            }
            e.clone_into(&mut d.escape);
        }
        d.check()?;
        Ok(d)
    }

    /// Whether these markers read one way only. Refused, whether the
    /// escape was given or is the default `\`:
    ///
    /// - the same opener and closer;
    /// - one tag marker inside the other (`< <<`): a closer would start a
    ///   tag, or an opener end one;
    /// - a `"` in a tag marker: a tag's quoted values are skipped while its
    ///   closer is looked for;
    /// - the escape the same as a tag marker, inside one, or holding one;
    /// - the escape and the opener overlapping where they meet: the escape
    ///   ending as the opener starts (`~<` and `<<`), or the opener ending
    ///   as the escape starts (`<<` and `<~`), so `~<<<` or `<<~<<` could
    ///   be an escaped opener or a tag.
    fn check(&self) -> Result<(), String> {
        let (open, close, esc) = (
            self.open.as_str(),
            self.close.as_str(),
            self.escape.as_str(),
        );
        if open == close {
            return Err(format!(
                "the opener and closer must differ, not both `{open}`"
            ));
        }
        if open.contains(close) || close.contains(open) {
            return Err(format!(
                "one tag marker can't be inside the other: `{open}` and `{close}`"
            ));
        }
        if let Some(m) = [open, close].into_iter().find(|m| m.contains('"')) {
            return Err(format!(
                "a tag marker can't hold `\"`, which quotes a value in a tag: `{m}`"
            ));
        }
        for (m, which) in [(open, "opener"), (close, "closer")] {
            if m.contains(esc) || esc.contains(m) {
                return Err(format!(
                    "the escape `{esc}` can't overlap the {which} `{m}`"
                ));
            }
        }
        if overlap(esc, open) || overlap(open, esc) {
            return Err(format!(
                "the escape `{esc}` can't overlap the opener `{open}` where they meet"
            ));
        }
        Ok(())
    }

    /// Delimiters with these tag markers, and comments and escape derived
    /// from them.
    pub fn with_tags(open: &str, close: &str) -> Delimiters {
        Delimiters {
            open: open.into(),
            close: close.into(),
            comment_open: vec![format!("{open}--"), format!("{open}—")],
            comment_close: vec![format!("--{close}"), format!("—{close}")],
            escape: "\\".into(),
        }
    }
}

/// Whether `a` ends as `b` starts: some of `a`'s last characters, not all
/// of either, are `b`'s first.
fn overlap(a: &str, b: &str) -> bool {
    a.char_indices()
        .skip(1)
        .any(|(i, _)| a.len() - i < b.len() && b.starts_with(&a[i..]))
}

/// A value in a tag's arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Plain or quoted text.
    Str(String),
    /// `$name`: a parameter, filled in when macros and params are expanded.
    Param(String),
    /// A `$param`'s value, filled in: text from outside the chit (a
    /// `{params}` value, or a macro parameter given one), which the caller
    /// may refuse as a file name, a URL or `{raw}` bytes. The reader never
    /// makes one; the expander does.
    Given(String),
}

impl Value {
    pub fn as_str(&self) -> &str {
        match self {
            Value::Str(s) | Value::Param(s) | Value::Given(s) => s,
        }
    }

    /// Is it a `$param`'s value (see [`Value::Given`])?
    pub fn is_given(&self) -> bool {
        matches!(self, Value::Given(_))
    }
}

/// One argument: `key=value`, or a bare word / quoted string (`key` is None).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arg {
    pub key: Option<String>,
    pub value: Value,
    /// Columns from the start of the tag to this argument (0 if made up).
    pub col: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub args: Vec<Arg>,
    /// `{/name}`.
    pub closing: bool,
    /// Ends with `/}`.
    pub self_closing: bool,
    /// The assignment form `{name=value}`.
    pub assign: Option<Value>,
    pub span: Span,
}

impl Arg {
    /// Where this argument's value starts, within a tag at `tag`: after
    /// `key=` for a keyed argument. A made-up argument points at the tag.
    pub fn value_span(&self, tag: &Span) -> Span {
        if self.col == 0 {
            return tag.clone();
        }
        let key = self.key.as_ref().map_or(0, |k| k.chars().count() + 1);
        Span {
            col: tag.col + self.col + key,
            ..tag.clone()
        }
    }
}

impl Tag {
    /// The value of `key=…`, if given.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.args
            .iter()
            .find(|a| a.key.as_deref() == Some(key))
            .map(|a| &a.value)
    }
    /// Bare words and quoted strings, in order.
    pub fn positional(&self) -> impl Iterator<Item = &Value> {
        self.args
            .iter()
            .filter(|a| a.key.is_none())
            .map(|a| &a.value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    Text(String, Span),
    /// `{$name}` in text.
    Param(String, Span),
    Tag(Tag),
    /// The end of a source line. `blank` = the line held nothing at all.
    /// `tags_only` = it held tags or comments but no text, so it prints
    /// nothing of its own.
    Newline {
        blank: bool,
        tags_only: bool,
    },
}

/// Read `src` into tokens. LF, CRLF and a lone CR each end a line.
pub fn read(src: &str, delims: &Delimiters, file: Option<&str>, diags: &mut Vec<Diag>) -> Vec<Tok> {
    let src = &crate::source::lone_cr_to_lf(src);
    let mut r = Reader {
        src,
        d: delims,
        i: 0,
        line: 1,
        col: 1,
        file: file.map(str::to_owned),
        out: Vec::new(),
        marks: None,
    };
    r.run(diags);
    finish_lines(r.out)
}

/// What a piece of chit source is, for highlighting. The names are those of
/// CodeMirror's highlight tags, which every chit highlighter is tested against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `{-- … --}` or `{— … —}`.
    Comment,
    /// A tag's `{`, `{/`, `}` and `/}`.
    AngleBracket,
    TagName,
    /// The key of `key=value`.
    AttributeName,
    /// The `=` of `key=value` and of `{name=value}`.
    Operator,
    /// A quoted value, quotes included.
    String,
    /// A bare value, or a bare positional word.
    Atom,
    /// `$name` in a tag, or the whole of `{$name}` in text.
    VariableName,
    /// `\{`, or `\\` before a `{` (a literal backslash, then a tag).
    Escape,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Comment => "comment",
            Kind::AngleBracket => "angleBracket",
            Kind::TagName => "tagName",
            Kind::AttributeName => "attributeName",
            Kind::Operator => "operator",
            Kind::String => "string",
            Kind::Atom => "atom",
            Kind::VariableName => "variableName",
            Kind::Escape => "escape",
        }
    }
}

/// One highlighted run on one line: lines from 1, columns in UTF-16 code
/// units from 0 (`to` exclusive), as editors count them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub line: usize,
    pub from: usize,
    pub to: usize,
    pub kind: Kind,
}

/// Where the reader found each piece of `src`, with the default delimiters:
/// the reference every chit highlighter is tested against. Unstyled text is
/// left out, a piece spanning lines is split at each line's end, and
/// touching runs of the same kind are merged. What the reader takes as text
/// (an unclosed `{`) is text here too.
pub fn highlight(src: &str) -> Vec<Highlight> {
    // A lone CR ends a line, as editors take it; byte for byte, so the
    // marks' offsets hold for `src` too.
    let src = &crate::source::lone_cr_to_lf(src);
    let d = Delimiters::default();
    let mut r = Reader {
        src,
        d: &d,
        i: 0,
        line: 1,
        col: 1,
        file: None,
        out: Vec::new(),
        marks: Some(Vec::new()),
    };
    r.run(&mut Vec::new());
    let mut marks = r.marks.take().unwrap_or_default();
    marks.sort_by_key(|m| m.start);
    let mut out: Vec<Highlight> = Vec::new();
    // The line and UTF-16 column at byte `at`, walked forward as marks go.
    let (mut line, mut col, mut at) = (1, 0, 0);
    for m in marks {
        for c in src[at..m.start].chars() {
            if c == '\n' {
                line += 1;
                col = 0;
            } else {
                col += c.len_utf16();
            }
        }
        let parts: Vec<&str> = src[m.start..m.end].split('\n').collect();
        for (k, part) in parts.iter().enumerate() {
            if k > 0 {
                line += 1;
                col = 0;
            }
            // A `\r` before a newline belongs to the line break.
            let shown = if k + 1 < parts.len() {
                part.strip_suffix('\r').unwrap_or(part)
            } else {
                part
            };
            let (from, to) = (col, col + shown.encode_utf16().count());
            col += part.encode_utf16().count();
            if from == to {
                continue;
            }
            match out.last_mut() {
                Some(h) if h.line == line && h.to == from && h.kind == m.kind => h.to = to,
                _ => out.push(Highlight {
                    line,
                    from,
                    to,
                    kind: m.kind,
                }),
            }
        }
        at = m.end;
    }
    out
}

/// A piece of the source the reader recognised: bytes `start..end`.
#[derive(Clone, Debug)]
struct Mark {
    start: usize,
    end: usize,
    kind: Kind,
}

/// Where `parse_tag` records what it finds, when highlighting: the marks,
/// and the byte offset of the text it is given.
struct Marks<'a> {
    out: Option<&'a mut Vec<Mark>>,
    base: usize,
}

impl Marks<'_> {
    /// Mark `part`, a slice of `whole` (the text whose offset is `base`).
    fn add(&mut self, whole: &str, part: &str, kind: Kind) {
        if let Some(out) = self.out.as_deref_mut() {
            if !part.is_empty() {
                let start = self.base + (part.as_ptr() as usize - whole.as_ptr() as usize);
                out.push(Mark {
                    start,
                    end: start + part.len(),
                    kind,
                });
            }
        }
    }
}

struct Reader<'a> {
    src: &'a str,
    d: &'a Delimiters,
    i: usize,
    line: usize,
    col: usize,
    file: Option<String>,
    out: Vec<Tok>,
    /// Where each piece was found, when highlighting.
    marks: Option<Vec<Mark>>,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.src[self.i..]
    }

    fn mark(&mut self, len: usize, kind: Kind) {
        if let Some(m) = &mut self.marks {
            m.push(Mark {
                start: self.i,
                end: self.i + len,
                kind,
            });
        }
    }

    fn span(&self) -> Span {
        Span {
            file: self.file.clone(),
            line: self.line,
            col: self.col,
            offset: None,
        }
    }

    fn advance(&mut self, bytes: usize) {
        for c in self.src[self.i..self.i + bytes].chars() {
            if c == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
        }
        self.i += bytes;
    }

    fn push_text(&mut self, s: &str, span: Span) {
        if s.is_empty() {
            return;
        }
        // Text runs on into the text before it only where it was written
        // straight after it: after an escape it starts a text of its own,
        // so each character's column is its text's plus where it is in it.
        match self.out.last_mut() {
            Some(Tok::Text(t, at))
                if at.line == span.line && at.col + t.chars().count() == span.col =>
            {
                t.push_str(s)
            }
            _ => self.out.push(Tok::Text(s.to_owned(), span)),
        }
    }

    fn run(&mut self, diags: &mut Vec<Diag>) {
        while self.i < self.src.len() {
            let rest = self.rest();
            // A literal escape before an escaped opener: `\\{` = `\` + tag.
            let esc_open = format!("{}{}", self.d.escape, self.d.open);
            if !self.d.escape.is_empty()
                && rest.starts_with(&format!("{}{}", self.d.escape, esc_open))
            {
                // What prints is written after the first escape.
                let e = self.d.escape.clone();
                let mut sp = self.span();
                sp.col += e.chars().count();
                self.push_text(&e, sp);
                self.mark(e.len() * 2, Kind::Escape);
                self.advance(e.len() * 2);
                continue;
            }
            if !self.d.escape.is_empty() && rest.starts_with(&esc_open) {
                // What prints is the opener, after the escape.
                let o = self.d.open.clone();
                let mut sp = self.span();
                sp.col += self.d.escape.chars().count();
                self.push_text(&o, sp);
                self.mark(esc_open.len(), Kind::Escape);
                self.advance(esc_open.len());
                continue;
            }
            if let Some(op) = self
                .d
                .comment_open
                .iter()
                .find(|o| rest.starts_with(o.as_str()))
                .cloned()
            {
                self.comment(&op, diags);
                continue;
            }
            if rest.starts_with(&self.d.open) {
                self.tag(diags);
                continue;
            }
            let c = rest.chars().next().unwrap();
            if c == '\n' {
                self.out.push(Tok::Newline {
                    blank: false,
                    tags_only: false,
                });
                self.advance(1);
                continue;
            }
            if c == '\r' {
                self.advance(1);
                continue;
            }
            let sp = self.span();
            // Take a run of plain text up to the next special thing.
            let mut end = c.len_utf8();
            let specials: Vec<&str> = [self.d.open.as_str(), self.d.escape.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
            while self.i + end < self.src.len() {
                let r = &self.src[self.i + end..];
                let nc = r.chars().next().unwrap();
                if nc == '\n' || nc == '\r' || specials.iter().any(|s| r.starts_with(s)) {
                    break;
                }
                end += nc.len_utf8();
            }
            let text = self.src[self.i..self.i + end].to_owned();
            self.push_text(&text, sp);
            self.advance(end);
        }
    }

    fn comment(&mut self, opener: &str, diags: &mut Vec<Diag>) {
        let sp = self.span();
        let body_start = self.i + opener.len();
        let found = self
            .d
            .comment_close
            .iter()
            .filter_map(|c| {
                self.src[body_start..]
                    .find(c.as_str())
                    .map(|p| (p, c.len()))
            })
            .min();
        match found {
            Some((p, clen)) => {
                let len = opener.len() + p + clen;
                self.mark(len, Kind::Comment);
                self.advance(len);
                self.out.push(Tok::Tag(Tag {
                    name: "--".into(),
                    args: vec![],
                    closing: false,
                    self_closing: true,
                    assign: None,
                    span: sp,
                }));
            }
            None => {
                diags.push(
                    Diag::error(diag::UNTERMINATED_COMMENT, sp, "comment is never closed")
                        .help(format!("end it with `{}`", self.d.comment_close[0])),
                );
                let len = self.src.len() - self.i;
                self.mark(len, Kind::Comment);
                self.advance(len);
            }
        }
    }

    fn tag(&mut self, diags: &mut Vec<Diag>) {
        let sp = self.span();
        let open_len = self.d.open.len();
        // Find the closing delimiter, skipping quoted strings.
        let body_start = self.i + open_len;
        let bytes = self.src.as_bytes();
        let mut j = body_start;
        let mut in_quote = false;
        let mut end = None;
        while j < self.src.len() {
            if in_quote {
                if bytes[j] == b'\\' && j + 1 < self.src.len() {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'"' {
                    in_quote = false;
                }
                j += 1;
                continue;
            }
            if bytes[j] == b'"' {
                in_quote = true;
                j += 1;
                continue;
            }
            if self.src[j..].starts_with(&self.d.close) {
                end = Some(j);
                break;
            }
            if self.src[j..].starts_with(&self.d.open) {
                break; // a new tag starts first: this one is unclosed
            }
            j += self.src[j..].chars().next().map_or(1, char::len_utf8);
        }
        // A quote that never closes ran past the tag's end: end the tag at
        // the first close after all, and the quote is reported.
        if end.is_none() && in_quote {
            end = self.src[body_start..]
                .find(self.d.close.as_str())
                .map(|p| body_start + p)
                .filter(|&e| !self.src[body_start..e].contains(self.d.open.as_str()));
        }
        let Some(end) = end else {
            diags.push(
                Diag::error(
                    diag::UNCLOSED,
                    sp.clone(),
                    format!("tag is missing its closing `{}`", self.d.close),
                )
                .help(format!(
                    "to print a literal `{}`, write `{}{}`",
                    self.d.open, self.d.escape, self.d.open
                )),
            );
            let o = self.d.open.clone();
            self.push_text(&o, sp);
            self.advance(open_len);
            return;
        };
        let inner = self.src[body_start..end].to_owned();
        let total = end + self.d.close.len() - self.i;
        let mut found = self.marks.as_ref().map(|_| Vec::new());
        let parsed = parse_tag(
            &inner,
            self.d.open.chars().count(),
            sp.clone(),
            Marks {
                out: found.as_mut(),
                base: body_start,
            },
        );
        if let (Some(marks), Some(mut found)) = (&mut self.marks, found) {
            if matches!(parsed, Ok(TagOrParam::Param(_))) {
                // `{$name}` is one thing, braces and all.
                marks.push(Mark {
                    start: self.i,
                    end: self.i + total,
                    kind: Kind::VariableName,
                });
            } else {
                marks.push(Mark {
                    start: self.i,
                    end: body_start,
                    kind: Kind::AngleBracket,
                });
                marks.append(&mut found);
                marks.push(Mark {
                    start: end,
                    end: self.i + total,
                    kind: Kind::AngleBracket,
                });
            }
        }
        self.advance(total);
        match parsed {
            Ok(TagOrParam::Tag(t)) => self.out.push(Tok::Tag(t)),
            Ok(TagOrParam::Param(p)) => self.out.push(Tok::Param(p, sp)),
            Err(msg) => {
                diags.push(Diag::error(diag::BAD_TAG, sp, msg));
            }
        }
    }
}

enum TagOrParam {
    Tag(Tag),
    Param(String),
}

/// Parse a tag's inside. `m` records where each part is, for highlighting.
fn parse_tag(inner: &str, lead: usize, span: Span, mut m: Marks) -> Result<TagOrParam, String> {
    let s = inner.trim();
    if let Some(p) = s.strip_prefix('$') {
        if p.is_empty()
            || !p
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
        {
            return Err(format!("bad parameter name `{p}`"));
        }
        return Ok(TagOrParam::Param(p.to_owned()));
    }
    let (closing, s) = match s.strip_prefix('/') {
        Some(r) => {
            m.add(inner, &s[..1], Kind::AngleBracket);
            (true, r.trim_start())
        }
        None => (false, s),
    };
    let (self_closing, s) = match s.strip_suffix('/') {
        Some(r) if !closing => {
            m.add(inner, &s[s.len() - 1..], Kind::AngleBracket);
            (true, r.trim_end())
        }
        _ => (false, s),
    };
    let name_end = s
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(s.len());
    let name = &s[..name_end];
    if name.is_empty() {
        return Err("empty tag".into());
    }
    m.add(inner, name, Kind::TagName);
    let mut rest = &s[name_end..];
    let mut assign = None;
    if let Some(r) = rest.strip_prefix('=') {
        m.add(inner, &rest[..1], Kind::Operator);
        let (v, r2) = take_value(r, inner, &mut m)?;
        assign = Some(v);
        rest = r2;
    }
    let mut args = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        // `rest` is a slice of `inner`; `s` may have lost a closing `/` and
        // the spaces before it, so the offset is measured from `inner`'s start.
        let col = lead
            + inner[..rest.as_ptr() as usize - inner.as_ptr() as usize]
                .chars()
                .count();
        if rest.starts_with('"') {
            let (v, r) = take_value(rest, inner, &mut m)?;
            args.push(Arg {
                key: None,
                value: v,
                col,
            });
            rest = r;
            continue;
        }
        let word_end = rest
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let word = &rest[..word_end];
        rest = &rest[word_end..];
        if let Some(r) = rest.strip_prefix('=') {
            m.add(inner, word, Kind::AttributeName);
            m.add(inner, &rest[..1], Kind::Operator);
            let (v, r2) = take_value(r, inner, &mut m)?;
            args.push(Arg {
                key: Some(word.to_owned()),
                value: v,
                col,
            });
            rest = r2;
        } else if let Some(p) = word.strip_prefix('$') {
            m.add(inner, word, Kind::VariableName);
            args.push(Arg {
                key: None,
                value: Value::Param(p.to_owned()),
                col,
            });
        } else {
            m.add(inner, word, Kind::Atom);
            args.push(Arg {
                key: None,
                value: Value::Str(word.to_owned()),
                col,
            });
        }
    }
    Ok(TagOrParam::Tag(Tag {
        name: name.to_owned(),
        args,
        closing,
        self_closing,
        assign,
        span,
    }))
}

/// A value: `"quoted"` (with `\"` and `\\`), `$param`, or a bare word.
/// `s` is a slice of `inner`, the tag's inside, for the marks.
fn take_value<'s>(s: &'s str, inner: &str, m: &mut Marks) -> Result<(Value, &'s str), String> {
    if let Some(r) = s.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = r.char_indices();
        while let Some((k, c)) = chars.next() {
            match c {
                '\\' => {
                    if let Some((_, n)) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => {
                    m.add(inner, &s[..k + 2], Kind::String);
                    return Ok((Value::Str(out), &r[k + 1..]));
                }
                c => out.push(c),
            }
        }
        m.add(inner, s, Kind::String);
        return Err("quoted value is missing its closing `\"`".into());
    }
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    let word = &s[..end];
    let v = match word.strip_prefix('$') {
        Some(p) if !p.is_empty() => {
            m.add(inner, word, Kind::VariableName);
            Value::Param(p.to_owned())
        }
        _ => {
            m.add(inner, word, Kind::Atom);
            Value::Str(word.to_owned())
        }
    };
    Ok((v, &s[end..]))
}

/// Mark each line's newline: blank, tags only, or ordinary. On a tags-only
/// line, whitespace before the first tag and after the last is indentation
/// and is dropped.
fn finish_lines(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut line: Vec<Tok> = Vec::new();
    let flush = |line: &mut Vec<Tok>, out: &mut Vec<Tok>, nl: bool| {
        let has_text = line.iter().any(|t| match t {
            Tok::Text(s, _) => !s.trim().is_empty(),
            Tok::Param(..) => true,
            _ => false,
        });
        let has_tag = line.iter().any(|t| matches!(t, Tok::Tag(_)));
        let blank = line
            .iter()
            .all(|t| matches!(t, Tok::Text(s, _) if s.trim().is_empty()));
        let tags_only = has_tag && !has_text;
        // Whitespace between two tags stays, as a space between things they
        // print (`{icon star} {icon star}`); layout drops it where nothing is
        // printed either side.
        let n = line.len();
        for (i, t) in line.drain(..).enumerate() {
            if tags_only
                && (i == 0 || i + 1 == n)
                && matches!(&t, Tok::Text(s, _) if s.trim().is_empty())
            {
                continue;
            }
            out.push(t);
        }
        if nl {
            out.push(Tok::Newline { blank, tags_only });
        }
    };
    for t in toks {
        if matches!(t, Tok::Newline { .. }) {
            flush(&mut line, &mut out, true);
        } else {
            line.push(t);
        }
    }
    flush(&mut line, &mut out, false);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rd(s: &str) -> Vec<Tok> {
        let mut d = Vec::new();
        let t = read(s, &Delimiters::default(), None, &mut d);
        assert!(d.is_empty(), "{d:?}");
        t
    }

    fn tag(t: &Tok) -> &Tag {
        match t {
            Tok::Tag(t) => t,
            other => panic!("not a tag: {other:?}"),
        }
    }

    #[test]
    fn text_and_tags() {
        let t = rd("Hi {bold}there{/bold}");
        assert!(matches!(&t[0], Tok::Text(s, _) if s == "Hi "));
        assert_eq!(tag(&t[1]).name, "bold");
        assert!(tag(&t[3]).closing);
    }

    #[test]
    fn args() {
        let t = rd(r#"{box border=double title="A \"B\"" wrap x=$x/}"#);
        let b = tag(&t[0]);
        assert!(b.self_closing);
        assert_eq!(b.get("border"), Some(&Value::Str("double".into())));
        assert_eq!(b.get("title"), Some(&Value::Str("A \"B\"".into())));
        assert_eq!(b.get("x"), Some(&Value::Param("x".into())));
        assert_eq!(b.positional().next(), Some(&Value::Str("wrap".into())));
    }

    #[test]
    fn assign_form() {
        let t = rd("{align=center}");
        assert_eq!(tag(&t[0]).assign, Some(Value::Str("center".into())));
    }

    #[test]
    fn params_in_text() {
        let t = rd("Hello {$name}!");
        assert!(matches!(&t[1], Tok::Param(p, _) if p == "name"));
    }

    #[test]
    fn escapes() {
        let t = rd(r"a \{b} c:\x \\{bold}");
        // A text starts after each escape, at its own column.
        let texts: Vec<(&str, usize)> = t
            .iter()
            .filter_map(|t| {
                if let Tok::Text(s, sp) = t {
                    Some((s.as_str(), sp.col))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(texts, [("a ", 1), (r"{b} c:\x ", 4), (r"\", 14)]);
        assert_eq!(
            texts.iter().map(|t| t.0).collect::<String>(),
            r"a {b} c:\x \"
        );
        assert_eq!(tag(&t[3]).name, "bold");
    }

    #[test]
    fn comments_both_forms() {
        let t = rd("a{-- one --}b{— two —}c{-- mixed —}d");
        let text: String = t
            .iter()
            .filter_map(|t| {
                if let Tok::Text(s, _) = t {
                    Some(s.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(text, "abcd");
    }

    #[test]
    fn tags_only_lines() {
        let t = rd("  {row}\nx\n\n");
        assert!(matches!(
            t[1],
            Tok::Newline {
                tags_only: true,
                ..
            }
        ));
        assert!(matches!(
            t[3],
            Tok::Newline {
                blank: false,
                tags_only: false
            }
        ));
        assert!(matches!(t[4], Tok::Newline { blank: true, .. }));
    }

    #[test]
    fn custom_delimiters() {
        let d = Delimiters::with_tags("<<", ">>");
        let mut diags = Vec::new();
        let t = read("a {b} <<bold>>c<<-- note -->>", &d, None, &mut diags);
        assert!(matches!(&t[0], Tok::Text(s, _) if s == "a {b} "));
        assert_eq!(tag(&t[1]).name, "bold");
        assert!(diags.is_empty());
    }

    #[test]
    fn unterminated_comment_is_an_error() {
        let mut d = Vec::new();
        read("a {-- never", &Delimiters::default(), None, &mut d);
        assert_eq!(d[0].code, crate::diag::UNTERMINATED_COMMENT);
    }

    /// Each highlight as `line kind text`.
    fn hl(src: &str) -> Vec<String> {
        let lines: Vec<Vec<u16>> = src
            .split('\n')
            .map(|l| l.encode_utf16().collect())
            .collect();
        highlight(src)
            .iter()
            .map(|h| {
                format!(
                    "{} {} {}",
                    h.line,
                    h.kind.as_str(),
                    String::from_utf16_lossy(&lines[h.line - 1][h.from..h.to])
                )
            })
            .collect()
    }

    #[test]
    fn highlight_tags() {
        assert_eq!(
            hl(r#"Hi {box border=double title="A \"B\"" wrap x=$x $y/}there{/box}"#),
            [
                "1 angleBracket {",
                "1 tagName box",
                "1 attributeName border",
                "1 operator =",
                "1 atom double",
                "1 attributeName title",
                "1 operator =",
                r#"1 string "A \"B\"""#,
                "1 atom wrap",
                "1 attributeName x",
                "1 operator =",
                "1 variableName $x",
                "1 variableName $y",
                "1 angleBracket /}",
                "1 angleBracket {/",
                "1 tagName box",
                "1 angleBracket }",
            ]
        );
    }

    #[test]
    fn highlight_assign_and_params() {
        assert_eq!(
            hl("{size=2x}"),
            [
                "1 angleBracket {",
                "1 tagName size",
                "1 operator =",
                "1 atom 2x",
                "1 angleBracket }"
            ]
        );
        assert_eq!(
            hl("Hello {$name}! { $who }"),
            ["1 variableName {$name}", "1 variableName { $who }"]
        );
        // A bad parameter name is an error: only the braces are the reader's.
        assert_eq!(hl("{$bad name}"), ["1 angleBracket {", "1 angleBracket }"]);
    }

    #[test]
    fn highlight_values_with_slash_and_percent() {
        assert_eq!(
            hl("{draw text x=50% y=a/b/}{qr https://x.io/}"),
            [
                "1 angleBracket {",
                "1 tagName draw",
                "1 atom text",
                "1 attributeName x",
                "1 operator =",
                "1 atom 50%",
                "1 attributeName y",
                "1 operator =",
                "1 atom a/b",
                "1 angleBracket /}{",
                "1 tagName qr",
                "1 atom https://x.io",
                "1 angleBracket /}",
            ]
        );
    }

    #[test]
    fn highlight_comments() {
        assert_eq!(
            hl("a{-- one --}b{— two —}"),
            ["1 comment {-- one --}", "1 comment {— two —}"]
        );
        // Across lines, each line's part; columns count UTF-16 units.
        assert_eq!(hl("é{— x\n\ny —}z"), ["1 comment {— x", "3 comment y —}"]);
        assert_eq!(
            highlight("é{— x")[0],
            Highlight {
                line: 1,
                from: 1,
                to: 5,
                kind: Kind::Comment
            }
        );
        // Never closed: the rest of the source.
        assert_eq!(
            hl("a {-- never\n{bold}"),
            ["1 comment {-- never", "2 comment {bold}"]
        );
    }

    #[test]
    fn highlight_escapes() {
        assert_eq!(hl(r"a \{b} c:\x"), [r"1 escape \{"]);
        // `\\{` is a backslash, then a tag.
        assert_eq!(
            hl(r"\\{b}"),
            [
                r"1 escape \\",
                "1 angleBracket {",
                "1 tagName b",
                "1 angleBracket }"
            ]
        );
    }

    #[test]
    fn highlight_unclosed() {
        // A `{` that meets another `{` before its `}` is text.
        assert_eq!(
            hl("a {b {i}"),
            ["1 angleBracket {", "1 tagName i", "1 angleBracket }"]
        );
        assert!(hl("a {b").is_empty());
        // A quote never closed: the tag ends at the first `}`, and is an error.
        assert_eq!(
            hl(r#"{box title="x} y"#),
            [
                "1 angleBracket {",
                "1 tagName box",
                "1 attributeName title",
                "1 operator =",
                r#"1 string "x"#,
                "1 angleBracket }"
            ]
        );
        // A tag may run across lines.
        assert_eq!(
            hl("{box\n  wrap}"),
            [
                "1 angleBracket {",
                "1 tagName box",
                "2 atom wrap",
                "2 angleBracket }"
            ]
        );
    }

    #[test]
    fn highlight_leaves_crlf_out() {
        assert_eq!(
            hl("{-- a\r\nb --}\r\n"),
            ["1 comment {-- a", "2 comment b --}"]
        );
    }

    #[test]
    fn arg_columns_in_self_closing_tags() {
        // Each argument's column, counted from the tag's `{`, is where it starts, closing `/` or not.
        for src in [
            "{box x=1 /}",
            "{box x=1/}",
            "{box  x=1  y=ปั้น  /}",
            "{box x=1}",
            "{ box x=1 / }",
        ] {
            let t = rd(src);
            let x = &tag(&t[0]).args[0];
            assert_eq!(src.chars().nth(x.col), Some('x'), "{src}: col {}", x.col);
        }
        // An argument starting with a multi-byte character, in a
        // self-closing tag: each one panicked before.
        for (src, first) in [
            ("{x é/}", 'é'),
            ("{icon 😀/}", '😀'),
            ("{draw text €5 x=1/}", '€'),
            ("{x é /}", 'é'),
        ] {
            let t = rd(src);
            let a = &tag(&t[0]).args;
            let at = if src.starts_with("{draw") {
                &a[1]
            } else {
                &a[0]
            };
            assert_eq!(src.chars().nth(at.col), Some(first), "{src}: {a:?}");
        }
        let t = rd("{draw text text=ปั้น ปี๊บ/}");
        let a = &tag(&t[0]).args;
        assert_eq!(a[2].col, 21, "{a:?}");
    }

    /// A tiny generator of tags full of multi-byte text next to spaces,
    /// quotes, `=`, `/` and ends, for [`multibyte_text_never_breaks_the_reader`].
    fn noise(seed: &mut u64) -> String {
        const BITS: [&str; 16] = [
            "ป", "ั้", "é", "😀", "語", " ", "  ", "=", "\"", "/", "\\", "$", "a", "x=", "\u{200f}",
            "\n",
        ];
        let mut s = String::from("{t ");
        for _ in 0..((*seed >> 33) % 12) {
            *seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            s.push_str(BITS[(*seed >> 33) as usize % BITS.len()]);
        }
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        s.push_str(["}", "/}", " /}", "ป/}", "ป}", ""][(*seed >> 33) as usize % 6]);
        s
    }

    #[test]
    fn multibyte_text_never_breaks_the_reader() {
        let mut seed = 7;
        for _ in 0..20_000 {
            let src = noise(&mut seed);
            let mut d = Vec::new();
            let toks = read(&src, &Delimiters::default(), None, &mut d);
            highlight(&src);
            // Every argument's column (from the tag's start) is inside the source.
            for t in &toks {
                if let Tok::Tag(t) = t {
                    for a in &t.args {
                        assert!(a.col >= 1 && a.col < src.chars().count(), "{src:?}: {a:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_lone_cr_ends_a_line() {
        // `hl` splits lines at `\n`, so the source is given it where the
        // reader has a lone `\r`.
        let lines = |src: &str| {
            highlight(src)
                .iter()
                .map(|h| (h.line, h.from, h.to))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lines("x\r{b}\r\n{-- a\rb --}"),
            lines("x\n{b}\r\n{-- a\nb --}")
        );
        let mut d = Vec::new();
        let toks = read("a\rb\r\rc{x", &Delimiters::default(), None, &mut d);
        let texts: Vec<(String, usize, usize)> = toks
            .iter()
            .filter_map(|t| {
                if let Tok::Text(s, sp) = t {
                    Some((s.clone(), sp.line, sp.col))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            texts,
            [("a".into(), 1, 1), ("b".into(), 2, 1), ("c{x".into(), 4, 1)]
        );
        assert_eq!(
            toks.iter()
                .filter(|t| matches!(t, Tok::Newline { blank: true, .. }))
                .count(),
            1
        );
    }
}

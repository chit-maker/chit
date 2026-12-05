//! Expansion: macros, parameters, include and import, the prelude.
//!
//! The prelude and every included or imported file are read by the same
//! reader as the chit itself; they're peers. A file's own definitions win
//! over the prelude's, wherever in the file they appear.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::diag::{self, did_you_mean, Diag, Span};
use crate::features::{Call, Feature, How, Registry};
use crate::layout::Item;
use crate::limits;
use crate::modes::{mode_def, MODES};
use crate::source::{decode, Encoding, Refused, Source};
use crate::syntax::{read, Arg, Delimiters, Tag, Tok, Value};
use crate::tree::{build, Node};

pub const PRELUDE: &str = concat!(
    include_str!("prelude.chit"),
    "\n",
    include_str!("icons.chit")
);

/// Which files `{include}`, `{import}` and `{image}` may read. The caller
/// decides. (The printer's own fonts and logos are read from the printer
/// settings' folder, whatever this says.)
#[derive(Clone, Debug, Default)]
pub struct Files {
    /// Whether any file may be read.
    pub allowed: bool,
    /// The directory of the main chit, for relative paths.
    pub base: Option<PathBuf>,
    /// The folders reads are kept to (`--files DIR`): a file elsewhere,
    /// however it's named (`..`, an absolute path, a link), is not found.
    /// A relative path is looked for beside the chit first, then in each
    /// folder in order. Empty: any folder.
    pub dirs: Vec<PathBuf>,
}

impl Files {
    /// Files read anywhere, relative paths from `base`.
    pub fn anywhere(base: Option<PathBuf>) -> Files {
        Files {
            allowed: true,
            base,
            dirs: Vec::new(),
        }
    }

    /// Files read only inside `dirs`.
    pub fn only(dirs: Vec<PathBuf>) -> Files {
        Files {
            allowed: true,
            base: None,
            dirs,
        }
    }

    /// Are reads kept to some folders?
    pub(crate) fn confined(&self) -> bool {
        !self.dirs.is_empty()
    }

    /// May `path` be read? Inside one of `dirs`, both resolved first so
    /// `..` and links can't escape; anywhere if there are none.
    pub(crate) fn permits(&self, source: &Source, path: &Path) -> bool {
        if !self.allowed {
            return false;
        }
        if self.dirs.is_empty() {
            return true;
        }
        let Ok(p) = source.canonicalize(path) else {
            return false;
        };
        self.dirs
            .iter()
            .filter_map(|d| source.canonicalize(d).ok())
            .any(|d| p.starts_with(d))
    }

    /// The file `spec` names, written in a file in `dir`: there, then (for
    /// a relative path) in each of `dirs`, the first that's a file and may
    /// be read. `None` if there's none.
    pub(crate) fn find(&self, source: &Source, spec: &str, dir: &Path) -> Option<PathBuf> {
        let p = Path::new(spec);
        // A chit from no folder (a proxy's block) has no folder to look in.
        let mut places = Vec::new();
        if !dir.as_os_str().is_empty() || self.dirs.is_empty() {
            places.push(crate::source::beside(dir, spec));
        }
        if p.is_relative() {
            places.extend(self.dirs.iter().map(|d| crate::source::beside(d, spec)));
        }
        places
            .into_iter()
            .find(|c| source.is_file(c) && self.permits(source, c))
    }
}

#[derive(Clone, Debug)]
struct Macro {
    /// For a style macro: the modes it sets.
    style: Option<Vec<Arg>>,
    params: Vec<(String, Option<String>)>,
    body_param: Option<(String, Option<String>)>,
    body: Vec<Node>,
    span: Span,
}

#[derive(Clone, Debug)]
struct Header {
    body_param: Option<String>,
}

/// A parameter's value. `bool`: it came from outside the chit, from a
/// `{params}` value (see [`Value::Given`]).
#[derive(Clone, Debug)]
enum Binding {
    Text(String, bool),
    Items(Vec<Item>, bool),
}

impl Binding {
    fn given(&self) -> bool {
        match self {
            Binding::Text(_, g) | Binding::Items(_, g) => *g,
        }
    }
}

type Bindings = HashMap<String, Binding>;

struct Loaded {
    toks: Option<Vec<Tok>>,
    nodes: Vec<Node>,
}

pub struct Expander<'a> {
    reg: &'static Registry,
    delims: Delimiters,
    files: Files,
    /// Whether a `$param` may name a file to include or import.
    param_sources: bool,
    source: Source,
    /// What included and imported files are written in (`None`: found).
    encoding: Option<Encoding>,
    diags: &'a mut Vec<Diag>,
    headers: HashMap<String, Header>,
    macros: HashMap<String, Rc<Macro>>,
    chit_params: HashMap<String, String>,
    /// `{params}` declared with no default and not supplied: reported
    /// where declared, and empty where used.
    unsupplied: HashSet<String>,
    caller_params: BTreeMap<String, String>,
    loaded: HashMap<PathBuf, Loaded>,
    /// How each loaded file's definitions are named: (file, prefix, only).
    scopes: Vec<(PathBuf, String, Option<Vec<String>>)>,
    include_stack: Vec<PathBuf>,
    included: HashSet<PathBuf>,
    dir_stack: Vec<PathBuf>,
    /// Unknown names already reported, so their closing tags aren't again.
    unknown_names: HashSet<String>,
    /// `{params}` whose value's direction override is already reported.
    overrides_warned: HashSet<String>,
    /// Macro calls and includes expanded so far, against
    /// [`limits::MAX_EXPANSIONS`].
    expansions: usize,
    /// How deep the expansion is now, against [`limits::MAX_DEPTH`].
    nesting: usize,
    /// A guard was gone over: the job is refused, so nothing more is
    /// expanded.
    stopped: bool,
    /// Files the guard wouldn't read ([`Source::read_named`]), reported
    /// when they were.
    refused: HashSet<PathBuf>,
}

impl<'a> Expander<'a> {
    pub fn new(
        reg: &'static Registry,
        delims: Delimiters,
        files: Files,
        params: BTreeMap<String, String>,
        diags: &'a mut Vec<Diag>,
    ) -> Self {
        let base = files.base.clone().unwrap_or_default();
        Expander {
            reg,
            delims,
            files,
            param_sources: true,
            source: Source::Disk,
            encoding: None,
            diags,
            headers: HashMap::new(),
            macros: HashMap::new(),
            chit_params: HashMap::new(),
            unsupplied: HashSet::new(),
            caller_params: params,
            loaded: HashMap::new(),
            scopes: Vec::new(),
            include_stack: Vec::new(),
            included: HashSet::new(),
            dir_stack: vec![base],
            unknown_names: HashSet::new(),
            overrides_warned: HashSet::new(),
            expansions: 0,
            nesting: 0,
            stopped: false,
            refused: HashSet::new(),
        }
    }

    /// Read, load, define and expand a chit.
    pub fn run(mut self, src: &str, file: Option<&str>) -> Vec<Item> {
        // 1. The prelude, read with the default delimiters.
        let prelude_toks = read(
            PRELUDE,
            &Delimiters::default(),
            Some(PRELUDE_FILE),
            self.diags,
        );
        self.scan_headers(&prelude_toks, "", None);
        // 2. The chit, and every file it includes or imports.
        let toks = read(src, &self.delims.clone(), file, self.diags);
        let base = self.dir_stack[0].clone();
        let params = self.early_params(&toks);
        self.preload(&toks, &base, &params);
        self.scan_headers(&toks, "", None);
        // 3. Trees.
        let prelude = self.tree(prelude_toks);
        self.collect_defs(&prelude, "", None);
        let built = self.build_loaded();
        // Imported and included definitions, then the chit's own (which win).
        self.collect_loaded_defs(&built);
        let main = self.tree(toks);
        self.collect_defs(&main, "", None);
        self.declare_params(&main);
        let bindings = Bindings::new();
        let items = self.expand(&main, &bindings);
        // A job a guard refuses isn't laid out: what's expanded may be vast.
        if self.stopped {
            return Vec::new();
        }
        items
    }

    /// Count one macro call or include, at `at`: false once the job has
    /// gone over [`limits::MAX_EXPANSIONS`], which is reported the first time.
    fn spend(&mut self, at: &Span) -> bool {
        if self.stopped {
            return false;
        }
        self.expansions += 1;
        if self.expansions > limits::MAX_EXPANSIONS {
            self.stopped = true;
            self.diags.push(
                Diag::error(
                    diag::TOO_MANY_EXPANSIONS,
                    at.clone(),
                    format!(
                        "macros and includes are expanded over {} times: nothing is printed",
                        limits::MAX_EXPANSIONS
                    ),
                )
                .help("a macro that uses another several times, nested, grows fast: check the macros this one uses"),
            );
            return false;
        }
        true
    }

    /// Whether a macro call or include at `at` may go a level deeper:
    /// false, reported there, past [`limits::MAX_DEPTH`], so a macro that
    /// uses itself is pointed at where it does.
    fn deeper(&mut self, at: &Span) -> bool {
        if self.nesting < limits::MAX_DEPTH {
            return true;
        }
        self.stopped = true;
        self.diags.push(nested_too_deep(at.clone()));
        false
    }

    /// The expansion goes deeper than [`limits::MAX_DEPTH`] at `nodes`:
    /// reported, and nothing more is expanded.
    fn too_deep(&mut self, nodes: &[Node]) {
        self.stopped = true;
        let at = nodes
            .iter()
            .find_map(|n| match n {
                Node::Text(_, sp) | Node::Param(_, sp) => Some(sp.clone()),
                Node::Tag(t) | Node::Close(t) | Node::Elem(t, _) => Some(t.span.clone()),
                Node::Newline { .. } => None,
            })
            .unwrap_or_default();
        self.diags.push(nested_too_deep(at));
    }

    fn tree(&mut self, toks: Vec<Tok>) -> Vec<Node> {
        let reg = self.reg;
        let headers = self.headers.clone();
        let is_block = move |t: &Tag| -> bool {
            if t.name == "def" {
                return true;
            }
            if let Some(h) = headers.get(&t.name) {
                return match &h.body_param {
                    Some(b) => t.get(b).is_none(),
                    None => false,
                };
            }
            reg.opens_block(t)
        };
        build(toks, &is_block, self.diags)
    }

    // ---- loading -------------------------------------------------------

    /// The first of `spec`'s `|` alternatives that's found (see [`Files::find`]).
    fn resolve(&self, spec: &str, dir: &Path) -> Option<PathBuf> {
        spec.split('|')
            .find_map(|p| self.files.find(&self.source, p.trim(), dir))
    }

    /// Whether a `$param` may name a file to include or import. When it
    /// may not, `{include $p}` is an error and nothing is read.
    pub fn param_sources(mut self, on: bool) -> Self {
        self.param_sources = on;
        self
    }

    /// Read included and imported files from `source`.
    pub fn source(mut self, source: Source) -> Self {
        self.source = source;
        self
    }

    /// Read included and imported files in `encoding` (`None`: found from
    /// their bytes, see [`crate::source::decode`]).
    pub fn encoding(mut self, encoding: Option<Encoding>) -> Self {
        self.encoding = encoding;
        self
    }

    /// The `{params}` values known before the chit is read: the caller's,
    /// then each top-level `{params}` default (as [`Self::declare_params`]
    /// gives them), so `{include $p}` and `{import $p}` are read with the
    /// rest. Only the file is found here; the value is checked again where
    /// it's used.
    fn early_params(&self, toks: &[Tok]) -> HashMap<String, String> {
        let mut out: HashMap<String, String> = self
            .caller_params
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (tag, in_def) in tags_by_def(toks) {
            if in_def || tag.name != "params" || tag.closing {
                continue;
            }
            for a in &tag.args {
                if let Some(k) = &a.key {
                    out.entry(k.trim_start_matches('&').to_owned())
                        .or_insert_with(|| a.value.as_str().to_owned());
                }
            }
        }
        out
    }

    /// Read every file `toks` includes or imports, and theirs. A `$param`
    /// outside a `{def}` is found from `params` (see [`Self::early_params`]);
    /// a macro's parameter isn't known yet, and its file is read when
    /// expanded.
    fn preload(&mut self, toks: &[Tok], dir: &Path, params: &HashMap<String, String>) {
        for (tag, in_def) in tags_by_def(toks) {
            if tag.closing || !(tag.name == "include" || tag.name == "import") {
                continue;
            }
            let spec = match tag.positional().next() {
                Some(Value::Str(spec)) => spec.clone(),
                Some(Value::Param(name)) if !in_def && self.param_sources => {
                    match params.get(name) {
                        Some(v) => v.clone(),
                        None => continue,
                    }
                }
                _ => continue,
            };
            if !self.files.allowed {
                continue; // reported when expanded
            }
            let Some(path) = self.resolve(&spec, dir) else {
                continue;
            };
            let (prefix, only) = if tag.name == "import" {
                import_scope(tag)
            } else {
                (String::new(), None)
            };
            self.load(tag, &path, &prefix, only.as_ref(), params);
        }
    }

    /// Read the file at `path` that `tag` names, and every file it
    /// includes or imports, naming its definitions with `prefix` and `only`.
    fn load(
        &mut self,
        tag: &Tag,
        path: &Path,
        prefix: &str,
        only: Option<&Vec<String>>,
        params: &HashMap<String, String>,
    ) {
        let key = self.key(path);
        let scope = (key.clone(), prefix.to_owned(), only.cloned());
        if !self.scopes.contains(&scope) {
            self.scopes.push(scope);
        }
        if self.refused.contains(&key) {
            return;
        }
        if self.loaded.contains_key(&key) {
            if tag.name == "import" {
                if let Some(t) = self.loaded.get(&key).and_then(|l| l.toks.clone()) {
                    self.scan_headers(&t, prefix, only);
                }
            }
            return;
        }
        let bytes = match self.source.read_named(path) {
            Ok(b) => b,
            Err(e) => {
                if let Some(r) = Refused::of(&e) {
                    self.diags
                        .push(r.diag(file_value_at(tag), &path.display().to_string()));
                    self.refused.insert(key);
                }
                return;
            }
        };
        let text = decode(&bytes, self.encoding, Some(&path.display().to_string()));
        self.diags.extend(text.notes);
        let src = text.text;
        let delims = match tag.get("syntax").map(Value::as_str) {
            Some("default") => Delimiters::default(),
            _ => self.delims.clone(),
        };
        let name = path.display().to_string();
        let ftoks = read(&src, &delims, Some(&name), self.diags);
        self.scan_headers(&ftoks, prefix, only);
        self.loaded.insert(
            key,
            Loaded {
                toks: Some(ftoks.clone()),
                nodes: Vec::new(),
            },
        );
        let sub = path.parent().map(Path::to_path_buf).unwrap_or_default();
        self.preload(&ftoks, &sub, params);
    }

    /// What a file is known by in `loaded` and `scopes`: its canonical
    /// path, so two spellings of one file are one file.
    fn key(&self, path: &Path) -> PathBuf {
        self.source
            .canonicalize(path)
            .unwrap_or_else(|_| path.to_path_buf())
    }

    /// Build the tree of every file read but not yet built, and return
    /// their keys.
    fn build_loaded(&mut self) -> Vec<PathBuf> {
        let paths: Vec<PathBuf> = self
            .loaded
            .iter()
            .filter(|(_, l)| l.toks.is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for p in &paths {
            if let Some(t) = self.loaded.get_mut(p).and_then(|l| l.toks.take()) {
                let nodes = self.tree(t);
                self.loaded.get_mut(p).unwrap().nodes = nodes;
            }
        }
        paths
    }

    /// Collect the definitions of the files `keys`, under each name
    /// (prefix and `only`) they were included or imported with. Later ones
    /// replace earlier ones of the same name.
    fn collect_loaded_defs(&mut self, keys: &[PathBuf]) {
        let scopes: Vec<_> = self
            .scopes
            .iter()
            .filter(|(key, _, _)| keys.contains(key))
            .cloned()
            .collect();
        for (key, prefix, only) in scopes {
            let nodes = self.loaded[&key].nodes.clone();
            self.collect_defs(&nodes, &prefix, only.as_ref());
        }
    }

    /// Read a file `{include}` names when it's expanded, because its name
    /// wasn't known before (a macro's parameter): the file, what it reads,
    /// and their definitions, which join the rest without replacing any.
    fn load_late(&mut self, tag: &Tag, path: &Path) {
        let params = self.chit_params.clone();
        self.load(tag, path, "", None, &params);
        let built = self.build_loaded();
        let known = self.macros.clone();
        self.collect_loaded_defs(&built);
        self.macros.extend(known);
    }

    fn scan_headers(&mut self, toks: &[Tok], prefix: &str, only: Option<&Vec<String>>) {
        for t in toks {
            let Tok::Tag(tag) = t else { continue };
            if tag.name != "def" || tag.closing {
                continue;
            }
            let Some(name) = tag.positional().next().map(|v| v.as_str().to_owned()) else {
                continue;
            };
            if only.is_some_and(|o| !o.contains(&name)) {
                continue;
            }
            let body_param = if tag.self_closing {
                None
            } else {
                tag.args.iter().find_map(|a| match &a.key {
                    Some(k) if k.starts_with('&') => Some(k[1..].to_owned()),
                    None => a.value.as_str().strip_prefix('&').map(str::to_owned),
                    _ => None,
                })
            };
            self.headers
                .insert(format!("{prefix}{name}"), Header { body_param });
        }
    }

    fn collect_defs(&mut self, nodes: &[Node], prefix: &str, only: Option<&Vec<String>>) {
        for n in nodes {
            match n {
                Node::Tag(tag) | Node::Elem(tag, _) if tag.name == "def" => {
                    let kids = if let Node::Elem(_, k) = n {
                        k.clone()
                    } else {
                        Vec::new()
                    };
                    if let Some((name, m)) = self.parse_def(tag, kids) {
                        if only.is_some_and(|o| !o.contains(&name)) {
                            continue;
                        }
                        self.macros.insert(format!("{prefix}{name}"), Rc::new(m));
                    }
                }
                Node::Elem(_, kids) => self.collect_defs(kids, prefix, only),
                _ => {}
            }
        }
    }

    fn parse_def(&mut self, tag: &Tag, body: Vec<Node>) -> Option<(String, Macro)> {
        let mut args = tag.args.iter();
        let name = loop {
            match args.next() {
                Some(Arg {
                    key: None, value, ..
                }) => break value.as_str().to_owned(),
                Some(_) => continue,
                None => {
                    self.diags.push(Diag::error(
                        diag::MISSING_REQUIRED,
                        tag.span.clone(),
                        "`def` needs a name: `{def name …}`",
                    ));
                    return None;
                }
            }
        };
        let rest: Vec<Arg> = tag
            .args
            .iter()
            .skip_while(|a| !(a.key.is_none() && a.value.as_str() == name))
            .skip(1)
            .cloned()
            .collect();
        if tag.self_closing {
            return Some((
                name,
                Macro {
                    style: Some(rest),
                    params: vec![],
                    body_param: None,
                    body: vec![],
                    span: tag.span.clone(),
                },
            ));
        }
        let mut params = Vec::new();
        let mut body_param = None;
        for a in rest {
            let written = match &a.key {
                Some(k) => k.trim_start_matches('&').to_owned(),
                None => a.value.as_str().trim_start_matches('&').to_owned(),
            };
            if !param_name_ok(&written) {
                self.diags.push(bad_param_name(&written, &a, &tag.span));
                continue;
            }
            match (a.key, a.value) {
                (Some(k), v) => {
                    if let Some(b) = k.strip_prefix('&') {
                        body_param = Some((b.to_owned(), Some(v.as_str().to_owned())));
                    } else {
                        params.push((k, Some(v.as_str().to_owned())));
                    }
                }
                (None, v) => {
                    let w = v.as_str();
                    if let Some(b) = w.strip_prefix('&') {
                        body_param = Some((b.to_owned(), None));
                    } else {
                        params.push((w.to_owned(), None));
                    }
                }
            }
        }
        Some((
            name,
            Macro {
                style: None,
                params,
                body_param,
                body,
                span: tag.span.clone(),
            },
        ))
    }

    fn declare_params(&mut self, nodes: &[Node]) {
        for n in nodes {
            let Node::Tag(tag) = n else { continue };
            if tag.name != "params" {
                continue;
            }
            for a in &tag.args {
                let (name, default) = match &a.key {
                    Some(k) => (
                        k.trim_start_matches('&').to_owned(),
                        Some(a.value.as_str().to_owned()),
                    ),
                    None => (a.value.as_str().trim_start_matches('&').to_owned(), None),
                };
                if !param_name_ok(&name) {
                    self.diags.push(bad_param_name(&name, a, &tag.span));
                    continue;
                }
                let v = self.caller_params.get(&name).cloned().or(default);
                match v {
                    Some(v) => {
                        self.chit_params.insert(name, v);
                    }
                    None => {
                        self.diags.push(
                            Diag::error(diag::MISSING_REQUIRED, tag.span.clone(), format!("parameter `{name}` has no default and wasn't supplied"))
                                .help(format!("supply it, e.g. `chit compile --param {name}=…`, or give it a default: `{name}=…`")),
                        );
                        // Declared: where it's used is no second problem.
                        self.unsupplied.insert(name);
                    }
                }
            }
        }
        for (k, v) in &self.caller_params {
            self.chit_params
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
    }

    // ---- expansion -----------------------------------------------------

    fn lookup(&self, name: &str, b: &Bindings) -> Option<Binding> {
        b.get(name).cloned().or_else(|| {
            self.chit_params
                .get(name)
                .map(|v| Binding::Text(v.clone(), true))
        })
    }

    /// If `$name` here is a `{params}` value (not a macro's argument)
    /// holding a direction override, warn at `at`, where it's used: once
    /// for each parameter. Its value came from outside the chit (`--param`,
    /// JSON, the API), so it has no place in the source but where it's
    /// used, which is where it would disguise text. A macro's argument is
    /// the writer's own text, as text may hold marks on purpose, or a
    /// `$param` passed on, reported where it's passed.
    fn check_value(&mut self, name: &str, b: &Bindings, at: &Span) {
        if b.contains_key(name) || self.overrides_warned.contains(name) {
            return;
        }
        let Some(v) = self.chit_params.get(name) else {
            return;
        };
        let Some(c) = v.chars().find(|&c| is_override(c)) else {
            return;
        };
        self.overrides_warned.insert(name.to_owned());
        self.diags.push(
            Diag::warning(
                diag::DIRECTION_OVERRIDE,
                at.clone(),
                format!(
                    "`${name}` holds a direction override ({} U+{:04X}), which can make its own text read as something else",
                    override_name(c),
                    c as u32
                ),
            )
            .help("it's isolated, so it can't move the text beside it; take it out of the value unless it's meant"),
        );
    }

    fn param_text(&mut self, name: &str, b: &Bindings, span: &Span) -> String {
        match self.lookup(name, b) {
            Some(Binding::Text(t, _)) => t,
            Some(Binding::Items(items, _)) => items_text(self.reg, &items),
            None if self.unsupplied.contains(name) => String::new(),
            None => {
                self.diags.push(
                    Diag::error(diag::UNKNOWN_PARAM, span.clone(), format!("unknown parameter `${name}`"))
                        .help("declare it with `{params …}` or as a macro parameter, or supply it with `--param`"),
                );
                String::new()
            }
        }
    }

    /// Fill in `$params` in a tag's arguments. A content macro's
    /// parameters keep their line breaks, for its `{$name}` in text; any
    /// other option has no line to break, so a break is a space there.
    fn resolve_tag(&mut self, tag: &Tag, b: &Bindings) -> Tag {
        let mut t = tag.clone();
        let keep_lines = self
            .macros
            .get(&tag.name)
            .is_some_and(|m| m.style.is_none());
        for a in &mut t.args {
            if let Value::Param(p) = &a.value {
                let p = p.clone();
                let given = self.is_given(&p, b);
                self.check_value(&p, b, &a.value_span(&tag.span));
                let mut v = self.param_text(&p, b, &tag.span);
                if !keep_lines {
                    v = self.one_line(v, &p, &a.value_span(&tag.span));
                }
                a.value = if given {
                    Value::Given(v)
                } else {
                    Value::Str(v)
                };
            }
        }
        if let Some(Value::Param(p)) = &t.assign {
            let p = p.clone();
            self.check_value(&p, b, &tag.span);
            let v = self.param_text(&p, b, &tag.span);
            t.assign = Some(Value::Str(self.one_line(v, &p, &tag.span)));
        }
        t
    }

    /// Did `$name`'s value come from outside the chit (see [`Value::Given`])?
    fn is_given(&self, name: &str, b: &Bindings) -> bool {
        self.lookup(name, b).is_some_and(|v| v.given())
    }

    /// Does any `$name` in `nodes` come from outside the chit?
    fn uses_given(&self, nodes: &[Node], b: &Bindings) -> bool {
        nodes.iter().any(|n| match n {
            Node::Param(p, _) => self.is_given(p, b),
            Node::Tag(t) => self.tag_uses_given(t, b),
            Node::Elem(t, kids) => self.tag_uses_given(t, b) || self.uses_given(kids, b),
            _ => false,
        })
    }

    fn tag_uses_given(&self, t: &Tag, b: &Bindings) -> bool {
        t.args
            .iter()
            .map(|a| &a.value)
            .chain(&t.assign)
            .any(|v| matches!(v, Value::Param(p) if self.is_given(p, b)) || v.is_given())
    }

    /// An option's value from `$name`, with any line breaks made spaces,
    /// and a warning that they were.
    fn one_line(&mut self, v: String, name: &str, at: &Span) -> String {
        if !v.contains(['\n', '\r']) {
            return v;
        }
        self.diags.push(
            Diag::warning(diag::CONTROL_CHAR, at.clone(), format!("`${name}` has a line break, which an option's value can't hold: it's a space here"))
                .help(format!("use `{{${name}}}` in text to keep its lines, or give a value without one")),
        );
        crate::source::lone_cr_to_lf(&v)
            .replace("\r\n", "\n")
            .split('\n')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn is_style(&self, name: &str) -> bool {
        self.macros.get(name).is_some_and(|m| m.style.is_some())
    }

    /// The modes a style macro, mode name or `key=value` stands for.
    fn style_sets(
        &mut self,
        name: &str,
        value: Option<String>,
        span: &Span,
        depth: usize,
    ) -> Vec<(String, Option<String>)> {
        if mode_def(name).is_some() {
            return vec![(name.to_owned(), value)];
        }
        if depth > 32 {
            self.diags.push(Diag::error(
                diag::MACRO_DEPTH,
                span.clone(),
                format!("style `{name}` refers to itself"),
            ));
            return vec![];
        }
        let Some(m) = self.macros.get(name).cloned().filter(|m| m.style.is_some()) else {
            self.unknown(name, span);
            return vec![];
        };
        let mut out = Vec::new();
        for a in m.style.as_ref().unwrap() {
            match &a.key {
                Some(k) => out.extend(self.style_sets(
                    k,
                    Some(a.value.as_str().to_owned()),
                    span,
                    depth + 1,
                )),
                None => out.extend(self.style_sets(a.value.as_str(), None, span, depth + 1)),
            }
        }
        out
    }

    fn unknown(&mut self, name: &str, span: &Span) {
        self.unknown_names.insert(name.to_owned());
        let mut cands: Vec<String> = self.reg.names().map(str::to_owned).collect();
        cands.extend(MODES.iter().map(|m| m.name.to_owned()));
        cands.extend(self.macros.keys().cloned());
        let mut d = Diag::error(
            diag::UNKNOWN_TAG,
            span.clone(),
            format!("unknown tag `{name}`"),
        );
        if let Some(s) = did_you_mean(name, cands.iter().map(String::as_str)) {
            d = d.help(format!("did you mean `{s}`?"));
        }
        self.diags.push(d);
    }

    fn expand(&mut self, nodes: &[Node], b: &Bindings) -> Vec<Item> {
        if self.stopped {
            return Vec::new();
        }
        if self.nesting >= limits::MAX_DEPTH {
            self.too_deep(nodes);
            return Vec::new();
        }
        self.nesting += 1;
        let out = self.expand_nodes(nodes, b);
        self.nesting -= 1;
        out
    }

    fn expand_nodes(&mut self, nodes: &[Node], b: &Bindings) -> Vec<Item> {
        let mut out = Vec::new();
        for n in nodes {
            match n {
                Node::Text(s, sp) => out.push(Item::Text(s.clone(), sp.clone())),
                Node::Newline { blank, tags_only } => out.push(Item::Newline {
                    blank: *blank,
                    tags_only: *tags_only,
                }),
                Node::Param(p, sp) => match self.lookup(p, b) {
                    Some(Binding::Text(t, _)) => {
                        self.check_value(p, b, sp);
                        out.extend(isolate(t, sp));
                    }
                    Some(Binding::Items(items, _)) => out.extend(items),
                    None => {
                        let _ = self.param_text(p, b, sp);
                    }
                },
                Node::Close(tag) => {
                    if mode_def(&tag.name).is_some() || self.is_style(&tag.name) {
                        out.push(Item::ModeOff {
                            name: tag.name.clone(),
                            span: tag.span.clone(),
                        });
                    } else if self
                        .macros
                        .get(&tag.name)
                        .is_some_and(|m| m.style.is_none() && m.body_param.is_none())
                    {
                        // The call before it was taken whole, and what's between printed as text.
                        self.diags.push(
                            Diag::error(
                                diag::BODY_NOT_ALLOWED,
                                tag.span.clone(),
                                format!(
                                    "`{}` takes no body, so `{{/{}}}` closes nothing",
                                    tag.name, tag.name
                                ),
                            )
                            .help(
                                "give the macro a body parameter, e.g. `&body`, and use `{$body}`",
                            ),
                        );
                    } else if self.reg.get(&tag.name).is_some()
                        || self.macros.contains_key(&tag.name)
                    {
                        self.diags.push(Diag::error(
                            diag::MISMATCHED_CLOSE,
                            tag.span.clone(),
                            format!(
                                "`{{/{}}}` closes nothing: no `{{{}}}` is open",
                                tag.name, tag.name
                            ),
                        ));
                    } else if !self.unknown_names.contains(&tag.name) {
                        // Nothing by this name opened, so nothing reported it yet.
                        self.unknown(&tag.name, &tag.span);
                    }
                }
                Node::Tag(tag) => {
                    let t = self.resolve_tag(tag, b);
                    out.extend(self.element(&t, None, b));
                }
                Node::Elem(tag, kids) => {
                    let t = self.resolve_tag(tag, b);
                    out.extend(self.element(&t, Some(kids), b));
                }
            }
        }
        out
    }

    /// Expand one tag, with its content if it's a block: a definition, a
    /// mode, a macro, or a feature's tag.
    fn element(&mut self, tag: &Tag, kids: Option<&Vec<Node>>, b: &Bindings) -> Vec<Item> {
        let name = tag.name.as_str();
        match name {
            "def" | "params" => return vec![],
            "import" => {
                self.import(tag);
                return vec![];
            }
            "reset" => return vec![Item::Reset],
            "include" => return self.include(tag, b),
            _ => {}
        }
        if let Some(v) = &tag.assign {
            return self.mode_assign(tag, v.as_str());
        }
        if mode_def(name).is_some() || self.is_style(name) {
            return self.modes(tag, kids, b);
        }
        if self.macros.contains_key(name) {
            return self.macro_call(tag, kids, b);
        }
        if let Some(f) = self.reg.get(name) {
            return self.feature_call(f, tag, kids, b);
        }
        self.unknown(name, &tag.span);
        vec![]
    }

    /// The modes written after a tag's name (`{size=1.2x vpos=middle}`,
    /// `{bold center}`), added to `sets`, with where each was written in
    /// `at`: its value, so a problem with one points there.
    fn more_modes(
        &mut self,
        tag: &Tag,
        sets: &mut Vec<(String, Option<String>)>,
        at: &mut Vec<Span>,
    ) {
        for a in &tag.args {
            let here = a.value_span(&tag.span);
            let more = match &a.key {
                Some(k) => self.style_sets(k, Some(a.value.as_str().to_owned()), &here, 0),
                None => self.style_sets(a.value.as_str(), None, &here, 0),
            };
            at.extend(std::iter::repeat_n(here, more.len()));
            sets.extend(more);
        }
    }

    /// `{align=center}`: a mode set to the value `v`, with any further
    /// modes on the tag.
    fn mode_assign(&mut self, tag: &Tag, v: &str) -> Vec<Item> {
        let (name, span) = (tag.name.as_str(), &tag.span);
        if mode_def(name).is_none() {
            self.diags.push(Diag::error(
                diag::UNKNOWN_TAG,
                span.clone(),
                format!("`{{{name}=…}}` only works for modes"),
            ));
            return vec![];
        }
        let mut sets = vec![(name.to_owned(), Some(v.to_owned()))];
        let mut at = vec![span.clone()];
        self.more_modes(tag, &mut sets, &mut at);
        vec![Item::Modes {
            name: name.to_owned(),
            sets,
            span: span.clone(),
            at,
        }]
    }

    /// A mode or a style macro, with any extra modes on the same tag.
    fn modes(&mut self, tag: &Tag, kids: Option<&Vec<Node>>, b: &Bindings) -> Vec<Item> {
        let (name, span) = (tag.name.as_str(), &tag.span);
        let mut sets = self.style_sets(name, None, span, 0);
        let mut at = vec![span.clone(); sets.len()];
        self.more_modes(tag, &mut sets, &mut at);
        let mut v = vec![Item::Modes {
            name: name.to_owned(),
            sets,
            span: span.clone(),
            at,
        }];
        if let Some(k) = kids {
            // A style used as a block (`{heading}…{/heading}` is normally
            // flat, but a self-classified block keeps working).
            v.extend(self.expand(k, b));
            v.push(Item::ModeOff {
                name: name.to_owned(),
                span: span.clone(),
            });
        }
        v
    }

    /// A feature's tag as a call of it: its options checked, its content
    /// expanded, and the options other features provide (`behind=`,
    /// `icon=`) turned into those features' calls.
    fn feature_call(
        &mut self,
        f: &'static dyn Feature,
        tag: &Tag,
        kids: Option<&Vec<Node>>,
        b: &Bindings,
    ) -> Vec<Item> {
        let span = &tag.span;
        let is_style = |w: &str| self.macros.get(w).is_some_and(|m| m.style.is_some());
        let mut args = self.reg.validate(f, tag, &is_style, self.diags);
        // Style macros written on a block (`{box small}`) become their modes.
        let words = std::mem::take(&mut args.modes);
        for (m, v) in words {
            args.modes.extend(self.style_sets(&m, v, span, 0));
        }
        let mut children = kids.map(|k| self.expand(k, b)).unwrap_or_default();
        let body_text = kids.map(|_| items_raw_text(self.reg, &children));
        // An option naming a definition (`{icon tick}`, `{rule icon=…}`):
        // its body becomes the children.
        if let Some((prefix, v, at)) = f.options().iter().find_map(|o| {
            Some((
                o.def?,
                args.get(o.name)?.to_owned(),
                args.span(o.name, span),
            ))
        }) {
            children = self.def_body(&at, prefix, &v, b);
        }
        let mut before = Vec::new();
        for (provider, option, value) in std::mem::take(&mut args.provided) {
            let Some(pf) = self.reg.get(provider) else {
                continue;
            };
            let Some(p) = pf.provides().iter().find(|p| p.opt.name == option) else {
                continue;
            };
            let written = tag.args.iter().find(|a| a.key.as_deref() == Some(option));
            // A value from outside the chit stays marked as such.
            let given = tag
                .args
                .iter()
                .any(|a| a.key.as_deref() == Some(option) && a.value.is_given());
            // Problems in the value point at it.
            let vspan = written.map_or_else(|| span.clone(), |a| a.value_span(span));
            match p.how {
                How::Child => {
                    children.extend(self.provided_children(pf.name(), &value, given, &vspan, b));
                }
                How::Before => {
                    let items = self.provided_before(pf.name(), value, given, vspan, span, b);
                    // A body that's data (`{qr}…{/qr}`) isn't laid out,
                    // so there it goes before, as on the item form.
                    if kids.is_some() && !matches!(f.kind(), crate::features::Kind::BodyOptional(_))
                    {
                        // At the start of the first line of the content.
                        let at = children
                            .iter()
                            .position(|i| !matches!(i, Item::Newline { .. }))
                            .unwrap_or(children.len());
                        children.splice(at..at, items);
                    } else {
                        before.extend(items);
                    }
                }
            }
        }
        before.push(Item::Call(Box::new(Call {
            name: f.name(),
            args,
            children,
            body_text,
            span: span.clone(),
        })));
        before
    }

    /// An option another feature provides as children ([`How::Child`]):
    /// each `|`-separated entry of `value` is a macro call, and becomes a
    /// call of the feature `provider` holding it. `given`: the value came
    /// from outside the chit. `vspan` is where it was written.
    fn provided_children(
        &mut self,
        provider: &'static str,
        value: &str,
        given: bool,
        vspan: &Span,
        b: &Bindings,
    ) -> Vec<Item> {
        let mut calls = Vec::new();
        for entry in value.split('|').map(str::trim).filter(|e| !e.is_empty()) {
            let src = format!("{}{}/{}", self.delims.open, entry, self.delims.close);
            let mut toks = read(&src, &self.delims.clone(), None, self.diags);
            for t in &mut toks {
                match t {
                    Tok::Text(_, sp) | Tok::Param(_, sp) => *sp = vspan.clone(),
                    Tok::Tag(t) => {
                        t.span = vspan.clone();
                        // Tags read from a `$param`'s value are its value too.
                        if given {
                            for a in &mut t.args {
                                if let Value::Str(v) = &a.value {
                                    a.value = Value::Given(v.clone());
                                }
                            }
                        }
                    }
                    Tok::Newline { .. } => {}
                }
            }
            let nodes = self.tree(toks);
            let items = self.expand(&nodes, b);
            calls.push(Item::Call(Box::new(Call {
                name: provider,
                args: Default::default(),
                children: items,
                body_text: None,
                span: vspan.clone(),
            })));
        }
        calls
    }

    /// An option another feature provides before the content
    /// ([`How::Before`]): a call of the feature `provider` with `value` as
    /// its first bare value, then a space. `given`: the value came from
    /// outside the chit. `vspan` is where it was written, and `span` the
    /// tag it's on.
    fn provided_before(
        &mut self,
        provider: &'static str,
        value: String,
        given: bool,
        vspan: Span,
        span: &Span,
        b: &Bindings,
    ) -> Vec<Item> {
        let t = Tag {
            name: provider.to_owned(),
            args: vec![Arg {
                key: None,
                value: if given {
                    Value::Given(value)
                } else {
                    Value::Str(value)
                },
                col: 0,
            }],
            closing: false,
            self_closing: false,
            assign: None,
            span: vspan,
        };
        let mut items = self.element(&t, None, b);
        if !items.is_empty() {
            items.push(Item::Text(" ".into(), span.clone()));
        }
        items
    }

    /// The expanded body of the definition `<prefix>.<name>`.
    /// `at` is where the name was written, for an unknown one.
    fn def_body(&mut self, at: &Span, prefix: &str, name: &str, b: &Bindings) -> Vec<Item> {
        let key = format!("{prefix}.{name}");
        match self.macros.get(&key).cloned() {
            Some(m) => {
                let body = m.body.clone();
                self.expand(&body, b)
            }
            None => {
                let dot = format!("{prefix}.");
                let known: Vec<String> = self
                    .macros
                    .keys()
                    .filter_map(|k| k.strip_prefix(&dot).map(str::to_owned))
                    .collect();
                let mut d = Diag::error(
                    diag::UNKNOWN_TAG,
                    at.clone(),
                    format!("unknown {prefix} `{name}`"),
                );
                d = match did_you_mean(name, known.iter().map(String::as_str)) {
                    Some(s) => d.help(format!("did you mean `{s}`?")),
                    None => d.help(format!("define it with `{{def {prefix}.{name}}}…{{/def}}`")),
                };
                self.diags.push(d);
                vec![]
            }
        }
    }

    fn macro_call(&mut self, tag: &Tag, kids: Option<&Vec<Node>>, b: &Bindings) -> Vec<Item> {
        let m = self.macros.get(&tag.name).cloned().unwrap();
        let span = &tag.span;
        if !self.spend(span) || !self.deeper(span) {
            return vec![];
        }
        let mut nb = Bindings::new();
        // Each value, and whether it came from outside the chit.
        let given = |v: &Value| (v.as_str().to_owned(), v.is_given());
        let mut positional = tag
            .args
            .iter()
            .filter(|a| a.key.is_none())
            .map(|a| given(&a.value));
        for (p, default) in &m.params {
            let v = tag
                .get(p)
                .map(given)
                .or_else(|| positional.next())
                .or_else(|| default.clone().map(|d| (d, false)));
            match v {
                Some((v, g)) => {
                    nb.insert(p.clone(), Binding::Text(v, g));
                }
                None => {
                    self.diags.push(
                        Diag::error(
                            diag::MISSING_REQUIRED,
                            span.clone(),
                            format!("`{}` needs `{p}`", tag.name),
                        )
                        .note(m.span.clone(), "defined here"),
                    );
                    // Reported once: the value is empty from here on.
                    nb.insert(p.clone(), Binding::Text(String::new(), false));
                }
            }
        }
        for a in &tag.args {
            if let Some(k) = &a.key {
                let known = m.params.iter().any(|(p, _)| p == k)
                    || m.body_param.as_ref().is_some_and(|(bp, _)| bp == k);
                if !known {
                    let at = if a.col > 0 {
                        Span {
                            col: span.col + a.col,
                            ..span.clone()
                        }
                    } else {
                        span.clone()
                    };
                    self.diags.push(Diag::warning(
                        diag::UNKNOWN_OPTION,
                        at,
                        format!("`{}` has no parameter `{k}`", tag.name),
                    ));
                }
            }
        }
        match (&m.body_param, kids) {
            (Some((bp, _)), Some(k)) => {
                let items = self.expand(k, b);
                let g = self.uses_given(k, b);
                nb.insert(bp.clone(), Binding::Items(items, g));
            }
            (Some((bp, default)), None) => {
                let v = tag
                    .get(bp)
                    .map(given)
                    .or_else(|| default.clone().map(|d| (d, false)));
                match v {
                    Some((v, g)) => {
                        nb.insert(bp.clone(), Binding::Text(v, g));
                    }
                    None => {
                        self.diags.push(Diag::error(
                            diag::MISSING_REQUIRED,
                            span.clone(),
                            format!("`{}` needs a body: `{{{0}}}…{{/{0}}}`", tag.name),
                        ));
                        // Reported once: the body is empty from here on.
                        nb.insert(bp.clone(), Binding::Text(String::new(), false));
                    }
                }
            }
            (None, Some(k)) if !k.is_empty() => {
                self.diags.push(
                    Diag::error(
                        diag::BODY_NOT_ALLOWED,
                        span.clone(),
                        format!("`{}` takes no body", tag.name),
                    )
                    .help("give the macro a body parameter, e.g. `&body`, and use `{$body}`"),
                );
            }
            _ => {}
        }
        // A macro that uses itself is stopped by the nesting guard.
        let body = m.body.clone();
        let mut items = self.expand(&body, &nb);
        if m.span.file.as_deref() == Some(PRELUDE_FILE) {
            // A built-in macro's insides aren't the writer's: problems point at the call.
            at_call(&mut items, span);
        }
        vec![Item::Seal(items)]
    }

    /// The file an `{include}` or `{import}` names, found, or `None` with
    /// the problem reported: none named, a `$param` the caller refuses,
    /// files turned off, or not found where the caller allows.
    fn named_file(&mut self, tag: &Tag) -> Option<PathBuf> {
        let span = &tag.span;
        let Some(arg) = tag.args.iter().find(|a| a.key.is_none()) else {
            self.diags.push(Diag::error(
                diag::MISSING_REQUIRED,
                span.clone(),
                format!("`{0}` needs a file: `{{{0} header.chit}}`", tag.name),
            ));
            return None;
        };
        let spec = arg.value.as_str().to_owned();
        if arg.value.is_given() && !self.param_sources {
            self.diags.push(param_refused(
                arg.value_span(span),
                "choose the file to read",
            ));
            return None;
        }
        if !self.files.allowed {
            self.diags.push(files_disabled(span.clone()));
            return None;
        }
        let at = file_value_at(tag);
        let dir = self.dir_stack.last().cloned().unwrap_or_default();
        let found = self.resolve(&spec, &dir);
        if found.is_none() && tag.get("missing").map(Value::as_str) != Some("ignore") {
            self.diags.push(if spec.trim().is_empty() {
                Diag::error(
                    diag::INCLUDE_MISSING,
                    at,
                    format!("`{}` names no file: the value is empty", tag.name),
                )
                .help("give the parameter a file, or add `missing=ignore` if it's optional")
            } else if self.files.confined() {
                file_outside(at, &spec)
            } else {
                Diag::error(diag::INCLUDE_MISSING, at, format!("can't find `{spec}`"))
                    .help("add `missing=ignore` if it's optional")
            });
        }
        found
    }

    /// `{import}`: its definitions were read before expanding; here only
    /// its problems are reported.
    fn import(&mut self, tag: &Tag) {
        let Some(path) = self.named_file(tag) else {
            return;
        };
        let key = self.key(&path);
        let (prefix, only) = import_scope(tag);
        if !self.scopes.contains(&(key.clone(), prefix, only)) {
            // Found now, but not before the chit was read: a macro's parameter.
            self.diags.push(
                Diag::error(
                    diag::INCLUDE_MISSING,
                    file_value_at(tag),
                    "an `import`'s file must be known before the chit is read: a `{params}` value is, a macro's parameter isn't",
                )
                .help("use `{include}` here, or name the file in the chit or a `{params}` value"),
            );
        } else if !self.loaded.contains_key(&key) && !self.refused.contains(&key) {
            self.diags.push(cant_read(tag, &path));
        }
    }

    fn include(&mut self, tag: &Tag, b: &Bindings) -> Vec<Item> {
        let span = &tag.span;
        if !self.spend(span) || !self.deeper(span) {
            return vec![];
        }
        let Some(path) = self.named_file(tag) else {
            return vec![];
        };
        let spec = tag
            .positional()
            .next()
            .map(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let key = self.key(&path);
        if !self.loaded.contains_key(&key) {
            self.load_late(tag, &path);
        }
        if !self.loaded.contains_key(&key) {
            if !self.refused.contains(&key) {
                self.diags.push(cant_read(tag, &path));
            }
            return vec![];
        }
        if self.include_stack.contains(&key) {
            self.diags.push(Diag::error(
                diag::INCLUDE_LOOP,
                span.clone(),
                format!("`{spec}` includes itself"),
            ));
            return vec![];
        }
        if !self.included.insert(key.clone()) {
            self.diags.push(Diag::warning(
                diag::INCLUDE_TWICE,
                span.clone(),
                format!("`{spec}` is included more than once"),
            ));
        }
        let nodes = self
            .loaded
            .get(&key)
            .map(|l| l.nodes.clone())
            .unwrap_or_default();
        self.include_stack.push(key);
        self.dir_stack
            .push(path.parent().map(Path::to_path_buf).unwrap_or_default());
        let no_context = tag.get("context").map(Value::as_str) == Some("none");
        let items = if no_context {
            let saved = std::mem::take(&mut self.chit_params);
            let mut v = vec![Item::Reset];
            v.extend(self.expand(&nodes, &Bindings::new()));
            self.chit_params = saved;
            v
        } else {
            self.expand(&nodes, b)
        };
        self.dir_stack.pop();
        self.include_stack.pop();
        vec![Item::Seal(items)]
    }
}

/// Each tag in `toks`, and whether it's inside a `{def}`'s body, where a
/// `$name` is the macro's parameter rather than a `{params}` value.
fn tags_by_def(toks: &[Tok]) -> impl Iterator<Item = (&Tag, bool)> {
    let mut depth = 0usize;
    toks.iter().filter_map(move |t| {
        let Tok::Tag(tag) = t else { return None };
        if tag.name == "def" {
            depth = if tag.closing {
                depth.saturating_sub(1)
            } else {
                depth + 1
            };
            return None;
        }
        Some((tag, depth > 0))
    })
}

/// Where the file an `{include}` or `{import}` names is written: problems
/// with the file point there.
fn file_value_at(tag: &Tag) -> Span {
    tag.args
        .iter()
        .find(|a| a.key.is_none())
        .map_or(tag.span.clone(), |a| a.value_span(&tag.span))
}

/// Blocks, macros or includes nested deeper than [`limits::MAX_DEPTH`], at `at`.
pub fn nested_too_deep(at: Span) -> Diag {
    Diag::error(
        diag::NESTED_TOO_DEEP,
        at,
        format!(
            "blocks, macros and includes are nested over {} deep here: nothing is printed",
            limits::MAX_DEPTH
        ),
    )
    .help("is a block never closed, or does a macro use itself?")
}

/// A file found but not read.
fn cant_read(tag: &Tag, path: &Path) -> Diag {
    Diag::error(
        diag::INCLUDE_MISSING,
        file_value_at(tag),
        format!("can't read `{}`", path.display()),
    )
}

fn import_scope(tag: &Tag) -> (String, Option<Vec<String>>) {
    let prefix = tag
        .get("as")
        .map(|v| format!("{}.", v.as_str()))
        .unwrap_or_default();
    let only = tag
        .get("only")
        .map(|v| v.as_str().split('|').map(str::to_owned).collect());
    (prefix, only)
}

/// The plain text of a body, after parameters are filled in (for data
/// bodies like `{qr}…{/qr}` and `{draw text}{$label}{/draw}`).
fn items_raw_text(reg: &Registry, items: &[Item]) -> String {
    let mut s = String::new();
    for i in items {
        match i {
            Item::Text(t, _) => s.push_str(t),
            Item::Newline { .. } => s.push('\n'),
            Item::Seal(inner) => s.push_str(&items_raw_text(reg, inner)),
            Item::Call(c) => s.extend(reg.get(c.name).and_then(|f| f.text())),
            _ => {}
        }
    }
    s
}

fn items_text(reg: &Registry, items: &[Item]) -> String {
    let mut s = String::new();
    for i in items {
        match i {
            Item::Text(t, _) => s.push_str(t),
            Item::Newline { .. } => s.push(' '),
            Item::Seal(inner) => s.push_str(&items_text(reg, inner)),
            Item::Call(c) => s.extend(reg.get(c.name).and_then(|f| f.text())),
            _ => {}
        }
    }
    s.trim().to_owned()
}

/// A parameter's value used where the caller refuses one: to `what`
/// ("choose the file to read", "give the raw bytes").
pub fn param_refused(at: Span, what: &str) -> Diag {
    Diag::error(
        diag::PARAM_REFUSED,
        at,
        format!("a parameter's value can't {what}: the caller doesn't let values decide which file, URL or raw bytes chit uses"),
    )
    .help("write it in the chit, or allow it with `--param-sources` (`param_sources=True` in Python); a value printed as text is always fine")
}

/// A file read when the caller turned files off.
pub fn files_disabled(at: Span) -> Diag {
    Diag::error(
        diag::FILES_DISABLED,
        at,
        "reading files is turned off by the caller",
    )
    .help("allow a folder with `--files DIR` (`files=[\"DIR\"]` in Python)")
}

/// A file not found in the folders the caller allows. Whether it's
/// somewhere else isn't said.
pub fn file_outside(at: Span, spec: &str) -> Diag {
    Diag::error(
        diag::FILE_OUTSIDE,
        at,
        format!("can't find `{spec}` in the folders the caller allows"),
    )
    .help("put it in one of them, or allow its folder with `--files DIR`")
}

/// The name problems in the prelude are reported under.
const PRELUDE_FILE: &str = "<prelude>";

/// Move what came from the prelude to `at`, the call that used it.
fn at_call(items: &mut [Item], at: &Span) {
    let fix = |sp: &mut Span| {
        if sp.file.as_deref() == Some(PRELUDE_FILE) {
            *sp = at.clone();
        }
    };
    for i in items {
        match i {
            Item::Text(_, sp) | Item::ModeOff { span: sp, .. } => fix(sp),
            Item::Modes { span, at: ats, .. } => {
                fix(span);
                ats.iter_mut().for_each(fix);
            }
            Item::Seal(inner) => at_call(inner, at),
            Item::Call(c) => {
                fix(&mut c.span);
                c.args.at.values_mut().for_each(fix);
                at_call(&mut c.children, at);
            }
            Item::Isolate(_, sp) => fix(sp),
            Item::Newline { .. } | Item::Reset => {}
        }
    }
}

const FSI: char = '\u{2068}';
const PDI: char = '\u{2069}';

/// A value (a `{params}` value or a macro's argument) as it goes into text:
/// each of its lines between FSI and PDI, so its direction can't reach the
/// text beside it (a name whose RLO would turn the price next to it round).
/// Enough of each to balance the value's own isolates: a PDI in it with no
/// isolate before it would close the FSI, so it gets one more FSI, and an
/// isolate it leaves open gets one more PDI. A value with nothing in it
/// that has or steers a direction ([`steers_direction`]) is left as it is,
/// as it can't change the order of what's beside it, and prints exactly as
/// it did.
pub(crate) fn isolate(value: String, at: &Span) -> Vec<Item> {
    if !value.chars().any(steers_direction) {
        return vec![Item::Text(value, at.clone())];
    }
    let mut out = Vec::new();
    // Each kind of line break is one break, as in text.
    let value = crate::source::lone_cr_to_lf(&value).replace("\r\n", "\n");
    for piece in value.split_inclusive('\n') {
        let (line, end) = piece.split_at(piece.trim_end_matches('\n').len());
        if !line.is_empty() {
            let (mut unmatched, mut open) = (0, 0usize);
            for c in line.chars() {
                match c {
                    '\u{2066}'..='\u{2068}' => open += 1,
                    PDI if open > 0 => open -= 1,
                    PDI => unmatched += 1,
                    _ => {}
                }
            }
            let fsi: String = std::iter::repeat_n(FSI, unmatched + 1).collect();
            let pdi: String = std::iter::repeat_n(PDI, open + 1).collect();
            out.push(Item::Isolate(fsi, at.clone()));
            out.push(Item::Text(line.to_owned(), at.clone()));
            out.push(Item::Isolate(pdi, at.clone()));
        }
        if !end.is_empty() {
            out.push(Item::Text(end.to_owned(), at.clone()));
        }
    }
    out
}

/// Does `c` have a direction that can change the order of text beside it,
/// or steer the bidirectional algorithm: a right-to-left letter, an Arabic
/// digit, or a direction mark?
fn steers_direction(c: char) -> bool {
    use unicode_bidi::{bidi_class, BidiClass};
    crate::text::is_direction_mark(c)
        || matches!(bidi_class(c), BidiClass::R | BidiClass::AL | BidiClass::AN)
}

/// Is `c` an embedding or override (LRE, RLE, LRO, RLO), which turns the
/// text after it round, or reorders its words, whatever its letters?
fn is_override(c: char) -> bool {
    matches!(c, '\u{202A}' | '\u{202B}' | '\u{202D}' | '\u{202E}')
}

fn override_name(c: char) -> &'static str {
    match c {
        '\u{202A}' => "LRE",
        '\u{202B}' => "RLE",
        '\u{202D}' => "LRO",
        _ => "RLO",
    }
}

/// A parameter's name, as `{$name}` can use it.
pub(crate) fn param_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
}

/// A parameter declared with a name `{$name}` can't use, at the name.
fn bad_param_name(name: &str, a: &Arg, tag: &Span) -> Diag {
    let at = Span {
        col: tag.col + a.col,
        ..tag.clone()
    };
    Diag::error(
        diag::BAD_TAG,
        at,
        format!("`{name}` isn't a parameter name: `{{$…}}` couldn't use it"),
    )
    .help("use letters, digits, `_`, `-` and `.`: `first_name`")
}

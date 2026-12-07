//! The chit interpreter for JavaScript, built to WebAssembly.
//!
//! ```js
//! import init, { Chit } from "./pkg/chit_wasm.js";
//! await init();
//! const chit = new Chit({ printer: tomlText, files: { "fonts/x.ttf": bytes }, now: "2026-11-23T19:05:00+09:30" });
//! const out = chit.compile(src, { params: { name: "Jo" } });
//! out.bytes; out.problems; out.plan; out.png; out.refused; out.listing;
//! chit.params(src);          // [{ name, default }] from {params …}
//! chit.escape(text);          // text as chit that prints exactly that text
//! chit.clean(text, 40);       // text's first line, plain, at most 40 characters
//! chit.preview(escposBytes);
//! chit.version;
//! ```
//!
//! It's the same engine as the `chit` command: a chit compiled here gives
//! the bytes, problems, plan and preview `chit compile`, `chit check
//! --format json`, `chit explain` and `chit preview` give for the same
//! settings, files and time. The browser has no files, so the caller hands
//! them over (`files`), and `{image https://…}` is refused.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chit::{Config, Options, PrinterFrom, Source};
use js_sys::{Array, Object, Reflect, Uint8Array, JSON};
use wasm_bindgen::prelude::*;

// The shapes `new Chit`, `compile` and `params` take and give, for the
// TypeScript declarations: the code below reads and builds them as plain
// JavaScript objects.
#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** What `new Chit` takes; every field may be left out. */
export interface ChitConfig {
    printer?: string;
    files?: { [path: string]: Uint8Array };
    now?: string;
    tags?: string;
    escape?: string;
    encoding?: string;
    safe?: boolean;
    raw?: boolean;
    paramSources?: boolean;
    folders?: string[];
    strict?: boolean;
    strictest?: boolean;
    limits?: { [name: string]: string };
}

/** What `compile` takes besides the chit. */
export interface CompileOptions {
    params?: { [name: string]: string };
    name?: string;
}

/** A problem, as `chit check --format json --hints` gives it. */
export interface Problem {
    level: "error" | "warning" | "hint";
    code: string;
    name: string;
    message: string;
    help: string | null;
    file: string | null;
    line: number;
    column: number;
    offset: number | null;
    more: number;
}

/** A line, picture or code and how it prints, as `chit explain --format json` gives it. */
export interface Step {
    how: "native" | "raster";
    what: string;
    why: string;
    kind: string;
    reasons: { code: string; text: string }[];
    file: string | null;
    line: number;
    column: number;
}

/** What `compile` gives. */
export interface Output {
    bytes: Uint8Array;
    png: Uint8Array;
    problems: Problem[];
    plan: Step[];
    refused: boolean;
    asked: number[];
    listing: string;
}

/** A value a chit declares with `{params}`; `default` is null when it must be given. */
export interface Param {
    name: string;
    default: string | null;
}
"#;

/// A chit interpreter with its printer settings, files and time.
#[wasm_bindgen]
pub struct Chit {
    opts: Options,
}

#[wasm_bindgen]
impl Chit {
    /// `{ printer?: string, files?: { [path]: Uint8Array }, now?: string,
    /// tags?: "<< >>", escape?: string, encoding?: string, safe?: boolean,
    /// raw?: boolean, paramSources?: boolean, folders?: string[],
    /// strict?: boolean, strictest?: boolean, limits?: { [name]: string } }`:
    /// `tags` and `escape` change
    /// the tag markers, as `--tags` and `--escape` do; `encoding` is what
    /// included files are written in, as `--encoding` takes it (default:
    /// found from their bytes); `now` is the time `{now}` prints (default:
    /// the clock, at each compile). `safe`, the switches, `strict` and
    /// `strictest` are the command line's, as a [`chit::Config`] takes
    /// them: `raw`, `paramSources`, and `folders` for `--files` (paths
    /// among `files`; `[]`: none). `limits` raises the paper limits, as
    /// `--limit`: `{ job: "5000mm" }`.
    /// Throws if the printer settings, the time, the encoding or a switch can't be read.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "ChitConfig")] config: JsValue,
    ) -> Result<Chit, JsError> {
        let text = |name: &str| -> Result<Option<String>, JsError> {
            field(&config, name)
                .map(|v| {
                    v.as_string()
                        .ok_or_else(|| JsError::new(&format!("`{name}` must be a string")))
                })
                .transpose()
        };
        let flag = |name: &str| -> Result<Option<bool>, JsError> {
            field(&config, name)
                .map(|v| {
                    v.as_bool()
                        .ok_or_else(|| JsError::new(&format!("`{name}` must be true or false")))
                })
                .transpose()
        };
        let printer = match field(&config, "printer") {
            Some(t) => PrinterFrom::Toml(
                t.as_string()
                    .ok_or_else(|| JsError::new("`printer` must be the settings' TOML text"))?,
            ),
            None => PrinterFrom::Default,
        };
        let now = match field(&config, "now") {
            Some(n) => Some(
                n.as_string()
                    .ok_or_else(|| JsError::new("`now` must be text: a date, time and offset, such as `2026-11-23T19:05:00+09:30`"))?,
            ),
            None => None,
        };
        let c = Config {
            printer,
            // Paths in the settings resolve against `files`, as `chit` resolves them against the settings file's folder.
            source: memory_files(&config)?,
            safe: flag("safe")?.unwrap_or(false),
            raw: flag("raw")?,
            param_sources: flag("paramSources")?,
            folders: folders(&config)?,
            tags: text("tags")?,
            escape: text("escape")?,
            encoding: text("encoding")?,
            now,
            strict: flag("strict")?.unwrap_or(false),
            strictest: flag("strictest")?.unwrap_or(false),
            limits: strings(&config, "limits")?.unwrap_or_default(),
            ..Config::default()
        };
        let opts = c.options().map_err(|e| JsError::new(&e.to_string()))?;
        Ok(Chit { opts })
    }

    /// The options for one compile: the clock's time, unless `now` was given.
    fn opts(&self) -> Options {
        let mut opts = self.opts.clone();
        opts.now.get_or_insert_with(js_now);
        opts
    }

    /// Compile chit text: `{ bytes, problems, plan, png, refused, asked,
    /// listing }`, each problem and step as `chit check --format json` and
    /// `chit explain --format json` give them. `options` is
    /// `{ params?: { [name]: string }, name?: string }`, `name` being the
    /// file name problems give.
    #[wasm_bindgen(unchecked_return_type = "Output")]
    pub fn compile(
        &self,
        src: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "CompileOptions")] options: JsValue,
    ) -> Result<JsValue, JsError> {
        let mut opts = self.opts();
        if let Some(params) = strings(&options, "params")? {
            opts.params = params;
        }
        if let Some(n) = field(&options, "name") {
            opts.file_name = n.as_string();
        }
        let out = chit::compile(src, &opts);
        let problems: Vec<String> = out.diags.iter().map(chit::Diag::to_json).collect();
        let plan: Vec<String> = out.plan.iter().map(chit::Step::to_json).collect();
        let list = |items: Vec<String>, what: &str| {
            JSON::parse(&format!("[{}]", items.join(",")))
                .map_err(|_| JsError::new(&format!("{what} aren't JSON")))
        };
        let asked = Array::new();
        for a in &out.asked {
            asked.push(&(*a as f64).into());
        }
        Ok(object(&[
            ("bytes", Uint8Array::from(&out.bytes[..]).into()),
            ("problems", list(problems, "problems")?),
            ("plan", list(plan, "steps")?),
            ("png", Uint8Array::from(&out.png(&opts.printer)[..]).into()),
            ("refused", out.refused.into()),
            ("asked", asked.into()),
            // The bytes as the tests' snapshots list them: one command or run
            // of text a line, pictures summed up as their size and a digest.
            (
                "listing",
                chit::disassemble(&out.bytes, &opts.printer).into(),
            ),
        ])
        .into())
    }

    /// The preview PNG of any ESC/POS stream (chit blocks in it compiled
    /// first), as `chit preview` draws a `.bin`.
    pub fn preview(&self, escpos: &[u8]) -> Vec<u8> {
        let out = chit::filter(escpos, &self.opts());
        chit::preview(&out.bytes, &self.opts.printer).png()
    }

    /// The values `src` declares with `{params …}`: `[{ name, default }]`,
    /// `default` null when the value must be supplied. For a form that asks
    /// for them, whose answers go to `compile`'s `params`.
    #[wasm_bindgen(unchecked_return_type = "Param[]")]
    pub fn params(&self, src: &str) -> JsValue {
        let list = Array::new();
        for p in chit::params(src, &self.opts) {
            let default = p.default.map_or(JsValue::NULL, |d| d.into());
            list.push(&object(&[("name", p.name.into()), ("default", default)]));
        }
        list.into()
    }

    /// Dots per millimetre on this printer (8 at 203 dpi), to show the
    /// preview at its real size.
    #[wasm_bindgen(getter, js_name = dotsPerMm)]
    pub fn dots_per_mm(&self) -> f64 {
        self.opts.printer.dots_per_mm
    }

    /// `text` as chit that prints exactly that text: for programs that
    /// build chit as text and paste in data from elsewhere. (Values passed
    /// as `params` are already printed as plain text.)
    pub fn escape(&self, text: &str) -> String {
        chit::escape(text, &self.opts.delimiters)
    }

    /// `text` as one line of at most `max` characters, without control or
    /// direction characters (RLO and the like): for data from elsewhere.
    /// Only the first line with anything on it is kept, for a one-line field
    /// such as a name; a third argument of `false` joins every line with a space, for
    /// free text such as a note. Tabs become a space, spaces are kept, and a
    /// character is never cut in two. `max` must be a whole number, 0 or more.
    pub fn clean(&self, text: &str, max: f64, first_line: Option<bool>) -> Result<String, JsError> {
        if !(max >= 0.0 && max.fract() == 0.0) {
            return Err(JsError::new("`max` must be a whole number, 0 or more"));
        }
        Ok(if first_line.unwrap_or(true) {
            chit::clean(text, max as usize)
        } else {
            chit::clean_joined(text, max as usize)
        })
    }

    /// The interpreter's version.
    #[wasm_bindgen(getter)]
    pub fn version(&self) -> String {
        chit::VERSION.into()
    }
}

/// The files given, `{ [path]: Uint8Array }`, in memory: none if there are none.
fn memory_files(config: &JsValue) -> Result<Source, JsError> {
    let Some(f) = field(config, "files") else {
        return Ok(Source::memory(Vec::<(String, Vec<u8>)>::new()));
    };
    let obj = f
        .dyn_ref::<Object>()
        .ok_or_else(|| JsError::new("`files` must be an object of path: Uint8Array"))?;
    let mut files = Vec::new();
    for key in Object::keys(obj) {
        let path = key.as_string().unwrap_or_default();
        let bytes = Reflect::get(&f, &key)
            .ok()
            .and_then(|v| v.dyn_into::<Uint8Array>().ok())
            .ok_or_else(|| JsError::new(&format!("files[\"{path}\"] must be a Uint8Array")))?;
        files.push((path, bytes.to_vec()));
    }
    Ok(Source::memory(files))
}

/// `folders`, the paths among the files given that may be read, if given.
fn folders(config: &JsValue) -> Result<Option<Vec<PathBuf>>, JsError> {
    field(config, "folders")
        .map(|v| {
            let bad = || JsError::new("`folders` must be an array of paths");
            v.dyn_into::<Array>()
                .map_err(|_| bad())?
                .iter()
                .map(|p| p.as_string().map(PathBuf::from).ok_or_else(bad))
                .collect()
        })
        .transpose()
}

/// `obj[name]` as an object of `name: string`, if it's there.
fn strings(obj: &JsValue, name: &str) -> Result<Option<BTreeMap<String, String>>, JsError> {
    let Some(v) = field(obj, name) else {
        return Ok(None);
    };
    let o = v
        .dyn_ref::<Object>()
        .ok_or_else(|| JsError::new(&format!("`{name}` must be an object of name: string")))?;
    let mut map = BTreeMap::new();
    for key in Object::keys(o) {
        let k = key.as_string().unwrap_or_default();
        let s = Reflect::get(&v, &key)
            .ok()
            .and_then(|v| v.as_string())
            .ok_or_else(|| JsError::new(&format!("{name}.{k} must be a string")))?;
        map.insert(k, s);
    }
    Ok(Some(map))
}

/// `obj[name]`, if it's there and not `null` or `undefined`.
fn field(obj: &JsValue, name: &str) -> Option<JsValue> {
    if !obj.is_object() {
        return None;
    }
    Reflect::get(obj, &name.into())
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null())
}

fn object(fields: &[(&str, JsValue)]) -> Object {
    let o = Object::new();
    for (k, v) in fields {
        Reflect::set(&o, &(*k).into(), v).unwrap();
    }
    o
}

/// The JavaScript clock's time, in its time zone.
fn js_now() -> chit::Time {
    let d = js_sys::Date::new_0();
    let millis = d.get_time() as i64;
    // JavaScript gives minutes west of UTC.
    let east = -(d.get_timezone_offset() as i32) * 60;
    chit::Time::from_unix_millis(millis, east)
        .or_else(|| chit::Time::from_unix_millis(millis, 0))
        .expect("the clock's time is in range")
}

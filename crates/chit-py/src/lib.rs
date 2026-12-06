//! The native half of the `chit` Python package: `chit._chit`.
//!
//! `python/chit/__init__.py` wraps it in the public API (`chit.Chit`,
//! `Output`, `Problem`, `send`, the async methods); this module only turns
//! Python values into [`chit::Options`] and runs the engine. It is the same
//! engine as the `chit` command, so a chit compiled here gives the bytes,
//! problems, plan and preview the command gives for the same settings,
//! files and time.
//!
//! An [`Engine`] never changes once made, and every call that compiles or
//! draws lets go of the GIL while it works, so one engine can be shared by
//! many threads at once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chit::{Config, Options, PrinterFrom, Setting, Source};
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyBytes;

pyo3::create_exception!(
    _chit,
    ChitError,
    PyException,
    "Chit was used wrongly: printer settings that don't read, bad tag markers, a bad `now`."
);

/// What a compile gives Python: `(bytes, problems as JSON, plan as JSON,
/// asked, refused)`, a problem and a step each as one JSON object.
type Compiled<'py> = (
    Bound<'py, PyBytes>,
    Vec<String>,
    Vec<String>,
    Vec<usize>,
    bool,
);

/// A compile's result before it's handed to Python (the laid-out pieces
/// stay behind: they aren't `Send`).
type Made = (Vec<u8>, Vec<String>, Vec<String>, Vec<usize>, bool);

/// What `send` gives Python: `(replies, status, unasked, unsent)`.
type Sent<'py> = (Bound<'py, PyBytes>, Option<String>, Option<String>, usize);

/// A chit interpreter with its printer settings, files and time.
#[pyclass(frozen, module = "chit._chit")]
struct Engine {
    opts: Options,
}

fn err(e: impl std::fmt::Display) -> PyErr {
    ChitError::new_err(e.to_string())
}

#[pymethods]
impl Engine {
    /// `printer_toml` is settings text, `printer_path` a settings file (one
    /// or neither). `files` puts every file in memory, as the browser does;
    /// without it files are read from the disk, relative to `base`.
    /// `encoding` is the label of the encoding chit files and their
    /// includes are written in (`None`: found from the bytes). `safe`, the
    /// switches, `strict` and `strictest` are the command line's, as a
    /// [`chit::Config`] takes them: `folders` is `--files` (an empty list:
    /// no files), each `None` leaving that switch as `safe` sets it.
    /// `limits` raises the paper limits for this engine, as `--limit`:
    /// `{"job": "5000mm"}`.
    #[new]
    #[pyo3(signature = (printer_toml=None, printer_path=None, files=None, base=None, now=None, tags=None, escape=None, urls=None, encoding=None, safe=false, raw=None, folders=None, param_sources=None, strict=false, strictest=false, limits=None))]
    #[expect(
        clippy::too_many_arguments,
        reason = "Python's keyword arguments, one parameter each"
    )]
    fn new(
        printer_toml: Option<String>,
        printer_path: Option<PathBuf>,
        files: Option<BTreeMap<String, Bound<'_, PyBytes>>>,
        base: Option<PathBuf>,
        now: Option<String>,
        tags: Option<String>,
        escape: Option<String>,
        urls: Option<bool>,
        encoding: Option<String>,
        safe: bool,
        raw: Option<bool>,
        folders: Option<Vec<PathBuf>>,
        param_sources: Option<bool>,
        strict: bool,
        strictest: bool,
        limits: Option<BTreeMap<String, String>>,
    ) -> PyResult<Self> {
        let source = match files {
            Some(f) => Source::memory(
                f.iter()
                    .map(|(path, bytes)| (path, bytes.as_bytes().to_vec())),
            ),
            None => Source::Disk,
        };
        let printer = match (printer_toml, printer_path) {
            (Some(t), _) => PrinterFrom::Toml(t),
            (None, Some(p)) => PrinterFrom::Path(p),
            (None, None) => PrinterFrom::Default,
        };
        let config = Config {
            printer,
            source,
            base,
            safe,
            raw,
            urls,
            param_sources,
            folders,
            tags,
            escape,
            encoding,
            now,
            strict,
            strictest,
            limits: limits.unwrap_or_default(),
            ..Config::default()
        };
        let opts = config.options().map_err(|e| {
            err(e.named(|s| match s {
                Setting::Folders => "files".to_owned(),
                s => s.name().to_owned(),
            }))
        })?;
        Ok(Engine { opts })
    }

    /// Compile chit text: `(bytes, problems, plan, asked, refused)`, each
    /// problem and step as JSON, `asked` being where in the bytes it asks
    /// for the printer's status (see [`chit::Output::asked`]). `base` is
    /// the folder its files are read from, if not this engine's.
    #[pyo3(signature = (src, params=None, name=None, base=None))]
    fn compile<'py>(
        &self,
        py: Python<'py>,
        src: &str,
        params: Option<BTreeMap<String, String>>,
        name: Option<String>,
        base: Option<PathBuf>,
    ) -> Compiled<'py> {
        let mut opts = self.opts.clone();
        opts.params = params.unwrap_or_default();
        opts.file_name = name;
        if base.is_some() {
            opts.files.base = base;
        }
        let made = py.detach(|| made(chit::compile(src, &opts)));
        compiled(py, made)
    }

    /// Compile a chit file, read through this engine's files (the disk, or
    /// the files given) in its encoding, as `chit compile` reads one: its
    /// files are read from its folder, and problems name it as given.
    /// Returns what [`Engine::compile`] does.
    #[pyo3(signature = (path, params=None))]
    fn compile_file<'py>(
        &self,
        py: Python<'py>,
        path: PathBuf,
        params: Option<BTreeMap<String, String>>,
    ) -> PyResult<Compiled<'py>> {
        let mut opts = self.opts.clone();
        opts.params = params.unwrap_or_default();
        opts.file_name = Some(path.display().to_string());
        let folder = path
            .parent()
            .map(Path::to_path_buf)
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from("."));
        opts.files.base = Some(folder);
        let made = py
            .detach(|| {
                let data = opts.source.read(&path)?;
                let src = opts.read_chit(&data);
                Ok::<_, std::io::Error>(made(chit::compile(&src, &opts)))
            })
            .map_err(|e| err(format!("{}: {e}", path.display())))?;
        Ok(compiled(py, made))
    }

    /// A stream with chit blocks in it → plain ESC/POS, as `chit filter`:
    /// what [`Engine::compile`] returns, and the replies.
    fn filter<'py>(&self, py: Python<'py>, stream: &[u8]) -> (Compiled<'py>, Vec<String>) {
        let (made, replies) = py.detach(|| {
            let mut out = chit::filter(stream, &self.opts);
            let replies = std::mem::take(&mut out.replies);
            (made(out), replies)
        });
        (compiled(py, made), replies)
    }

    /// The preview PNG of any ESC/POS (chit blocks in it compiled first), as `chit preview` draws a `.bin`.
    fn preview<'py>(&self, py: Python<'py>, escpos: &[u8]) -> Bound<'py, PyBytes> {
        let png = py.detach(|| {
            let out = chit::filter(escpos, &self.opts);
            chit::preview(&out.bytes, &self.opts.printer).png()
        });
        PyBytes::new(py, &png)
    }

    /// The preview PNG of bytes `compile` made, drawn as they are.
    fn render<'py>(&self, py: Python<'py>, escpos: &[u8]) -> Bound<'py, PyBytes> {
        let png = py.detach(|| chit::preview(escpos, &self.opts.printer).png());
        PyBytes::new(py, &png)
    }

    /// The bytes as the tests' snapshots list them.
    fn listing(&self, py: Python<'_>, escpos: &[u8]) -> String {
        py.detach(|| chit::disassemble_in(escpos, &self.opts.printer.codepages))
    }

    /// The values `src` declares with `{params …}`: `[(name, default)]`.
    fn params(&self, src: &str) -> Vec<(String, Option<String>)> {
        chit::params(src, &self.opts)
            .into_iter()
            .map(|p| (p.name, p.default))
            .collect()
    }

    /// `text` as chit that prints exactly that text.
    fn escape(&self, text: &str) -> String {
        chit::escape(text, &self.opts.delimiters)
    }

    /// `text` as one line of at most `max` characters, without control or
    /// direction characters: its first line with anything on it, or every
    /// line joined.
    #[pyo3(signature = (text, max, first_line=true))]
    fn clean(&self, text: &str, max: usize, first_line: bool) -> String {
        if first_line {
            chit::clean(text, max)
        } else {
            chit::clean_joined(text, max)
        }
    }

    #[getter]
    fn dots_per_mm(&self) -> f64 {
        self.opts.printer.dots_per_mm
    }
}

/// What Python is given of a compile's output.
fn made(out: chit::Output) -> Made {
    (
        out.bytes,
        out.diags.iter().map(chit::Diag::to_json).collect(),
        out.plan.iter().map(chit::Step::to_json).collect(),
        out.asked,
        out.refused,
    )
}

fn compiled(py: Python<'_>, (bytes, problems, plan, asked, refused): Made) -> Compiled<'_> {
    (PyBytes::new(py, &bytes), problems, plan, asked, refused)
}

/// A compile's whole result as one JSON object, as `chit compile --format
/// json` writes it ([`chit::compiled_json`]): the problems and steps
/// as the JSON of each.
#[pyfunction]
fn result_json(
    bytes: &[u8],
    png: &[u8],
    problems: Vec<String>,
    plan: Vec<String>,
    refused: bool,
    asked: Vec<usize>,
) -> String {
    chit::compiled_json(bytes, png, &problems, &plan, refused, &asked)
}

/// Send `job` to the printer at `to` (`host:port`, `usb:VVVV:PPPP`, or a
/// device file that exists) as `chit print --to` does ([`chit::send::to`]), letting go of
/// the GIL while it waits. `timeout` is in seconds, for connecting and for
/// the printer taking more of the job (`None`: no limit); `wait` the quiet
/// time after it; `asked` where in `job` it asks for the printer's status
/// on purpose ([`chit::Output::asked`]). Returns the replies, the answer to
/// those questions and what `chit print` would warn about the rest
/// ([`chit::send::heard`]), and the bytes left unsent. A port or `usb:`
/// address that isn't written right raises `ValueError`; other failures
/// the `OSError` for their kind (refused, reset, timed out, no such file).
#[pyfunction]
fn send<'py>(
    py: Python<'py>,
    job: &[u8],
    to: &str,
    timeout: Option<f64>,
    wait: f64,
    asked: Vec<usize>,
) -> PyResult<Sent<'py>> {
    let seconds = |x: f64, what: &str| {
        Duration::try_from_secs_f64(x)
            .ok()
            .filter(|d| !d.is_zero())
            .ok_or_else(|| {
                PyValueError::new_err(format!(
                    "{what} must be a number of seconds more than 0, not {x}"
                ))
            })
    };
    let timeout = timeout.map(|t| seconds(t, "timeout")).transpose()?;
    let wait = chit::send::Wait {
        quiet: seconds(wait, "wait")?,
        ..Default::default()
    };
    let timeout = chit::send::Timeout {
        connect: timeout,
        write: timeout,
    };
    let f = py
        .detach(|| chit::send::to(to, job, &timeout, &wait))
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::InvalidInput => PyValueError::new_err(e.to_string()),
            _ => PyErr::from(e),
        })?;
    let heard = chit::send::heard(job, &asked, &f.replies);
    Ok((
        PyBytes::new(py, &f.replies),
        heard.status,
        heard.unasked,
        f.unsent,
    ))
}

/// The `chit` command ([`chit_cli::main`]), run with these arguments, the
/// program's name first: its exit status. The package's `chit` command
/// (`chit._cli`) calls it with `sys.argv`.
#[pyfunction]
fn command(py: Python<'_>, args: Vec<std::ffi::OsString>) -> u8 {
    py.detach(|| chit_cli::main(args))
}

#[pymodule(gil_used = false)]
fn _chit(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Engine>()?;
    m.add_function(wrap_pyfunction!(send, m)?)?;
    m.add_function(wrap_pyfunction!(result_json, m)?)?;
    m.add_function(wrap_pyfunction!(command, m)?)?;
    m.add("ChitError", m.py().get_type::<ChitError>())?;
    m.add("VERSION", chit::VERSION)?;
    Ok(())
}

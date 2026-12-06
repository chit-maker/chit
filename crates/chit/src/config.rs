//! What a caller asks for, in plain values, and the one place that turns it
//! into [`Options`]: the command line, Python, the browser build and the
//! tests each fill in a [`Config`] from their own arguments and call
//! [`Config::options`], so the rules (the defaults, what `safe` turns off,
//! what a switch given turns back on, which files stay readable) are
//! written once.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::diag::Strictness;
use crate::limits::Limits;
use crate::{source, Delimiters, Files, Options, Printer, Source, Urls};

/// Where the printer settings come from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PrinterFrom {
    /// The default printer: 80 mm, 576 dots.
    #[default]
    Default,
    /// Settings as TOML text. Their font and logo paths are relative to
    /// [`Config::base`].
    Toml(String),
    /// A settings file, read through [`Config::source`]. Its font and logo
    /// paths are relative to its folder.
    Path(PathBuf),
}

/// What a caller asks for. Every switch is an `Option`: `None` is "not
/// given", which leaves it as `safe` sets it.
#[derive(Clone, Debug, Default)]
pub struct Config {
    pub printer: PrinterFrom,
    /// Where files are read from: the disk, or files the caller gives.
    pub source: Source,
    /// The folder the chit's relative paths start from.
    pub base: Option<PathBuf>,
    /// Every switch on its safe side ([`Options::make_safe`]), for chits or
    /// values from people you don't trust.
    pub safe: bool,
    /// `{raw}`, and the built-ins that send it. Normal: on.
    pub raw: Option<bool>,
    /// `{image https://…}`. Normal: [`Config::urls_by_default`]; under
    /// `safe`, turned back on for public addresses only.
    pub urls: Option<bool>,
    /// A parameter's value deciding which file, URL or `{raw}` bytes chit
    /// uses. Normal: on.
    pub param_sources: Option<bool>,
    /// Files only inside these folders (`--files DIR`); `Some([])`: no
    /// files. Normal: any file. Files given in memory are the caller's own
    /// choice, so they stay readable under `safe` unless this says otherwise.
    pub folders: Option<Vec<PathBuf>>,
    /// Whether URLs are fetched when neither `safe` nor `urls` says. The
    /// command line fetches them; a library or a program shouldn't fetch
    /// what a chit names unless asked, so the default is no.
    pub urls_by_default: bool,
    /// The tag markers, `"<< >>"`, as [`Delimiters::parse`] takes them.
    pub tags: Option<String>,
    /// What makes an opener literal.
    pub escape: Option<String>,
    /// The label of the encoding chit files and their includes are
    /// written in. `None`: found from the bytes.
    pub encoding: Option<String>,
    /// The time `{now}` prints, as [`Time::parse`](crate::Time::parse) reads it
    /// (RFC 3339 or ISO 8601, with an offset). `None`: the clock, at each compile.
    pub now: Option<String>,
    /// Refuse to print on errors.
    pub strict: bool,
    /// Refuse to print on errors or warnings.
    pub strictest: bool,
    /// Values for `{params}`.
    pub params: BTreeMap<String, String>,
    /// Paper limits raised for this run, over the printer settings'
    /// `[limits]`: `job` → `5000mm`, as `--limit` takes them.
    pub limits: BTreeMap<String, String>,
}

/// A setting a caller gave that can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Printer,
    Tags,
    Encoding,
    Now,
    Folders,
    Limits,
}

impl Setting {
    /// The setting's name in [`Config`].
    pub fn name(self) -> &'static str {
        match self {
            Setting::Printer => "printer",
            Setting::Tags => "tags",
            Setting::Encoding => "encoding",
            Setting::Now => "now",
            Setting::Folders => "folders",
            Setting::Limits => "limits",
        }
    }
}

/// Why a [`Config`] gives no [`Options`]: which setting, and what's wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub setting: Setting,
    pub message: String,
}

impl ConfigError {
    /// The message with the setting called by the caller's own name for
    /// it (`--files`, `files`). The printer's and the tags' messages say
    /// what they are already, so they stand alone.
    pub fn named(&self, name: impl Fn(Setting) -> String) -> String {
        match self.setting {
            Setting::Printer | Setting::Tags => self.message.clone(),
            s => format!("{}: {}", name(s), self.message),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.named(|s| s.name().to_owned()))
    }
}

impl std::error::Error for ConfigError {}

fn error(setting: Setting) -> impl Fn(String) -> ConfigError {
    move |message| ConfigError { setting, message }
}

impl Config {
    /// The command line's starting point: URLs fetched unless a switch says not.
    pub fn command() -> Config {
        Config {
            urls_by_default: true,
            ..Config::default()
        }
    }

    /// The [`Options`] this asks for.
    pub fn options(&self) -> Result<Options, ConfigError> {
        let printer = self.printer()?;
        // The settings' own `[limits]` were checked when they were read.
        let limits = Limits::new(&printer, &self.limits).map_err(error(Setting::Limits))?;
        let mut o = Options {
            printer,
            limits,
            delimiters: Delimiters::parse(self.tags.as_deref(), self.escape.as_deref())
                .map_err(error(Setting::Tags))?,
            params: self.params.clone(),
            strictness: if self.strictest {
                Strictness::Strictest
            } else if self.strict {
                Strictness::Strict
            } else {
                Strictness::Lenient
            },
            now: self
                .now
                .as_deref()
                .map(crate::Time::parse)
                .transpose()
                .map_err(error(Setting::Now))?,
            files: Files::anywhere(self.base.clone()),
            source: self.source.clone(),
            urls: if self.urls_by_default {
                Urls::on()
            } else {
                Urls::default()
            },
            encoding: self
                .encoding
                .as_deref()
                .map(source::Encoding::for_label)
                .transpose()
                .map_err(error(Setting::Encoding))?,
            ..Options::default()
        };
        self.switch(&mut o)?;
        Ok(o)
    }

    /// The printer settings, reading their fonts and logos from `source`.
    fn printer(&self) -> Result<Printer, ConfigError> {
        let fail = error(Setting::Printer);
        let mut printer = match (&self.printer, &self.source) {
            (PrinterFrom::Default, _) => Printer::default(),
            (PrinterFrom::Toml(t), _) => {
                Printer::from_toml(t).map_err(|e| fail(format!("printer settings: {e}")))?
            }
            (PrinterFrom::Path(p), Source::Disk) => Printer::load(p).map_err(&fail)?,
            // In memory the settings file is one of the files, and its fonts and logos are found beside it.
            (PrinterFrom::Path(p), src @ Source::Memory(_)) => {
                let bytes = src
                    .read(p)
                    .map_err(|e| fail(format!("{}: {e}", p.display())))?;
                let mut printer = Printer::from_toml_bytes(&bytes, p).map_err(&fail)?;
                printer.dir = p
                    .parent()
                    .map(Path::to_path_buf)
                    .filter(|d| !d.as_os_str().is_empty());
                printer
            }
        };
        // Settings given as text name fonts and logos relative to `base`, or to the files given.
        if printer.dir.is_none() {
            printer.dir = self.base.clone();
        }
        printer.source = self.source.clone();
        Ok(printer)
    }

    /// What a chit may reach: all on the safe side if `safe`, then each
    /// switch given, then files given in memory unless `folders` is.
    fn switch(&self, o: &mut Options) -> Result<(), ConfigError> {
        if self.safe {
            o.make_safe();
        }
        if let Some(on) = self.raw {
            o.allow_raw = on;
        }
        if let Some(on) = self.urls {
            o.urls.allowed = on;
        }
        if let Some(on) = self.param_sources {
            o.param_sources = on;
        }
        match &self.folders {
            Some(dirs) => {
                // Folders among files given in memory aren't on the disk.
                if self.source == Source::Disk {
                    if let Some(d) = dirs.iter().find(|d| !d.is_dir()) {
                        return Err(ConfigError {
                            setting: Setting::Folders,
                            message: format!("{} isn't a folder", d.display()),
                        });
                    }
                }
                o.files.allowed = !dirs.is_empty();
                o.files.dirs = dirs.clone();
            }
            None if self.source != Source::Disk => o.files.allowed = true,
            None => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_follow_the_caller_then_safe_then_the_switch() {
        let urls = |c: Config| {
            let u = c.options().unwrap().urls;
            (u.allowed, u.public_only)
        };
        assert_eq!(urls(Config::default()), (false, false));
        assert_eq!(urls(Config::command()), (true, false));
        let safe = Config {
            safe: true,
            ..Config::command()
        };
        assert_eq!(urls(safe.clone()), (false, true));
        let back_on = Config {
            urls: Some(true),
            ..safe
        };
        assert_eq!(urls(back_on), (true, true));
    }

    #[test]
    fn files_in_memory_stay_readable_under_safe_unless_folders_says() {
        let memory = Config {
            source: Source::memory([("a.chit", b"x".to_vec())]),
            safe: true,
            ..Config::default()
        };
        assert!(memory.options().unwrap().files.allowed);
        let none = Config {
            folders: Some(Vec::new()),
            ..memory
        };
        assert!(!none.options().unwrap().files.allowed);
        let disk = Config {
            safe: true,
            ..Config::default()
        };
        assert!(!disk.options().unwrap().files.allowed);
    }

    #[test]
    fn strictest_wins_over_strict() {
        let c = Config {
            strict: true,
            strictest: true,
            ..Config::default()
        };
        assert_eq!(c.options().unwrap().strictness, Strictness::Strictest);
    }

    #[test]
    fn a_bad_setting_is_named_as_the_caller_names_it() {
        let c = Config {
            folders: Some(vec![PathBuf::from("no/such/folder")]),
            ..Config::default()
        };
        let e = c.options().unwrap_err();
        assert_eq!(e.setting, Setting::Folders);
        assert_eq!(
            e.named(|_| "--files".into()),
            "--files: no/such/folder isn't a folder"
        );
        let e = Config {
            now: Some("noon".into()),
            ..Config::default()
        }
        .options()
        .unwrap_err();
        assert!(e.to_string().starts_with("now: "));
    }
}

//! `chit logo upload | delete | list`: change what the printer holds, and
//! the settings file with it. Each says what it changed.
//!
//! The printer's flash memory wears with writes, so these are for setting a
//! printer up, never for every print. `chit filter` and `chit serve` never
//! store logos.

use std::path::{Path, PathBuf};

use super::commands::{self, BIT_IMAGE_MAX, GRAPHICS_MAX};
use super::edit::{Entry, SettingsFile};
use super::link::Link;
use super::{Key, Logo, Logos};
use crate::raster::Bitmap;
use crate::settings::Printer;

/// What `chit logo upload` was asked to store.
#[derive(Clone, Debug)]
pub struct Upload {
    pub file: PathBuf,
    pub key: Key,
    pub dither: Option<String>,
    pub width: Option<String>,
    pub inverse: bool,
    /// Store NV graphics even though that wipes the numbered logos.
    pub replace_numbered: bool,
}

/// Which logos `chit logo delete` removes.
#[derive(Clone, Copy, Debug)]
pub enum Which {
    One(Key),
    /// Every NV graphics logo (`GS ( L` "CLR").
    All,
}

/// Store a logo on the printer and write its entry into the settings.
pub fn upload(
    settings: &Path,
    u: &Upload,
    link: &mut Link,
    say: &mut dyn FnMut(String),
) -> Result<(), String> {
    let key = u.key;
    let old = Printer::load(settings)?;
    if matches!(key, Key::Code(_)) {
        no_graphics(&old, &format!("storing {key}"))?;
    }
    let dir = old.dir.clone().unwrap_or_default();
    let mut file = SettingsFile::open(settings)?;
    file.set_logo(
        key,
        &Entry {
            file: relative(&u.file, &dir),
            dither: u.dither.clone(),
            width: u.width.clone(),
            inverse: u.inverse,
        },
    );
    // The settings as they'll be, read back: the one place entries are checked.
    let new = reread(&file, &dir, settings)?;
    let bytes = match key {
        Key::Code(code) => {
            let numbered: Vec<String> = stored_numbered(&old.logos);
            if !numbered.is_empty() {
                if !u.replace_numbered {
                    return Err(format!(
                        "storing {key} would delete the numbered logos ({}): on Epson printers, storing NV graphics clears every `FS q` logo. Pass --replace-numbered to go ahead (they're then marked `stored = false`), or use a numbered key",
                        numbered.join(", ")
                    ));
                }
                for l in old.logos.numbered() {
                    file.set_logo_stored(l.key, false);
                }
                say(format!(
                    "marked logos {} `stored = false`: storing NV graphics clears them",
                    numbered.join(", ")
                ));
            }
            let (dots, note) = new.logos.get(key).unwrap().stored_dots(&new)?;
            if let Some(n) = note {
                say(format!("warning: {n}"));
            }
            fits(&dots, GRAPHICS_MAX, key)?;
            let logo = new.logos.get(key).unwrap();
            within_limit(&new, data_bytes(&dots), Some((logo, &dots)))?;
            if link.two_way() {
                let (need, free) = (commands::graphics_size(&dots), link.free_space()?);
                if need > free {
                    return Err(format!("{key} needs {need} bytes, but the printer has {free} free: delete a logo with `chit logo delete`, or make it smaller with --width"));
                }
            }
            say(format!("storing {key} ({}x{} dots)", dots.w, dots.h));
            commands::define_graphics(code, &dots)
        }
        Key::Number(_) => {
            let bytes = define_numbered(&new, Some(key), say)?;
            for l in new.logos.numbered() {
                file.set_logo_stored(l.key, true);
            }
            bytes
        }
    };
    write(link, &bytes, say)?;
    file.save()?;
    say(format!("wrote logos.{key} in {}", settings.display()));
    Ok(())
}

/// What to do once `key` is stored at `to`, for the settings `settings`:
/// how to see it print, and what to set if it doesn't print right. Chit
/// prints nothing itself: paper is the owner's to spend.
pub fn after_upload(key: Key, settings: &Path, to: Option<&str>) -> Vec<String> {
    let file = settings.display();
    let to = to.map_or(String::new(), |t| format!(" --to {t}"));
    let mut out = vec![
        format!("To see it print: echo '{{center}}{{logo {key}}}{{/center}}' | chit print - --printer {file}{to}"),
        format!("or put {{logo {key}}} in a chit of your own."),
        format!("If it doesn't print, or prints wrong, set `stored = false` on logos.{key} in {file}: chit then draws it from its file."),
    ];
    if matches!(key, Key::Number(_)) {
        out.push(format!("If it prints at the left though centred, add \"fs_p_ignores_align\" to `quirks` in {file}: chit then places it with the margin."));
    }
    out
}

/// Delete logos from the printer and take them out of the settings.
pub fn delete(
    settings: &Path,
    which: Which,
    link: &mut Link,
    say: &mut dyn FnMut(String),
) -> Result<(), String> {
    let p = Printer::load(settings)?;
    match which {
        Which::All => no_graphics(&p, "deleting every two-character logo")?,
        Which::One(key @ Key::Code(_)) => no_graphics(&p, &format!("deleting {key}"))?,
        Which::One(Key::Number(_)) => {}
    }
    let dir = p.dir.clone().unwrap_or_default();
    let mut file = SettingsFile::open(settings)?;
    let bytes = match which {
        Which::All => {
            let codes: Vec<Key> = p
                .logos
                .iter()
                .map(|l| l.key)
                .filter(|k| matches!(k, Key::Code(_)))
                .collect();
            for k in &codes {
                file.remove_logo(*k);
            }
            say("deleting every NV graphics logo (GS ( L \"CLR\")".into());
            if !p.logos.numbered().is_empty() {
                say("the numbered logos are left in the settings: whether this clears them too isn't known".into());
            }
            commands::delete_all_graphics()
        }
        Which::One(key @ Key::Code(code)) => {
            if p.logos.get(key).is_none() {
                say(format!(
                    "{key} isn't in the settings: deleting it from the printer anyway"
                ));
            }
            file.remove_logo(key);
            say(format!("deleting {key}"));
            commands::delete_graphics(code)
        }
        Which::One(key @ Key::Number(n)) => {
            let count = p.logos.numbered().len();
            if p.logos.get(key).is_none() {
                return Err(format!("there's no logo {key} in the settings: numbered logos can only be deleted from the settings' list"));
            }
            if n as usize != count {
                return Err(format!("deleting {key} would renumber the logos after it: `FS q` stores 1-{count} as one list. Delete from the last ({count}), or mark {key} `stored = false`"));
            }
            if count == 1 {
                return Err(format!("{key} is the only numbered logo, and `FS q` can't store none: upload another over it, or mark it `stored = false`"));
            }
            file.remove_logo(key);
            let rest = reread(&file, &dir, settings)?;
            define_numbered(&rest, None, say)?
        }
    };
    write(link, &bytes, say)?;
    file.save()?;
    say(format!("wrote {}", settings.display()));
    Ok(())
}

/// Compare what the printer holds with what the settings say. With `fix`,
/// mark each logo the printer is missing `stored = false`.
pub fn list(
    settings: &Path,
    fix: bool,
    link: &mut Link,
    say: &mut dyn FnMut(String),
) -> Result<(), String> {
    if !link.two_way() {
        return Err("listing needs an answer from the printer, and this one can only be written to: give --to a printer that answers (on the network, or by USB)".into());
    }
    let p = Printer::load(settings)?;
    if !p.has_graphics() {
        return Err("listing asks the printer with `GS ( L`, and the printer settings say this printer lacks it; numbered logos can't be listed: print one to check it, as `chit logo upload` says".into());
    }
    let held: Vec<Key> = link.list()?.into_iter().map(Key::Code).collect();
    let mut file = SettingsFile::open(settings)?;
    let mut fixed = Vec::new();
    for l in p.logos.iter().filter(|l| matches!(l.key, Key::Code(_))) {
        let k = l.key;
        match (held.contains(&k), l.stored) {
            (true, true) => say(format!("{k}  held  {}", l.file.display())),
            (true, false) => say(format!("{k}  held, but the settings say `stored = false`: it's drawn from {}", l.file.display())),
            (false, false) => say(format!("{k}  not held (`stored = false`): drawn from {}", l.file.display())),
            (false, true) if fix => {
                file.set_logo_stored(k, false);
                fixed.push(k.to_string());
            }
            (false, true) => say(format!("warning: the printer doesn't hold {k}, but the settings say it does: upload it, or run with --fix to mark it `stored = false`")),
        }
    }
    for k in held.iter().filter(|k| p.logos.get(**k).is_none()) {
        say(format!("warning: the printer holds {k}, which the settings don't list: add it with `chit logo upload`, or delete it"));
    }
    if !p.logos.numbered().is_empty() {
        say(
            "numbered logos can't be listed: print one to check it, as `chit logo upload` says"
                .into(),
        );
    }
    if !fixed.is_empty() {
        file.save()?;
        say(format!(
            "marked {} `stored = false` in {}",
            fixed.join(", "),
            settings.display()
        ));
    }
    Ok(())
}

/// Refuse `what`, which needs `GS ( L`, before anything is sent, on a
/// printer whose settings say it lacks the command.
fn no_graphics(p: &Printer, what: &str) -> Result<(), String> {
    match p.has_graphics() {
        true => Ok(()),
        false => Err(format!("{what} needs `GS ( L` (two-character keys), and the printer settings say this printer lacks it: give its logos numbered keys (`--key 1`), which it keeps with `FS q`")),
    }
}

/// Send a write and wait until the printer has finished it. The bytes
/// are checked first: a real-time command in them (which the printer would
/// act on mid-write) is a bug in chit, and nothing is sent.
fn write(link: &mut Link, bytes: &[u8], say: &mut dyn FnMut(String)) -> Result<(), String> {
    if let Some(i) = crate::realtime::find(bytes).next() {
        return Err(format!("internal error: the logo's bytes would hold a real-time command ({}) at byte {i}: nothing was sent. This is a bug in chit: please report it", crate::realtime::describe(bytes, i)));
    }
    say("writing the printer's flash memory: don't switch it off until chit says it's done".into());
    link.send(bytes)?;
    if link.two_way() {
        link.wait_written()?;
        say("done".into());
    } else {
        say("sent: chit can't hear back over a one-way link, so give the printer a few seconds before switching it off".into());
    }
    Ok(())
}

/// One `FS q` with every numbered logo in the settings, re-storing them all.
/// `uploading` is the one being stored now, which a refusal over
/// `logo_max_bytes` suggests a width for.
fn define_numbered(
    p: &Printer,
    uploading: Option<Key>,
    say: &mut dyn FnMut(String),
) -> Result<Vec<u8>, String> {
    let list = p.logos.numbered();
    let mut images = Vec::new();
    for l in &list {
        let (dots, note) = l.stored_dots(p)?;
        if let Some(n) = note {
            say(format!("warning: {n}"));
        }
        fits(&dots, BIT_IMAGE_MAX, l.key)?;
        images.push(dots);
    }
    let total = images.iter().map(data_bytes).sum();
    let upload = list
        .iter()
        .zip(&images)
        .find(|(l, _)| Some(l.key) == uploading)
        .map(|(l, d)| (*l, d));
    within_limit(p, total, upload)?;
    Ok(commands::define_bit_images(&images))
}

/// The bytes of logo data in `b`: each row a whole number of bytes, as
/// both store commands send it.
fn data_bytes(b: &Bitmap) -> usize {
    b.w.div_ceil(8) * b.h
}

/// Refuse a store of `total` bytes of logo data over the printer's
/// `logo_max_bytes`, before anything is written. `upload` is the logo
/// being stored and its dots: the message says the width it would fit at,
/// keeping its shape, beside the other logos the same `FS q` stores.
fn within_limit(p: &Printer, total: usize, upload: Option<(&Logo, &Bitmap)>) -> Result<(), String> {
    let Some(max) = p.logo_max_bytes.filter(|&m| total > m) else {
        return Ok(());
    };
    let limit =
        format!("this printer stores at most {max} bytes of logo data at once (`logo_max_bytes`)");
    let Some((logo, dots)) = upload else {
        return Err(format!("the numbered logos come to {total} bytes, which `FS q` stores together, but {limit}: make one smaller with `chit logo upload --width`"));
    };
    let key = logo.key;
    let others = total - data_bytes(dots);
    let what = if others == 0 {
        format!("{key} is {}x{} dots, {total} bytes", dots.w, dots.h)
    } else {
        format!(
            "{key} at {}x{} dots brings the numbered logos, which `FS q` stores together, to {total} bytes",
            dots.w, dots.h
        )
    };
    let fix = match fit_width(logo, p, dots.w, max.saturating_sub(others))? {
        Some((w, h)) => format!("--width {w}dots would fit ({w}x{h} dots)"),
        None => format!("the other numbered logos take {others} bytes already: make them smaller"),
    };
    Err(format!("{what}, but {limit}: {fix}"))
}

/// The widest `logo` can be, up to `from` dots, keeping its shape, with
/// its dots in `budget` bytes: that width and the height it then has.
fn fit_width(
    logo: &Logo,
    p: &Printer,
    from: usize,
    budget: usize,
) -> Result<Option<(usize, usize)>, String> {
    let (gw, gh) = logo.source_size(p)?;
    let numbered = matches!(logo.key, Key::Number(_));
    let step = if numbered { 8 } else { 1 };
    let size = |w: usize| {
        let h = (w * gh).div_ceil(gw).max(1);
        (w, if numbered { h.div_ceil(8) * 8 } else { h })
    };
    Ok((1..=from / step)
        .rev()
        .map(|n| size(n * step))
        .find(|&(w, h)| w.div_ceil(8) * h <= budget))
}

fn fits(b: &Bitmap, (w, h): (usize, usize), key: Key) -> Result<(), String> {
    if b.w > w || b.h > h {
        return Err(format!(
            "{key} is {}x{} dots, but the printer stores at most {w}x{h}: use --width",
            b.w, b.h
        ));
    }
    Ok(())
}

fn stored_numbered(logos: &Logos) -> Vec<String> {
    logos
        .numbered()
        .iter()
        .filter(|l| l.stored)
        .map(|l| l.key.to_string())
        .collect()
}

/// The settings as edited so far, checked as if loaded from `path`.
fn reread(file: &SettingsFile, dir: &Path, path: &Path) -> Result<Printer, String> {
    let mut p = Printer::from_toml(&file.text()).map_err(|e| format!("{}: {e}", path.display()))?;
    p.logos
        .check_files(dir)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    p.dir = Some(dir.to_owned());
    Ok(p)
}

/// `file` as the settings write it: relative to their folder if it's
/// inside, else in full. Folders are parted by `/` on every system, as
/// Windows takes them too, so a settings file reads the same anywhere.
fn relative(file: &Path, dir: &Path) -> String {
    let abs = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    match abs(file).strip_prefix(abs(dir)) {
        Ok(inside) => inside
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        // In full, but not as `canonicalize` spells it on Windows (`\\?\C:\…`).
        Err(_) => slashed(&std::path::absolute(file).unwrap_or_else(|_| file.to_owned())),
    }
}

/// `path` with its folders parted by `/`. Only Windows parts them by `\`:
/// elsewhere `\` can be part of a name, and is kept.
fn slashed(path: &Path) -> String {
    let s = path.to_string_lossy();
    match std::path::MAIN_SEPARATOR {
        '/' => s.into_owned(),
        sep => s.replace(sep, "/"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logos::link::fake;

    /// A folder with a settings file and two small PNGs.
    fn setup(name: &str, settings: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("chit-manage-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("logos")).unwrap();
        for (f, w) in [("a.png", 20u32), ("b.png", 12)] {
            let img = ::image::GrayImage::from_fn(w, 10, |x, _| {
                ::image::Luma([if x < 4 { 0 } else { 255 }])
            });
            img.save(dir.join("logos").join(f)).unwrap();
        }
        std::fs::write(dir.join("p.toml"), settings).unwrap();
        dir
    }

    fn upload_of(dir: &Path, key: Key) -> Upload {
        Upload {
            file: dir.join("logos/a.png"),
            key,
            dither: None,
            width: None,
            inverse: false,
            replace_numbered: false,
        }
    }

    fn run(
        f: impl FnOnce(&mut dyn FnMut(String)) -> Result<(), String>,
    ) -> (Result<(), String>, Vec<String>) {
        let mut said = Vec::new();
        let r = f(&mut |s| said.push(s));
        (r, said)
    }

    #[test]
    fn upload_graphics() {
        let dir = setup("graphics", "# mine\nname = \"k\"\n");
        let fake = fake::start(vec![], 100_000);
        let u = upload_of(&dir, Key::Code(*b"A1"));
        let (r, said) = run(|say| upload(&dir.join("p.toml"), &u, &mut fake.link(), say));
        r.unwrap();
        let mut want = commands::free_space();
        let p = Printer::load(&dir.join("p.toml")).unwrap();
        let dots = p.logos.get(Key::Code(*b"A1")).unwrap().dots(&p).unwrap();
        assert_eq!((dots.w, dots.h), (20, 10));
        want.extend(commands::define_graphics(*b"A1", &dots));
        want.extend(commands::STATUS);
        assert_eq!(fake.received(want.len()), want);
        assert_eq!(
            std::fs::read_to_string(dir.join("p.toml")).unwrap(),
            "# mine\nname = \"k\"\n\n[logos]\nA1 = \"logos/a.png\"\n"
        );
        assert!(said.iter().any(|s| s == "done"), "{said:?}");
    }

    #[test]
    fn upload_refuses_when_memory_is_short() {
        let dir = setup("short", "name = \"k\"\n");
        let fake = fake::start(vec![], 10);
        let u = upload_of(&dir, Key::Code(*b"A1"));
        let (r, _) = run(|say| upload(&dir.join("p.toml"), &u, &mut fake.link(), say));
        assert!(r
            .unwrap_err()
            .contains("A1 needs 41 bytes, but the printer has 10 free"));
        assert!(!std::fs::read_to_string(dir.join("p.toml"))
            .unwrap()
            .contains("logos"));
    }

    /// On a printer that lacks `GS ( L`, storing, deleting and listing
    /// two-character logos are refused before anything is sent or written.
    #[test]
    fn no_graphics_refused() {
        let settings = "lacks = [\"GS ( L\"]\n[logos]\nA1 = \"logos/a.png\"\n";
        let dir = setup("no-graphics", settings);
        let path = dir.join("p.toml");
        let fake = fake::start(vec![], 100_000);
        let u = upload_of(&dir, Key::Code(*b"B2"));
        let (r, _) = run(|say| upload(&path, &u, &mut fake.link(), say));
        assert!(r.unwrap_err().contains("storing B2 needs `GS ( L`"));
        for which in [Which::One(Key::Code(*b"A1")), Which::All] {
            let (r, _) = run(|say| delete(&path, which, &mut fake.link(), say));
            assert!(r.unwrap_err().contains("needs `GS ( L`"));
        }
        let (r, _) = run(|say| list(&path, false, &mut fake.link(), say));
        assert!(r.unwrap_err().contains("lacks it"));
        assert!(fake.received(0).is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), settings);
    }

    /// A black `w` x `h` PNG in `dir/logos`.
    fn picture(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let path = dir.join("logos").join(name);
        ::image::GrayImage::from_pixel(w, h, ::image::Luma([0]))
            .save(&path)
            .unwrap();
        path
    }

    /// Upload `file` under `key` to a printer whose settings are `settings`:
    /// what came back, and how many bytes the printer was sent.
    fn upload_to(
        dir: &Path,
        settings: &str,
        file: PathBuf,
        key: Key,
    ) -> (Result<(), String>, usize) {
        std::fs::write(dir.join("p.toml"), settings).unwrap();
        let fake = fake::start(vec![], 100_000);
        let u = Upload {
            file,
            ..upload_of(dir, key)
        };
        let (r, _) = run(|say| upload(&dir.join("p.toml"), &u, &mut fake.link(), say));
        let sent = fake.received(if r.is_ok() { 1 } else { 0 }).len();
        (r, sent)
    }

    #[test]
    fn logo_max_bytes() {
        // A printer tested: 200x272 (6800 bytes) stored, 240x328 (9840) didn't.
        let dir = setup("max", "");
        let (big, fits) = (
            picture(&dir, "big.png", 240, 326),
            picture(&dir, "fits.png", 200, 272),
        );
        let max = "logo_max_bytes = 6800\n";
        let (r, sent) = upload_to(&dir, max, big.clone(), Key::Number(1));
        assert_eq!(
            r.unwrap_err(),
            "1 is 240x328 dots, 9840 bytes, but this printer stores at most 6800 bytes of logo data at once (`logo_max_bytes`): --width 200dots would fit (200x272 dots)"
        );
        assert_eq!(sent, 0);
        assert!(!std::fs::read_to_string(dir.join("p.toml"))
            .unwrap()
            .contains("[logos]"));
        // At the limit: stored.
        let (r, sent) = upload_to(&dir, max, fits.clone(), Key::Number(1));
        r.unwrap();
        assert!(sent > 6800);
        // No setting: no limit.
        let (r, _) = upload_to(&dir, "", big.clone(), Key::Number(1));
        r.unwrap();
        // `FS q` stores the numbered logos together: their total counts.
        let two = "logo_max_bytes = 6800\n[logos]\n1 = \"logos/b.png\"\n";
        let (r, sent) = upload_to(&dir, two, fits, Key::Number(2));
        assert_eq!(sent, 0);
        assert!(r.unwrap_err().starts_with("2 at 200x272 dots brings the numbered logos, which `FS q` stores together, to 6832 bytes, but this printer stores at most 6800"));
        // NV graphics: each logo alone, unpadded.
        let (r, _) = upload_to(&dir, max, big, Key::Code(*b"A1"));
        assert!(r.unwrap_err().starts_with("A1 is 240x326 dots, 9780 bytes"));
    }

    #[test]
    fn numbered_logo_guard() {
        let dir = setup("guard", "[logos]\n1 = \"logos/b.png\"\n");
        let fake = fake::start(vec![], 100_000);
        let u = upload_of(&dir, Key::Code(*b"A1"));
        let (r, _) = run(|say| upload(&dir.join("p.toml"), &u, &mut fake.link(), say));
        assert!(r
            .unwrap_err()
            .contains("would delete the numbered logos (1)"));
        assert!(fake.received(0).is_empty());
        let u = Upload {
            replace_numbered: true,
            ..u
        };
        let (r, said) = run(|say| upload(&dir.join("p.toml"), &u, &mut fake.link(), say));
        r.unwrap();
        assert!(
            said[0].contains("marked logos 1 `stored = false`"),
            "{said:?}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("p.toml")).unwrap(),
            "[logos]\n1 = { file = \"logos/b.png\", stored = false }\nA1 = \"logos/a.png\"\n"
        );
    }

    #[test]
    fn fs_q_re_sends_every_numbered_logo() {
        let dir = setup(
            "fsq",
            "[logos]\n1 = { file = \"logos/b.png\", stored = false }\n",
        );
        let fake = fake::start(vec![], 0);
        let u = Upload {
            dither: Some("floyd".into()),
            ..upload_of(&dir, Key::Number(2))
        };
        let (r, _) = run(|say| upload(&dir.join("p.toml"), &u, &mut fake.link(), say));
        r.unwrap();
        let got = fake.received(3);
        // FS q 2, then 1 (12x10 padded to 16x16) and 2 (20x10 padded to 24x16).
        assert_eq!(&got[..7], [0x1C, b'q', 2, 2, 0, 2, 0]);
        let first = 3 + 4 + 16 * 2;
        assert_eq!(&got[first..first + 4], [3, 0, 2, 0]);
        assert_eq!(got.len(), first + 4 + 24 * 2 + 3);
        // No free-space question for FS q; both are stored now.
        assert_eq!(&got[got.len() - 3..], commands::STATUS);
        assert_eq!(
            std::fs::read_to_string(dir.join("p.toml")).unwrap(),
            "[logos]\n1 = \"logos/b.png\"\n2 = { file = \"logos/a.png\", dither = \"floyd\" }\n"
        );
        // A gap is refused.
        let u = Upload {
            key: Key::Number(4),
            ..u
        };
        let (r, _) = run(|say| upload(&dir.join("p.toml"), &u, &mut fake.link(), say));
        assert!(r.unwrap_err().contains("no gaps, and 3 is missing"));
    }

    #[test]
    fn delete_logos() {
        let dir = setup("delete", "[logos]\n1 = \"logos/b.png\"\n2 = \"logos/a.png\"\nA1 = \"logos/a.png\"  # keep me? no\nB2 = \"logos/b.png\"\n");
        let fake = fake::start(vec![], 0);
        let path = dir.join("p.toml");
        let (r, _) = run(|say| delete(&path, Which::One(Key::Code(*b"A1")), &mut fake.link(), say));
        r.unwrap();
        assert_eq!(
            fake.received(12),
            [commands::delete_graphics(*b"A1"), commands::STATUS.to_vec()].concat()
        );
        // Numbered: only the last, which re-stores the rest.
        let (r, _) = run(|say| delete(&path, Which::One(Key::Number(1)), &mut fake.link(), say));
        assert!(r.unwrap_err().contains("would renumber"));
        let (r, _) = run(|say| delete(&path, Which::One(Key::Number(2)), &mut fake.link(), say));
        r.unwrap();
        let (r, _) = run(|say| delete(&path, Which::One(Key::Number(1)), &mut fake.link(), say));
        assert!(r.unwrap_err().contains("the only numbered logo"));
        let (r, said) = run(|say| delete(&path, Which::All, &mut fake.link(), say));
        r.unwrap();
        assert!(said.iter().any(|s| s.contains("numbered logos are left")));
        assert!(fake
            .received(100)
            .windows(10)
            .any(|w| w == commands::delete_all_graphics()));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[logos]\n1 = \"logos/b.png\"\n"
        );
    }

    #[test]
    fn list_compares_and_fixes() {
        let dir = setup("list", "[logos]\nA1 = \"logos/a.png\"\nB2 = \"logos/b.png\"\nC3 = { file = \"logos/b.png\", stored = false }\n");
        let fake = fake::start(vec![*b"A1", *b"D4", *b"C3"], 0);
        let path = dir.join("p.toml");
        let (r, said) = run(|say| list(&path, false, &mut fake.link(), say));
        r.unwrap();
        assert_eq!(
            said,
            [
                "A1  held  logos/a.png",
                "warning: the printer doesn't hold B2, but the settings say it does: upload it, or run with --fix to mark it `stored = false`",
                "C3  held, but the settings say `stored = false`: it's drawn from logos/b.png",
                "warning: the printer holds D4, which the settings don't list: add it with `chit logo upload`, or delete it",
            ]
        );
        let (r, said) = run(|say| list(&path, true, &mut fake.link(), say));
        r.unwrap();
        assert!(said
            .last()
            .unwrap()
            .starts_with("marked B2 `stored = false`"));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("B2 = { file = \"logos/b.png\", stored = false }"));
    }
}

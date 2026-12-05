//! Changing a printer settings file in place, for `chit printer` and
//! `chit logo`. Only the values changed are touched: the rest of the file
//! (comments, order, spacing, line ends) stays as it was.

use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, InlineTable, Item, RawString, Value};

/// A settings file being changed.
pub struct SettingsFile {
    path: PathBuf,
    pub(crate) doc: DocumentMut,
    /// A top-level value has been added: the next goes with it.
    added: bool,
    /// The file's lines end in CR LF (as Notepad writes them): it's edited
    /// with LF and saved with CR LF again.
    crlf: bool,
}

impl SettingsFile {
    pub fn open(path: &Path) -> Result<SettingsFile, String> {
        // Read as the settings are (UTF-8 or UTF-16, else Windows-1252);
        // written back as UTF-8.
        let bytes = crate::Source::Disk
            .read(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        SettingsFile::parse(path, &crate::source::decode(&bytes, None, None).text)
    }

    /// A settings file, to be saved at `path`, starting from `src`.
    pub fn parse(path: &Path, src: &str) -> Result<SettingsFile, String> {
        // Its first line says how its lines end.
        let crlf = src.split('\n').next().is_some_and(|l| l.ends_with('\r')) && src.contains('\n');
        let doc = src
            .replace("\r\n", "\n")
            .parse::<DocumentMut>()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(SettingsFile {
            path: path.to_owned(),
            doc,
            added: false,
            crlf,
        })
    }

    pub fn save(&self) -> Result<(), String> {
        std::fs::write(&self.path, self.text())
            .map_err(|e| format!("{}: {}", self.path.display(), crate::source::plain(e)))
    }

    pub fn text(&self) -> String {
        match self.crlf {
            true => self.doc.to_string().replace('\n', "\r\n"),
            false => self.doc.to_string(),
        }
    }

    /// Set a top-level value, keeping its place and the comment after it.
    /// One the file has commented out (`# feed_before_cut_mm = 3.0  T9`)
    /// is set on that line, uncommented, with what followed the value as
    /// its comment. Otherwise it's added after the other top-level values,
    /// before the first table. What's added goes together, a blank line
    /// after the values already there, so it doesn't read as under the
    /// comment above the last of them.
    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        let value = value.into();
        if self.doc.get(key).is_none() && self.uncomment(key, &value) {
            return;
        }
        match self.doc.get_mut(key).and_then(Item::as_value_mut) {
            Some(old) => {
                let mut decor = old.decor().clone();
                keep_comment_column(&mut decor, bare_len(old), bare_len(&value));
                *old = value;
                *old.decor_mut() = decor;
            }
            None => {
                let after_values = self.doc.iter().any(|(_, v)| v.is_value());
                self.doc.insert(key, Item::Value(value));
                if after_values && !self.added {
                    if let Some(mut k) = self.doc.key_mut(key) {
                        k.leaf_decor_mut().set_prefix("\n");
                    }
                }
                self.added = true;
            }
        }
    }

    /// Mark byte `b` on the code page `name` (one `p`, the settings as
    /// they are, has) as printing nothing usable: `changes = { 0xA4 = "" }`
    /// in its entry, keeping the entry's comment. A file without
    /// `[codepages]` gets one, with the page `p` has by default.
    pub fn set_codepage_change(&mut self, name: &str, p: &super::Printer, b: u8) {
        let page = p
            .codepages
            .iter()
            .find(|c| c.name == name)
            .map_or(0, |c| c.page);
        let byte = format!("0x{b:02X}");
        let pages = self
            .doc
            .entry("codepages")
            .or_insert_with(|| Item::Table(toml_edit::Table::new()));
        let Some(pages) = pages.as_table_like_mut() else {
            return;
        };
        let entry = pages
            .entry(name)
            .or_insert(Item::Value(Value::from(page as i64)));
        if let Some(t) = entry.as_table_mut() {
            // `[codepages.name]`, a table of its own.
            let changes = t
                .entry("changes")
                .or_insert(Item::Value(Value::InlineTable(InlineTable::new())));
            if let Some(c) = changes.as_inline_table_mut() {
                c.insert(&byte, Value::from(""));
            }
            return;
        }
        let Some(v) = entry.as_value_mut() else {
            return;
        };
        let decor = v.decor().clone();
        let mut t = match v {
            Value::InlineTable(t) => t.clone(),
            Value::Integer(n) => InlineTable::from_iter([("page", Value::from(*n.value()))]),
            _ => return,
        };
        let mut changes = t
            .get("changes")
            .and_then(Value::as_inline_table)
            .cloned()
            .unwrap_or_default();
        changes.insert(&byte, Value::from(""));
        t.insert("changes", Value::InlineTable(changes));
        t.fmt();
        *v = Value::InlineTable(t);
        *v.decor_mut() = decor;
    }

    /// Set `key` on the line where the file has it commented out, before
    /// any table, if it has: false if it hasn't.
    fn uncomment(&mut self, key: &str, value: &Value) -> bool {
        let text = self.doc.to_string();
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            if line.trim_start().starts_with('[') {
                return false;
            }
            if let Some(new) = uncommented(line, key, value) {
                let changed = format!("{}{new}{}", &text[..at], &text[at + line.len()..]);
                if let Ok(doc) = changed.parse::<DocumentMut>() {
                    self.doc = doc;
                    return true;
                }
            }
            at += line.len();
        }
        false
    }

    /// Put `name` in the top-level list `key`, or take it out, leaving the
    /// list's other entries and their comments as they are.
    pub fn set_in_list(&mut self, key: &str, name: &str, on: bool) {
        let has = |a: &Array| a.iter().any(|v| v.as_str() == Some(name));
        match self.doc.get_mut(key).and_then(Item::as_array_mut) {
            Some(a) if on && !has(a) => push_on_own_line(a, name),
            Some(a) if !on => {
                let at: Vec<usize> = (0..a.len())
                    .filter(|&i| a.get(i).and_then(Value::as_str) == Some(name))
                    .collect();
                for i in at.into_iter().rev() {
                    remove_keeping_comments(a, i);
                }
            }
            Some(_) => {}
            None if on => self.set(key, Array::from_iter([name])),
            None => {}
        }
    }
}

/// How long `v` is written, without the space and comment around it.
fn bare_len(v: &Value) -> usize {
    let mut v = v.clone();
    v.decor_mut().clear();
    v.to_string().chars().count()
}

/// Keep the comment after a value at its column when the value, `old`
/// characters long, becomes `new` long: the spaces before it grow or shrink,
/// leaving at least one.
fn keep_comment_column(decor: &mut toml_edit::Decor, old: usize, new: usize) {
    let Some(suffix) = decor.suffix().and_then(RawString::as_str) else {
        return;
    };
    let comment = suffix.trim_start_matches([' ', '\t']);
    let spaces = suffix.len() - comment.len();
    if !comment.starts_with('#') || suffix[..spaces].contains('\t') {
        return;
    }
    let pad = (spaces + old).saturating_sub(new).max(1);
    decor.set_suffix(format!("{}{comment}", " ".repeat(pad)));
}

/// `line` with `key = value` in place of its commented-out setting
/// (`# key = old  note`), if it is one: what followed the old value stays
/// where it was, as a comment.
fn uncommented(line: &str, key: &str, value: &Value) -> Option<String> {
    let body = line.trim_start().strip_prefix('#')?.trim_start();
    let rest = body.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    let end = line.len() - line.trim_end_matches(['\n', '\r']).len();
    let rest = &rest[..rest.len() - end.min(rest.len())];
    // The old value is the shortest start of the rest that reads as one.
    let cuts = rest
        .char_indices()
        .filter(|&(i, c)| c.is_whitespace() && i > 0 && !rest[..i].trim().is_empty())
        .map(|(i, _)| i)
        .chain([rest.len()]);
    let cut = cuts
        .into_iter()
        .find(|&i| format!("k = {}", &rest[..i]).parse::<DocumentMut>().is_ok())?;
    let note = rest[cut..].trim();
    let setting = format!("{key} = {}", value.to_string().trim());
    let note = match note {
        "" => String::new(),
        n if n.starts_with('#') => n.to_owned(),
        n => format!("# {n}"),
    };
    // The note keeps its column, as far as the new value leaves room.
    let column = line.len() - end - rest[cut..].trim_start().len();
    let out = match note.is_empty() {
        true => setting,
        false => format!(
            "{setting:<w$} {note}",
            w = column.max(setting.len() + 1) - 1
        ),
    };
    Some(format!("{out}{}", &line[line.len() - end..]))
}

/// Add `name` at the end of a list: on a line of its own, indented as the
/// last entry is, if the list has one entry a line; after the comments that
/// follow the last entry, which are its own.
fn push_on_own_line(a: &mut Array, name: &str) {
    let text = |r: Option<&RawString>| r.and_then(RawString::as_str).unwrap_or("").to_owned();
    let last = a
        .get(a.len().wrapping_sub(1))
        .map(|v| text(v.decor().prefix()));
    let Some((_, indent)) = last.as_deref().and_then(|p| p.rsplit_once('\n')) else {
        a.push(name);
        return;
    };
    let indent = indent.to_owned();
    let trailing = text(Some(a.trailing()));
    // The comments after the last entry stay with it; the list's end keeps
    // its own line.
    let (comments, end) = match trailing.rsplit_once('\n') {
        Some((c, end)) => (format!("{c}\n"), format!("\n{end}")),
        None => (format!("{trailing}\n"), "\n".to_owned()),
    };
    a.push(name);
    let new = a.len() - 1;
    a.get_mut(new)
        .unwrap()
        .decor_mut()
        .set_prefix(format!("{comments}{indent}"));
    a.set_trailing(end);
    a.set_trailing_comma(true);
}

/// Take entry `i` out of a list, with the comment on its own line, and keep
/// the comments before it. In TOML's layout an entry's prefix holds the end
/// of the line before it and any comment lines between, and the next
/// entry's prefix (or the list's end) starts with the end of its own line.
fn remove_keeping_comments(a: &mut Array, i: usize) {
    let text = |r: Option<&RawString>| r.and_then(RawString::as_str).unwrap_or("").to_owned();
    // What follows the first line: that line belonged to the entry taken out.
    let after_line = |s: &str| s.split_once('\n').map_or(s, |(_, r)| r).to_owned();
    let gone = a.remove(i);
    let before = text(gone.decor().prefix());
    let keep = match before.rsplit_once('\n') {
        Some((lines, _)) => format!("{lines}\n"),
        None => String::new(),
    };
    match a.get_mut(i) {
        Some(next) => {
            let p = text(next.decor().prefix());
            let p = if keep.is_empty() { p } else { after_line(&p) };
            next.decor_mut().set_prefix(format!("{keep}{p}"));
        }
        None => {
            let t = text(Some(a.trailing()));
            let t = if keep.is_empty() { t } else { after_line(&t) };
            a.set_trailing(format!("{keep}{t}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_what_it_sets() {
        let src = "# Kitchen\nname = \"k\"  # by the pass\nline_pitch_dots = 24 # measured\nquirks = [\n  \"a\",   # one\n  \"b\",\n]\n\n[codepages]\ncp437 = 0\n";
        let mut f = SettingsFile::parse(Path::new("k.toml"), src).unwrap();
        f.set("line_pitch_dots", 30);
        f.set("has_cutter", false);
        f.set_in_list("quirks", "b", false);
        f.set_in_list("lacks", "page mode", true);
        let want = "# Kitchen\nname = \"k\"  # by the pass\nline_pitch_dots = 30 # measured\nquirks = [\n  \"a\",   # one\n]\n\nhas_cutter = false\nlacks = [\"page mode\"]\n\n[codepages]\ncp437 = 0\n";
        assert_eq!(f.text(), want);
    }

    /// A value the file lacks goes on its own, after a blank line, before
    /// the first table: not under the comment above the last value.
    #[test]
    fn adds_values_apart_from_the_comments_above_others() {
        let src = "name = \"k\"\n\n# It garbles turned text.\nquirks = [\"esc_v_sizes_garbled\"]\n\n# Its code pages.\n[codepages]\ncp437 = 0\n";
        let mut f = SettingsFile::parse(Path::new("k.toml"), src).unwrap();
        f.set("has_cutter", false);
        f.set("line_pitch_dots", 30);
        let want = "name = \"k\"\n\n# It garbles turned text.\nquirks = [\"esc_v_sizes_garbled\"]\n\nhas_cutter = false\nline_pitch_dots = 30\n\n# Its code pages.\n[codepages]\ncp437 = 0\n";
        assert_eq!(f.text(), want);
        // A file with no values yet starts with them.
        let mut f = SettingsFile::parse(Path::new("k.toml"), "[codepages]\ncp437 = 0\n").unwrap();
        f.set("has_cutter", false);
        assert_eq!(f.text(), "has_cutter = false\n[codepages]\ncp437 = 0\n");
    }

    /// A setting the file has commented out is set on its own line,
    /// uncommented, never added a second time.
    #[test]
    fn sets_a_commented_out_value_in_place() {
        let src = "name = \"k\"\n# Troubleshooting tests set these:\n# bar_shave_dots = 1          T6\n# feed_before_cut_mm = 3.0    T9\n#   smallest_text_mm = 2.1\n# name2 = \"a b\"  # quoted\n\n[codepages]\n# raster_font = \"spleen\"\ncp437 = 0\n";
        let mut f = SettingsFile::parse(Path::new("k.toml"), src).unwrap();
        f.set("feed_before_cut_mm", 4.0);
        f.set("smallest_text_mm", 1.5);
        f.set("bar_shave_dots", 12345678901_i64);
        // A comment past the first table isn't a top-level setting: it's
        // added, with the other values.
        f.set("raster_font", "spleen");
        let want = "name = \"k\"\n# Troubleshooting tests set these:\nbar_shave_dots = 12345678901  # T6\nfeed_before_cut_mm = 4.0      # T9\nsmallest_text_mm = 1.5\n\nraster_font = \"spleen\"\n# name2 = \"a b\"  # quoted\n\n[codepages]\n# raster_font = \"spleen\"\ncp437 = 0\n";
        assert_eq!(f.text(), want);
        // Set again, it's the value now there that changes.
        f.set("feed_before_cut_mm", 5.0);
        assert!(
            f.text().contains("feed_before_cut_mm = 5.0      # T9\n"),
            "{}",
            f.text()
        );
        assert_eq!(f.text().matches("feed_before_cut_mm").count(), 1);
        // A quoted value with a space in it, and a comment of its own.
        let mut f =
            SettingsFile::parse(Path::new("k.toml"), "# name = \"a b\"  # quoted\n").unwrap();
        f.set("name", "c");
        assert_eq!(f.text(), "name = \"c\"      # quoted\n");
    }

    /// A file with CR LF line ends (as Notepad writes) keeps them, on the
    /// lines changed and added as on the rest.
    #[test]
    fn keeps_crlf_line_ends() {
        let src = "name = \"k\"\r\nnative_qr = false   # T1\r\n# feed_before_cut_mm = 3.0    T9\r\nquirks = [\r\n  \"a\",\r\n]\r\n\r\n[codepages]\r\ncp437 = 0\r\n";
        let mut f = SettingsFile::parse(Path::new("k.toml"), src).unwrap();
        f.set("native_qr", true);
        f.set("feed_before_cut_mm", 4.0);
        f.set("has_cutter", false);
        f.set_in_list("quirks", "b", true);
        let want = "name = \"k\"\r\nnative_qr = true    # T1\r\nfeed_before_cut_mm = 4.0      # T9\r\nquirks = [\r\n  \"a\",\r\n  \"b\",\r\n]\r\n\r\nhas_cutter = false\r\n\r\n[codepages]\r\ncp437 = 0\r\n";
        assert_eq!(f.text(), want);
        // An LF file stays LF.
        let mut f = SettingsFile::parse(Path::new("k.toml"), "a = 1\n").unwrap();
        f.set("b", 2);
        assert!(!f.text().contains('\r'), "{:?}", f.text());
    }

    /// A changed value's comment keeps its column: the spaces before it
    /// make up the difference, never fewer than one.
    #[test]
    fn keeps_the_comment_column() {
        let src =
            "native_qr = false   # T1\nnative_barcode = true # T2\nwidth_dots = 576 # paper\n";
        let mut f = SettingsFile::parse(Path::new("k.toml"), src).unwrap();
        f.set("native_qr", true);
        f.set("native_barcode", false);
        f.set("width_dots", 384);
        let want =
            "native_qr = true    # T1\nnative_barcode = false # T2\nwidth_dots = 384 # paper\n";
        assert_eq!(f.text(), want);
        f.set("native_qr", false);
        assert!(f.text().starts_with("native_qr = false   # T1\n"));
    }

    #[test]
    fn lists_keep_one_entry_a_line() {
        let src = "quirks = [\n  \"a\",   # one\n  \"b\", # two,\n        # on two lines\n]\nlacks = [\"x\"]\n";
        let mut f = SettingsFile::parse(Path::new("k.toml"), src).unwrap();
        f.set_in_list("quirks", "c", true);
        f.set_in_list("lacks", "y", true);
        let want = "quirks = [\n  \"a\",   # one\n  \"b\", # two,\n        # on two lines\n  \"c\",\n]\nlacks = [\"x\", \"y\"]\n";
        assert_eq!(f.text(), want);
        // Taking it out again gives back the file as it was.
        f.set_in_list("quirks", "c", false);
        f.set_in_list("lacks", "y", false);
        assert_eq!(f.text(), src);
    }
}

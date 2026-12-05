//! Rewriting `[logos]` in a printer settings file, for `chit logo`. Only the entries changed are touched: the rest of the
//! file (comments, order, spacing) stays as it was.

use toml_edit::{InlineTable, Item, Table, Value};

use super::Key;
pub use crate::settings::edit::SettingsFile;

/// What an uploaded logo's entry says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub file: String,
    pub dither: Option<String>,
    pub width: Option<String>,
    pub inverse: bool,
}

impl SettingsFile {
    fn logos(&mut self) -> &mut Table {
        let item = self
            .doc
            .entry("logos")
            .or_insert_with(|| Item::Table(Table::new()));
        item.as_table_mut()
            .expect("`[logos]` was read as a table when the settings loaded")
    }

    /// Write a logo's entry: a plain path when that says it all, else an
    /// inline table. Replaces any entry with that key.
    pub(crate) fn set_logo(&mut self, key: Key, e: &Entry) {
        let value = if e.dither.is_none() && e.width.is_none() && !e.inverse {
            Value::from(e.file.as_str())
        } else {
            let mut t = InlineTable::new();
            t.insert("file", e.file.as_str().into());
            if let Some(d) = &e.dither {
                t.insert("dither", d.as_str().into());
            }
            if let Some(w) = &e.width {
                t.insert("width", w.as_str().into());
            }
            if e.inverse {
                t.insert("inverse", true.into());
            }
            Value::InlineTable(t)
        };
        let k = key.to_string();
        let logos = self.logos();
        match logos.get_mut(&k).and_then(Item::as_value_mut) {
            // Keep the comment after the old entry.
            Some(old) => {
                let decor = old.decor().clone();
                *old = value;
                *old.decor_mut() = decor;
            }
            None => {
                logos.insert(&k, Item::Value(value));
            }
        }
    }

    /// Mark an entry held or not: `stored = false`, or no `stored`.
    pub fn set_logo_stored(&mut self, key: Key, stored: bool) {
        let k = key.to_string();
        let Some(v) = self.logos().get_mut(&k).and_then(Item::as_value_mut) else {
            return;
        };
        let decor = v.decor().clone();
        let mut t = match v {
            Value::String(s) => InlineTable::from_iter([("file", Value::from(s.value().as_str()))]),
            Value::InlineTable(t) => t.clone(),
            _ => return,
        };
        if stored {
            t.remove("stored");
        } else {
            t.insert("stored", false.into());
        }
        t.fmt();
        *v = if t.len() == 1 && t.contains_key("file") {
            t.get("file").unwrap().clone()
        } else {
            Value::InlineTable(t)
        };
        *v.decor_mut() = decor;
    }

    /// Take an entry out.
    pub fn remove_logo(&mut self, key: Key) {
        self.logos().remove(&key.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const SRC: &str = "# Kitchen printer\nname = \"kitchen\"   # by the pass\n\n[logos]\n# the shop's\nA1 = \"logos/shop.png\"  # the big one\n1 = { file = \"old.png\" }\n\n[codepages]\ncp437 = 0\n";

    #[test]
    fn keeps_the_rest_of_the_file() {
        let mut f = SettingsFile::parse(Path::new("k.toml"), SRC).unwrap();
        f.set_logo(
            Key::Code(*b"B2"),
            &Entry {
                file: "logos/stamp.png".into(),
                width: Some("40mm".into()),
                ..Entry::default()
            },
        );
        f.set_logo_stored(Key::Number(1), false);
        f.set_logo(
            Key::Code(*b"A1"),
            &Entry {
                file: "logos/shop2.png".into(),
                ..Entry::default()
            },
        );
        let want = "# Kitchen printer\nname = \"kitchen\"   # by the pass\n\n[logos]\n# the shop's\nA1 = \"logos/shop2.png\"  # the big one\n1 = { file = \"old.png\", stored = false }\nB2 = { file = \"logos/stamp.png\", width = \"40mm\" }\n\n[codepages]\ncp437 = 0\n";
        assert_eq!(f.text(), want);
        f.set_logo_stored(Key::Number(1), true);
        f.remove_logo(Key::Code(*b"B2"));
        assert!(f.text().contains("1 = \"old.png\"\n"), "{}", f.text());
        assert!(!f.text().contains("B2"));
    }

    #[test]
    fn adds_the_table_if_missing() {
        let mut f = SettingsFile::parse(Path::new("k.toml"), "name = \"k\"\n").unwrap();
        f.set_logo(
            Key::Code(*b"A1"),
            &Entry {
                file: "a.png".into(),
                ..Entry::default()
            },
        );
        assert_eq!(f.text(), "name = \"k\"\n\n[logos]\nA1 = \"a.png\"\n");
    }
}

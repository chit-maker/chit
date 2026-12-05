# Hyphenation dictionaries

`en-gb.standard.bincode` is the British English dictionary shipped with the
[`hyphenation`](https://crates.io/crates/hyphenation) crate, version 0.8.4
(`dictionaries/en-gb.standard.bincode`), copied here unchanged so it can be
embedded without the crate's `embed_all` feature (about 6 MB of every
language). It's in that crate's own serialised format, so it has to be
re-copied if the crate's major version changes.

It's compiled from `hyph-en-gb.tex` in the TeX `hyph-utf8` package (patterns
by Dominik Wujastyk and Graham Toal), which is under the MIT licence, as its
header says. The crate itself is MIT or Apache-2.0.

US English (`en`, `en-us`) comes from the crate's `embed_en-us` feature.

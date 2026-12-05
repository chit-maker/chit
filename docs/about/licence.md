# Licence

Chit is MIT licensed; see `LICENSE` in the repository. Some files bundled with it keep their own licences:

- **Fonts:** the SIL Open Font Licence for Noto, Iosevka and the example fonts, BSD for Spleen. See `fonts/README.md` and the licence files next to the fonts in `crates/chit/fonts/`.
- **The British English hyphenation dictionary,** `crates/chit/hyphenation/en-gb.standard.bincode`: from the `hyphenation` crate (MIT or Apache-2.0), compiled from the hyph-utf8 patterns by Dominik Wujastyk and Graham Toal (MIT).
- **Mermaid,** `docs/mermaid.min.js`, which draws the book's diagrams: MIT, with the libraries it bundles under the licences noted in the file.
- **`docs/mermaid-init.js`,** from mdbook-mermaid: MPL-2.0.
- **The demo's editor,** `crates/chit-wasm/demo/editor.bundle.js`: CodeMirror and Lezer, with their small helpers (style-mod, w3c-keyname, crelt), all MIT.

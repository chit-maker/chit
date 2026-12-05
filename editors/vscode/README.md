# chit for VS Code

Highlighting for chit, the small language for thermal receipt printers: files ending `.chit` open as chit, with tags, their names, options, values, `$parameters`, escapes and `{-- comments --}` coloured by whatever theme you use. Toggle Block Comment (⇧⌥A) writes `{-- --}`, and typing `{` adds its `}`.

It's highlighting only: no checking or preview yet. For those, `chit check` and `chit preview`.

## Install

It isn't on the Marketplace. Build it and install the file:

```
cd editors/vscode
npm run package                                  # writes chit-0.5.0.vsix
code --install-extension chit-0.5.0.vsix
```

Reload the window if a `.chit` file was already open.

## The grammar

`syntaxes/chit.tmLanguage.json` follows chit's reader (`crates/chit/src/syntax.rs`): a `{` is a tag when its `}` comes before another `{`, skipping quoted values; otherwise it's text. Its test (`crates/chit-wasm/editor/tests/textmate.test.mjs`, run by `npm test` there and by `cargo test`) tokenises every chit in the repo with VS Code's own engine and compares the result with what the reader finds. It differs in one way: TextMate reads a line at a time, so a tag that runs on to the next line (the reader allows it) shows as text.

| Scope | What |
|---|---|
| `comment.block.chit` | `{-- … --}`, `{— … —}` |
| `punctuation.definition.tag.begin.chit`, `.end.chit` | a tag's `{` and `}` |
| `punctuation.definition.tag.chit` | the `/` of `{/name}` and `{name/}` |
| `entity.name.tag.chit` | the tag's name |
| `entity.other.attribute-name.chit` | the key of `key=value` |
| `keyword.operator.assignment.chit` | `=` |
| `string.quoted.double.chit` | `"a quoted value"` |
| `support.constant.property-value.chit` | a bare value or word |
| `variable.other.chit` | `$name` in a tag, and `{$name}` in text |
| `constant.character.escape.chit` | `\{`, and `\\` before a tag |
| `meta.tag.chit` | the whole tag |

MIT, as chit is.

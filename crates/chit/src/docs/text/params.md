## Names and values

- **A name** is letters (any script), digits, `_`, `-` and `.`: `name`, `first-name`, `order_no`, `café`, `2nd`. No spaces: `{params "first name"}` declares a name no `{$…}` can use. Names are case-sensitive: `Name` isn't `name`.
- **Using one:** `{$name}` in text; `$name` as an option's value inside a tag (`{box title=$name}`).
- **A default** follows `=`: `role=Volunteer`. Quote it for spaces: `event="Trivia Night"`, with `\"` for a quote and `\\` for a backslash inside. Everything after the first `=` is the default, so `a=b=c` defaults to `b=c`. No default means it must be given.
- **For a few blanks:** parameters fill in values in a chit that otherwise stays the same. For more (a row per item, a part only some printouts have), generate the chit with your templating language: see [Templates](../guide/templates.md).
- **A value** is printed as plain text, whatever it holds: a value of `{bold}Hi{/bold}` prints those characters, so data from elsewhere can't change the chit. Clean data from outside first with `clean()`, which keeps its first line without printer commands or direction controls. Prefer parameters for outside data; a program that builds chit as text instead should pass the data through `escape()` (Rust `chit::escape`, the browser build's `chit.escape`), which returns chit that prints exactly that text. It keeps its lines: a line break in it (`\n` or `\r\n`) breaks the line where `{$name}` is in text, as [`{br}`](br.md) does, so an address can come as one value. In an option's value there's no line to break, so it's a space there, with a warning.
- **Its direction stays in it.** In text, a value with right-to-left letters or direction marks in it is isolated (between FSI and PDI, which print nothing), so it can't move what's beside it: a Hebrew name doesn't pull the price after it to its left, and a name ending in a right-to-left override (RLO) doesn't print that price backwards. An override in a value (RLO, LRO, or the embeddings RLE and LRE) can still turn the value's own text, so it's a `direction-override` warning, where the value is first used. A line that's only a value still runs the value's way under `{dir=auto}`; beside text of the chit's own, that text decides (see [`dir`](dir.md#direction-marks)).
- **Deciding a file, a URL or raw bytes,** a value can say which file `{image $logo}` or `{include $part}` reads, or give `{raw $bytes}` its bytes, unless the caller refuses that (`--safe`, `--no-param-sources`): then each is a `param-refused` error, and nothing is read or sent. A value printed as text is always fine. A macro's parameter given a value is that value, except in `{import $styles}`: an import is read before the chit, so its file comes from a `{params}` value, never a macro's parameter. A value that names no file, or one that isn't there, is an `include-missing` error at the value, unless the tag says `missing=ignore`. See [Security](../security.md).
- **On the command line,** `--param name=value` splits at the first `=`; quote the whole thing for spaces (`--param "event=Quiz Night"`), and in bash or zsh `$'…'` gives a line break: `--param $'addr=12 Smith St\nDarwin'`. Values given for names the chit doesn't declare are still available as `{$name}`.

## Example

A name badge, saved as `badge.chit`. `name` must be given; `role` and `event` have defaults.

```chit
{{chit}}
```

Give the values on the command line, once for each:

```
chit preview badge.chit{{flags}} -o badge.png
```

`event` wasn't given, so it's the default. What prints:

![The badge: Jordan Example, Quizmaster, a dashed rule, Trivia Night](images/params-example.png)

Leave out `name` and `chit check` reports a `missing-required` error saying it has no default and wasn't supplied. The same values can come from the library (`Options.params`), the browser build (`compile(src, { params })`), or the proxy, as JSON in an `FS $` header: see [The proxy protocol](../proxy.md).

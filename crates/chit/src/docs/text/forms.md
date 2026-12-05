<!-- The language's own forms, beyond the tags, read by `chit docs` for the reference, summary.html and
language.md. Each is a `### ` heading with the form in code, a paragraph saying what it is, a `**Takes:**`
paragraph if it takes anything, and an example with «» round the part it shows. -->

## Syntax

### `FS { 1 … FS }`

The envelope: a chit block inside any ESC/POS stream. `1` is the language version. Everything outside it passes through untouched, and the printer's state is put back after it.

```chit
ESC @  …the POS app's own bytes…
«FS { 1»
{center}{big}Order 117{/big}{/center}
«FS }»
GS V 0
```

### `{tag} {/tag} /}`

A tag is a name in braces, with options after it: `key=value`, a value with spaces in quotes (`title="Table 4"`), and a list as `a|b|c`. A block, such as `{box}`, holds what's up to its closing tag (`{/box}`); an item, such as `{leader}`, stands alone. Any tag can close itself with `/}`. The braces can be changed: see [Changing the tag markers](syntax.md#changing-the-tag-markers).

```chit
«{box» border=double title=«"Table 4"»«}»
Flat white«{leader}»4.50
«{/box}»
«{def heading center big bold/}»
«{heading}»Thank you!«{/heading}»
```

### `{-- … --}`

A comment. It can span lines, and a line holding only a comment prints nothing. `{— … —}` works too, since phones turn `--` into a dash.

```chit
«{-- House style for Corner Cafe --}»
{def heading center big bold/}
```

### `\{  {lb}`

A literal `{`. A backslash is special only just before a brace, so `C:\Users` needs nothing; `{lb}` is for where a backslash is awkward to type. A `}` on its own prints as typed.

```chit
Type «\{»name} or «{lb}»name}
→ Type {name} or {name}
```

## Definitions

### `{def name/}`

A style: a bundle of modes. Its closing tag puts all of them back.

```chit
«{def heading center big bold/}»
{heading}TRAVEL ITINERARY{/heading}
```

### `{def name}…{/def}`

Content, with parameters. One with no default must be given. The body is sealed, like a block's, so nothing it changes leaks out.

**Takes:** `name` (must be given) or `name=default`; used as `$name` inside a tag and `{$name}` in text

```chit
«{def stop x label}»
  {draw circle x=«$x» y=40% r=2.5mm}
  {draw text x=«$x» y=90% align=center text=«$label»/}
«{/def}»
{canvas height=14mm}
{stop x=15% label=DRW/}
{stop x=50% label=ASP/}
{stop x=85% label=SYD/}
{/canvas}
```

### `&body`

The parameter that takes what's between the opening and closing tags. You name it. Without one, a macro takes no body; `&body=` makes it optional.

```chit
{def card title «&body»}
  {box border=rounded title=$title}«{$body}»{/box}
{/def}
{card title=Course}Diploma of Theology{/card}
```

### `{params}`

The chit's own parameters, filled by whoever sends it: `--param name=Jo`, `Options.params`, or an `FS $` header to the proxy.

**Takes:** `name` (must be given) or `name=default`

```chit
«{params name role=Volunteer}»
{center}{big}«{$name}»{/big}{/center}
```

### `{include}`

Another chit's content, here. It sees the modes and parameters, and its definitions come along. Paths are relative to the including chit, and the caller says what may be read (`--files`, `--safe`).

**Takes:** a file, or `a.chit|b.chit` for the first found; `missing=ignore` if it's optional; `context=none` to start without the caller's modes and parameters; `syntax=default` for the usual markers

```chit
«{include header.chit»«}»
{include footer.chit «missing=ignore»}
```

### `{import}`

Only another chit's definitions, printing nothing: a house style shared by every chit. Your own definitions win.

**Takes:** a file, `missing=ignore` and `syntax=default`, as `{include}` does; `as=hs` to name its definitions `hs.…`; `only=a|b` to take just those

```chit
«{import house.chit as=hs}»
{hs.card title=Course}…{/hs.card}
```

# Comments and escaping

A `{` starts a tag, so chit needs a way to print one, and a way to leave notes that don't print. When a template language writes your chits and uses braces itself, chit's markers can change.

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/escaping.chit}}
```

</div>
<div class="chit-out">

![Soup of the day with dots to 9.50; Type {name} or {name} to print a brace; A } on its own prints as typed, as does C:\Menu](examples/escaping.png)

</div>
</div>

## Comments

- **`{-- … --}`** is a comment. It prints nothing, and can run over several lines.
- **A line holding only a comment** prints nothing, not even a blank line. A comment inside a line leaves the rest of the line as it was.
- **`{— … —}`** works too, since phones and word processors turn `--` into a dash.
- **A comment never closed** is an error, `unterminated-comment` (C019), at where it opens.

## A literal brace

- **`\{`** prints `{`. A backslash is special only just before a brace, so `C:\Menu` needs nothing.
- **`{lb}`** prints `{` too, for where a backslash is awkward: in a shell, or in a language that treats backslashes itself.
- **A `}` on its own** prints as typed.

**Values you pass in are never tags.** A [`{params}`](../reference/params.md) value prints exactly as given, braces and all, so a customer called `{cut}` doesn't cut the paper. A program that builds chit as text, rather than passing values, escapes each piece of outside data with `escape()`: Rust `chit::escape(text, &opts.delimiters)`, Python `c.escape(text)`, the browser build's `chit.escape(text)`. It returns chit that prints exactly that text. Clean it first: see [Data from outside](templates.md#data-from-outside).

## Changing the tag markers

Jinja, Handlebars, Go templates and Mustache use braces themselves, so a template that writes a chit clashes with chit's own. Give chit other markers with `--tags`, and the two stay apart:

```chit
{# A Jinja template that writes a chit, with chit's markers set to << >> #}
<<center>><<big>><<bold>>{{ shop.name }}<</bold>><</big>><</center>>
{% for item in order.items %}
{{ item.name }}<<leader>>{{ item.price }}
{% endfor %}
<<rule>>
<<cut>>
```

```
chit print receipt.chit --tags '<< >>' --to 192.168.1.100:9100
```

The tags mean the same; only the markers change. Comments become `<<-- … -->>` and a literal opener `\<<`. `--escape '~'` changes the backslash too, for a template language that treats it specially: then `~<<` prints `<<`.

- **Give the same markers to every command** that reads the chit: `check`, `explain`, `preview`, `compile`, `print`, and `serve` for every block it receives.
- **In a program:** Rust `Delimiters::parse(Some("<< >>"), Some("~"))`, Python `Chit(tags="<< >>", escape="~")`, the browser build `new Chit({ tags: "<< >>", escape: "~" })`. `escape()` then uses the same markers.
- **Included and imported files** are read with the same markers, unless `{include … syntax=default}` says they use the default ones.

[Changing the tag markers](../reference/syntax.md#changing-the-tag-markers) has the rules for which markers chit accepts.

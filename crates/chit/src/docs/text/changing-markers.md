### Changing the tag markers

Chit's markers are `{` and `}`. When chit is written by a template language that uses braces itself (Jinja,
Handlebars, Go templates, Mustache), the two clash. Give chit other markers and they don't: the
tags mean the same, only how they're written changes.

```chit
{# A Jinja template that writes a chit, with chit's markers set to << >> #}
<<center>><<big>><<bold>>{{ shop.name }}<</bold>><</big>><</center>>
{% for item in order.items %}
{{ item.name }}<<leader>>{{ item.price }}
{% endfor %}
<<rule>>
<<cut>>
```

What follows the markers:

| | Default | With `<< >>` |
|---|---|---|
| A tag, and its closing tag | `{bold}` `{/bold}` | `<<bold>>` `<</bold>>` |
| Closing itself | `{item name=Tea/}` | `<<item name=Tea/>>` |
| A comment | `{-- … --}` | `<<-- … -->>` |
| A parameter in text | `{$name}` | `<<$name>>` |
| A literal opener | `\{` | `\<<` |

The escape, `\`, can change too, for a template language that treats backslashes specially: with
`--escape '~'`, `~<<` prints `<<`.

**On the command line,** give the same markers to every command that reads the chit:

```
chit check receipt.chit --tags '<< >>'
chit compile receipt.chit --tags '<< >>' -o receipt.bin
chit serve --tags '<< >>' --to kitchen:9100        # the proxy: every block it receives
```

A chit written with another escape needs it everywhere too: `--tags '<< >>' --escape '~'` on each command.

**In a program:** Rust `Options { delimiters: Delimiters::parse(Some("<< >>"), Some("~"))?, .. }`; the
browser build `new Chit({ tags: "<< >>", escape: "~" })`. `escape()` uses the same markers, so data
pasted into such a chit stays plain text.

**Rules:** the markers are two words, the opener and the closer, so a chit reads only one way:
they differ, neither is inside the other, and neither holds `"`. The escape (given, or `\`) isn't a
marker, inside one or holding one, and doesn't overlap the opener where they meet (`~<` or `<~`
with `<<`). Markers that break a rule are refused before anything is read. Files a chit includes or imports are read with the same markers unless
`{include … syntax=default}` says they use the default ones.

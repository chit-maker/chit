# Templates

**No loops or conditions, on purpose.** A chit describes one printout. Generate it with the templating you already use, such as Jinja in Python, Handlebars or a template literal in JavaScript, ERB in Ruby or a Go template, for example one row per order line. For simple cases, `{params}` fills a few values in a stored chit, and `{def}` and `{include}` reuse pieces. If your templating uses `{`, `--tags '<< >>'` changes chit's delimiters.

## Parameters for blanks, templating for the rest

**`{params}` is for filling in a few blanks** in a chit that otherwise stays the same: the name on a badge, an order number, a table. A value always prints as plain text, never as tags, so it can't change the layout around it.

**When you want more than blanks,** such as a row for each item, a section only some orders have, or a word that's bold only sometimes, don't stretch parameters to do it: generate the chit with your templating language. Your program writes plain chit, one line per item, and chit lays out whatever it's given. That's what chit is for; parameters are a convenience for the simple case.

## Data from outside

**Anything you didn't write is where trouble comes from:** a customer's name, a note, a field from a web form. It may be written to make the receipt lie (a name with a line break adds a line that looks like the receipt's own `TOTAL 0.00`), or to send the printer commands. Whichever way you fill the chit:

- **Clean it** with `clean(text, max)`: its first line only, no printer commands or direction controls, at most `max` characters. Spaces are kept as typed. For free text such as a note, where a later line matters, ask for every line joined instead.
- **Keep `max` below the room it has on its line,** so it can't wrap onto a line of its own.
- **Keep it from becoming tags:** a parameter does this by itself; text you build into a chit goes through `escape()` too (Rust `chit::escape`, the browser build's `chit.escape`).
- **Better still, check it when it's entered.** A name or a phone number has a shape: refuse input that doesn't fit, rather than tidy it up and print it. `clean` is the safety net, not the check.

For example, a loyalty card prints `Name: {$name}`, and someone types this as their name, with the printer's bytes for bold around the last line:

```python
name = "John Doh\n10/10 tokens.\n\x1bE\x01Bonus Free Coffee\x1bE\x00\n"
```

Given as it is, chit drops the printer bytes (with a warning, so they can't turn bold on), but the line breaks stay, and the card prints three lines:

```
Name: John Doh
10/10 tokens.
EBonus Free CoffeeE
```

`c.clean(name, 32)` keeps the first line, so the card prints `Name: John Doh` and nothing of the rest. Had it been a note, cleaned with every line joined, it would be one line that can't pass for the card's own: `John Doh 10/10 tokens. EBonus Fr`, cut at 32. The stray `E` is what's left of the bold command: a plain letter, harmless.

In Rust, building chit as text:

```
let line = format!("{{bold}}{}{{/bold}}", chit::escape(&chit::clean(&name, 32), &Delimiters::default()));
```

The proxy can keep templates as files and fill them from values a program sends: see [The proxy protocol](../proxy.md).

Each form, with what it takes and an example, is in the reference: [`{def}`](../reference/def.md), [`{params}`](../reference/params.md), [`{include}`](../reference/include.md) and [`{import}`](../reference/import.md).

## A worked example

A café prints a pickup ticket for each takeaway order. The layout never changes; the name and the order number do. Keep the layout as a file, `pickup.chit`, with its blanks declared at the top:

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/pickup.chit}}
```

</div>
<div class="chit-out">

![117 in very large bold type, Jordan large below it, Takeaway · 19:05, a rule, and a wrapped line asking the customer to wait](examples/pickup.png)

</div>
</div>

- **`{params name order where=Takeaway}`** declares three values. `name` and `order` must be given; `where` is `Takeaway` unless it's given too.
- **`{$order}`** prints a value where it's written, in the modes in force there.
- **`{now}`** is the time the ticket is made, not a value: chit fills it in.

From the command line, give each value with `--param`. Look first, then print:

```
chit preview pickup.chit --param name=Jordan --param order=117 -o pickup.png
chit print pickup.chit --param name=Jordan --param order=117 --to 192.168.1.100:9100
```

A value left out is an error that names it. The rest of the ticket still prints, without the number, unless you give `--strict`, which refuses to print a chit with errors: worth it for a ticket that's no use without its number.

```
chit print pickup.chit --param name=Jordan --strict --to 192.168.1.100:9100
```

```text
error[C006 missing-required]: parameter `order` has no default and wasn't supplied
  --> pickup.chit:1:1
  help: supply it, e.g. `chit compile --param order=…`, or give it a default: `order=…`
```

Nothing is sent, and `chit print` exits with 1.

From a program, pass the values as a dictionary, cleaned as above. In Python:

```python
import pathlib
import chit

c = chit.Chit(printer=pathlib.Path("printer.toml"))
out = c.compile_file("pickup.chit", params={
    "name": c.clean(order.customer, 20),
    "order": str(order.number),
})
```

`c.params(src)` (`chit.params` in the browser build, `chit::params` in Rust) lists the values a chit declares, with their defaults, to build a form from. Through [the proxy](../proxy.md), the till sends just the values and `{include pickup.chit}`, and the proxy fills in the layout it keeps.

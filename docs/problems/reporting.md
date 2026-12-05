# How problems are reported

Every problem has a level (error, warning or hint), a [code](../reference/diagnostic-codes.md) that never changes meaning, the place in the source, and usually a hint on how to fix it. Chit never changes what was written without saying so.

- `chit check` lists them; `--hints` shows hints too.
- `--strict` refuses to print on errors, `--strictest` on warnings too. Going over a [limit](../security.md#limits) refuses the job whatever the strictness.
- `--format json` gives the same as data, for editors and tools: an array of objects with `level`, `code`, `name`, `message`, `help`, `file`, `line`, `column`, `offset` and `more`. The Python and browser packages' `problems` are the same.

A job reports at most 20 problems of each code. After them comes one line, `and 80 more C012`, at the highest level of those it stands for; in JSON its `more` is that number (0 on every other problem), so the true count is the problems with `more` 0 plus the sum of `more`. `chit check`'s totals count them all.

What a problem shows of the source is kept short and harmless to print: a quote in a message (between backticks) and the line under the caret are cut to 80 characters, with `…`, and control characters and direction controls are shown as escapes (`\x1b`, `\u{202e}`), in the terminal, `chit serve`'s log and JSON alike.

## What each level means for printing

| Level | Means | Prints |
|---|---|---|
| **error** | Chit couldn't do what was written: an unknown tag, a block left open, a value that must be given and wasn't. | The rest of the chit, without what's wrong. `--strict` or `--strictest` refuses the whole job instead. |
| **warning** | Chit printed something, but not quite what was written: a size rounded, a title cut to fit, a dashed rule printed as `-`. The printout isn't what you wrote. | Everything, with the change. `--strictest` refuses the whole job instead. |
| **hint** | Worth knowing; nothing was changed. `chit check` shows hints only with `--hints`. | Everything. Never refuses. |

Two kinds of problem refuse the whole job whatever the strictness: going over a [paper limit](../security.md#paper-limits), and the [engine's guards](../security.md#the-engines-guards) (C065 to C073). Nothing of the job is printed. In a stream (`chit filter`, `chit serve`) only that chit block is refused; the bytes round it go through.

Fix every error and warning before printing, or know why one is fine. `chit check` exits with 1 when there's an error; `chit compile` and `chit print` exit with 1 when the job is refused, and write or send nothing.

## An error

`order.chit`:

```chit
{cetner}Hello{/center}
Flat white{leader}4.50
```

```text
error[C001 unknown-tag]: unknown tag `cetner`
  --> order.chit:1:1
  |
1 | {cetner}Hello{/center}
  | ^
  help: did you mean `center`?
warning[C003 mismatched-close]: `{/center}` closes nothing
  --> order.chit:1:14
  |
1 | {cetner}Hello{/center}
  |              ^
  help: there's no open `{center}` here
1 error, 1 warning
```

By default this prints `Hello` at the left, then the second line: the unknown tag is left out and the rest goes on. With `--strict`, nothing prints:

```
chit print order.chit --strict --to 192.168.1.100:9100
```

## A warning

`total.chit`:

```chit
{size=2.5x}TOTAL{/size}
```

```text
warning[C082 inexact]: size `2.5x` needs an outline font: this font prints only whole sizes, so it prints at `3x`
  --> total.chit:1:1
  |
1 | {size=2.5x}TOTAL{/size}
  | ^
  help: use a font from the printer settings' `[fonts]` for a fractional size, or a whole size like `2x`
0 errors, 1 warning
```

It prints, at `3x`. Under `--strictest` it doesn't.

## A hint

`raw.chit`:

```chit
{raw 1b 45 01}Bold?
```

```text
hint[C023 raw-effects]: chit doesn't track what raw bytes do; settings they change may affect what follows
  --> raw.chit:1:1
  |
1 | {raw 1b 45 01}Bold?
  | ^
0 errors, 0 warnings
```

`chit check --hints` shows it; the totals count only errors and warnings.

## Over a limit

`feed.chit`:

```chit
Order 117
{feed 600mm}
{cut}
```

```text
error[C067 feed-too-long]: this feed is 600 mm, over its limit of 500 mm: nothing is printed
  --> feed.chit:2:7
  |
2 | {feed 600mm}
  |       ^
  help: if that's meant, raise the limit: `feed = "600mm"` in the printer settings' `[limits]`, or `--limit feed=600mm`
1 error, 0 warnings
```

Nothing prints, `--strict` or not: a typo shouldn't feed metres of paper. If it's meant, raise the limit for the run, `--limit feed=1000mm`, or for the printer in its settings' [`[limits]`](../printers/settings.md#limits).

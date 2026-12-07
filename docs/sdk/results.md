# Results as data

A front end, an editor or a print service wants what chit found as data, not as text to read: the bytes, the preview, the problems, and which lines print natively and why. Chit gives them in one shape, from the command, Rust, Python and JavaScript alike.

| | Command | Rust | Python | Browser |
|---|---|---|---|---|
| The plan | `chit explain --format json` | `chit::explain_json(src, &opts)`, or `out.plan` | `out.plan` | `out.plan` |
| Everything from one compile | `chit compile --format json` | `out.to_json(&opts.printer)` | `out.to_json()` | `chit.compile(src)` |

## The plan

```
chit explain menu.chit --format json
```

```json
{
  "version": "0.6.1",
  "plan": [
    {
      "how": "native",
      "what": "Flat white..................................4.50",
      "why": "",
      "kind": "text",
      "reasons": [],
      "file": "menu.chit",
      "line": 1,
      "column": 1
    },
    {
      "how": "raster",
      "what": "Banana bread................................6.50",
      "why": "italic",
      "kind": "text",
      "reasons": [{ "code": "italic", "text": "italic" }],
      "file": "menu.chit",
      "line": 2,
      "column": 1
    },
    {
      "how": "raster",
      "what": "QR code",
      "why": "the settings don't say the printer makes its own QR codes (`native_qr`)",
      "kind": "qr",
      "reasons": [{ "code": "no-native-code", "text": "the settings don't say the printer makes its own QR codes (`native_qr`)" }],
      "file": "menu.chit",
      "line": 3,
      "column": 1
    },
    { "how": "native", "what": "cut", "why": "", "kind": "cut", "reasons": [], "file": "menu.chit", "line": 4, "column": 1 }
  ]
}
```

`plan` has a step for each line, picture, code, feed, cut and `{raw}`, in the order they print: what `chit explain` lists, one line each.

| Field | | |
|---|---|---|
| `how` | string | `"native"` (the printer's own text, barcodes, QR codes, stored logos) or `"raster"` (drawn as a picture). |
| `what` | string | The line's text as written, or what it is: `"picture 576x30 dots"`, `"QR code"`, `"feed 16 dots"`. |
| `why` | string | The reasons as one sentence, as `chit explain` prints them; `""` when there are none. For people. |
| `kind` | string | `"text"` (a line), `"picture"`, `"qr"`, `"barcode"`, `"logo"`, `"feed"`, `"cut"` or `"raw"`. |
| `reasons` | array | Why it prints as it does, first to last: each `{ code, text }`. For programs: match on `code`, show `text`. |
| `file`, `line`, `column` | | Where it was written, as a [problem](../problems/reporting.md) gives it, so a step and a problem on the same line meet. `line` is 0 when it isn't known (a feed). |

A reason's `code` is one of the [plan reasons](../reference/plan-reasons.md) and never changes meaning; its `text` has the particulars: `outline-font` says `"font display is an outline font"`, `missing-character` names the character. A drawn line's first reason is why it's drawn; reasons after it say more (`spacing`, `grown`). A native line can have reasons too: `defined-characters` for its icons, `code-page` for characters from another code page. Under `raster=never`, a line that needed drawing prints `native` with `degraded` first, then the reason it needed drawing:

```json
"why": "degraded: italic",
"reasons": [{ "code": "degraded", "text": "degraded" }, { "code": "italic", "text": "italic" }]
```

## Everything from one compile

```
chit compile menu.chit --format json -o menu.json
```

```json
{
  "version": "0.6.1",
  "bytes": "GzMeRmxhdCB3aGl0ZS4uLi4u…",
  "png": "iVBORw0KGgoAAAANSUhEUgAA…",
  "problems": [],
  "plan": [ … ],
  "refused": false,
  "asked": []
}
```

| Field | | |
|---|---|---|
| `version` | string | The interpreter's version. |
| `bytes` | string | The ESC/POS, base64: what `chit compile` writes. Empty when the job is refused. |
| `png` | string | The preview of those bytes, base64: what `chit preview` draws. |
| `problems` | array | Each as `chit check --format json` gives it: `{ level, code, name, message, help, file, line, column, offset, more }`. |
| `plan` | array | Each step as [above](#the-plan). |
| `refused` | boolean | Nothing was printed: `--strict` or `--strictest` refused it, or a [paper limit](../security.md#paper-limits). The command then exits 1, the JSON written all the same. |
| `asked` | array | Where in `bytes` the chit asks for the printer's status (`{status}`), for a program that sends the bytes to tell the printer's answer from other replies. |

The command writes one JSON object rather than a folder of files: one compile gives all four, a program reads it from a pipe in one go, and the four can't come from different runs. The bytes and the picture are base64, as JSON has no bytes. Its problems are in the JSON and not also on stderr; hints are in it only with `--hints`, as with `chit check`. `--reset` puts `ESC @` at the start of `bytes`, and `asked` counts it.

## From Rust

```rust
let out = chit::compile(src, &opts);
for step in &out.plan {
    // step.how, step.kind, step.what, step.at (a Span), step.why()
    for r in &step.reasons {
        if r.cause == chit::causes::OUTLINE_FONT {
            println!("line {}: {}", step.at.line, r.text);
        }
    }
}
let json = out.to_json(&opts.printer); // as `chit compile --format json`
let plan = chit::explain_json(src, &opts); // as `chit explain --format json`
```

`Step::to_json()` gives one step's object, `out.png(&printer)` the preview, and `chit::compiled_json` builds the whole object from its parts. `chit::causes::ALL` lists every reason's cause: its `code` and what it means.

## From Python

```python
out = c.compile(src, name="menu.chit")
for step in out.plan:
    if step.how == "raster":
        print(step.line, step.what, [r.code for r in step.reasons])
out.refused       # True when nothing was printed
out.to_json()     # as `chit compile --format json --hints` writes it
```

Each step is a `chit.Step`, its reasons `chit.Reason`s (`code`, `text`): see [Python](python.md#the-api).

## From the browser

`chit.compile(src)` returns the same fields, `bytes` and `png` as `Uint8Array`s rather than base64, and `listing` besides: see [JavaScript and TypeScript](web.md#chitcompilesrc-options). Each of its `plan` steps is the object above.

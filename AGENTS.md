# Working with chit

For anyone, person or agent, who uses chit to print or finds something wrong with it. Read the part you need before starting.

Chit is a small language for thermal receipt printers and the engine that turns it into the right ESC/POS for the printer in hand. The book in `docs/` (start at `docs/overview.md`, or `mdbook build docs` for the site) has the whole of it; this file is how to work with it.

## Using chit

### Writing a chit

- **Look things up, don't guess.** `docs/language.md` is the whole language on one page of plain Markdown, to read or search: every tag and option, the modes, built-ins, units, settings and problem codes. Each tag's full page, with examples and pictures, is in `docs/reference/`; `docs/summary.html` is the one-page version for people. A tag or option that isn't in them doesn't exist.
- **One chit is one printout.** Chit has no loops or conditions, on purpose: generate the chit with whatever templating you already have, one line per item. For a few values in a stored chit, use `{params}`.
- **Think in the printer's width.** An 80 mm printer is 576 dots, 48 characters of `mono` at `1x`, 24 at `{big}`. Long text wraps; `{leader}` fills to the right edge.
- **Native is clearest; images are fine.** Text in the printer's font, its box characters, barcodes and QR codes print natively, most reliably and crisply. Outline fonts, emoji, drawings, pictures and turned blocks are drawn as images: nearly as fast (9 to 14% longer, timed on one printer), though a long, picture-heavy job can pause while data arrives. Use them where they look better.

### Before anything prints

Always, in this order:

```
chit check --format json order.chit     # problems, with positions and hints
chit explain order.chit                 # which lines are native, which are images, and why
chit preview order.chit -o order.png    # look at it
```

- **Look at the preview.** It's drawn from the same bytes the printer gets, so what's wrong there is wrong on paper. Give `--printer myprinter.toml` so it follows that printer's behaviour.
- **Fix every error and warning,** or say why one is fine. Chit never changes what you wrote without a warning, so a warning means the printout isn't what you wrote.
- **Print only when the person has seen the preview and said so.** Paper, and someone's printer, are theirs. `chit print order.chit --to host:9100`.

### Things that change a printer, not just print on it

Never send these without the person's explicit go-ahead, each time:

- **Storing logos** (`chit logo upload`, `FS q`, `GS ( L`): writes the printer's flash memory, which wears. Once, when setting a printer up.
- **Printer settings commands** from a maker's tools (network, DHCP, density, factory reset): they're undocumented, and a wrong one can leave a printer unreachable.
- **`{raw}` bytes** you haven't checked: they go straight to the printer.

Defined characters (`ESC &`, used for icons) live in the printer's working memory, not flash: chit sends them with every job.

## Reporting a bug

Search the project's [GitHub issues](https://github.com/chit-maker/chit/issues), open and closed, first: it may already be known, or fixed. If not, create an issue. A good one lets someone reproduce it without your printer:

- **The chit**, cut down to the smallest that still shows the problem.
- **The printer settings file** (`--printer …toml`), or say there was none.
- **`chit --version`**, and the operating system.
- **What chit said:** `chit check --format json`, `chit explain`, and the preview PNG.
- **For a printer problem:** the printer's make and model, the bytes (`chit compile x.chit -o x.bin`), and a photo of the paper next to the preview. Say which part differs.
- **What you expected,** and why (a line in the reference, Epson's manual, another printer).

Printers get things wrong too. If the bytes are right by the manual and the printer prints something else, that's a printer quirk, not a chit bug: report it the same way, with the photo, so it can be recorded in that printer's settings.

## Asking for a feature

Search the [GitHub issues](https://github.com/chit-maker/chit/issues), open and closed, for it first: it may be planned, done, or decided against with the reason. If you can't find it, create an issue: what you want to print, a chit showing how you'd like to write it, and a picture or sketch of the paper you're after.

## Changing chit

Before changing chit (code, tests, docs or scripts), read [CONTRIBUTING.md](CONTRIBUTING.md), all of it: the rules, the checks and the traps.

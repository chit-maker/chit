# Changes

Each release of chit, newest first. The release pages on GitHub start with the release's entry from here.

## Unreleased

### Fixed

- **`chit serve` can't be stopped by a crafted print job.** serde_json goes to 1.0.157, which fixes [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html): crafted JSON in a job's block header could overflow the stack and stop the proxy. Its two other advisories ([RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html), [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html)) don't touch anything chit does. serde goes to 1.0.230, as 1.0.229 was withdrawn.

## 0.6.2

### Fixed

- **The npm packages are published with the release.** 0.6.1 reached GitHub, Homebrew and PyPI but not npm; `@chit-maker/chit` and `chit-maker` go from 0.6.0 to 0.6.2.

## 0.6.1

### Added

- **Chit for JavaScript and TypeScript on npm.** `npm install @chit-maker/chit` gives the same engine as the `chit` command, in Node 22 or newer and in the browser through Vite, webpack or esbuild, with TypeScript types. In Node it's ready on import; in a page, `await init()` loads it once. See the book's [JavaScript and TypeScript](https://chit-maker.github.io/chit/sdk/web.html) page.

## 0.6.0

### Added

- **A playground in the browser** at <https://chit-maker.github.io/chit/play/>: write a chit and see the printout, the problems and the plan as you type, with nothing to install. **Share** puts the chit and its printer settings in a link, and every chit in the book has a button that opens it there, the book's examples with their own settings and files.
- **The `chit` command from PyPI.** The `chit-maker` package brings the `chit` command, so `uv tool install chit-maker` installs it, and `uvx --from chit-maker chit` runs it without installing. It is the same command as the binary, run through Python.

### Changed

- **Text is shaped with harfrust** in place of rustybuzz, which is no longer maintained. Printouts are unchanged.
- **Dates and time zones come from jiff** in place of chrono, which is no longer maintained.
- **`{now format=…}` takes only the codes in its reference's table:** `%Y %y %m %b %B %d %a %A %j %V %H %I %M %S %p %P %z %Z %%`, and `-` on the number codes (`%-d`, `%-m`, `%-H`, `%-I`, `%-j`). Any other code, such as `%e`, `%F`, `%T`, `%c`, `%f` or `%s`, and flags such as `%^a`, `%_d` or `%5d`, is now an error that prints nothing, as `%Q` always was.
- **The time zone data for `{now tz=…}` is newer** (tzdb 2026f, was 2025b), so zones whose rules have changed since, such as `America/Vancouver`, print their current times.
- **`now` and `--now` take more forms:** any date, time and offset in RFC 3339 or ISO 8601, such as `2026-11-23 19:05Z`, `2026-11-23T19:05:00+0930`, or an offset with seconds as Python gives for some zones. A time without an offset, or a date without a time, is still refused, with a message that says what's missing.
- **For Rust programs, `Options.now` is a `chit::Time`** in place of a chrono `DateTime`: make one with `Time::parse` (the text `--now` takes), `Time::now()` or `Time::from_unix_millis`.

## 0.5.0

Pleased to put chit out into the world.

Receipt printers are cheap now, so I bought one, and went looking for a way to print on it: a shopping list, the day's weather, a stock price. What I found was either raw ESC/POS or plain text with a few styles. I wanted real layout: tables, boxes, columns that line up, pictures, and any language. And I wanted my agents to write it, because they're good at producing structured text and fixing their own mistakes, provided the tool tells them clearly what's wrong.

Nothing out there suited that, so I wrote my own, and it grew:

- **a small language** for what the paper should look like;
- **an engine** that knows what each printer can do;
- **a preview** drawn from the exact bytes the printer gets;
- **checks** that say what's wrong and how to fix it.

It comes as a command, a Rust library, a Python package, and in the browser.

**[The book](https://chit-maker.github.io/chit/)** · **[Install](https://chit-maker.github.io/chit/start/install.html)** · **[PyPI](https://pypi.org/project/chit-maker/)**

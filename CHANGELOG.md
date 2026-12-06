# Changes

Each release of chit, newest first. The release pages on GitHub start with the release's entry from here.

## Unreleased

### Added

- **The `chit` command from PyPI.** The `chit-maker` package brings the `chit` command, so `uv tool install chit-maker` installs it, and `uvx --from chit-maker chit` runs it without installing. It is the same command as the binary, run through Python.

### Changed

- **Text is shaped with harfrust** in place of rustybuzz, which is no longer maintained. Printouts are unchanged.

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

<p align="center"><img src="docs/brand/chitty-blink.svg" alt="Chitty, chit's mascot: a torn-off receipt slip with a smiling face and red cheeks, blinking" width="140"></p>

# chit

**Plain text in, beautiful receipts out.** Written by you or your agent, for ESC/POS receipt printers.

- **See it before you print:** a preview image made from the exact bytes the printer gets, so what you see is what prints. Chit warns you, rather than quietly changing what you wrote.
- **Checks built in:** problems found before printing, with the line and a fix, easy for an agent to read and act on.
- **Every language and emoji,** even on printers whose fonts have none of them.
- **Plenty to print:** boxes, tables, barcodes, QR codes, drawings, icons, pictures, turned text and templates.
- **Crisp and quick:** the printer's own fonts and codes wherever possible, pictures only where needed.
- **Works around printers' quirks:** a settings file says what yours gets wrong, and chit adjusts.
- **Runs anywhere:** a command for macOS, Linux and Windows, and libraries for Rust, Python and JavaScript (Node and the browser), all printing the same bytes. Prints over the network, USB or serial.
- **Works with apps you already have:** chit can sit between a till app and its printer, with no change to the app.
- **Safe with untrusted input:** a chit from a stranger can't harm the printer or your machine.

<p align="center"><img src="docs/readme/sushi.png" alt="The printed receipt: 寿司 in large type, SUSHI KAZU, three items with dotted leaders, the total, a QR code and ありがとうございました" width="300"></p>

Written as:

```chit
{center}{size=4x}寿司{/size}
{font=display}{big}{bold}SUSHI KAZU{/bold}{/big}
Table 7 · Friday 7:05pm{/font}{/center}
{rule thick}
サーモン Salmon nigiri ×2{leader}9.00
まぐろ Tuna maki{leader}7.50
味噌汁 Miso soup{leader}4.00
{rule dashed}
{big}{bold}TOTAL{leader}20.50{/bold}{/big}

{center}{qr https://example.com/kazu}
ありがとうございました{/center}
{cut}
```

Lines in plain Latin text, like the total, print in the printer's own font, and the QR code is the printer's own too. Lines with Japanese or the display face are drawn as images, in fonts named in the printer settings ([`docs/readme/printer.toml`](docs/readme/printer.toml)); `chit explain` lists which is which, and why.

## Examples

A receipt printer is cheap, quick and quiet, and great for small printouts: chits. These four come from a home assistant that prints what you ask it for.

<p align="center">
<a href="docs/examples/shopping.md"><img src="docs/readme/shopping.png" alt="A shopping list in a rounded box: five items with checkboxes and the count" width="200"></a>
<a href="docs/examples/todo.md"><img src="docs/readme/todo.png" alt="A to-do as a sticky note pinned at the top: Put out the bins" width="200"></a>
<a href="docs/examples/forecast.md"><img src="docs/readme/forecast.png" alt="A weather forecast: today large with emoji, then the days ahead" width="200"></a>
<a href="docs/examples/stock.md"><img src="docs/readme/stock.png" alt="A share price: Chitty as the logo, the price, a month's chart and figures" width="200"></a>
</p>

## Try it

**[Try chit in your browser](https://chit-maker.github.io/chit/play/)**, with nothing to install: write a chit and see the printout as you type.

Then install the `chit` command:

```
# macOS and Linux
curl -LsSf https://github.com/chit-maker/chit/releases/latest/download/chit-installer.sh | sh

# Windows (PowerShell)
powershell -c "irm https://github.com/chit-maker/chit/releases/latest/download/chit-installer.ps1 | iex"

# Homebrew
brew install chit-maker/tap/chit

# uv (or pipx), from PyPI
uv tool install chit-maker
```

Then:

```
chit preview menu.chit -o menu.png          # what it will look like
chit explain menu.chit                      # which lines are native, which are images, and why
chit print menu.chit --to 192.168.1.100:9100
```

[Install](docs/start/install.md) has the other ways, building from source among them, and what each system can print to. The book walks through [your first chit](docs/start/first-chit.md).

## How it works

1. **Write a chit:** plain text with a few `{tags}`, by hand, from a script, or by an agent.
2. **Check it and see it:** `chit check` lists any problems, and `chit preview` draws the printout.
3. **Print it:** chit turns it into ESC/POS, the commands receipt printers understand, made to suit your printer. `chit print` sends them over the network or USB. Or take the bytes (`chit compile`, or the library in your app) and send them yourself.

Printers differ, and cheap ones get some commands wrong. `chit printer new` prints a few tests and writes a settings file for yours, and chit [works around](docs/reference/printers-that-get-things-wrong.md) what it gets wrong.

## Documentation

- **[The book](https://chit-maker.github.io/chit/)**, with everything: getting started, the guide, the reference (a page per tag, with examples), a page per command, and using chit in your app. Its source is in [`docs/`](docs/overview.md).
- **[chit, at a glance](https://chit-maker.github.io/chit/summary.html)**: the whole language on one page.
- **[The whole language, in plain Markdown](docs/language.md)**: the same with no pictures, for agents and for searching.
- **[For agents](AGENTS.md):** how to write, check and print a chit safely. Point your agent here.

## Bugs, features and contributing

Bugs and feature requests are [GitHub issues](https://github.com/chit-maker/chit/issues): search open and closed ones first, then create one. What a good report holds is in [AGENTS.md](AGENTS.md); how to change chit (where tests go, reviewing snapshots) is in [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

MIT, see [LICENSE](LICENSE). Some bundled fonts and files keep their own licences: [Licence](docs/about/licence.md) lists them.

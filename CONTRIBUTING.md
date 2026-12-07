# Contributing to chit

For anyone, person or agent, who changes chit: its code, tests, docs or scripts. Read all of it before starting. Using chit, reporting a bug and asking for a feature are in [AGENTS.md](AGENTS.md); the book in `docs/` (start at `docs/overview.md`) has the language and the engine themselves.

## Where things are

| | |
|---|---|
| `crates/chit` | The library: the parser, the planner (native or raster), the ESC/POS back end, the preview. Its public API is what `src/lib.rs` re-exports (compiling, the output, printer settings, the preview, escaping text), and the modules of its Cargo features: `send`, `serve`, `setup`, `logos` and `docs`, for the command (`Cargo.toml` says what each brings). Every other module is private to the crate. |
| `crates/chit/tests/` | Tests through the public API; `tests/inside/` holds those that reach inside the crate (every feature's chits against their snapshots, real-time commands, URLs, the generated pages), built into the library's own tests. |
| `crates/chit/src/features/<name>/` | One folder per feature: its code, its reference text (`<tag>.md`), `examples/` (shown in the reference), `tests/` and `snapshots/`. |
| `crates/chit/src/modes/<name>/` | One folder per mode with a reference page of its own (`dir`): the page's text, `examples/`, `tests/` and `snapshots/`. The mode itself is in `modes.rs`. |
| `crates/chit/src/docs/text/` | The fixed text of the generated pages: Markdown for the book, HTML for `summary.html`. `{{name}}` marks where `chit docs` fills in what it reads from the code. |
| `crates/chit-cli` | The `chit` command. |
| `crates/chit-py` | The Python package (`chit-maker`, imported as `chit`): PyO3 in `src/lib.rs`, the API in `python/chit/`. |
| `crates/chit-wasm` | The browser build (WebAssembly), its parity test, and the demo page with its editor, published beside the book as the playground (`just build wasm play` puts it together in `target/book/play`). `npm/` holds the npm package's entry points, types and README, `npm/alias/` the other name's, and `npm/test/` the type check's pinned TypeScript: `just build npm` makes `@chit-maker/chit` and `chit-maker` (which re-exports it) from them in `target/npm`. |
| `editors/vscode` | The VS Code extension: highlighting for `.chit` files. |
| `printers/` | Example printer settings to copy and edit. `crates/chit/tests/printers.rs` loads each. |
| `scripts/` | What `just` runs: a folder per part (`rust/`, `wasm/`, `npm/`, `python/`, `book/`, `play/`), a script per verb (`test.sh`), and `run.sh`, which runs a verb across parts. |
| `docs/brand/` | Chitty, the mascot, and the wordmark. The SVGs are the source; `just brand` makes the PNGs and the book's favicon (`docs/theme/`) from them. |
| `docs/` | The book (mdBook). The reference, command pages, sidebar, `summary.html` and `language.md` are generated, and so are the pictures of the hand-written pages' examples; the rest is written by hand. |

## How changes are made

- **Agree the design first.** Anything that changes the language, what chit sends, or how it behaves starts as an issue that says what and why, and is agreed before the code.
- **Nothing written is changed silently.** Whenever chit changes what was written (clamps, shrinks, drops, uses a default instead), it warns.
- **Each kind of problem has its own code** (`crates/chit/src/diag.rs`). A new problem takes the code for its kind, or a new one numbered on from the last, with a short name and a line for the reference. `bad-value` (C004) is only for a value an option can't take.
- **Chit never sends a real-time command inside data.** A printer acts on `10 04`, `10 05` and `10 14` wherever they come, even in a picture's bytes, and `emit` refuses a block that holds one. A new command that carries data must keep to this: `crates/chit/src/realtime.rs` says how each kind of data is handled, `tests/inside/realtime.rs` checks it.
- **[Printers that get things wrong](docs/reference/printers-that-get-things-wrong.md):** the settings record what a printer does (`quirks`, `lacks`, measurements), never what the writer wants. Chit's output works around a fault; the preview draws it and never corrects it. With nothing in the settings: a way that works on any printer if it's cheap, else Epson's documented behaviour.
- **Check on paper when you can.** A manual says what the maker meant; a test print says what the firmware does. Record what you found as the printer's settings (`quirks`, `lacks`, measurements), and in its issue.

## Working rules

- **Verify by running it.** If you say it works, you've run it and seen the output, the preview or the paper.
- **Only general features go into the crates,** with their own examples and tests.
- **Code comments say what the thing is** and why: never what it used to be. History goes in the commit message.
- **Never print, store logos or change a printer's settings** to test something without the printer owner's go-ahead (see [*Things that change a printer*](AGENTS.md#things-that-change-a-printer-not-just-print-on-it)).

## Running things

Build, test and lint through `just` (`just` lists the recipes); each calls a script in `scripts/`, the same locally and in CI. `just check` before a change is done (about a minute); `just check rust` or `just test python` for one part; `just snapshots` and `just docs` after an intended change; `just setup` if a tool seems missing.

On a pull request, CI runs `just check` on Linux, macOS and Windows, and a fast set of the Python package: the Linux x86-64 wheels, tested on the oldest and newest Python. Every platform's wheels, on every Python, run on `main`, and on a pull request that touches `crates/chit-py/`, `Cargo.lock` or the workflows; a maintainer can ask for them on any pull request with the `full-ci` label.

- **If a script fails for its own reasons** (a missing tool, a wrong path), fix the script rather than work round it, and say what you changed.
- **Never weaken a check to pass it.** Fix the code; loosening a check, or silencing a lint, is agreed first. An agreed exception is an `#[expect(lint, reason = "…")]` on the one item, never an `allow`: the reason says why, and the build fails once the lint no longer fires, so the exception goes when its cause does. Clippy enforces this (`allow_attributes` and `allow_attributes_without_reason` in `Cargo.toml`): an `allow`, or an exception without a reason, fails the build.
- **Keep functions short enough to follow.** Clippy fails on one over 150 lines (`clippy.toml`): split it by step, each named for what it does, never crammed. Too many arguments is the same: group the ones that go together in a small struct with named fields (`Rect { x, y, w, h }`, not a tuple).
- **A step you'll repeat becomes a script,** `scripts/<part>/<verb>.sh`, not a command in the docs.

## Tests

- `just check` lints and tests everything: clippy with no warnings, rustfmt, the docs current and no page left "To be written", `cargo test`, the browser build's parity test, the npm packages installed, compared with the command and type-checked, and the Python package's tests and ruff.
- **Where a test goes:** in the folder of the feature whose code you'd fix if it failed; problems across features (how blocks measure, nest or seal) in `crates/chit/tests/core/`. Never in two places. A Rust test file in `crates/chit/tests/` sees only the public API; one that needs more goes in `tests/inside/`.
- **The public API is a promise.** Keep a module private unless a program using chit needs it; make what a binding or the command needs public on purpose, through `src/lib.rs` or a feature's module, never by making a module public. A part only the command uses goes behind a feature, its dependencies optional. `cargo build -p chit --no-default-features` and `cargo doc -p chit --no-deps` must stay free of warnings.
- **Snapshots:** each example and test is compared with a listing of its bytes and a PNG of the printout. After an intended change, `just snapshots` rewrites those that changed. Review each one critically: the bytes are minimal, problems point at the right place with a useful hint, and the test does what its comment says.
- **Tests are only tests.** Making the docs from the code is a build (`just docs`), and checking they're current is a lint (`just lint book`).
- **If you change the language** (anything `crates/chit/src/syntax.rs` reads), regenerate the highlighting golden file and review its diff (`crates/chit/tests/syntax.rs` says how). Then make each highlighter agree: `crates/chit-wasm/editor/chit-language.js` (then `node build.js`), `docs/chit-highlight.js` and `editors/vscode/syntaxes/chit.tmLanguage.json`. `tools/check-grammars.sh` runs their tests; `crates/chit/tests/grammars.rs` says how `cargo test` does.
- **Adding or changing any `.chit` under `crates/` or `docs/`** also means regenerating the highlighting golden file: it covers every chit there, so the syntax test fails until you do.

## The Python package

`crates/chit-py` is a uv project: everything Python goes through uv (no pip, no plain venv). It isn't a default workspace member, so `cargo test` doesn't need Python; `just test python` and `just lint python` run its tests, ruff and clippy. By hand:

```
cd crates/chit-py
uv sync                                    # .venv, with the package built into it (rebuilt by `uv run` when the Rust changes)
uv run --isolated --python 3.11 pytest     # the oldest supported Python; also 3.14t, 3.15t (free-threaded)
uvx maturin build --release -i 3.11        # the abi3 wheel, in target/wheels
```

Its parity test compiles every chit `crates/chit-wasm/tests/parity.mjs` does, from the disk and from memory, and compares bytes, PNG and problems with `target/debug/chit`. Change the API in `python/chit/__init__.py`, its stub `__init__.pyi` and `docs/sdk/python.md` together. Support for a Python version follows CPython's own end of life.

## The reference pages

A tag's page is built from its code, its reference text and its `examples/`: the options table from each option's line, the opening from the top of `<tag>.md`, **At a glance** from `examples/glance.chit`, **Options in detail** from each option's `### name` under that heading in `<tag>.md` and an example named after it (`examples/pad.chit`), **Native or raster** from that section of `<tag>.md`, **In use** from the rest. `{box}` is the pattern. A mode's own page (`{dir}`) comes the same way from its `ModePage` in `src/modes/<name>/mod.rs`. Every claim is checked by running chit.

## The hand-written pages' examples

An example with a picture on a hand-written page is a chit in `docs/start` or `docs/guide/examples`, included with `{{#include examples/name.chit}}`; `chit docs` draws its `.png` beside it, and `just check` fails if the picture is stale or the chit has a warning. It's compiled as the parity tests compile it: with its own `name.toml` or the folder's `printer.toml`, the values in `name.json`, and a fixed time.

## Commits and the changelog

A commit's subject is its type and what changed, in plain words with no full stop:

```
feat: the chit command from PyPI, for uvx and uv tool install
fix: flush stdout before returning, so piped output isn't cut short
```

| Type | For | In the changelog |
|---|---|---|
| `feat` | something new people can use | Added |
| `fix` | something that was wrong | Fixed |
| `deps` | dependencies | Changed, if people notice |
| `docs` | the book, the README | only a large addition |
| `test` | tests and snapshots only | no |
| `ci` | workflows and release tooling | no |
| `chore` | tidying and refactoring | no |

A change that breaks old chits or old code adds `!` (`feat!:`), and its body says what breaks and why.

A change that people will notice adds its line to `CHANGELOG.md` in the same commit, under `## Unreleased` at the top, in **Added**, **Fixed** or **Changed**. The line is written for whoever reads the release page, not copied from the subject.

## Making a release

A release is a tag. `release.yml` (dist, set up in `dist-workspace.toml`) builds the `chit` command and its installers; `python.yml` builds the Python package and uploads it to PyPI; `npm.yml` builds the JavaScript packages, `@chit-maker/chit` and `chit-maker`, and publishes them to npm in the same way.

1. Bump `version` in `Cargo.toml`'s `[workspace.package]`, and in `CHANGELOG.md` rename `## Unreleased` to `## X.Y.Z` (the release page starts with that entry). `just check`, commit, and push to `main`.
2. Tag the commit `vX.Y.Z` (the same version) and push the tag. That's all: the release appears with the binaries and installers, the tap is updated, and the packages go to PyPI and npm. Each refuses a tag that doesn't match the version, isn't on `main`, or is already there.

If a build fails, fix the build and tag again. If a release turns out broken, fix it and release the next patch version.

## Traps that have cost time

- **Any change to an example, an option, a tag's `<tag>.md` or the pages' text (`crates/chit/src/docs/text/`) puts the docs out of date,** and `just check` fails. Run `just docs`; never edit `docs/reference/` by hand.
- **Renaming an example** leaves its old snapshots and its old picture in `docs/reference/images/`: delete both.
- **mdBook turns `README.md` into `index.html`** and breaks links to it, so the book turns that off (`docs/book.toml`). Diagrams need `mdbook-mermaid` on the path.
- **A printer may not do what Epson says** (one keeps defined characters after `ESC @`, for instance, where Epson's clears them). Test, then record it as a quirk.
- **Thermal heat spreads along the feed.** Bars that run across the paper print thicker and gaps close: turned barcodes need their bars shaved (`bar_shave_dots`).

## Code review checklist

What every change must meet: whoever writes it checks before asking for review, and whoever reviews it checks again.

- [ ] A change to the language, what chit sends, or how it behaves was agreed in an issue first.
- [ ] It was verified by running it: the output, the preview or the paper.
- [ ] `just check` passes.
- [ ] No function is over clippy's 150 lines (`clippy.toml`): a long one is split by step, each named for what it does, never crammed to fit.
- [ ] No lint is silenced and no check loosened without agreeing it first; an agreed exception is an `expect` with its reason, never an `allow`.
- [ ] Settings and switches are built only through `chit::Config` (`crates/chit/src/config.rs`), never in one binding.
- [ ] Each rule has one copy: no logic repeated between the library, the CLI, Python and the browser build, or between printing and the preview.
- [ ] Whatever changes what was written warns.
- [ ] Each problem has the code for its kind; `bad-value` (C004) is only for a value an option can't take.
- [ ] No real-time command can go out inside data (`crates/chit/src/realtime.rs`).
- [ ] A printer's faults are in its settings, worked around in chit's output, and drawn, not corrected, in the preview.
- [ ] Rust holds no long prose for the docs where Markdown would do.
- [ ] Code comments say what and why, never history.
- [ ] The docs carry no caveat that one of chit's own pages or outputs works only somewhere: a check makes sure it works.
- [ ] Each test is in the folder of the feature it tests, or `crates/chit/tests/core/`, and only once.
- [ ] Every changed snapshot was reviewed one by one, never accepted wholesale.
- [ ] Generated docs were rebuilt with `just docs`, not edited; a renamed example's old snapshots and picture are gone.
- [ ] A language change updated the highlighters; a Python API change updated `__init__.py`, `__init__.pyi` and `docs/sdk/python.md` together.

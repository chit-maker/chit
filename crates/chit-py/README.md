# chit-maker

Chit for Python. Chit is a small language for thermal receipt printers: you write the receipt as text with a few tags, and chit turns it into the right ESC/POS for your printer, with a picture of the printout to check first.

```
uv add chit-maker
```

Or with pip: `pip install chit-maker`.

Python 3.11 or newer. The package is `chit-maker`; you import it as `chit`.

```python
import chit
from pathlib import Path

# optional: your printer's settings
c = chit.Chit(printer=Path("printer.toml"))
out = c.compile("""{center}{big}{bold}Hello{/bold}{/big}{/center}
Flat white{leader}4.50
{cut}
""")

# what's wrong with the chit, if anything: never raised
out.problems
# the preview, drawn from the same bytes the printer gets
out.png
# the ESC/POS
out.bytes

# after you've looked at the preview
chit.send(out.bytes, "kitchen:9100")
```

- **The same engine as the `chit` command,** byte for byte: the same chit, settings, files and time give the same bytes, preview and problems.
- **Bytes stay bytes.** `out.bytes` is `bytes`, and `send` refuses `str`: text turned back into bytes breaks pictures and accented letters.
- **Parameters:** `c.params(src)` lists a chit's `{params}`, `c.compile(src, params={"name": "Jo"})` fills them, as plain text whatever they hold.
- **Files** from the disk (a settings file's fonts beside it, `{include}` from `base` or the chit's folder), or all in memory with `files={path: bytes}`.
- **Threads and asyncio:** a `Chit` is immutable and safe to share; compiling lets go of the GIL; `await c.compile_async(…)`, `await chit.send_async(…)`. Free-threaded Python (3.14t, 3.15t) is supported.
- **Pillow** is optional: `out.image()` gives a `PIL.Image`.
- **Typed:** full stubs.

The API in full, printer settings and fonts, sending, threads and async, and the wheels: the book's *Python* page (`docs/sdk/python.md` in the chit repository).

## Developing

```
cd crates/chit-py
# builds the package into .venv (needs Rust)
uv sync
uv run pytest
# another Python
uv run --isolated --python 3.11 pytest
# a wheel
uvx maturin build --release -i 3.11
```

## Licence

MIT. The bundled fonts keep their own licences (SIL Open Font Licence for Noto and Iosevka, BSD for Spleen).

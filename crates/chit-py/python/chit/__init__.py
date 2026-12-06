"""Chit: a small language for thermal receipt printers, compiled to ESC/POS.

    import chit
    c = chit.Chit()
    out = c.compile("{center}{big}Hello{/big}{/center}\\n{cut}")
    out.bytes      # the ESC/POS, as bytes
    out.png        # the preview, as PNG bytes
    out.problems   # what's wrong with the chit, if anything
    chit.send(out.bytes, "kitchen:9100")

It is the same engine as the `chit` command: the same chit, settings,
files and time give the same bytes, preview and problems. Problems in the
chit are results, never exceptions; `ChitError` is raised only when chit
is used wrongly (settings that don't read, bad tag markers, a bad `now`).
"""

from __future__ import annotations

import asyncio
import datetime as _dt
import json
import os
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any

from . import _chit
from ._chit import ChitError

if TYPE_CHECKING:
    from PIL import Image as _PILImage

__all__ = [
    "Chit",
    "ChitError",
    "Output",
    "Param",
    "Problem",
    "Reason",
    "Sent",
    "Step",
    "__version__",
    "send",
    "send_async",
]

__version__: str = _chit.VERSION

StrPath = str | os.PathLike[str]


@dataclass(frozen=True)
class Problem:
    """A problem in a chit, as `chit check --format json --hints` gives it."""

    level: str
    """`"error"`, `"warning"` or `"hint"`."""
    code: str
    """The problem's code, e.g. `"E0101"`."""
    name: str
    """The problem's name, e.g. `"unknown-tag"`."""
    message: str
    help: str | None
    """A hint at the fix, if there is one."""
    file: str | None
    """The file it's in: `None` for the chit itself (unless given a `name`), else an included file."""
    line: int
    column: int
    offset: int | None
    """Bytes from the start of the file, when known."""
    more: int = 0
    """On the line after a code's first 20 problems ("and 80 more C012"), how many more there were; 0 on any other."""

    def __str__(self) -> str:
        where = f"{self.file or '<chit>'}:{self.line}:{self.column}"
        return f"{where}: {self.level}: {self.message}"


@dataclass(frozen=True)
class Reason:
    """Why a step prints as it does: a code to match on, and the sentence."""

    code: str
    """What kind of reason, e.g. `"outline-font"`: a name that never changes meaning."""
    text: str
    """The particulars, as `chit explain` says them, e.g. `"font Inter is an outline font"`."""


@dataclass(frozen=True)
class Step:
    """One line of the plan, as `chit explain --format json` gives it."""

    how: str
    """`"native"` (the printer's own text, barcodes, QR codes) or `"raster"` (drawn as a picture)."""
    what: str
    why: str
    """The reasons as one sentence, as `chit explain` prints them; empty when there are none."""
    kind: str
    """`"text"`, `"picture"`, `"qr"`, `"barcode"`, `"logo"`, `"feed"`, `"cut"` or `"raw"`."""
    reasons: tuple[Reason, ...]
    file: str | None
    """Where it was written, as a problem gives it."""
    line: int
    """0 when not known."""
    column: int

    @classmethod
    def _from_json(cls, text: str) -> Step:
        d = json.loads(text)
        d["reasons"] = tuple(Reason(**r) for r in d["reasons"])
        return cls(**d)


@dataclass(frozen=True)
class Param:
    """A value a chit declares with `{params}`."""

    name: str
    default: str | None
    """`None` when the value must be given."""


class Output:
    """What a compile gives: the bytes, problems and plan, and the preview.

    `png` and `listing` are drawn from the bytes the first time they're asked for.
    """

    __slots__ = (
        "_engine",
        "_json",
        "_listing",
        "_png",
        "asked",
        "bytes",
        "plan",
        "problems",
        "refused",
        "replies",
    )

    bytes: bytes
    problems: list[Problem]
    plan: list[Step]
    asked: list[int]
    refused: bool
    replies: list[str]

    def __init__(
        self,
        engine: Any,
        data: bytes,
        problems: list[str],
        plan: list[str],
        asked: list[int],
        refused: bool,
        replies: list[str] | None = None,
    ) -> None:
        self._engine = engine
        self.bytes = data
        self.problems = [Problem(**json.loads(p)) for p in problems]
        self.plan = [Step._from_json(s) for s in plan]
        self.asked = asked
        self.refused = refused
        self.replies = replies or []
        self._json = (problems, plan)
        self._png: bytes | None = None
        self._listing: str | None = None

    @property
    def png(self) -> bytes:
        """The preview, as `chit preview` draws it: a PNG of what the printer prints from `bytes`."""
        png = self._png
        if png is None:
            png = self._png = self._engine.render(self.bytes)
        return png

    @property
    def listing(self) -> str:
        """The bytes as a readable list of commands, pictures summed up."""
        listing = self._listing
        if listing is None:
            listing = self._listing = self._engine.listing(self.bytes)
        return listing

    @property
    def errors(self) -> list[Problem]:
        """The problems that are errors."""
        return [p for p in self.problems if p.level == "error"]

    def to_json(self) -> str:
        """Everything as one JSON object, as `chit compile --format json --hints` writes it: the bytes and
        preview (each base64), the problems, the plan, `refused` and `asked`."""
        problems, plan = self._json
        return _chit.result_json(self.bytes, self.png, problems, plan, self.refused, self.asked)

    def image(self) -> _PILImage.Image:
        """The preview as a PIL image. Needs Pillow (`uv add pillow`, or `chit-maker[pillow]`)."""
        try:
            from PIL import Image
        except ImportError:
            raise ImportError(
                "Output.image() needs Pillow (uv add pillow, or pip install pillow); out.png is the PNG without it"
            ) from None
        import io

        img = Image.open(io.BytesIO(self.png))
        img.load()
        return img

    def __repr__(self) -> str:
        return f"<chit.Output {len(self.bytes)} bytes, {len(self.problems)} problems, {len(self.plan)} steps>"


def _bytes_like(data: Any, what: str) -> bytes:
    """`data` as bytes. Text is refused: ESC/POS is bytes, and text turned into bytes isn't the same bytes."""
    if isinstance(data, Output):
        return data.bytes
    if isinstance(data, bytes):
        return data
    if isinstance(data, (bytearray, memoryview)):
        return bytes(data)
    if isinstance(data, str):
        raise TypeError(
            f"{what} must be bytes, not str: ESC/POS is bytes, and encoding text changes them (use out.bytes)"
        )
    raise TypeError(f"{what} must be bytes, not {type(data).__name__}")


def _now(now: None | str | _dt.datetime) -> str | None:
    if now is None or isinstance(now, str):
        return now
    if isinstance(now, _dt.datetime):
        # A time without a zone is local time, as Python takes it.
        return (now if now.tzinfo is not None else now.astimezone()).isoformat()
    raise ChitError(f"now must be a datetime or a date-and-time string, not {type(now).__name__}")


class Chit:
    """A chit interpreter with its printer settings, files and time.

    Make one and reuse it. It never changes once made, so one can be shared
    by many threads; compiling lets go of the GIL.

    - `printer`: the printer settings, as TOML text (`str`), or a settings
      file (`pathlib.Path` or other path object), whose fonts and logos are
      found relative to its folder, as with `chit --printer`. Default: an
      80 mm printer, 576 dots, code page 437.
    - `files`: which files `{include}`, `{import}` and `{image}` may read.
      A list of folders, as `--files`: only files inside them (a relative
      path is looked for beside the chit, if that's inside one, then in each
      folder in order). `False` or `[]`: none. Or every file chit may read,
      `{path: bytes}`, instead of the disk (as the browser build takes
      them). Default: any file on the disk (none under `safe`).
    - `base`: the folder `{include}`, `{import}` and `{image}` read from.
      Default: the current directory (or the file's folder, for `compile_file`).
    - `now`: the time `{now}` prints: a `datetime`, or text with a date, time
      and offset (RFC 3339 or ISO 8601, such as `"2026-11-23T19:05:00+09:30"`).
      Default: the clock, at each compile.
    - `tags`, `escape`: other tag markers (`"<< >>"`, `"~"`), as `--tags` and `--escape`.
    - `urls`: allow `{image https://…}` to be fetched. Off by default. Under
      `safe`, public addresses only: never the machine itself or its network.
    - `safe`: for chits, or values, from people you don't trust, as `--safe`:
      no files, no `{raw}`, no URLs, and no parameter deciding which file,
      URL or raw bytes chit uses, unless the switch for one turns it back on. Files
      given as `{path: bytes}` stay readable: they're the ones you chose.
    - `raw`: allow `{raw}`, and `{drawer}`, `{beep}` and `{status}`, which
      send raw bytes. Default: yes (no under `safe`).
    - `param_sources`: let a parameter's value decide which file, URL or
      `{raw}` bytes chit uses (a value printed as text is always fine).
      Default: yes (no under `safe`).
    - `strict`, `strictest`: refuse to print a chit with errors (`strict`),
      or with errors or warnings (`strictest`), as `--strict` and
      `--strictest`: its output's `bytes` are then empty, and its problems
      say why. Default: neither, so a chit with problems prints the rest.
    - `encoding`: what chit files (`compile_file`) and the files they
      include are written in, when it isn't UTF-8 or UTF-16: a label such
      as `"windows-1252"`, `"cp1251"`, `"cp437"`, `"shift_jis"`, as
      `--encoding`. Default: found from the bytes, and a file that's
      neither is read as Windows-1252 with a warning. Text given to
      `compile` is already text, and printer settings are always found
      from their bytes.
    - `limits`: paper limits raised for this interpreter, as `--limit`:
      `{"job": "5000mm", "cuts": "40"}`. The limits are `job` (2 m of
      paper), `cuts` (20), `feed` (50 cm) and `picture` (1 m tall), lengths
      in `mm` or `dots`. Over one, a chit isn't printed: its `bytes` are
      empty, and its problems say which limit and how to raise it.
    """

    __slots__ = ("_engine",)

    def __init__(
        self,
        printer: None | str | os.PathLike[str] = None,
        files: Mapping[StrPath, bytes | bytearray | memoryview] | Sequence[StrPath] | bool | None = None,
        base: StrPath | None = None,
        now: None | str | _dt.datetime = None,
        tags: str | None = None,
        escape: str | None = None,
        urls: bool | None = None,
        encoding: str | None = None,
        safe: bool = False,
        raw: bool | None = None,
        param_sources: bool | None = None,
        strict: bool = False,
        strictest: bool = False,
        limits: Mapping[str, str] | None = None,
    ) -> None:
        toml = path = None
        if isinstance(printer, str):
            toml = printer
        elif isinstance(printer, os.PathLike):
            path = os.fspath(printer)
        elif isinstance(printer, bytes):
            raise ChitError(
                "printer must be the settings' TOML text (str) or a settings file's path (pathlib.Path), not bytes"
            )
        elif printer is not None:
            raise ChitError(f"printer must be TOML text or a path, not {type(printer).__name__}")
        mem = folders = None
        if files is None or files is True:
            pass
        elif files is False:
            folders = []
        elif isinstance(files, Mapping):
            mem = {os.fspath(k): _bytes_like(v, f"files[{k!r}]") for k, v in files.items()}
        elif isinstance(files, (str, bytes, os.PathLike)):
            raise ChitError(f"files takes a list of folders, not one: files=[{files!r}]")
        elif isinstance(files, Sequence):
            folders = [os.fspath(f) for f in files]
        else:
            raise ChitError(f"files must be a list of folders, {{path: bytes}} or False, not {type(files).__name__}")
        try:
            self._engine = _chit.Engine(
                printer_toml=toml,
                printer_path=path,
                files=mem,
                base=None if base is None else os.fspath(base),
                now=_now(now),
                tags=tags,
                escape=escape,
                urls=None if urls is None else bool(urls),
                encoding=encoding,
                safe=bool(safe),
                raw=None if raw is None else bool(raw),
                folders=folders,
                param_sources=None if param_sources is None else bool(param_sources),
                strict=bool(strict),
                strictest=bool(strictest),
                limits=None if limits is None else {str(k): str(v) for k, v in limits.items()},
            )
        except ChitError:
            if toml is not None and "\n" not in toml and toml.strip().endswith(".toml"):
                raise ChitError(
                    f"printer: {toml!r} isn't settings text; give a settings file as a path: Chit(printer=pathlib.Path({toml!r}))"
                ) from None
            raise

    def compile(self, src: str, params: Mapping[str, str] | None = None, name: str | None = None) -> Output:
        """Compile chit text. `params` are values for its `{params}`; `name` is the file name problems give."""
        if not isinstance(src, str):
            raise TypeError(f"src must be chit text (str), not {type(src).__name__}")
        return Output(self._engine, *self._engine.compile(src, _params(params), name))

    def compile_file(self, path: StrPath, params: Mapping[str, str] | None = None) -> Output:
        """Compile a chit file, as `chit compile` does: its files are read from its folder, and problems name it as given."""
        return Output(self._engine, *self._engine.compile_file(os.fspath(path), _params(params)))

    def filter(self, stream: bytes | bytearray | memoryview) -> Output:
        """A stream with chit blocks in it → plain ESC/POS, as `chit filter` (and the proxy) make it."""
        compiled, replies = self._engine.filter(_bytes_like(stream, "stream"))
        return Output(self._engine, *compiled, replies)

    def preview(self, escpos: bytes | bytearray | memoryview) -> bytes:
        """The preview PNG of any ESC/POS (chit blocks in it are compiled first)."""
        return self._engine.preview(_bytes_like(escpos, "escpos"))

    def params(self, src: str) -> list[Param]:
        """The values a chit declares with `{params}`, in order."""
        return [Param(n, d) for n, d in self._engine.params(src)]

    def escape(self, text: str) -> str:
        """`text` as chit that prints exactly that text. (`params` values don't need it.)"""
        return self._engine.escape(text)

    def clean(self, text: str, max: int, first_line: bool = True) -> str:
        """`text` as one line of at most `max` characters, without control or direction characters (RLO and the like).

        For outside data. Only the first line with anything on it is kept, for a one-line field such as a name;
        `first_line=False` joins every line with a space instead, for free text such as a note. Tabs become a space,
        spaces are kept, and a character is never cut in two. A program that builds chit as text `escape`s the result too.
        """
        if max < 0:
            raise ValueError("max must be 0 or more")
        return self._engine.clean(text, max, first_line)

    async def compile_async(self, src: str, params: Mapping[str, str] | None = None, name: str | None = None) -> Output:
        """`compile`, in a worker thread so the event loop runs on. The preview is drawn there too."""

        def work() -> Output:
            out = self.compile(src, params, name)
            out.png  # noqa: B018 - drawn here, off the loop
            return out

        return await asyncio.to_thread(work)

    async def compile_file_async(self, path: StrPath, params: Mapping[str, str] | None = None) -> Output:
        """`compile_file`, in a worker thread."""

        def work() -> Output:
            out = self.compile_file(path, params)
            out.png  # noqa: B018
            return out

        return await asyncio.to_thread(work)

    async def filter_async(self, stream: bytes | bytearray | memoryview) -> Output:
        """`filter`, in a worker thread."""
        return await asyncio.to_thread(self.filter, stream)

    async def preview_async(self, escpos: bytes | bytearray | memoryview) -> bytes:
        """`preview`, in a worker thread."""
        return await asyncio.to_thread(self.preview, escpos)

    @property
    def version(self) -> str:
        """The interpreter's version."""
        return _chit.VERSION

    @property
    def dots_per_mm(self) -> float:
        """Dots per millimetre on this printer (8 at 203 dpi), to show the preview at its real size."""
        return self._engine.dots_per_mm


def _params(params: Mapping[str, str] | None) -> dict[str, str] | None:
    if params is None:
        return None
    out = {}
    for k, v in params.items():
        if not isinstance(k, str) or not isinstance(v, str):
            raise TypeError(f"params must be str: str, not {type(k).__name__}: {type(v).__name__} (for {k!r})")
        out[k] = v
    return out


@dataclass(frozen=True)
class Sent:
    """What came back from a printer while `send` finished with it."""

    replies: bytes
    """Every byte the printer sent back (empty for a device file, which is write-only)."""
    note: str | None
    """What the replies nobody asked for say, as `chit print` warns: e.g. `"the printer sent 35 status bytes unasked: online, no errors; …"`. `None` if there were none."""
    unsent: int
    """Bytes of the job the operating system still hadn't sent when chit stopped waiting: more than 0 means the printer stopped taking the job (out of paper, stuck). Always 0 where it can't tell (not Linux, macOS or Windows)."""
    status: str | None = None
    """The printer's answer to the chit's `{status}`, as `chit print` says it: e.g. `"online, no errors"`. `None` if the chit didn't ask (only an `Output` sent says where it asks), or no answer came."""


def _check_wait(wait: float) -> None:
    if not (isinstance(wait, int | float) and 0 < wait < float("inf")):
        raise ValueError(f"wait must be a number of seconds more than 0, not {wait!r}")


def send(
    data: bytes | bytearray | memoryview | Output, to: str, timeout: float | None = 10.0, wait: float = 2.0
) -> Sent:
    """Send ESC/POS to a printer: `to` is `host:port` (TCP, e.g. `kitchen:9100`), a USB printer
    (`usb:0416:5011:83700000000`, on macOS and Windows) or a device file (`/dev/usb/lp0`).

    `data` must be bytes (or an `Output`); text is refused. `timeout` is in
    seconds, for connecting and for each write: the printer taking nothing
    more of the job for that long (`None`: no limit).

    It is `chit print`'s own sender: after the job it reads whatever the
    printer sends back until the printer closes, or has been quiet for
    `wait` seconds with the job all sent (60 s at most): closing a TCP
    connection with replies unread resets it, and can lose the end of the
    job. Returns what came back, as a `Sent`: given an `Output`, the
    printer's answer to the chit's `{status}` is its `status`, apart from
    replies nobody asked for. A port or `usb:` address that
    isn't written right raises `ValueError`; connection problems the
    `OSError` for them (refused, reset, timed out, no such printer).

    `to` is a file if it has no colon, or a file by that name exists, as
    for `chit print --to`. The file must already exist, and isn't emptied
    first: a mistyped device name raises `FileNotFoundError` rather than
    making a new file.
    """
    asked = data.asked if isinstance(data, Output) else []
    data = _bytes_like(data, "data")
    _check_wait(wait)
    replies, status, note, unsent = _chit.send(data, to, timeout, wait, asked)
    return Sent(replies, note, unsent, status)


async def send_async(
    data: bytes | bytearray | memoryview | Output, to: str, timeout: float | None = 10.0, wait: float = 2.0
) -> Sent:
    """`send`, in a worker thread: its arguments, result and errors are `send`'s.

    Cancelling the task stops waiting for it, but not the send: that
    finishes in its thread, as a printer may otherwise lose the end of the job.
    """
    if not isinstance(data, Output):
        data = _bytes_like(data, "data")
    _check_wait(wait)
    return await asyncio.to_thread(send, data, to, timeout, wait)

"""Chit: a small language for thermal receipt printers, compiled to ESC/POS."""

import datetime
import os
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import TypeAlias

from PIL import Image as _PILImage

__version__: str

_StrPath: TypeAlias = str | os.PathLike[str]
_Bytes: TypeAlias = bytes | bytearray | memoryview

class ChitError(Exception):
    """Chit was used wrongly: printer settings that don't read, bad tag markers, a bad `now`.
    Problems in the chit itself are never raised: they're in `Output.problems`."""

@dataclass(frozen=True)
class Problem:
    """A problem in a chit, as `chit check --format json --hints` gives it."""

    level: str
    """`"error"`, `"warning"` or `"hint"`."""
    code: str
    name: str
    message: str
    help: str | None
    file: str | None
    line: int
    column: int
    offset: int | None
    more: int = 0

@dataclass(frozen=True)
class Reason:
    """Why a step prints as it does: a code to match on, and the sentence."""

    code: str
    """What kind of reason, e.g. `"outline-font"`: a name that never changes meaning."""
    text: str
    """The particulars, as `chit explain` says them."""

@dataclass(frozen=True)
class Step:
    """One line of the plan, as `chit explain --format json` gives it."""

    how: str
    """`"native"` or `"raster"`."""
    what: str
    why: str
    """The reasons as one sentence, as `chit explain` prints them; empty when there are none."""
    kind: str
    """`"text"`, `"picture"`, `"qr"`, `"barcode"`, `"logo"`, `"feed"`, `"cut"` or `"raw"`."""
    reasons: tuple[Reason, ...]
    file: str | None
    line: int
    """0 when not known."""
    column: int

@dataclass(frozen=True)
class Param:
    """A value a chit declares with `{params}`; `default` is `None` when it must be given."""

    name: str
    default: str | None

class Output:
    """What a compile gives."""

    bytes: bytes
    """The ESC/POS, as `chit compile` writes it."""
    problems: list[Problem]
    plan: list[Step]
    asked: list[int]
    """Where in `bytes` the chit asks for the printer's status (`{status}`), for `send` to tell the answer apart."""
    refused: bool
    """Nothing was printed (`bytes` is empty): the strictness refused it, or a limit did."""
    replies: list[str]
    """`filter` only: the replies a proxy would send back for each block."""
    @property
    def png(self) -> bytes:
        """The preview PNG, as `chit preview` draws it (drawn on first use)."""
    @property
    def listing(self) -> str:
        """The bytes as a readable list of commands."""
    @property
    def errors(self) -> list[Problem]:
        """The problems that are errors."""
    def image(self) -> _PILImage.Image:
        """The preview as a PIL image; raises ImportError without Pillow."""
    def to_json(self) -> str:
        """Everything as one JSON object, as `chit compile --format json --hints` writes it."""

class Chit:
    """A chit interpreter with its printer settings, files and time. Immutable; safe to share between threads."""

    def __init__(
        self,
        printer: None | str | os.PathLike[str] = None,
        files: Mapping[_StrPath, _Bytes] | Sequence[_StrPath] | bool | None = None,
        base: _StrPath | None = None,
        now: None | str | datetime.datetime = None,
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
        """`files`: a list of folders (only files inside them), `False` (none), or `{path: bytes}` (these, from
        memory); default: any file. `safe`: for untrusted chits or values, as `--safe`: no files, no `{raw}`, no
        URLs, no parameter deciding which file, URL or raw bytes chit uses, unless `files`, `raw`, `urls` or `param_sources`
        turns that one back on (URLs then public addresses only). `strict`, `strictest`: no bytes for a chit with
        errors, or with errors or warnings, as `--strict` and `--strictest`. `limits`: paper limits raised, as
        `--limit`: `{"job": "5000mm"}`."""
    def compile(self, src: str, params: Mapping[str, str] | None = None, name: str | None = None) -> Output: ...
    def compile_file(self, path: _StrPath, params: Mapping[str, str] | None = None) -> Output: ...
    def filter(self, stream: _Bytes) -> Output: ...
    def preview(self, escpos: _Bytes) -> bytes: ...
    def params(self, src: str) -> list[Param]: ...
    def escape(self, text: str) -> str: ...
    def clean(self, text: str, max: int, first_line: bool = True) -> str: ...
    async def compile_async(
        self, src: str, params: Mapping[str, str] | None = None, name: str | None = None
    ) -> Output: ...
    async def compile_file_async(self, path: _StrPath, params: Mapping[str, str] | None = None) -> Output: ...
    async def filter_async(self, stream: _Bytes) -> Output: ...
    async def preview_async(self, escpos: _Bytes) -> bytes: ...
    @property
    def version(self) -> str: ...
    @property
    def dots_per_mm(self) -> float: ...

@dataclass(frozen=True)
class Sent:
    """What came back from a printer while `send` finished with it."""

    replies: bytes
    """Every byte the printer sent back (empty for a device file)."""
    note: str | None
    """What the replies nobody asked for say, as `chit print` warns; `None` if there were none."""
    unsent: int
    """Bytes of the job the OS still hadn't sent when chit stopped waiting (0 where it can't tell)."""
    status: str | None = None
    """The printer's answer to the chit's `{status}` (an `Output` sent), e.g. `"online, no errors"`; else `None`."""

def send(data: _Bytes | Output, to: str, timeout: float | None = 10.0, wait: float = 2.0) -> Sent:
    """Send ESC/POS to `host:port` (TCP), a USB printer (`usb:VVVV:PPPP[:SERIAL]`) or a device file. Refuses `str`.

    Then reads the printer's replies until it closes or has been quiet for `wait` seconds (60 s at most).
    `timeout` is for connecting and for the printer taking more of the job. A device file must already exist
    (`FileNotFoundError` if not), and isn't emptied first.
    """

async def send_async(data: _Bytes | Output, to: str, timeout: float | None = 10.0, wait: float = 2.0) -> Sent:
    """`send`, in a worker thread."""

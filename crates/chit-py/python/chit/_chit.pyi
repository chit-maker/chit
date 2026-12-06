# The native module. Use `chit`, which wraps it; this is its private shape.

from typing import TypeAlias

VERSION: str

class ChitError(Exception): ...

def command(args: list[str]) -> int: ...
def send(
    job: bytes, to: str, timeout: float | None, wait: float, asked: list[int]
) -> tuple[bytes, str | None, str | None, int]: ...
def result_json(
    bytes: bytes, png: bytes, problems: list[str], plan: list[str], refused: bool, asked: list[int]
) -> str: ...

# (bytes, problems as JSON, plan as JSON, asked, refused)
_Compiled: TypeAlias = tuple[bytes, list[str], list[str], list[int], bool]

class Engine:
    def __init__(
        self,
        printer_toml: str | None = None,
        printer_path: str | None = None,
        files: dict[str, bytes] | None = None,
        base: str | None = None,
        now: str | None = None,
        tags: str | None = None,
        escape: str | None = None,
        urls: bool | None = None,
        encoding: str | None = None,
        safe: bool = False,
        raw: bool | None = None,
        folders: list[str] | None = None,
        param_sources: bool | None = None,
        strict: bool = False,
        strictest: bool = False,
        limits: dict[str, str] | None = None,
    ) -> None: ...
    def compile(
        self, src: str, params: dict[str, str] | None = None, name: str | None = None, base: str | None = None
    ) -> _Compiled: ...
    def compile_file(self, path: str, params: dict[str, str] | None = None) -> _Compiled: ...
    def filter(self, stream: bytes) -> tuple[_Compiled, list[str]]: ...
    def preview(self, escpos: bytes) -> bytes: ...
    def render(self, escpos: bytes) -> bytes: ...
    def listing(self, escpos: bytes) -> str: ...
    def params(self, src: str) -> list[tuple[str, str | None]]: ...
    def escape(self, text: str) -> str: ...
    def clean(self, text: str, max: int, first_line: bool = True) -> str: ...
    @property
    def dots_per_mm(self) -> float: ...

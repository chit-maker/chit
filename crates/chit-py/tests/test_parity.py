"""The Python package is the same engine as the `chit` command.

Every chit the browser build's parity test compiles
(crates/chit-wasm/tests/parity.mjs): the features' and the mode pages'
examples and tests, the core, font, code-page, language and showcase tests,
and the book's own examples, and its chits with other tag markers
(markers.json). Each is compiled with Python and with the CLI
(`target/debug/chit`), and the ESC/POS bytes and preview PNG must be the
same byte for byte, the problems the same as `chit check --format json
--hints` gives, and `Output.to_json()` what `chit compile --format json
--hints` writes.

Each is run as crates/chit/tests/inside/features.rs runs it: printer
settings from `<name>.toml` next to it, else its folder's (or feature's)
`printer.toml`, else the default printer; files relative to the chit's
folder; parameters from `<name>.json`; the caller's switches from
`<name>.switches` (`--safe --files pics`); `{now}` at a fixed time; URLs off
for both.

Python reads them two ways: from the disk (`printer=Path`, `base=`), as a
script would, and from memory (`files=`), as the browser does. A chit with
switches is read from the disk only: files given in memory are the caller's
own choice, which `safe` leaves readable, and folders name the disk's.
"""

import json
import os
import re
import subprocess
from pathlib import Path

import chit
import pytest
from conftest import NOW, ROOT


def _chits(d: Path) -> list[Path]:
    return sorted(d.glob("*.chit")) if d.is_dir() else []


def _cases() -> list[tuple[Path, Path]]:
    """`(chit, folder whose printer.toml it shares)`."""
    cases = []
    for top in ("features", "modes"):
        for f in sorted((ROOT / "crates/chit/src" / top).iterdir()):
            for kind in ("examples", "tests"):
                cases += [(c, f) for c in _chits(f / kind)]
    for t in ("core", "fonts", "codepages", "languages", "showcase"):
        d = ROOT / "crates/chit/tests" / t
        for kind in ("examples", "tests"):
            cases += [(c, d) for c in _chits(d / kind)]
    for d in ("docs/start", "docs/guide/examples", "docs/readme"):
        cases += [(c, ROOT / d) for c in _chits(ROOT / d)]
    return cases


CASES = _cases()


def _printer(c: Path, folder: Path):
    for p in (c.with_suffix(".toml"), folder / "printer.toml"):
        if p.exists():
            return p
    return None


def _files_under(d: Path) -> dict[str, bytes]:
    """Every file under `d` (but snapshots), by its path relative to `d`."""
    out = {}
    for root, dirs, files in os.walk(d):
        dirs[:] = [x for x in dirs if x != "snapshots"]
        for f in files:
            p = Path(root) / f
            out[p.relative_to(d).as_posix()] = p.read_bytes()
    return out


def _printer_files(toml: Path, into: dict[str, bytes]) -> None:
    """The files a printer settings file names (fonts, logos), by the path as written."""
    for path in re.findall(r'"([^"\n]+\.[A-Za-z0-9]+)"', toml.read_text(encoding="utf-8")):
        p = (toml.parent / path).resolve()
        if p.is_file():
            into[path] = p.read_bytes()


def _switches(c: Path) -> tuple[list[str], dict]:
    """`<name>.switches`, as the CLI's flags and as `Chit`'s arguments."""
    f = c.with_suffix(".switches")
    if not f.exists():
        return [], {}
    flags = f.read_text(encoding="utf-8").split()
    kwargs: dict = {}
    words = iter(flags)
    for w in words:
        if w == "--safe":
            kwargs["safe"] = True
        elif w == "--files":
            kwargs.setdefault("files", []).append(c.parent / next(words))
        elif w == "--no-files":
            kwargs["files"] = False
        else:
            on = not w.startswith("--no-")
            kwargs[w.removeprefix("--no-").removeprefix("--").replace("-", "_")] = on
    return flags, kwargs


def _run(cli: Path, args: list[str], cwd: Path) -> bytes:
    # `chit check` exits 1 on errors; its JSON is still the answer.
    return subprocess.run([str(cli), *args], cwd=cwd, capture_output=True, check=False).stdout


def _within(folder: Path) -> str:
    """How chit names a file in `folder`: the folder as it was given, then `/`."""
    return str(folder) + "/"


def _alike(problems: list[dict], folder: Path) -> list[dict]:
    """A problem's file is the same file however it's named: the CLI names an
    included file from the chit's folder (`parts/x.chit`), Python from the
    `base` it was given (`<folder>/parts/x.chit`). A missing file is missing
    from the disk for one and from the files given for the other."""
    out = []
    for p in problems:
        p = dict(p)
        if p["file"] is not None:
            p["file"] = p["file"].removeprefix(_within(folder))
        p["message"] = (
            p["message"].replace("there's no such file", "not among the files given").replace(_within(folder), "")
        )
        out.append(p)
    return out


def _cli_result(cli: Path, c: Path, folder: Path, tmp: Path):
    printer = _printer(c, folder)
    pfile = c.with_suffix(".json")
    params = json.loads(pfile.read_text(encoding="utf-8")) if pfile.exists() else {}
    args = ["--now", NOW, "--no-urls", *_switches(c)[0], *(["--printer", str(printer)] if printer else [])]
    for k, v in params.items():
        args += ["--param", f"{k}={v}"]
    _run(cli, ["compile", c.name, "-o", str(tmp / "out.bin"), *args], c.parent)
    _run(cli, ["preview", c.name, "-o", str(tmp / "out.png"), *args], c.parent)
    problems = json.loads(_run(cli, ["check", c.name, "--format", "json", "--hints", *args], c.parent))
    whole = json.loads(_run(cli, ["compile", c.name, "--format", "json", "--hints", *args], c.parent))
    # A job a limit refuses writes no bytes.
    bin_ = tmp / "out.bin"
    got = bin_.read_bytes() if bin_.exists() else b""
    return printer, params, got, (tmp / "out.png").read_bytes(), problems, whole


def _same_whole(out: chit.Output, whole: dict, folder: Path) -> bool:
    """`out.to_json()` is what `chit compile --format json --hints` wrote, a file named either way."""
    mine = json.loads(out.to_json())
    for d in (mine, whole):
        d["problems"] = _alike(d["problems"], folder)
        d["plan"] = _alike_steps(d["plan"], folder)
    return mine == whole


def _alike_steps(steps: list[dict], folder: Path) -> list[dict]:
    """Each step's file named as `_alike` names a problem's."""
    out = []
    for s in steps:
        s = dict(s)
        if s["file"] is not None:
            s["file"] = s["file"].removeprefix(_within(folder))
        out.append(s)
    return out


def _ids(cases):
    return [str(c.relative_to(ROOT)) for c, _ in cases]


@pytest.mark.parametrize(("c", "folder"), CASES, ids=_ids(CASES))
def test_same_as_cli(cli, tmp_path, c: Path, folder: Path):
    printer, params, bin_, png, problems, whole = _cli_result(cli, c, folder, tmp_path)
    src = c.read_text(encoding="utf-8")

    # From the disk.
    switches = _switches(c)[1]
    disk = chit.Chit(printer=printer, base=c.parent, now=NOW, **switches)
    out = disk.compile(src, params=params, name=c.name)
    assert out.bytes == bin_, "bytes differ (disk)"
    assert out.png == png, "PNG differs (disk)"
    got = [p.__dict__ for p in out.problems]
    assert _alike(got, c.parent) == _alike(problems, c.parent), "problems differ (disk)"
    assert disk.preview(out.bytes) == png, "preview(bytes) differs"
    assert _same_whole(out, whole, c.parent), "to_json() differs from compile --format json (disk)"

    if switches:
        return
    # From memory, as the browser build reads them.
    files = _files_under(c.parent)
    if printer:
        _printer_files(printer, files)
    mem = chit.Chit(printer=printer.read_text(encoding="utf-8") if printer else None, files=files, now=NOW)
    out = mem.compile(src, params=params, name=c.name)
    assert out.bytes == bin_, "bytes differ (memory)"
    assert out.png == png, "PNG differs (memory)"
    got = [p.__dict__ for p in out.problems]
    assert _alike(got, c.parent) == _alike(problems, c.parent), "problems differ (memory)"
    assert _same_whole(out, whole, c.parent), "to_json() differs from compile --format json (memory)"


def test_there_are_cases():
    # parity.mjs finds over 350; a discovery that finds few has gone wrong.
    assert len(CASES) > 300


# Chits written with other tag markers and escape, shared with parity.mjs:
# `tags` and `escape` against `--tags` and `--escape` on each command.
MARKERS = json.loads((ROOT / "crates/chit-wasm/tests/markers.json").read_text(encoding="utf-8"))


@pytest.mark.parametrize("case", MARKERS, ids=[c["label"] for c in MARKERS])
def test_other_markers_same_as_cli(cli, tmp_path, case):
    (tmp_path / "main.chit").write_text(case["main"], encoding="utf-8")
    files = {name: text.encode() for name, text in case.get("files", {}).items()}
    for name, data in files.items():
        (tmp_path / name).write_bytes(data)
    params = case.get("params", {})
    marks = {"tags": case["tags"], "escape": case.get("escape")}

    args = ["--now", NOW, "--no-urls", "--tags", case["tags"]]
    if case.get("escape"):
        args += ["--escape", case["escape"]]
    for k, v in params.items():
        args += ["--param", f"{k}={v}"]
    _run(cli, ["compile", "main.chit", "-o", "out.bin", *args], tmp_path)
    _run(cli, ["preview", "main.chit", "-o", "out.png", *args], tmp_path)
    problems = json.loads(_run(cli, ["check", "main.chit", "--format", "json", "--hints", *args], tmp_path))
    bin_, png = (tmp_path / "out.bin").read_bytes(), (tmp_path / "out.png").read_bytes()
    assert b"\x1bE\x01" in bin_, "no bold: the markers weren't read"

    for how, c in (
        ("disk", chit.Chit(base=tmp_path, now=NOW, **marks)),
        ("memory", chit.Chit(files=files, now=NOW, **marks)),
    ):
        out = c.compile(case["main"], params=params, name="main.chit")
        assert out.bytes == bin_, f"bytes differ ({how})"
        assert out.png == png, f"PNG differs ({how})"
        got = [p.__dict__ for p in out.problems]
        assert _alike(got, tmp_path) == _alike(problems, tmp_path), f"problems differ ({how})"

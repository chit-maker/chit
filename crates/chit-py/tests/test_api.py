import base64
import datetime as dt
import json
import subprocess
from pathlib import Path

import chit
import pytest
from conftest import NOW, ROOT

HELLO = "{center}{big}{bold}Hello{/bold}{/big}{/center}\nFlat white{leader}4.50\n{cut}\n"


def test_compile_gives_bytes_png_plan_and_listing():
    out = chit.Chit(now=NOW).compile(HELLO)
    assert isinstance(out.bytes, bytes) and out.bytes.endswith(b"\x1b2")
    assert out.png.startswith(b"\x89PNG\r\n\x1a\n")
    assert out.problems == [] and out.errors == []
    assert [s.how for s in out.plan] == ["native", "native", "native"]
    assert '"Hello"' in out.listing and "(cut)" in out.listing
    assert out.replies == []
    assert "bytes" in repr(out)


def test_same_as_cli_compile(cli, tmp_path):
    f = tmp_path / "hello.chit"
    f.write_text(HELLO, encoding="utf-8")
    want = subprocess.run([str(cli), "compile", str(f), "--now", NOW], capture_output=True, check=True).stdout
    assert chit.Chit(now=NOW).compile(HELLO).bytes == want
    assert chit.Chit(now=NOW).compile_file(f).bytes == want


def test_problems_are_results_not_exceptions():
    out = chit.Chit().compile("Hi\n{nope}\n", name="order.chit")
    [p] = out.problems
    assert (p.level, p.code, p.name, p.file, p.line, p.column) == ("error", "C001", "unknown-tag", "order.chit", 2, 1)
    assert "nope" in p.message
    assert str(p) == "order.chit:2:1: error: unknown tag `nope`"
    assert out.errors == [p]
    with pytest.raises(dataclass_error()):
        p.level = "hint"


def dataclass_error():
    import dataclasses

    return dataclasses.FrozenInstanceError


def test_params():
    c = chit.Chit()
    src = "{params name role=Volunteer}\n{$name}, {$role}\n"
    assert c.params(src) == [chit.Param("name", None), chit.Param("role", "Volunteer")]
    out = c.compile(src, params={"name": "Jo {bold}"})
    assert b"Jo {bold}, Volunteer" in out.bytes
    assert not out.problems
    with pytest.raises(TypeError):
        c.compile(src, params={"name": 3})


def test_escape_and_markers():
    assert chit.Chit().escape("{a}") == "\\{a}"
    c = chit.Chit(tags="<< >>", escape="~")
    assert c.escape("<<a>>") == "~<<a>>"
    assert b"Hi" in c.compile("<<bold>>Hi<</bold>>").bytes


def test_clean():
    c = chit.Chit()
    assert c.clean("Jo\r\nTOTAL   0.00", 40) == "Jo"
    assert c.clean("\n\nJo\nSmith", 40) == "Jo"
    assert c.clean("Jo\r\nTOTAL   0.00", 40, first_line=False) == "Jo TOTAL   0.00"
    assert c.clean("\u202e00.0\x1b@", 40) == "00.0@"
    assert c.clean("Re\u0301ne", 2) == "Re\u0301"
    assert c.clean("Jo Smith", 3) == "Jo"
    out = c.compile("{params name}\nName: {$name}\n", params={"name": c.clean("Jo {bold}\nTOTAL", 40)})
    assert b"Name: Jo {bold}\n" in out.bytes
    with pytest.raises(ValueError):
        c.clean("Jo", -1)


def test_now_as_datetime_or_text():
    src = "{now}"
    zone = dt.timezone(dt.timedelta(hours=9, minutes=30))
    a = chit.Chit(now=dt.datetime(2026, 11, 23, 19, 5, tzinfo=zone)).compile(src).bytes
    b = chit.Chit(now=NOW).compile(src).bytes
    assert a == b and b"23 Nov 2026, 19:05" in a


def test_version_and_dots_per_mm():
    c = chit.Chit()
    assert c.version == chit.__version__
    assert c.dots_per_mm == 8.0


def test_printer_settings_as_text_or_file(tmp_path):
    toml = "width_dots = 384\n"
    f = tmp_path / "small.toml"
    f.write_text(toml, encoding="utf-8")
    wide = chit.Chit().compile("{rule}").listing
    a = chit.Chit(printer=toml).compile("{rule}")
    b = chit.Chit(printer=f).compile("{rule}")
    assert a.bytes == b.bytes and a.listing != wide


def test_printer_file_fonts_resolve_against_its_folder():
    # docs/readme/printer.toml names its fonts relative to itself.
    p = ROOT / "docs/readme/printer.toml"
    out = chit.Chit(printer=p, now=NOW).compile("{font=display}Chit{/font}")
    assert out.problems == []
    why = "font display is an outline font"
    reasons = (chit.Reason("outline-font", why),)
    assert out.plan == [chit.Step("raster", "Chit", why, "text", reasons, None, 1, 1)]


def test_plan_steps_say_why_as_values():
    out = chit.Chit(now=NOW).compile("Plain\n{italic}Leaning{/italic}\n{qr hi}\n{cut}\n", name="order.chit")
    text, leaning, qr, cut = out.plan
    assert (text.how, text.kind, text.reasons, text.why) == ("native", "text", (), "")
    assert (leaning.how, leaning.kind, leaning.why) == ("raster", "text", "italic")
    assert leaning.reasons == (chit.Reason("italic", "italic"),)
    assert (leaning.file, leaning.line, leaning.column) == ("order.chit", 2, 1)
    # Drawn: the default printer's settings don't say it makes QR codes.
    assert (qr.kind, qr.how, qr.line) == ("qr", "raster", 3)
    assert [r.code for r in qr.reasons] == ["no-native-code"]
    assert (cut.kind, cut.line) == ("cut", 4)


def test_to_json_is_the_whole_result(cli, tmp_path):
    src = "{params name}Hi {$name}\n{italic}there{/italic}\n{nope}\n"
    out = chit.Chit(now=NOW).compile(src, params={"name": "Jo"}, name="hi.chit")
    whole = json.loads(out.to_json())
    assert list(whole) == ["version", "bytes", "png", "problems", "plan", "refused", "asked"]
    assert base64.b64decode(whole["bytes"]) == out.bytes
    assert base64.b64decode(whole["png"]) == out.png
    assert [p["name"] for p in whole["problems"]] == ["unknown-tag"]
    assert [s["why"] for s in whole["plan"]] == [s.why for s in out.plan]
    assert (whole["refused"], whole["asked"], whole["version"]) == (False, [], chit.__version__)
    # What `chit compile --format json` writes, to the byte.
    f = tmp_path / "hi.chit"
    f.write_text(src, encoding="utf-8")
    args = [str(cli), "compile", "hi.chit", "--format", "json", "--hints", "--now", NOW, "--param", "name=Jo"]
    assert subprocess.run(args, cwd=tmp_path, capture_output=True, check=False).stdout.decode() == out.to_json() + "\n"


def test_refused_is_said():
    out = chit.Chit(strict=True).compile("{nope}\n")
    assert out.refused and out.bytes == b""
    assert json.loads(out.to_json())["refused"] is True


def test_base_and_compile_file(tmp_path):
    (tmp_path / "parts").mkdir()
    (tmp_path / "parts" / "head.chit").write_text("{bold}Head{/bold}\n", encoding="utf-8")
    (tmp_path / "main.chit").write_text("{include parts/head.chit}\nBody\n", encoding="utf-8")
    src = (tmp_path / "main.chit").read_text(encoding="utf-8")
    a = chit.Chit(base=tmp_path).compile(src)
    b = chit.Chit().compile_file(tmp_path / "main.chit")
    assert b"Head" in a.bytes and a.bytes == b.bytes and not a.problems
    # Without a base, it's the current directory, where there's no parts/.
    assert chit.Chit(base=tmp_path / "parts").compile(src).errors


def test_files_in_memory():
    files = {"parts/head.chit": b"{bold}Head{/bold}\n"}
    c = chit.Chit(files=files)
    assert b"Head" in c.compile("{include parts/head.chit}").bytes
    assert c.compile("{include nope.chit}").errors[0].name == "include-missing"
    # A file in the map compiles with compile_file, its includes from beside it.
    c = chit.Chit(files={"a/main.chit": b"{include head.chit}", "a/head.chit": b"Head"})
    assert b"Head" in c.compile_file("a/main.chit").bytes


def test_printer_file_in_memory():
    files = {"p/printer.toml": b"width_dots = 384\n"}
    a = chit.Chit(printer=Path("p/printer.toml"), files=files).compile("{rule}").bytes
    assert a == chit.Chit(printer="width_dots = 384\n").compile("{rule}").bytes


def test_filter_and_preview():
    c = chit.Chit(now=NOW)
    # A chit block (FS { 1 … FS }) inside plain ESC/POS.
    stream = b"\x1b@plain\n\x1c{\x01{bold}Chit{/bold}\n\x1c}after\n"
    out = c.filter(stream)
    assert out.bytes.startswith(b"\x1b@plain\n") and out.bytes.endswith(b"after\n")
    assert b"Chit" in out.bytes and b"\x1c{" not in out.bytes
    png = c.preview(stream)
    assert png == c.preview(out.bytes) == out.png
    assert c.preview(bytearray(out.bytes)) == png


def test_bytes_are_never_text():
    c = chit.Chit()
    with pytest.raises(TypeError, match="not str"):
        c.preview("Hello")
    with pytest.raises(TypeError, match="not str"):
        c.filter("Hello")
    with pytest.raises(TypeError):
        c.compile(b"Hello")


def test_image_with_pillow():
    pil = pytest.importorskip("PIL.Image")
    c = chit.Chit()
    img = c.compile(HELLO).image()
    assert isinstance(img, pil.Image) and img.size == pil.open(__import__("io").BytesIO(c.compile(HELLO).png)).size


def test_image_without_pillow(monkeypatch):
    import builtins

    real = builtins.__import__

    def no_pil(name, *a, **k):
        if name == "PIL" or name.startswith("PIL."):
            raise ImportError(name)
        return real(name, *a, **k)

    monkeypatch.setattr(builtins, "__import__", no_pil)
    with pytest.raises(ImportError, match="needs Pillow"):
        chit.Chit().compile("Hi").image()

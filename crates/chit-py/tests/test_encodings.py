"""Chit files, includes and settings in any encoding or line ends, as the CLI reads them."""

import subprocess
from pathlib import Path

import chit
import pytest
from conftest import NOW

MENU = "{center}{bold}Café{/bold}{/center}\nTea{leader}€4.50\n\n\nCake{br}Crème\n{rule}\n"

CERTAIN = {
    "utf-8": MENU.encode(),
    "utf-8 with a BOM": MENU.encode("utf-8-sig"),
    "crlf": MENU.replace("\n", "\r\n").encode(),
    "cr": MENU.replace("\n", "\r").encode(),
    "utf-16 with a BOM": MENU.encode("utf-16"),
    "utf-16le": MENU.replace("\n", "\r\n").encode("utf-16-le"),
    "utf-16be": MENU.encode("utf-16-be"),
}


@pytest.mark.parametrize("how", CERTAIN)
def test_compile_file_reads_every_certain_encoding(tmp_path, how):
    c = chit.Chit(now=NOW)
    want = c.compile(MENU).bytes
    f = tmp_path / "menu.chit"
    f.write_bytes(CERTAIN[how])
    out = c.compile_file(f)
    assert out.bytes == want
    assert out.problems == []
    # And from files given in memory.
    out = chit.Chit(now=NOW, files={"menu.chit": CERTAIN[how]}).compile_file("menu.chit")
    assert out.bytes == want and out.problems == []


def test_lone_crs_in_text_given():
    c = chit.Chit(now=NOW)
    assert c.compile(MENU.replace("\n", "\r")).bytes == c.compile(MENU).bytes


def test_windows_1252_with_a_warning_as_the_cli(cli, tmp_path):
    f = tmp_path / "menu.chit"
    f.write_bytes(MENU.encode("cp1252"))
    out = chit.Chit(now=NOW).compile_file(f)
    assert out.bytes == chit.Chit(now=NOW).compile(MENU).bytes
    [p] = out.problems
    assert (p.code, p.name, p.file, p.line, p.column) == ("C054", "not-utf8", str(f), 1, 18)
    cli_bytes = subprocess.run([str(cli), "compile", str(f), "--now", NOW], capture_output=True, check=True).stdout
    assert out.bytes == cli_bytes
    # Given, nothing to say.
    assert chit.Chit(now=NOW, encoding="windows-1252").compile_file(f).problems == []


@pytest.mark.parametrize(
    ("label", "text"),
    [("cp1251", "Привет{br}Чай{leader}4.50\n"), ("shift_jis", "こんにちは\n"), ("cp437", "Café ╔═╗\n")],
)
def test_encoding_given_reads_the_file_and_its_includes(tmp_path, label, text):
    want = chit.Chit(now=NOW).compile(text + "End\n").bytes
    codec = {"cp1251": "cp1251", "shift_jis": "shift_jis", "cp437": "cp437"}[label]
    (tmp_path / "main.chit").write_bytes(text.encode(codec) + b"{include end.chit}\n")
    (tmp_path / "end.chit").write_bytes("End\n".encode(codec))
    out = chit.Chit(now=NOW, encoding=label).compile_file(tmp_path / "main.chit")
    assert out.bytes == want
    assert [p for p in out.problems if p.code in ("C054", "C055")] == []


def test_includes_in_memory_in_other_encodings():
    files = {
        "a.chit": "Café{leader}€4.50\n".encode("utf-16"),
        "b.chit": "Crème\n".encode("cp1252"),
        "c.chit": b"Tea\r\rEnd\r",
    }
    src = "{include a.chit}\n{include b.chit}\n{include c.chit}\n"
    want = chit.Chit(now=NOW).compile("Café{leader}€4.50\nCrème\nTea\n\nEnd\n").bytes
    out = chit.Chit(now=NOW, files=files).compile(src)
    assert out.bytes == want
    [p] = out.problems
    assert (p.code, p.file, p.line, p.column) == ("C054", "b.chit", 1, 3)


def test_printer_settings_in_other_encodings(tmp_path):
    toml = '# Café\'s printer\nname = "kitchen"\nwidth_dots = 384\n'
    for data in (toml.encode("utf-16"), toml.encode("utf-16-le"), toml.replace("\n", "\r").encode()):
        (tmp_path / "p.toml").write_bytes(data)
        c = chit.Chit(printer=Path(tmp_path / "p.toml"), now=NOW)
        assert c.compile("Tea\n").problems == []
    (tmp_path / "p.toml").write_bytes(toml.encode("cp1252"))
    [p] = chit.Chit(printer=Path(tmp_path / "p.toml"), now=NOW).compile("Tea\n").problems
    assert (p.code, p.line, p.column) == ("C054", 1, 6)
    assert p.file is not None and p.file.endswith("p.toml")
    # In memory too.
    [p] = chit.Chit(printer=Path("p.toml"), files={"p.toml": toml.encode("cp1252")}, now=NOW).compile("Tea\n").problems
    assert (p.code, p.file) == ("C054", "p.toml")


def test_a_bad_encoding_is_misuse():
    with pytest.raises(chit.ChitError, match="`klingon` isn't an encoding"):
        chit.Chit(encoding="klingon")

"""The package's own `chit` command: installed with it, and the same engine."""

import os
import subprocess
import sysconfig
from pathlib import Path

import chit
from conftest import NOW

# The one installed with this package: on the path there may be another, from Homebrew.
CHIT = Path(sysconfig.get_path("scripts")) / ("chit.exe" if os.name == "nt" else "chit")


def test_installed_with_the_package():
    out = subprocess.run([str(CHIT), "--version"], capture_output=True, text=True, check=True).stdout
    assert out.split() == ["chit", chit.__version__]


def test_preview_is_the_librarys(tmp_path):
    src = "{center}{big}{bold}Hello{/bold}{/big}{/center}\nFlat white{leader}4.50\n{cut}\n"
    f = tmp_path / "hello.chit"
    f.write_text(src)
    png = subprocess.run([str(CHIT), "preview", str(f), "--now", NOW], capture_output=True, check=True).stdout
    assert png == chit.Chit(now=NOW).compile(src).png

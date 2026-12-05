import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
CLI = ROOT / "target" / "debug" / ("chit.exe" if __import__("os").name == "nt" else "chit")
NOW = "2026-11-23T19:05:00+09:30"


@pytest.fixture(scope="session")
def cli() -> Path:
    """The `chit` command, built if it's out of date."""
    subprocess.run(["cargo", "build", "-q", "-p", "chit-cli"], cwd=ROOT, check=True)
    return CLI

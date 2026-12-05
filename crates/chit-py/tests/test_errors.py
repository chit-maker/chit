"""Misuse raises ChitError; problems in the chit never do."""

import chit
import pytest


@pytest.mark.parametrize(
    ("kwargs", "match"),
    [
        ({"printer": "width_dots = = 3"}, "printer settings"),
        ({"printer": "width_dots = 'wide'"}, "printer settings"),
        ({"printer": "myprinter.toml"}, "pathlib.Path"),
        ({"printer": b"width_dots = 384"}, "not bytes"),
        ({"printer": 384}, "TOML text or a path"),
        ({"now": "yesterday"}, "now"),
        ({"now": 1700000000}, "now must be"),
        ({"tags": "<<"}, "tag markers"),
        ({"tags": "<< <"}, "inside the other"),
        ({"tags": "<< >>", "escape": "<~"}, "where they meet"),
        ({"tags": "<< >>", "escape": ">>"}, "overlap the closer"),
    ],
)
def test_misuse_raises(kwargs, match):
    with pytest.raises(chit.ChitError, match=match):
        chit.Chit(**kwargs)


def test_missing_settings_file(tmp_path):
    from pathlib import Path

    with pytest.raises(chit.ChitError, match="nope.toml"):
        chit.Chit(printer=Path(tmp_path / "nope.toml"))


def test_missing_chit_file(tmp_path):
    with pytest.raises(chit.ChitError, match="nope.chit"):
        chit.Chit().compile_file(tmp_path / "nope.chit")


def test_files_must_be_bytes():
    with pytest.raises(TypeError, match="not str"):
        chit.Chit(files={"a.chit": "text"})


def test_chit_error_is_an_exception():
    assert issubclass(chit.ChitError, Exception)


def test_bad_chit_is_a_result():
    out = chit.Chit().compile("{nope}\n{image https://example.com/x.png}")
    assert [p.line for p in out.errors] == [1, 2] and all(isinstance(p, chit.Problem) for p in out.problems)
    # URLs are off unless asked for.
    assert "fetching URLs is turned off" in out.errors[1].message

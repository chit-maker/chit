"""`safe` and its switches, as `--safe` and its switches on the command line."""

import json
import os
import subprocess

import chit
import pytest


def codes(out):
    """The codes of the errors and warnings, as `chit check` gives them without `--hints`."""
    return [p.code for p in out.problems if p.level != "hint"]


@pytest.fixture
def folder(tmp_path):
    (tmp_path / "logos").mkdir()
    (tmp_path / "templates").mkdir()
    (tmp_path / "logos" / "part.chit").write_text("from logos", encoding="utf-8")
    (tmp_path / "templates" / "extra.chit").write_text("from templates", encoding="utf-8")
    (tmp_path / "secret.chit").write_text("secret", encoding="utf-8")
    job = tmp_path / "job.chit"
    job.write_text(
        "{params p=secret.chit}\n{include part.chit}\n{include extra.chit}\n{raw 1b 40}\n{include $p}\n",
        encoding="utf-8",
    )
    return tmp_path


def test_safe_refuses_each_and_says_which_switch(folder):
    out = chit.Chit(safe=True).compile_file(folder / "job.chit")
    assert codes(out) == ["C028", "C028", "C024", "C062"]
    helps = " ".join(p.help or "" for p in out.problems)
    assert "files=" in helps and "raw=True" in helps and "param_sources=True" in helps
    assert b"secret" not in out.bytes


def test_switches_turn_their_own_back_on(folder):
    c = chit.Chit(safe=True, raw=True, files=[folder / "logos", folder / "templates"])
    out = c.compile_file(folder / "job.chit")
    assert codes(out) == ["C062"]
    assert b"from logos" in out.bytes and b"from templates" in out.bytes and b"secret" not in out.bytes
    # The chit's own folder isn't one of them.
    out = chit.Chit(safe=True, param_sources=True, files=[folder / "logos"]).compile_file(folder / "job.chit")
    assert "C063" in codes(out)


def test_each_switch_works_alone(folder):
    job = folder / "job.chit"
    assert "C024" in codes(chit.Chit(raw=False).compile_file(job))
    assert "C062" in codes(chit.Chit(param_sources=False).compile_file(job))
    assert codes(chit.Chit(files=False).compile_file(job)) == ["C028", "C028", "C028"]
    assert codes(chit.Chit(files=[]).compile_file(job)) == ["C028", "C028", "C028"]
    assert "C063" in codes(chit.Chit(files=[folder / "logos"]).compile("{include ../secret.chit}"))


def test_links_out_of_a_folder_are_refused(folder):
    if not hasattr(os, "symlink"):
        pytest.skip("no symlinks")
    os.symlink(folder / "secret.chit", folder / "logos" / "link.chit")
    out = chit.Chit(files=[folder / "logos"]).compile("{include link.chit}")
    assert codes(out) == ["C063"] and b"secret" not in out.bytes


def test_private_urls_are_refused_under_safe():
    out = chit.Chit(safe=True, urls=True).compile("{image http://127.0.0.1:9/x.png}")
    assert codes(out) == ["C064"]
    assert codes(chit.Chit(safe=True).compile("{image http://127.0.0.1:9/x.png}")) == ["C032"]


def test_files_in_memory_stay_readable_under_safe():
    files = {"part.chit": b"from memory", "logos/inside.chit": b"inside"}
    out = chit.Chit(safe=True, files=files).compile("{include part.chit}")
    assert codes(out) == [] and b"from memory" in out.bytes


def test_bad_files_are_refused(tmp_path):
    with pytest.raises(chit.ChitError, match="list of folders"):
        chit.Chit(files="logos/")
    with pytest.raises(chit.ChitError, match="isn't a folder"):
        chit.Chit(files=[tmp_path / "nothere"])


def test_same_as_cli(cli, folder):
    job = folder / "job.chit"
    for flags, kwargs in [
        (["--safe"], {"safe": True}),
        (
            ["--safe", "--raw", "--files", str(folder / "logos")],
            {"safe": True, "raw": True, "files": [folder / "logos"]},
        ),
        (["--no-param-sources"], {"param_sources": False}),
    ]:
        run = subprocess.run(
            [str(cli), "check", "--format", "json", str(job), *flags], check=False, capture_output=True
        )
        want = [p["code"] for p in json.loads(run.stdout)]
        assert codes(chit.Chit(**kwargs).compile_file(job)) == want, flags


def test_strict_refuses_errors_and_strictest_warnings_too():
    def printed(src, **kw):
        out = chit.Chit(**kw).compile(src)
        assert out.problems
        return len(out.bytes) > 0

    assert printed("hi {nosuch}")
    assert not printed("hi {nosuch}", strict=True)
    assert printed("\u2605", strict=True)
    assert not printed("\u2605", strictest=True)

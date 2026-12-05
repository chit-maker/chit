"""Paper limits: over one, nothing prints, strict or not; `limits=` raises them, as `--limit` does."""

import chit
import pytest


def test_over_a_limit_prints_nothing():
    out = chit.Chit().compile("{feed 600mm}")
    assert out.bytes == b""
    assert [p.code for p in out.problems] == ["C067"]
    assert "--limit feed=600mm" in out.problems[0].help


def test_limits_raise_them():
    assert chit.Chit(limits={"feed": "600mm"}).compile("{feed 600mm}").bytes
    assert chit.Chit(printer='[limits]\nfeed = "600mm"\n').compile("{feed 600mm}").bytes


def test_a_bad_limit_is_misuse():
    with pytest.raises(chit.ChitError, match="limits: job"):
        chit.Chit(limits={"job": "5m"})

"""One Chit, many threads at once: every one gets the same bytes."""

import threading
import time
from concurrent.futures import ThreadPoolExecutor

import chit
from conftest import NOW, ROOT

PRINTER = ROOT / "docs/readme/printer.toml"
SHOWCASE = sorted((ROOT / "crates/chit/tests/showcase").rglob("*.chit"))


def _src():
    # Something with text, rules, QR and an outline font (drawn as a picture): real work for each thread.
    return "{center}{big}Order 42{/big}{/center}\n{rule}\nFlat white{leader}4.50\n{qr https://example.com}\n{font=display}Thank you{/font}\n{cut}\n"


def test_many_threads_same_bytes():
    c = chit.Chit(printer=PRINTER, now=NOW)
    src = _src()
    want = c.compile(src)
    with ThreadPoolExecutor(max_workers=16) as pool:
        outs = list(pool.map(lambda _: c.compile(src), range(64)))
    assert all(o.bytes == want.bytes for o in outs)
    assert all(o.png == want.png for o in outs)
    assert all(o.problems == want.problems for o in outs)


def test_many_threads_different_chits():
    c = chit.Chit(now=NOW, base=ROOT)
    srcs = [p.read_text(encoding="utf-8") for p in SHOWCASE] or [_src()]
    want = [c.compile(s).bytes for s in srcs]
    with ThreadPoolExecutor(max_workers=8) as pool:
        got = list(pool.map(lambda s: c.compile(s).bytes, srcs * 4))
    assert got == want * 4


def test_compiling_lets_go_of_the_gil():
    # While one thread compiles, another keeps running Python. Forty receipts are over a job's paper limits.
    c = chit.Chit(printer=PRINTER, now=NOW, limits={"job": "20000mm", "cuts": "40"})
    big = _src() * 40
    ticks = 0
    done = threading.Event()

    def tick():
        nonlocal ticks
        while not done.is_set():
            ticks += 1
            time.sleep(0)

    t = threading.Thread(target=tick)
    t.start()
    try:
        start = time.perf_counter()
        before = ticks
        c.preview(c.compile(big).bytes)
        took = time.perf_counter() - start
    finally:
        done.set()
        t.join()
    assert took > 0.01, "too quick to tell"
    assert ticks - before > 100

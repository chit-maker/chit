import asyncio

import chit
from conftest import NOW

SRC = "{center}{big}Async{/big}{/center}\n{qr https://example.com}\n{cut}\n"


def test_compile_async_matches_compile():
    c = chit.Chit(now=NOW)
    want = c.compile(SRC)

    async def main():
        outs = await asyncio.gather(*(c.compile_async(SRC) for _ in range(16)))
        png = await c.preview_async(want.bytes)
        filt = await c.filter_async(want.bytes)
        return outs, png, filt

    outs, png, filt = asyncio.run(main())
    assert all(o.bytes == want.bytes and o.png == want.png for o in outs)
    assert png == want.png
    assert filt.bytes == want.bytes


def test_compile_file_async(tmp_path):
    f = tmp_path / "a.chit"
    f.write_text(SRC, encoding="utf-8")
    c = chit.Chit(now=NOW)
    out = asyncio.run(c.compile_file_async(f))
    assert out.bytes == c.compile(SRC).bytes


def test_the_loop_runs_on_while_compiling():
    c = chit.Chit(now=NOW)
    big = SRC * 60

    async def main():
        ticks = 0
        stop = False

        async def tick():
            nonlocal ticks
            while not stop:
                ticks += 1
                await asyncio.sleep(0)

        t = asyncio.create_task(tick())
        await c.compile_async(big)
        stop = True
        await t
        return ticks

    assert asyncio.run(main()) > 10

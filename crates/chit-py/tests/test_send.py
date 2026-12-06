"""`send` to a local TCP server standing in for a printer, and to a file. Never a real printer."""

import asyncio
import socket
import struct
import threading
import time

import chit
import pytest

DATA = b"\x1b@Hello \xe9\x80\xff\n\x1dV\x41\x18"  # bytes above 127 must arrive as they are


class Printer:
    """A TCP server on localhost that keeps what it's sent."""

    def __init__(self):
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen()
        self.to = f"127.0.0.1:{self.sock.getsockname()[1]}"
        self.got = []
        self.thread = threading.Thread(target=self._serve, daemon=True)
        self.thread.start()

    def _serve(self):
        while True:
            try:
                conn, _ = self.sock.accept()
            except OSError:
                return
            with conn:
                buf = b""
                while chunk := conn.recv(65536):
                    buf += chunk
                self.got.append(buf)

    def wait(self, n):
        for _ in range(200):
            if len(self.got) >= n:
                return self.got
            threading.Event().wait(0.01)
        raise AssertionError(f"got {len(self.got)} jobs, wanted {n}")

    def close(self):
        self.sock.close()


@pytest.fixture
def printer():
    p = Printer()
    yield p
    p.close()


def test_send_tcp(printer):
    assert chit.send(DATA, printer.to) == chit.Sent(b"", None, 0)
    chit.send(bytearray(DATA), printer.to, timeout=2)
    out = chit.Chit().compile("Hi\n{cut}")
    chit.send(out, printer.to)
    assert printer.wait(3) == [DATA, DATA, out.bytes]


def test_send_async_tcp(printer):
    async def main():
        await asyncio.gather(*(chit.send_async(DATA, printer.to) for _ in range(5)))

    asyncio.run(main())
    assert printer.wait(5) == [DATA] * 5


def test_send_file(tmp_path):
    f = tmp_path / "lp0"
    f.write_bytes(b"")
    chit.send(DATA, str(f))
    assert f.read_bytes() == DATA
    asyncio.run(chit.send_async(DATA, str(f)))
    assert f.read_bytes() == DATA


def test_send_never_makes_a_file(tmp_path):
    # A mistyped device name is an error, not a new file that seems to work.
    f = tmp_path / "lp1"
    with pytest.raises(FileNotFoundError, match="lp1"):
        chit.send(DATA, str(f))
    with pytest.raises(FileNotFoundError, match="lp1"):
        asyncio.run(chit.send_async(DATA, str(f)))
    assert not f.exists()


def test_send_refuses_text(tmp_path):
    with pytest.raises(TypeError, match="not str"):
        chit.send("Hello", str(tmp_path / "x"))
    with pytest.raises(TypeError, match="not str"):
        asyncio.run(chit.send_async("Hello", "127.0.0.1:9"))
    assert not (tmp_path / "x").exists()


def test_send_nowhere_raises():
    # A port nothing listens on: the connection is refused, as an OSError.
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    with pytest.raises(OSError):
        chit.send(DATA, f"127.0.0.1:{port}", timeout=2)
    with pytest.raises(OSError):
        asyncio.run(chit.send_async(DATA, f"127.0.0.1:{port}", timeout=2))


def test_send_bad_port():
    with pytest.raises(ValueError, match="port"):
        chit.send(DATA, "kitchen:lp")


class Answering:
    """A fake printer for one job that answers every `DLE EOT n` in what it reads with a status byte, as a printer's
    real-time parser does even inside a picture's data. `slow` pauses after each read (a printer busy printing);
    `hold` keeps the connection open that long after the job ends; `reset` ends it with a reset (RST) rather than a
    close, as some printers do."""

    def __init__(self, answer=True, slow=0.0, hold=0.0, reset=False):
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen()
        self.to = f"127.0.0.1:{self.sock.getsockname()[1]}"
        self.answer, self.slow, self.hold, self.reset = answer, slow, hold, reset
        self.got = None
        self.done = threading.Event()
        threading.Thread(target=self._serve, daemon=True).start()

    def _serve(self):
        conn, _ = self.sock.accept()
        buf = bytearray()
        with conn:
            while True:
                try:
                    chunk = conn.recv(4096)
                except OSError:
                    break
                if not chunk:
                    break
                # Only the new bytes, and the two before them, can hold a question not yet answered.
                start = max(0, len(buf) - 2)
                buf += chunk
                if self.answer:
                    qs = [
                        buf[i + 2]
                        for i in range(start, len(buf) - 2)
                        if buf[i] == 0x10 and buf[i + 1] == 0x04 and 1 <= buf[i + 2] <= 4
                    ]
                    for q in qs:
                        try:
                            conn.sendall(b"\x16" if q == 1 else b"\x12")
                        except OSError:
                            pass
                time.sleep(self.slow)
            self.got = bytes(buf)
            self.done.set()
            time.sleep(self.hold)
            if self.reset:
                conn.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))

    def received(self):
        assert self.done.wait(30), "the job never ended"
        return self.got


def picture_job():
    # A 576 KB picture (`GS v 0`, 576 dots wide), more than the OS holds for sending, whose data holds 35 status
    # questions by chance, as the one that hung a printer did.
    w, h = 72, 8000
    data = bytearray(b"\x55" * (w * h))
    for i in range(35):
        at = 1000 + i * 16000
        data[at : at + 3] = bytes([0x10, 0x04, 1 if i % 2 == 0 else 2])
    return bytes([0x1D, ord("v"), ord("0"), 0, w, 0, h & 0xFF, h >> 8]) + bytes(data) + b"\x1dVA\x00"


# A quiet time for a fake printer that closes once it has the job and has answered: chit leaves when it closes. The
# OS takes the whole job into the fake's buffer at once, so chit's quiet time starts before the fake has read most of
# it; a busy machine can hold up the fake's thread for longer than a short quiet time, and chit then rightly leaves
# without the answers still to come.
UNTIL_CLOSED = 30

NOTE = "the printer sent 35 status bytes unasked: online, no errors; the job has 35 status questions (DLE EOT, 10 04 n)"


def test_every_byte_arrives_though_the_printer_answers_mid_job():
    # Closing with the printer's replies unread resets the connection and throws away what hadn't been sent.
    p = Answering(slow=0.002)
    job = picture_job()
    sent = chit.send(job, p.to, wait=UNTIL_CLOSED)
    got = p.received()
    assert len(got) == len(job)
    assert got == job
    assert sent.replies == bytes([0x16, 0x12] * 17 + [0x16])
    assert sent.note.startswith(NOTE)
    assert sent.unsent == 0


def test_every_byte_arrives_async():
    p = Answering(slow=0.002)
    job = picture_job()
    sent = asyncio.run(chit.send_async(job, p.to, wait=UNTIL_CLOSED))
    got = p.received()
    assert len(got) == len(job)
    assert got == job
    assert len(sent.replies) == 35 and sent.note.startswith(NOTE)


@pytest.mark.parametrize("use_async", [False, True])
def test_the_answer_to_status_is_said_not_warned(use_async):
    # The chit asks with {status}: its answer is the status, as `chit print` says it, not a reply nobody asked for.
    out = chit.Chit().compile("Hi\n{status}\n")
    assert len(out.asked) == 1 and out.bytes[out.asked[0] : out.asked[0] + 2] == b"\x10\x04"
    p = Answering()
    sent = (
        asyncio.run(chit.send_async(out, p.to, wait=UNTIL_CLOSED))
        if use_async
        else chit.send(out, p.to, wait=UNTIL_CLOSED)
    )
    assert p.received() == out.bytes
    assert sent == chit.Sent(b"\x16", None, 0, "online, no errors")


def test_status_from_bytes_alone_is_unasked():
    # Bytes alone don't say where the chit asks, so the answer is warned about as `chit.send` always has.
    out = chit.Chit().compile("Hi\n{status}\n")
    p = Answering()
    sent = chit.send(out.bytes, p.to, wait=UNTIL_CLOSED)
    assert sent.status is None and sent.note.startswith("the printer sent 1 status byte unasked")


@pytest.mark.parametrize("use_async", [False, True])
def test_a_silent_printer_is_left_after_the_quiet_time(use_async):
    # It keeps the connection open for 20 s; chit goes after 0.5 s of quiet.
    p = Answering(answer=False, hold=20)
    t = time.monotonic()
    sent = asyncio.run(chit.send_async(DATA, p.to, wait=0.5)) if use_async else chit.send(DATA, p.to, wait=0.5)
    took = time.monotonic() - t
    assert p.received() == DATA
    assert 0.5 <= took < 10, took
    assert sent == chit.Sent(b"", None, 0)


@pytest.mark.parametrize("use_async", [False, True])
def test_a_printer_that_closes_ends_the_wait(use_async):
    p = Answering(answer=False)
    t = time.monotonic()
    asyncio.run(chit.send_async(DATA, p.to, wait=10)) if use_async else chit.send(DATA, p.to, wait=10)
    assert p.received() == DATA
    assert time.monotonic() - t < 5


@pytest.mark.parametrize("use_async", [False, True])
def test_a_reset_after_the_whole_job_is_not_a_loss(use_async):
    # Some printers reset the connection, rather than closing it, once it has printed the job.
    p = Answering(answer=False, reset=True)
    job = picture_job()
    sent = asyncio.run(chit.send_async(job, p.to, wait=10)) if use_async else chit.send(job, p.to, wait=10)
    assert p.received() == job
    assert sent == chit.Sent(b"", None, 0)


def test_wait_must_be_more_than_nothing(tmp_path):
    for bad in (0, -1, float("inf")):
        with pytest.raises(ValueError, match="wait"):
            chit.send(DATA, str(tmp_path / "x"), wait=bad)
    with pytest.raises(ValueError, match="wait"):
        asyncio.run(chit.send_async(DATA, "127.0.0.1:9", wait=0))

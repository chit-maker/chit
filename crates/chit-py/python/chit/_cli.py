"""The `chit` command, installed with the package: the same as the `chit` binary."""

import signal
import sys

from . import _chit


def main() -> None:
    # Python catches Ctrl-C itself and would only see it once the command is done;
    # this hands it back, so Ctrl-C stops a long print or a wait at once, as it does the binary.
    # Only Python's own handler: Ctrl-C ignored by the shell (a background job) stays ignored.
    if signal.getsignal(signal.SIGINT) is signal.default_int_handler:
        signal.signal(signal.SIGINT, signal.SIG_DFL)
    sys.exit(_chit.command(sys.argv))

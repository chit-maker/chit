# The proxy protocol

How a program talks to [`chit serve`](commands/serve.md): what it sends, the headers it can add, and what comes back.

`chit serve` listens for print jobs, so a POS app points at it instead of the printer. Each connection's bytes go through the filter as they arrive: plain ESC/POS goes straight on, and a chit block is held until its `FS }`, then expanded. Jobs take turns at the printer, and each starts with the printer reset (`ESC @`), so settings one sender leaves behind never reach the next. What the printer sends back (`DLE EOT`, `GS a`, `GS ( H` replies) is relayed to the sender, along with chit's own replies. Replies wait while the sender is still sending, and go once it has paused for a tenth of a second or finished: a sender that hangs up with replies unread is reset by its own system, which drops whatever of the job it hadn't sent yet. A sender that asks and waits for the answer has paused, so it gets it. When a sender has finished, the proxy keeps reading the printer until it has been quiet for 2 s with the job all sent (60 s at most), even if the sender has gone: a connection closed with replies unread is reset, and the end of the job lost (see [Why chit waits after sending](printers/connecting.md#why-chit-waits-after-sending)).

**Where it prints.** `--to` takes any printer [`chit print`](commands/print.md) does: on the network, by USB, or a device file ([Connecting to your printer](printers/connecting.md)). The replies of any printer that answers are relayed.

**Where it listens.** On this machine only, `127.0.0.1:9100`, unless `--listen` says where: a sender on another machine reaches the proxy only through an address, network interface or host name `--listen` names. `--listen` takes an address and port (`192.168.1.20:9100`, `[::1]:9100`), an interface and port (`en0:9100`) for each of its addresses, or a host name and port (`printhost.lan:9100`) for each address it resolves to, and can be given again for more; `0.0.0.0:9100` (or `[::]:9100`) is every network. When it starts, the proxy says each address and who can reach it: this machine only, the network on a named interface, or every network. There's no password, since a till or driver sending to port 9100 can't give one: listen only where the senders are ([Through the proxy](printers/connecting.md#through-the-proxy)).

Options: `--printer`, `--param` (defaults; a block's own values win), `--strict` / `--strictest`, `--tags`, `--block-timeout SECONDS` (a block not closed in time is dropped; default 30), `--quiet`. A block over 16 MB is dropped too.

**Safe by default.** Anyone who can reach the proxy can send it a chit, so it starts as `--safe`: no files, no `{raw}` (nor `{drawer}`, `{beep}`, `{status}`), no URLs, and no parameter deciding which file or raw bytes chit uses. Turn back on only what you need: `--files DIR` (once for each folder; reads only inside them), `--raw`, `--urls` (public addresses only, never the proxy's own network), `--param-sources`. `--unsafe` starts from `chit compile`'s settings instead, for a proxy nobody else can reach. See [Security](security.md).

**Inside a block**, before the chit text, a sender can add headers, each `FS`, a kind byte, UTF-8 text and `NUL`:

| Header | Means |
|---|---|
| `FS $ {"name":"Jo","n":3} NUL` | Values for `{params}`, a JSON object. |
| `FS ? 1 NUL` | Preview only: return a PNG, print nothing. `2` prints and returns the PNG of exactly what was sent. `0` just prints. |

**Replies** to the sender, each one frame. None can be mistaken for a printer's status bytes (`DLE EOT`, `GS a`):

| Reply | When |
|---|---|
| `FS \| 0.6.2 NUL` | Answer to the `FS \|` query: the interpreter's version. |
| `FS } text NUL` | When a block ends. The first line is `ok`, `ok with N errors`, `error: …` or `cancelled`; then each error and warning, one JSON object per line (as `chit check --format json`). |
| `FS ? n1 n2 n3 n4 PNG` | A preview, before its block's reply. The PNG's length is four bytes, least significant first. |

```
printf '\x1c|' | nc localhost 9100 | xxd                        # the version
printf '\x1c{1\x1c?1\x00{big}Hi\x1c}' | nc localhost 9100 | xxd   # a preview, nothing printed
```

**Templates.** Keep layouts as files on the proxy machine and send only the data. Start the proxy with `chit serve --files templates/`, put a chit such as `templates/badge.chit` there that begins with `{params name role}`, and send:

```
FS { 1
FS $ {"name":"Jo","role":"Leader"} NUL
{include badge.chit}
FS }
```

The included file sees the values. The proxy reads the file for each job, so a changed template is used from the next job on. Templates are deployed as files, like printer settings; they can't be saved over the wire.

**Values last one block.** A block's `FS $` values are laid over the proxy's `--param` defaults for that block only. The next block, on the same connection or another, starts again from the defaults. Definitions (`{def}`) don't carry from one block to the next either.

`chit::read_replies` splits what comes back into chit's replies and the printer's bytes. In Rust, the same proxy is `chit::serve::Proxy`, and the filter a piece at a time is `chit::Stream`.

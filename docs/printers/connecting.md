# Connecting to your printer

How chit talks to a printer: where it sends, and what it does after the last byte.

## Where chit sends

Every command that sends takes `--to`, the printer's address: `host:port` on the network, `usb:…` or a device file for USB, as below. The printer settings file can hold it instead, as `address`:

```toml
address = "192.168.1.100:9100"
```

Then a command given that file (`--printer kitchen.toml`, or the file `chit printer check` and `test` take) sends there with no `--to`. `chit printer new kitchen.toml --to 192.168.1.100:9100` writes it.

Two environment variables save giving the same options every time, for a shell or a program that always prints to one printer:

| Variable | Stands for | |
|---|---|---|
| `CHIT_TO` | `--to` | The printer's address, in any form `--to` takes. |
| `CHIT_PRINTER` | `--printer` | The printer settings file. |

```
export CHIT_PRINTER=kitchen.toml
chit preview order.chit -o order.png
chit print order.chit
```

Where the address comes from, the first that gives one winning:

1. `--to`
2. `CHIT_TO`
3. `address` in the printer settings, which come from `--printer`, else `CHIT_PRINTER`

A variable set but blank counts as unset. With no address at all, `chit print`, `chit logo` and `chit serve` say how to give one, and `chit printer check` and `test` write the bytes to stdout. `-o` on those two writes the bytes to a file even when `CHIT_TO` or `address` says where the printer is: only `--to` sends then. `chit printer new` takes `CHIT_TO` as its `--to`, and writes it as the new file's `address`. The `chit printer` commands take their settings file as their first word, not `--printer`, so `CHIT_PRINTER` doesn't stand in for it.

## Over the network

Most receipt printers take a job on TCP port 9100:

```
chit print order.chit --to 192.168.1.100:9100
```

### Why chit waits after sending

After the last byte, chit waits a moment before it finishes. It reads whatever the printer sends back until the printer has been quiet for 2 seconds (`--wait`, or `wait=` in Python), or closes, and 60 seconds at most; it also waits while the computer still has part of the job to send.

A printer answers status questions (`DLE EOT`, the bytes `10 04 n`) wherever they appear, even by chance inside a picture's data. A connection closed with those replies unread is reset by the computer, which throws away whatever of the job it hadn't sent yet: the printer gets half a picture and waits for the rest for ever, still saying it's online. Reading every reply before closing avoids that.

Over the network, chit also says the job has ended only once the printer has acknowledged all of it, where the computer can tell (Linux, macOS, and Windows 10 from 1703). Some printers reset the connection as soon as they see the end, and a reset with part of the job unacknowledged looks like a loss even when it all printed. A printer that acknowledges nothing more for 60 seconds (or the send's timeout) has its job ended anyway.

The answer to a chit's `{status}` is printed plainly:

```
192.168.1.100:9100: status: online, no errors
```

If the printer sent anything nobody asked for, chit warns on stderr:

```
warning: 192.168.1.100:9100: the printer sent 35 status bytes unasked: online, no errors; the job has 35 status questions (DLE EOT, 10 04 n) in it, which a picture's data may contain by chance
```

That's harmless once read. A warning that the printer hadn't taken the end of the job means it stopped: out of paper, or the cover open.

In Python, `chit.send` returns what the printer sent back (`replies`), the same report (`note`), and how much of the job it hadn't taken (`unsent`): see [Python](../sdk/python.md#sending-to-a-printer).

## By USB

A printer plugged in by USB is named by what it is, not by the socket it's in. [`chit usb`](../commands/usb.md) lists those plugged in, each with the address to give `--to`, then the printer's name and maker:

```
$ chit usb
usb:0416:5011:83700000000   POS80 Printer USB (STMicroelectronics)
```

### macOS and Windows

The address is `usb:`, then the printer's vendor and product numbers, four hex digits each as the printer reports them, then its serial number:

```
chit print order.chit --to usb:0416:5011:83700000000
chit print order.chit --to usb:0416:5011
```

Without the serial number the address means any printer of that vendor and product, which is enough while only one is plugged in. Chit sends only to a printer that matches everything written. If none does, it says so; if more than one does, it lists them all with their addresses and sends to none: it never chooses.

Chit sends the job and reads the printer's replies as it does over the network, and waits after the last byte the same way ([below](#why-chit-waits-after-sending)). It needs the printer to itself while it sends: if a print queue is printing on it at that moment, chit says the printer is busy and sends nothing. On macOS chit talks to the printer itself; on Windows it goes through the USB printer driver Windows already uses for it, so the printer's own queue keeps working too.

### Linux

On Linux a USB printer is a device file made by the kernel's `usblp` driver: `/dev/usb/lp0` for the first. `chit usb` lists them, with the maker and model each reports. Give the file to `--to`:

```
chit print order.chit --to /dev/usb/lp0
```

Writing to it needs permission, usually by being in the `lp` group. A `usb:` address on Linux is an error that says to use the device file.

[`chit serve`](../commands/serve.md) and [`chit logo`](../commands/logo.md) take the same addresses. A Mac or PC with the printer on USB can stand in for a printer on the network, its replies and all:

```
chit serve --to usb:0416:5011 --listen en0:9100
```

## Through the proxy

[`chit serve`](../commands/serve.md) stands between a till and the printer: the till sends to the proxy as it would to the printer, and the proxy sends on. It listens on port 9100 of this machine only (`127.0.0.1:9100`), so a till on another machine reaches it only when `--listen` says where:

```
chit serve --to 192.168.1.100:9100                          # this machine only
chit serve --to 192.168.1.100:9100 --listen en0:9100        # the network on en0 too
chit serve --to 192.168.1.100:9100 --listen 0.0.0.0:9100    # every network
```

`--listen` takes an address and port (`192.168.1.20:9100`, `[::1]:9100`), a network interface and port (`en0:9100`, `eth0:9100`, `Ethernet:9100` on Windows), which is each address the interface has when the proxy starts, or a host name and port (`printhost.lan:9100`), which is each address the name resolves to then. A name that is both an interface and a host is the interface. Give it again for more than one. When it starts, the proxy says each address it listens on and who can reach it:

```
chit 0.5.0 printing to 192.168.1.100:9100, listening on:
  127.0.0.1:9100, reached from this machine only
  192.168.1.20:9100, reached from the network on en0, 192.168.1.0/24
```

There's no password: a till or driver sending to port 9100 has no way to give one. Whoever can reach an address the proxy listens on can print, so listen only where the tills are. See [The proxy protocol](../proxy.md) and [Security](../security.md).

## Device files

A printer on a device file (`/dev/usb/lp0`, a serial port) is sent the job, and then its replies are read from the same file until it's quiet, as over the network:

```
chit print order.chit --to /dev/usb/lp0
```

A plain file is only written: nothing comes back from it.

On Windows a file is a path, with `\` or `/` (`C:\printers\out.bin`, `C:/printers/out.bin`), or a device (`--to \\.\COM3`): a drive letter is never taken for a host. A device there is only written, as a plain file is.

## Real-time commands

A few printer commands act the moment the printer sees them, not in their turn: the status questions (`DLE EOT`, the bytes `10 04 n`), recovering from an error and clearing the buffers (`DLE ENQ`, `10 05 n`), and opening the cash drawer or switching off (`DLE DC4`, `10 14 n`). They're made that way on purpose. A register printing a long receipt can open the drawer the instant the till button is pressed, and a program can ask whether the paper's out while the printer is stuck.

The cost is that the printer looks for those bytes everywhere, even inside another command's data, without regard to what they're part of. A picture whose dots happen to spell `10 14 01` opens the cash drawer. Pictures come from outside (a logo, a photo, an image from a URL), so a crafted one could do it on purpose.

### Chit never sends one by accident

- **Pictures, stored logos and icons** lose one dot wherever their data would hold such a pair: the `10` byte becomes `00`. You can't see it on paper, and the preview, drawn from the same bytes, shows it too. A hint says how many dots were cleared (C056).
- **Barcode and QR data** that would hold one is an error (C057): a code can't lose a dot.
- **Everything chit sends is checked** before it goes: a pair anywhere chit didn't put one on purpose stops that part of the job (C059).
- **Bytes from another program,** passed through `chit filter` or `chit serve`, are never changed, but chit warns when it finds such a pair inside another command's data, or made where a chit block's output meets them: a block may end on `10` (`ESC J 16` feeds 16 dots) and the bytes after it start with `14 01` (C060).

### Sending one on purpose

- **In a receipt:** `{drawer}` opens the cash drawer, `{beep}` sounds the buzzer and `{status}` asks for the printer's status. `{drawer}` uses `ESC p`, which isn't real-time: the drawer opens in its turn, after what's before it has printed, which is what a receipt wants.
- **At once:** `{raw 10 14 01 00 08}` sends the real-time drawer command as written. It works, with a warning that names what it does (C058), so it's never sent by mistake. A status question on its own is sent quietly.
- **Outside a chit:** bytes before or after the chit in a stream, or on their own connection to the printer, pass straight through `chit filter` and `chit serve`. A register's "open the drawer now" works as the printer intends.

# Overview

<img class="chitty" src="brand/chitty-printing.svg" width="130" alt="Chitty, chit's mascot: a receipt slip printing out of a printer, torn off, then smiling">

Chit is a small language for thermal receipt printers. Write what the paper should look like, and chit makes the right ESC/POS for the printer in hand, whether the chit comes from a script, a POS app or an AI.

**Why chit**

- **What you see is what prints.** The [preview](commands/preview.md) is drawn from the same bytes the printer gets, [`chit explain`](commands/explain.md) says how each line will print, and chit never changes what you wrote without a warning.
- **Fast.** Text, barcodes and QR codes use the printer's own fonts and commands. Pictures and outline fonts are drawn only where they're needed, and print nearly as fast.
- **Every language.** Japanese, Chinese and Korean, Arabic and Hebrew right to left, Thai, emoji: on printers whose own fonts have none of them.
- **Plenty to print with.** Boxes, tables, barcodes, QR codes, drawings, icons, pictures and turned text, and [templates](guide/templates.md) with values filled in.
- **Portable.** One engine, byte for byte the same: the command line on macOS, Linux and Windows, Rust, [Python](sdk/python.md), and [JavaScript](sdk/web.md) in Node and the browser. It prints over the network, USB or a device file.
- **In front of what you have.** The [proxy](proxy.md) sits between an existing POS app and its printer; the app doesn't change.
- **It knows printers' faults.** A settings file says what each printer can do and what it [gets wrong](reference/printers-that-get-things-wrong.md), learnt from real printers.
- **Safe.** A [safe mode](security.md) for chits from strangers, limits so a typo can't feed metres of paper, and nothing that writes the printer's memory or changes its settings unless you ask.
- **Easy to generate.** Plain text, no loops: any template engine or AI can write it, and [the whole language](language.md) fits on one page.

## A first look

```chit
{{#include readme/sushi.chit}}
```

<img src="readme/sushi.png" width="384" alt="The printed receipt: 寿司 in large type, SUSHI KAZU, three items with dotted leaders, the total, a QR code and ありがとうございました">

The Latin text and the total print in the printer's own font, and the QR code is the printer's own too. The Japanese and the display face are drawn as images. `chit explain` lists which is which, and why.

## How it works

A chit block sits inside an ordinary ESC/POS stream, between `FS { 1` and `FS }`. Chit replaces each block with plain ESC/POS and passes everything else through untouched, so the printer never sees chit.

```mermaid
flowchart LR
    app["script, POS app<br/>or designer"] -- "ESC/POS with<br/>chit blocks" --> chit
    settings[("printer<br/>settings")] -.-> chit
    chit -- "plain ESC/POS" --> printer["printer"]
    chit -. "ESC/POS, preview,<br/>problems" .-> app
```

- **Native where it can:** the printer's own fonts, box characters, barcodes and QR codes.
- **An image where it must:** Unicode the printer's code pages lack, outline fonts, shapes, pictures, turned blocks.
- **For your printer:** a settings file says what your printer can do and what it gets wrong, and chit builds for it. See [Printers that get things wrong](reference/printers-that-get-things-wrong.md).

## Ways to use it

- **In your browser:** the [playground](play/), to write a chit and see the printout as you type, with nothing to install. The examples in this book open in it.
- **The command line:** [`chit compile`](commands/compile.md) to bytes, [`chit print`](commands/print.md) to a printer, [`chit preview`](commands/preview.md) to a picture, [`chit explain`](commands/explain.md) and [`chit check`](commands/check.md) to see how it will print and what's wrong.
- **The proxy:** [`chit serve`](commands/serve.md) sits in front of the printer, so a POS app prints to it as if it were the printer.
- **In your app:** the library in Rust, the [Python](sdk/python.md) package (`pip install chit-maker`) and the [JavaScript and TypeScript](sdk/web.md) package (`npm install @chit-maker/chit`), for Node and the browser. See [Using chit in your app](sdk/overview.md).

Chit runs on macOS, Linux and Windows: see [Install](start/install.md#operating-systems).

## Your printer

Receipt printers differ: in width, in the characters they have, in what they can draw themselves, and in what they get wrong. So chit builds for the printer in hand, and what you write prints correctly and consistently on each. A [settings file](printers/settings.md) per printer says what it has and does: its width, code pages, fonts, stored logos and faults. [`chit printer`](commands/printer.md) makes the file, prints short tests and records what they show, so you don't need to know the details.

## Where next

- [Your first chit](start/first-chit.md), to write, preview and print one.
- [Tags](reference/README.md): every tag, with its options and examples.
- [Writing chit](guide/text-and-modes.md): how the language works.
- [Diagnostic codes](reference/diagnostic-codes.md): what each problem means.

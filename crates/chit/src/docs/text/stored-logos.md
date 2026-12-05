## Stored logos

A printer can hold logos in its flash memory and print them itself, fast and sharp. The printer settings
list the ones it holds, by key, with the file each came from; `{logo A1}` prints one.

```toml
[logos]
A1 = "logos/shop.png"                                     # held by the printer
B2 = { file = "logos/stamp.png", dither = "floyd", width = "40mm" }
1  = { file = "logos/old.png", stored = false }           # not held: chit draws it
```

- **The key decides the commands.** Two characters (from `0x20` to `0x7E`) are NV graphics (`GS ( L`): use these.
  A number from 1 to 255 is an old NV bit image (`FS q` / `FS p`), for printers that only have those or already hold
  logos stored that way. Numbered logos are one list, 1 to n with no gaps, because `FS q` stores them all at once.
- **A printer that lacks `GS ( L`** (in the settings' `lacks`) is never sent it: give its logos numbered keys. There,
  `chit logo upload`, `delete` and `list` refuse two-character keys before writing anything, and `{logo A1}` is drawn
  from its file, or left out if the settings don't list it, with a `no-graphics-logo` warning.
- **Listed means held,** unless `stored = false`: then chit always draws the file.
- **`dither`, `width` and `inverse`** say how the file becomes dots, as for `{image}`; `dither` starts at `threshold`, and
  `width` is in `mm`, `dots` or `%` of the paper. Uploading, the preview and drawing it all use them, so all three show the same dots.
- **Paths are relative to the settings file.** A bad key, a gap in the numbers, an unknown option or a file that can't be read
  stops the settings loading. A file that isn't a picture is a `bad-logo` error where the logo is used.
- **Drawn where it must be:** inside a box, table, layer or canvas, a stored logo is drawn from its file. A key the settings
  don't list is still sent (`unknown-logo` warning), and the preview draws a labelled box for it.
- **`chit logo upload shop.png --key A1 --to kitchen:9100 --printer kitchen.toml`** stores a logo and writes its entry
  (`--dither`, `--width`, `--inverse` as above). It checks the printer has room, and waits until the printer has finished
  writing before it returns: don't switch the printer off before then. A numbered key re-stores every numbered logo,
  since `FS q` replaces them all. Storing NV graphics clears the numbered logos on Epson printers, so it's refused while
  the settings list stored ones, unless `--replace-numbered` (which marks them `stored = false`).
- **Some printers store less than Epson's maximum,** and fail without saying so above it. `logo_max_bytes` in the settings
  is the most logo data (width times height over 8) one store may hold: one NV graphics logo, or all the numbered logos
  together. An upload over it is refused before anything is written, with a `--width` that fits.
- **`chit logo delete A1`** (or `--all`) removes one and its entry; a numbered logo only from the end, as the rest would be renumbered.
  **`chit logo list`** shows what the printer holds next to the settings, and `--fix` marks the missing ones `stored = false`.
  Numbered logos can't be listed: print one to check it.
- **The printer's flash memory wears with writes,** so store logos rarely, when setting a printer up: never on every print.
  `chit filter` and `chit serve` never store logos.
- **To check a stored logo, print it:** `chit logo upload` prints nothing, and says once it's stored how to see it,
  `echo '{center}{logo 1}{/center}' | chit print - --printer kitchen.toml --to kitchen:9100`, or put `{logo 1}` in a chit
  of your own. If it doesn't print, or prints wrong, set `stored = false` on that logo in the settings: chit then draws
  it from its file. If a numbered logo prints at the left though centred, the printer's `FS p` ignores the alignment:
  add the quirk `fs_p_ignores_align`, and chit places it with the margin.

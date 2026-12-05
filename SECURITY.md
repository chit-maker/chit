# Security

## Reporting a vulnerability

Please report it privately, not in a public issue: use **Report a vulnerability** on the repository's Security tab ([github.com/chit-maker/chit/security/advisories/new](https://github.com/chit-maker/chit/security/advisories/new)). Only the maintainers see it.

A good report holds:

- **What it lets someone do,** and who: the writer of a chit, a sender to `chit serve`, a value passed in as a parameter.
- **How to reproduce it:** the smallest chit, the command and its switches (`--safe`, `--files` and so on), and the printer settings file, if one matters.
- **`chit --version`**, and the operating system.
- **What you expected** chit to do instead.

You'll get a reply in the advisory. Once a fix is out, the advisory is published, with credit to you if you'd like it.

## Using chit safely

A chit can read files, fetch pictures and send bytes straight to the printer. For chits or values you don't trust, see [Security](docs/security.md) in the book: what a chit can reach, `--safe` and its switches, and what they don't cover.

# Versions and changes

Chit has two version numbers: the language's, and the program's.

## The language version

A chit sent through `chit serve`, inside a stream of ordinary printer bytes, goes in an envelope, `FS { 1 … FS }`. The `1` is the language version: what the tags mean. A `.chit` file given to `chit print` or `chit compile` needs no envelope; it's read as the current version.

- **Within a version, nothing changes meaning.** New tags and options can be added, but a chit written for version 1 prints the same with every later chit that speaks version 1.
- **A new version is only for a change that would break old chits.** Chit would keep reading version 1 the old way, so old chits still print.
- **A version chit doesn't speak is skipped,** with an error ([C010](../reference/diagnostic-codes.md), `unknown-version`). Everything outside that block still prints.

## The program version

`chit --version` says which chit you have:

```
$ chit --version
chit 0.5.0
```

From a program:

| Where | The version |
| --- | --- |
| Rust | `chit::VERSION` |
| Python | `chit.__version__` |
| The browser | `chit.version` |
| [Results as data](../sdk/results.md) | the `version` field |

Chit numbers its releases as `major.minor.patch`. Until the language is stable they're 0.x: 0.5.0 is the first release. From 1.0.0:

- **Major** is the language version it speaks.
- **Minor** goes up when features are added: a sender that needs a feature checks for "at least 1.3".
- **Patch** is fixes only.

## Changes

Each release's changes are in [`CHANGELOG.md`](https://github.com/chit-maker/chit/blob/main/CHANGELOG.md), and at the top of its [release page](https://github.com/chit-maker/chit/releases).

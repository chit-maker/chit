<!-- The reference text for `{now}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

It's the time the interpreter renders the chit (in the proxy, when the job comes through; with `chit compile`, when that runs), not when the sender wrote it or the paper comes out, so a reprint shows the reprint time and bytes saved to a file keep the time they were made. A sender who wants a fixed time passes it in as a parameter; `--now` sets it for tests.

## Options in detail

### format

The default prints `Mon 23 Nov 2026, 19:05`. Quote a pattern with spaces in it. Everything that isn't a code prints as written; characters the printer lacks make the line raster.

These are the codes, and the only ones chit promises:

| Code | Gives | |
|---|---|---|
| `%Y` | `2026` | year |
| `%y` | `26` | year, two digits |
| `%m` | `11` | month, two digits |
| `%b` | `Nov` | month, short name (English) |
| `%B` | `November` | month, full name (English) |
| `%d` | `03` | day of the month, two digits |
| `%a` | `Mon` | weekday, short name (English) |
| `%A` | `Monday` | weekday, full name (English) |
| `%j` | `327` | day of the year, three digits |
| `%V` | `48` | ISO week, two digits: week 1 holds the year's first Thursday, so 1 January can be in week 52 or 53 of the year before |
| `%H` | `19` | hour, 24-hour clock, two digits |
| `%I` | `07` | hour, 12-hour clock, two digits (`12` at midnight and noon) |
| `%M` | `05` | minute |
| `%S` | `00` | second |
| `%p` | `PM` | `AM` or `PM` |
| `%P` | `pm` | `am` or `pm` |
| `%z` | `+0930` | offset from UTC |
| `%Z` | `ACST` or `+09:30` | with `tz=`, the zone's abbreviation; without it, only the offset, since that's all chit knows of the local zone |
| `%%` | `%` | a literal `%` |

A `-` drops the leading zero from a number code: `%-d`, `%-m`, `%-H`, `%-I`, `%-j` (`3`, not `03`). It works the same on every platform.

Any other code, or `-` on a code that gives words, is an error and prints nothing.

### tz

A zone name from the tz database, spelt as it is there: `Australia/Darwin`, `Europe/London`, `UTC`. With `tz=`, `%Z` gives the zone's abbreviation (`ACST`, `AEDT`); without it, `%Z` gives only the offset (`+09:30`). An unknown zone is an error, and the time prints in the local zone.

## Native or raster

It's text, so native unless the format uses characters the printer lacks.

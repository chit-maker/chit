<!-- The reference text for `{now}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

It's the time the interpreter renders the chit (in the proxy, when the job comes through; with `chit compile`, when that runs), not when the sender wrote it or the paper comes out, so a reprint shows the reprint time and bytes saved to a file keep the time they were made. A sender who wants a fixed time passes it in as a parameter; `--now` sets it for tests.

## Options in detail

### format

The default prints `Mon 23 Nov 2026, 19:05`. Quote a pattern with spaces in it. A `-` drops the leading zero (`%-d`, `%-I`), and `%%` is a literal `%`. A pattern that can't be formatted, such as `%Q`, is an error and prints nothing. Characters the printer lacks in the pattern make the line raster.

### tz

A zone name from the tz database, spelt as it is there: `Australia/Darwin`, `Europe/London`, `UTC`. With `tz=`, `%Z` gives the zone's abbreviation (`ACST`, `AEDT`); without it, `%Z` gives only the offset (`+09:30`). An unknown zone is an error, and the time prints in the local zone.

## Native or raster

It's text, so native unless the format uses characters the printer lacks.

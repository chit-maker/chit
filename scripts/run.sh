#!/usr/bin/env bash
# Runs one verb (build, test, lint, …) for the parts named, or for every part
# that has it. A part is a folder here; its verbs are the scripts in it
# (scripts/rust/test.sh). Every part runs even when one fails, and the
# summary at the end says which passed.
#
#   scripts/run.sh test             every part with a test.sh
#   scripts/run.sh test rust wasm   those parts
set -uo pipefail

here=$(cd "$(dirname "$0")" && pwd)
cd "$here/.."

verb=${1:?usage: scripts/run.sh VERB [PART…]}
shift

# Parts run in this order, as later ones use what earlier ones build;
# a part not listed runs after them, in name order.
order="rust grammars wasm npm python book"

if [ $# -gt 0 ]; then
    # A named part without this verb is skipped, so `just check book` lints
    # the book though it has no tests.
    parts=""
    for p in "$@"; do
        if [ ! -d "scripts/$p" ]; then
            echo "no part \`$p\`: parts are folders in scripts/" >&2
            exit 2
        fi
        if [ -f "scripts/$p/$verb.sh" ]; then
            parts="$parts $p"
        else
            echo "($p has no $verb)"
        fi
    done
    if [ -z "$parts" ]; then
        echo "nothing to $verb"
        exit 0
    fi
else
    parts=""
    for p in $order; do
        [ -f "scripts/$p/$verb.sh" ] && parts="$parts $p"
    done
    for f in scripts/*/"$verb.sh"; do
        [ -f "$f" ] || continue
        p=$(basename "$(dirname "$f")")
        case " $order " in *" $p "*) ;; *) parts="$parts $p" ;; esac
    done
    if [ -z "$parts" ]; then
        echo "no part has a $verb (scripts/*/$verb.sh)" >&2
        exit 2
    fi
fi

bold=$'\e[1m' green=$'\e[32m' red=$'\e[31m' plain=$'\e[0m'
[ -t 1 ] || { bold='' green='' red='' plain=''; }

passed="" failed=""
for p in $parts; do
    printf '\n%s▶ %s %s%s\n' "$bold" "$verb" "$p" "$plain"
    start=$SECONDS
    if bash "scripts/$p/$verb.sh"; then
        passed="$passed $p ($((SECONDS - start)) s)"
    else
        failed="$failed $p ($((SECONDS - start)) s)"
    fi
done

echo
[ -n "$passed" ] && printf '%s✓ %s:%s%s\n' "$green" "$verb" "$passed" "$plain"
[ -n "$failed" ] && { printf '%s✗ %s:%s%s\n' "$red" "$verb" "$failed" "$plain"; exit 1; }
exit 0

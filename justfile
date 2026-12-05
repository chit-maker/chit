# Each recipe calls a script in scripts/, which also runs on its own.
# A part is a folder in scripts/ (rust, book, …) and its verbs are the scripts in
# it; `just test` runs every part's tests, `just test rust` one part's.

set shell := ["bash", "-cu"]

# Your own recipes, never committed.
import? 'local/justfile'

# List the recipes
default:
    @just --list

# Check the tools the build and tests need
setup:
    scripts/setup.sh

# Build the parts named, or all
build *parts:
    scripts/run.sh build {{ parts }}

# Test the parts named, or all
test *parts:
    scripts/run.sh test {{ parts }}

# Lint the parts named, or all
lint *parts:
    scripts/run.sh lint {{ parts }}

# Lint, then test, the parts named, or all: the everyday check
check *parts:
    #!/usr/bin/env bash
    status=0
    scripts/run.sh lint {{ parts }} || status=1
    scripts/run.sh test {{ parts }} || status=1
    exit $status

# After an intended change: rewrite the snapshots that changed, then review them
snapshots:
    scripts/rust/snapshots.sh

# Regenerate the docs made from the code (`just build book`)
docs:
    scripts/book/build.sh

# After changing Chitty's SVGs in docs/brand: remake the PNGs and the book's favicon
brand:
    scripts/brand/png.sh

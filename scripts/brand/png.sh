#!/usr/bin/env bash
# Makes Chitty's PNGs and the book's favicon from the SVGs in docs/brand,
# which are the source: the favicon at 16, 32, 64, 128, 180 (apple-touch)
# and 512 px, and docs/theme/favicon.{svg,png}, where mdBook looks for them.
# Needs rsvg-convert (brew install librsvg). Review and commit what changed.
set -euo pipefail
cd "$(dirname "$0")/../.."

brand=docs/brand
for px in 16 32 64 128 180 512; do
    # Each size from the drawing made for it: heavier lines and no smile at
    # 16 px, finer lines from 64 px up.
    case $px in
        16) src=chitty-favicon-16.svg ;;
        32) src=chitty-favicon.svg ;;
        *) src=chitty-favicon-64.svg ;;
    esac
    rsvg-convert -w "$px" -h "$px" "$brand/$src" -o "$brand/chitty-favicon-$px.png"
done

mkdir -p docs/theme
cp "$brand/chitty-favicon.svg" docs/theme/favicon.svg
cp "$brand/chitty-favicon-32.png" docs/theme/favicon.png
echo "made the PNGs in $brand and docs/theme/favicon.{svg,png}"

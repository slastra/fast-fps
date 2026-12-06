#!/bin/bash
# Render the cards' icons (art/icons.txt) from game-icons.net into
# assets/icons/<card>.png: white on transparent, 128 px, for the game to
# tint, and the credits beside them (LICENSE.txt). Fetches the icon set into
# target/game-icons the first time.
#
#   scripts/card-icons.sh
#
# Needs: git, and resvg or rsvg-convert.
set -euo pipefail
cd "$(dirname "$0")/.."

SET=target/game-icons
if [ ! -d "$SET" ]; then
    git clone -q --depth 1 https://github.com/game-icons/icons.git "$SET"
fi
mkdir -p assets/icons

render() {
    if command -v resvg >/dev/null; then
        resvg -w 128 -h 128 "$1" "$2"
    else
        rsvg-convert -w 128 -h 128 -o "$2" "$1"
    fi
}

tmp=$(mktemp --suffix .svg)
trap 'rm -f "$tmp"' EXIT
credits=assets/icons/LICENSE.txt
cat >"$credits" <<'TEXT'
The cards' icons are from game-icons.net (https://game-icons.net), licensed under
Creative Commons Attribution 3.0 (https://creativecommons.org/licenses/by/3.0/).
Rendered white from the originals; otherwise unchanged.

TEXT
grep -v '^#' art/icons.txt | while IFS='|' read -r card icon; do
    [ -n "$card" ] || continue
    svg="$SET/$icon.svg"
    if [ ! -f "$svg" ]; then
        echo "card-icons: no icon $icon (for $card)" >&2
        exit 1
    fi
    slug=$(echo "$card" | tr 'A-Z ' 'a-z-')
    # Each icon is white on a black square; drop the square.
    sed 's|<path d="M0 0h512v512H0z"/>||' "$svg" >"$tmp"
    render "$tmp" "assets/icons/$slug.png"
    echo "$slug.png: \"${icon#*/}\" by ${icon%%/*}" >>"$credits"
    echo "$card: $icon"
done

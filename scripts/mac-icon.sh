#!/bin/bash
# Draws frontend/assets/icons/Codez.icns again from app-icon.svg. Only needed after a change of the icon.
set -euo pipefail
cd "$(dirname "$0")/../frontend/assets/icons"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/Codez.iconset"

for size in 16 32 128 256 512; do
    for scale in 1 2; do
        pixels=$((size * scale))
        name="icon_${size}x${size}"
        [ "$scale" = 2 ] && name="$name@2x"
        sips --setProperty format png --resampleHeightWidth "$pixels" "$pixels" app-icon.svg \
            --out "$work/Codez.iconset/$name.png" > /dev/null
    done
done
iconutil --convert icns "$work/Codez.iconset" --output Codez.icns
echo "frontend/assets/icons/Codez.icns"

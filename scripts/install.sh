#!/bin/bash
# Installs the latest Codez on a Mac or on Linux:
#   curl -fsSL https://raw.githubusercontent.com/GtechGovind/codez/main/scripts/install.sh | bash
set -euo pipefail

case "$(uname -sm)" in
    "Darwin arm64") file="macos-arm64.dmg" ;;
    "Linux x86_64") file="linux-x86_64.tar.gz" ;;
    *) echo "There is no installer for $(uname -sm) yet. Build Codez from source: https://github.com/GtechGovind/codez" >&2; exit 1 ;;
esac
latest=$(curl -fsSL https://api.github.com/repos/GtechGovind/codez/releases/latest)
url=$(grep -o "https://[^\"]*-$file" <<< "$latest" | head -1)
[ -n "$url" ] || { echo "The latest release has no $file" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
echo "Downloading $url"
curl -fL --progress-bar "$url" -o "$work/$file"

if [ "$(uname -s)" = Darwin ]; then
    to=${CODEZ_INSTALL_DIR:-/Applications}
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/disk" "$work/$file"
    rm -rf "$to/Codez.app"
    cp -R "$work/disk/Codez.app" "$to"
    hdiutil detach -quiet "$work/disk"
    echo "Codez is in $to."
else
    to=${CODEZ_INSTALL_DIR:-$HOME/.local}
    mkdir -p "$to"
    tar --extract --gzip --file "$work/$file" --strip-components 1 --directory "$to"
    echo "Codez is in $to/bin. Start it from your apps, or with: $to/bin/codez"
fi

#!/bin/bash
# Builds target/release/Codez.app. Arguments go to cargo, such as --offline.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --package codez-app --bin codez "$@"

target=${CARGO_TARGET_DIR:-target}
app="$target/release/Codez.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' frontend/Cargo.toml | head -1)

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$target/release/codez" "$app/Contents/MacOS/codez"
cp frontend/assets/icons/Codez.icns "$app/Contents/Resources/Codez.icns"
sed "s/@VERSION@/$version/" scripts/Info.plist > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

# Ad hoc: good for this Mac only. Every build counts as a new program, see "On a Mac" in README.md.
codesign --force --sign - --identifier io.github.gtechgovind.codez "$app"
codesign --verify --strict "$app"
echo "$app"

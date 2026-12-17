#!/bin/bash
# Builds target/release/Codez.app. Arguments go to cargo, such as --offline.
# With DMG=1 it also makes target/release/Codez-<version>-macos-<processor>.dmg, to give to others.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --package codez-app --bin codez "$@"

target=${CARGO_TARGET_DIR:-target}
app="$target/release/Codez.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' frontend/Cargo.toml | head -1)

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$target/release/codez" "$app/Contents/MacOS/codez"
strip -x "$app/Contents/MacOS/codez"
cp frontend/assets/icons/Codez.icns "$app/Contents/Resources/Codez.icns"
sed "s/@VERSION@/$version/" scripts/Info.plist > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

# Without a certificate it is signed ad hoc: good for this Mac only, and every build counts as a new program,
# see "On a Mac" in README.md.
codesign --force --sign "${CODEZ_SIGN_IDENTITY:--}" --identifier io.github.gtechgovind.codez "$app"
codesign --verify --strict "$app"
echo "$app"

if [ -n "${DMG:-}" ]; then
    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    cp -R "$app" "$folder"
    ln -s /Applications "$folder/Applications"
    dmg="$target/release/Codez-$version-macos-$(uname -m).dmg"
    hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname Codez -srcfolder "$folder" "$dmg"
    echo "$dmg"
fi

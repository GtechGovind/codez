#!/bin/bash
# Puts installers on the release of a tag: scripts/attach.sh v0.0.1 file... It makes the release if there is none,
# with the notes from scripts/release-notes.sh, and keeps SHA256SUMS.txt up to date with every installer on it.
# A file that is already there stays.
set -euo pipefail
tag=$1
shift
dir=$(dirname "$0")

if ! gh release view "$tag" > /dev/null 2>&1; then
    notes=$(mktemp)
    "$dir/release-notes.sh" "$tag" > "$notes"
    gh release create "$tag" --verify-tag --title "Codez ${tag#v}" --notes-file "$notes" \
        || gh release view "$tag" > /dev/null # another workflow was faster
fi

there=$(gh release view "$tag" --json assets --jq '.assets[].name')
for file in "$@"; do
    if grep -qxF "$(basename "$file")" <<< "$there"; then
        echo "$(basename "$file") is already there"
    else
        gh release upload "$tag" "$file"
    fi
done

# The checksums of all installers on the release, so the last system to finish leaves the full list.
sums=$(mktemp -d)
gh release download "$tag" --dir "$sums" --pattern "Codez-*"
if command -v sha256sum > /dev/null; then sum=(sha256sum); else sum=(shasum -a 256); fi
(cd "$sums" && "${sum[@]}" Codez-* > SHA256SUMS.txt)
gh release upload "$tag" "$sums/SHA256SUMS.txt" --clobber
rm -rf "$sums"

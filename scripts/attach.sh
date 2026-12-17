#!/bin/bash
# Puts installers on the release of a tag: scripts/attach.sh v0.0.1 file... It makes the release if there is none.
# A file that is already there stays.
set -euo pipefail
tag=$1
shift
gh release view "$tag" > /dev/null 2>&1 || gh release create "$tag" --verify-tag --generate-notes --title "Codez ${tag#v}" \
    || gh release view "$tag" > /dev/null # another workflow was faster
there=$(gh release view "$tag" --json assets --jq '.assets[].name')
for file in "$@"; do
    if grep -qxF "$(basename "$file")" <<< "$there"; then
        echo "$(basename "$file") is already there"
    else
        gh release upload "$tag" "$file"
    fi
done

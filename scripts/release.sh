#!/bin/bash
# Prepares a release: scripts/release.sh 0.4.0
# Raises the version everywhere, moves the notes under [Unreleased] in CHANGELOG.md to a section of the version,
# and opens a pull request. When it is merged, .github/workflows/tag.yml tags it and builds the installers.
set -euo pipefail
cd "$(dirname "$0")/.."
version=${1:?give the new version, such as 0.4.0}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not a version: $version" >&2; exit 1; }
old=$(sed -n 's/^version = "\(.*\)"/\1/p' frontend/Cargo.toml | head -1)
[ "$version" != "$old" ] || { echo "already $version" >&2; exit 1; }
git diff --quiet && git diff --cached --quiet || { echo "commit or stash your changes first" >&2; exit 1; }
notes=$(awk '/^## \[Unreleased\]/ {on=1; next} /^## \[/ {on=0} on && NF' CHANGELOG.md)
[ -n "$notes" ] || { echo "CHANGELOG.md has nothing under [Unreleased]" >&2; exit 1; }
today=$(date +%F)

git switch -c "release/$version"
sed -i.bak "s/^version = \"$old\"/version = \"$version\"/" backend/Cargo.toml frontend/Cargo.toml
sed -i.bak "s/^version: .*/version: $version/; s/^date-released: .*/date-released: $today/" CITATION.cff
sed -i.bak "s/\"softwareVersion\": \"[^\"]*\"/\"softwareVersion\": \"$version\"/" docs/index.html
# perl, because the sed of macOS does not make a new line of \n.
V=$version O=$old D=$today perl -pi -e 's/^## \[Unreleased\]$/## [Unreleased]\n\n## [$ENV{V}] - $ENV{D}/;
    s{^\[Unreleased\]: (.*)/compare/v\Q$ENV{O}\E\.\.\.HEAD$}{[Unreleased]: $1/compare/v$ENV{V}...HEAD\n[$ENV{V}]: $1/compare/v$ENV{O}...v$ENV{V}}' CHANGELOG.md
rm -f backend/Cargo.toml.bak frontend/Cargo.toml.bak CITATION.cff.bak docs/index.html.bak
cargo update --workspace --quiet
scripts/release-notes.sh "v$version" > /dev/null

git commit -qam "Release $version"
git push -q -u origin "release/$version"
gh pr create --base main --head "release/$version" --title "Release $version" \
    --body "Version $version. When this is merged, the Tag workflow tags \`v$version\` and builds the installers."

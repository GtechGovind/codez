#!/bin/bash
# Prints the notes of a release: .github/release-template.md, filled with the section of the version in CHANGELOG.md.
#   scripts/release-notes.sh v0.2.0
# Fails if CHANGELOG.md has no section or no compare link for the version, so a release never goes out without notes.
set -euo pipefail
cd "$(dirname "$0")/.."
version=${1#v}

changes=$(awk -v head="## [$version]" '
    index($0, head) == 1 { found = 1; next }
    found && /^## \[/ { exit }
    found { print }
' CHANGELOG.md | sed '/./,$!d' | awk '
    # GitHub shows every line break in release notes, so each point of the changelog becomes one line.
    /^  +[^ -]/ && last != "" { sub(/^ +/, ""); last = last " " $0; next }
    { if (started) print last; last = $0; started = 1 }
    END { if (started) print last }
')
# The changelog's ### headings go one level below "What's new".
changes=$'\n'$changes
changes=${changes//$'\n'### /$'\n'#### }
changes=${changes#$'\n'}
[ -n "$changes" ] || { echo "CHANGELOG.md has no section for $version" >&2; exit 1; }

compare=$(grep -m1 "^\[$version\]: " CHANGELOG.md | cut -d' ' -f2-)
[ -n "$compare" ] || { echo "CHANGELOG.md has no link for $version" >&2; exit 1; }

template=$(cat .github/release-template.md)
template=${template//\{\{VERSION\}\}/$version}
template=${template//\{\{COMPARE\}\}/$compare}
printf '%s\n' "${template//\{\{CHANGES\}\}/$changes}"

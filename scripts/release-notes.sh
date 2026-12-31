#!/usr/bin/env bash
# Print the CHANGELOG.md section of a version, without its heading.
#
#   scripts/release-notes.sh 3.0
#
# GitHub takes a description of 125,000 characters at most. Of a longer section
# only what stands above its first "###" heading is printed, with a link to all.
set -euo pipefail
version=${1:?usage: $0 VERSION}
limit=125000
root=$(cd "$(dirname "$0")/.." && pwd)
notes=$(awk -v v="$version" '
    /^## / { if (found) exit; if ($0 == "## " v || index($0, "## " v " ") == 1) { found = 1; next } }
    found { print }
' "$root/CHANGELOG.md")
[[ -n ${notes//[[:space:]]/} ]] || { echo "No CHANGELOG section for $version" >&2; exit 1; }
if ((${#notes} > limit)); then
    short=$(awk '/^### / { exit } { print }' <<< "$notes")
    if [[ -z ${short//[[:space:]]/} ]] || ((${#short} > limit)); then
        echo "The section for $version has ${#notes} characters, GitHub takes $limit:" \
            "say what matters above its first ### heading" >&2
        exit 1
    fi
    notes="$short"$'\n\n'"All changes: [CHANGELOG.md](https://github.com/yhymid/XFeeder/blob/$version/CHANGELOG.md)"
fi
# A description keeps every line break, unlike a file: on a phone each line of a
# paragraph would end in the middle. A paragraph or an item is one line here.
awk '
    function flush() { if (line != "") print line; line = "" }
    /^ *```/ { flush(); print; code = !code; next }
    code || /^ *$/ || /^ *[#|]/ { flush(); print; next }
    /^ *- / || line == "" { flush(); line = $0; next }
    { sub(/^ +/, ""); line = line " " $0 }
    END { flush() }
' <<< "$notes"

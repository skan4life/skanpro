#!/usr/bin/env bash
# Publishes a SKANPro release (D-078) where every installed SKANPro looks
# for updates: the public repository skan4life/skanpro-releases.
#
#     tools/pack/publish-release.sh VERSION SETUP_EXE KEY_FILE NOTES_FILE
#
#   VERSION     x.y.z: must be the version built into SETUP_EXE (checked:
#               a feed that names a newer version than the program it
#               points to would offer the same update forever)
#   SETUP_EXE   SKANPro-Setup.exe of a Windows build (branch dist-windows)
#   KEY_FILE    the update signing key; it never goes into a repository
#   NOTES_FILE  the release's text, Markdown
#
# Signs latest.json for the release, makes the release vVERSION as a draft,
# puts both files on it, publishes it (it becomes "latest", which is what
# the feed's address names), then reads back what GitHub lists.
#
# Once SKANPro has users other than the owner, publish only with his
# go-ahead (D-078).
set -euo pipefail

REPO=skan4life/skanpro-releases
[ $# -eq 4 ] || { sed -n '2,20p' "$0"; exit 2; }
version=$1 setup=$2 key=$3 notes=$4
here=$(cd "$(dirname "$0")" && pwd)

[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not a version: $version" >&2; exit 2; }
built=$(python3 -I - "$setup" <<'PY'
import re, sys
data = open(sys.argv[1], "rb").read()
found = re.search(rb'name="SKANPro" version="(\d+\.\d+\.\d+)\.0"', data)
print(found.group(1).decode() if found else "")
PY
)
[ "$built" = "$version" ] || { echo "the program in $setup is version '${built:-unknown}', not $version" >&2; exit 1; }
if gh api "repos/$REPO/releases/tags/v$version" >/dev/null 2>&1; then
    echo "v$version is already published" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
url="https://github.com/$REPO/releases/download/v$version/SKANPro-Setup.exe"
python3 -I "$here/sign-feed.py" --key "$key" --version "$version" --release "$setup" \
    --url "$url" --os windows --out "$work/latest.json"

body=$(python3 -I -c 'import json, sys; print(json.dumps(open(sys.argv[1], encoding="utf-8").read()))' "$notes")
release=$(printf '{"tag_name":"v%s","target_commitish":"main","name":"SKANPro %s","body":%s,"draft":true}' "$version" "$version" "$body" |
    gh api -X POST "repos/$REPO/releases" --input - --jq .id)
echo "draft release $release"
for file in "$setup" "$work/latest.json"; do
    name=$(basename "$file")
    [ "$name" = latest.json ] || name=SKANPro-Setup.exe
    type=application/octet-stream
    [ "$name" = latest.json ] && type=application/json
    gh api -X POST "https://uploads.github.com/repos/$REPO/releases/$release/assets?name=$name" \
        -H "Content-Type: $type" --input "$file" --jq '"  " + .name + ": " + (.size | tostring) + " bytes"'
done
gh api -X PATCH "repos/$REPO/releases/$release" -F draft=false -f make_latest=true --jq '"published: " + .html_url'
gh api "repos/$REPO/releases/latest" --jq '"latest is " + .tag_name + ": " + ([.assets[] | .name + " " + (.size | tostring)] | join(", "))'

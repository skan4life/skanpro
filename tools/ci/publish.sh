#!/usr/bin/env bash
# Force-push a directory as the single commit of an orphan branch.
# Usage: publish.sh <branch> <dir>
set -euo pipefail
branch="$1"; dir="$2"
# A run dispatched from a branch other than the integration branch publishes
# beside it, as <branch>--<its branch> (slashes become dashes), so that work
# going on in parallel does not overwrite another's results.
ref="${GITHUB_REF_NAME:-}"
case "$ref" in
  ""|main|claude/project-thread-2xzu4l) ;;
  *) branch="$branch--${ref//\//-}" ;;
esac
echo "Publishing to $branch"
mkdir -p "$dir"
echo "commit ${GITHUB_SHA:-unknown} run ${GITHUB_RUN_ID:-0} $(date -u +%FT%TZ)" > "$dir/BUILD_INFO.txt"
cd "$dir"
rm -rf .git
git init -q -b "$branch"
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git add -A
git commit -q -m "Build output for ${GITHUB_SHA:-unknown}"
git push -q -f "https://x-access-token:${GITHUB_TOKEN}@github.com/${GITHUB_REPOSITORY}.git" "$branch"

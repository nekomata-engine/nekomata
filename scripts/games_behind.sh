#!/usr/bin/env bash
# Lists the community games' folders that are on a version main had before, one
# path a line: `git pull` alone doesn't move submodules. A folder with changes,
# or on a commit main never had, isn't listed.
#
# Usage: scripts/games_behind.sh
set -euo pipefail
cd "$(dirname "$0")/.."

while read -r _ path; do
  [[ -e "$path/.git" ]] || continue
  head=$(git -C "$path" rev-parse HEAD)
  [[ "$head" != "$(git rev-parse "HEAD:$path")" ]] || continue
  [[ -z "$(git -C "$path" status --porcelain)" ]] || continue
  if git log --format= --raw --no-abbrev HEAD -- "$path" | grep -F " $head " >/dev/null; then
    printf '%s\n' "$path"
  fi
done < <(git config --file .gitmodules --get-regexp '\.path$')

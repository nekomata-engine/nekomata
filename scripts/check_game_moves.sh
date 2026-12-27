#!/usr/bin/env bash
# Fails when a community game was added, or its `source` submodule moved to
# another commit, since <base>. ci.yml runs it on pull requests that didn't
# come from the "Share a game" issue. Removing a game passes.
#
# Usage: scripts/check_game_moves.sh <base commit>
set -euo pipefail

base="${1:?usage: check_game_moves.sh <base commit>}"

# --raw lines: ":<old mode> <new mode> <old id> <new id> <status>\t<path>".
# 160000 is a submodule's mode.
changes="$(git diff --raw --no-renames --ignore-submodules=none "$base" HEAD -- site/community/games)"
moved="$(awk -F '\t' '$1 ~ /^:[0-7]+ 160000 / && $2 ~ /\/source$/ { print $2 }' <<<"$changes")"

if [ -z "$moved" ]; then
  echo "No community game was added or moved."
  exit 0
fi

while read -r path; do
  echo "::error::$path was added or moved by hand."
done <<<"$moved"
cat <<'HELP'
A community game is added or updated through its "Share a game" issue, which
checks the commit and shows what to read before it is accepted:

1. Take the submodule change out of this branch.
2. Open the issue, with a tag of the game's repository:
   https://github.com/nekomata-engine/nekomata/issues/new?template=community_game.yml
3. The maintainer accepts it with the `accept-game` label or
   `just add-game <issue>`. Either one opens the pull request.

See site/README.md, "Accepting a community game".
HELP
exit 1

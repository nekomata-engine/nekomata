#!/usr/bin/env bash
# Tests for scripts/check_game_moves.sh, in a throwaway repository.
# Usage: scripts/test_check_game_moves.sh
set -euo pipefail

check="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check_game_moves.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
failures=0

git init -q
git config user.name test
git config user.email test@example.com

games=site/community/games
one=1111111111111111111111111111111111111111
two=2222222222222222222222222222222222222222

# link <name> <commit>: points the game's submodule at a commit.
link() { git update-index --add --cacheinfo "160000,$2,$games/$1/source"; }

# expect <pass|fail> <why>: commits what is staged, checks it, and goes back.
expect() {
  local want="$1" why="$2" got=pass
  git commit -q -m "$why"
  "$check" "$base" >out.txt 2>&1 || got=fail
  if [ "$got" = "$want" ]; then
    echo "ok: $why"
  else
    echo "FAILED: $why: wanted $want, got $got"
    cat out.txt
    failures=$((failures + 1))
  fi
  git reset -q --hard "$base"
}

mkdir -p "$games/snake"
echo '{}' >"$games/snake/item.json"
git add "$games/snake/item.json"
link snake "$one"
git commit -q -m base
base="$(git rev-parse HEAD)"

link snake "$two"
expect fail "a game moved to another commit"

link chess "$one"
expect fail "a new game"

echo '{"title": "Snake"}' >"$games/snake/item.json"
git add "$games/snake/item.json"
expect pass "only a game's item.json changed"

git rm -q -r --cached "$games/snake"
expect pass "a game removed"

echo hello >README.md
git add README.md
expect pass "nothing about games"

[ "$failures" -eq 0 ] || exit 1

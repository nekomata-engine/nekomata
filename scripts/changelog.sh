#!/usr/bin/env bash
# Print CHANGELOG.md: git-cliff's output (cliff.toml) with each release's
# highlights, docs/releases/X.Y.Z.md, under its heading. A release without
# that file has no highlights. Arguments go to git-cliff.
#
# Usage: scripts/changelog.sh [git-cliff options] <range>   (`just changelog`)
set -euo pipefail
cd "$(dirname "$0")/.."

RUST_LOG=warn git-cliff --config cliff.toml "$@" | awk '
  { print }
  /^## \[/ {
    version = $2
    gsub(/[][]/, "", version)
    file = "docs/releases/" version ".md"
    if ((getline line < file) > 0) {
      print "\n### Highlights\n"
      do print line; while ((getline line < file) > 0)
      close(file)
    }
  }
'

#!/usr/bin/env bash
# Print a version's notes for its GitHub release page: its CHANGELOG.md
# section with the highlights and breaking changes in view, and every other
# area folded under a heading that opens on a click.
#
# Usage: scripts/release_notes.sh X.Y.Z
set -euo pipefail
cd "$(dirname "$0")/.."

awk -v heading="## [${1:?usage: release_notes.sh X.Y.Z}]" '
  function close_area() { if (folded) print "</details>\n"; folded = 0 }
  /^## \[/ { close_area(); shown = index($0, heading) == 1; next }
  !shown { next }
  /^### / {
    close_area()
    if ($0 != "### Highlights" && $0 != "### Breaking changes") {
      print "<details>\n<summary><b>" substr($0, 5) "</b></summary>"
      folded = 1
      next
    }
  }
  { print }
  END { close_area() }
' CHANGELOG.md

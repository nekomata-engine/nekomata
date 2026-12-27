# 39. The website is static, and community items are files in the repo

Date: 2026-12-24

## Status

Accepted. Extended by ADR 0041: a community game is a submodule, and runs
on the release it names. Extended by ADR 0043: online leaderboards need a
server, which stays apart from the site.

## Context

Nekomata has a README and a manual, and nowhere to see the engine run before
installing it. People also have no place to share snippets, libraries, sounds,
tunes, palettes and sprite sheets.

Sharing usually means accounts, uploads, storage, moderation and a server that
somebody keeps running. The engine has one maintainer.

## Decision

**The site is static, built from `site/` and published to GitHub Pages.** Node
with two small libraries, no framework. Its source stays here; the built files
go to the `nekomata-engine.github.io` repository, which gives it that address.

**It documents the latest release.** The manual, examples and web runtime come
from the release's tag and archives, so nothing on the site is ahead of what
the installer fetches. The changelog page shows that release too, but reads its
notes from `main`, where they can be edited after the tag.

**A community item is a folder in `site/community/`**, added by pull request,
or by a maintainer from an issue form. The build checks each one, names its
mistakes, and refuses licenses outside a short list.

## Considered options

- **A hosted service** with accounts and uploads: anyone can post at once, but
  it needs a server, a budget and daily moderation. The item format would carry
  over if the shelf outgrows pull requests.
- **GitHub Discussions, or a list of links**: nothing to build, but items
  can't be played, searched by kind or checked, and links rot.
- **A repository of its own for the items**: keeps pictures and sounds out of
  the engine's history. Worth doing if they grow; the 2 MB limit per item
  holds that off.

## Consequences

- Each item waits for a review. That is also the moderation.
- Shared Lua runs in the visitor's browser inside the engine's WebAssembly
  sandbox, under the site's own origin. Nothing private may live there.
- A change to the manual shows on the site when its release is published.

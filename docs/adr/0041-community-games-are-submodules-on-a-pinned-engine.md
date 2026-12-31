# 41. Community games are submodules, on the engine they name

Date: 2026-12-26

## Status

Accepted. Extends ADR 0039. Extended by ADR 0047: a game's touch buttons come
from its `_config`. Its `item.json` can't list any, but `touch` controls there
stop the website from guessing some.

## Context

The community page takes snippets, sounds and art as files in this
repository, up to 2 MB each, under an open license, and runs them on the
latest release. None of that suits a full game. It is bigger, it has its own
repository and history, its art often has stricter terms than its code, and
its author may be done with it when a release breaks it.

## Decision

**A community game is a git submodule** of its author's public repository, at
`site/community/games/<name>/source`, beside the `item.json` that describes
it. The site bundles it and plays it on its own page.

**It runs on the release it names**, from 4.0.0 on. The site serves that
release's web runtime for it.

**The commit moves by pull request or issue**, so each version is looked at
before it is published. A game with `follow_releases` gets that issue from a
workflow here when it publishes a release, so its repository needs no secret of
ours. A person still accepts it, at the commit that was checked.

**A repository that can't be fetched drops its game, not the site.** The
build warns and publishes the rest. A pull request that adds or moves a game
does fail when its commit can't be fetched.

**Any license is allowed** that the game's repository states, if the author
agrees to the site hosting a playable copy.

## Considered options

- **Links to itch.io**: any size, engine or license, but nothing plays here,
  and links die.
- **The source copied in, like other items**: the engine's history would carry
  every game's art and music, and each update would be a copy.
- **Every game on the latest release**: one runtime to serve, but a breaking
  release would stop old games, and their failing tests would stop the site.
- **Forks in the nekomata-engine organization**: a deleted repository would
  lose nothing, but there would be forks to look after.
- **Following the author's branch**: no pull requests, but nobody would see the
  code before visitors run it.

## Consequences

- An accepted version that came from a release is merged by a GitHub App once its
  checks pass. One from the form isn't, because its author can edit the issue
  between the reading and the label. The App's key
  is a secret of this repository, and only the job that opens the pull request
  uses it.
- A clone of this repository has empty game folders until `npm run build` in
  `site/` fetches them.
- The site's page around a game (`player.html`) has to keep working with every
  runtime since 4.0.0. The test that starts every game checks it.
- Each engine version in use adds about 3 MB to the published site.
- Building the site exports each game, and exporting runs its `_config` with
  full access to the machine. So a game's code is read before it's built
  anywhere but in CI, whose build job holds no secrets, and the check of a
  submitted game never exports it: it counts the size from the files.
- The games share the site's origin, so two with the same **game id** share
  their **save data**.

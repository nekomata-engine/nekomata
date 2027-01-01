---
name: website
description: Website work (`site/`): adding a community game or publishing a new version of one, a community item, a page's text or layout, the games a page plays.
---

`site/README.md` says how the site is built, tested and published, and `site/community/README.md` what a community item holds. This skill holds the rules they don't.

## Branches

- **A game to add, or a new version of one**: it goes through the "Share a game" issue, whoever made the game. Follow `templates/init/nekomata_agents.md` → "Publishing" for the author's side and `site/README.md` → "Accepting a community game" for ours. A game with `follow_releases` in its `item.json` gets that issue by itself for each release. The Action or `just add-game` opens the pull request that moves the submodule; `ci ok` fails on one moved by hand (`scripts/check_game_moves.sh`).
- **A listed game's cover, controls or text**: an ordinary pull request on its `item.json` and `cover.png`, with `source` left where it is.
- **An embedded game that looks frozen**: check that its canvas has focus first, since the engine stops a game without it (`pause_on_focus_lost`). In Playwright, a page behind another tab stops its game loop too.
- **An instrument under `site/`**: the site is built with the latest release, so its file has to load and sound right there. Leave out a field that no release has yet, also where this checkout's `nekomata migrate` writes one.
- **A page or its layout**: the menu keeps the same five links on every page, so a new way in goes in the front page's content. Rooftops stays the front page's top game.

A merge to `main` publishes the site.

## Steps the maintainer takes

Reading a submitted game's code, the `accept-game` label, "Approve and run workflows" and the merge are the maintainer's decisions: hand over the link and say which one is next. Once the GitHub App is set up, a version that came from a release needs only the label. A stranger's game is built, exported or started only once its code has been read, because its `_config` runs with full access to the computer.

## Text

Write short, plain, literal sentences, as one developer telling another what a thing does. A heading names what is under it.

## Done

- `npm test`, `npm run test:browser` and `npm run test:games` pass in `site/`. Only Chromium installs in a cloud container; CI runs WebKit.
- A layout change holds at 360 px wide with text 1.2 times larger, and works by touch.
- The maintainer has a playable preview of the changed pages, not only screenshots, before the merge.

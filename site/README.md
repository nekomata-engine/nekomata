# The website

A static site: a front page, the manual as chapters, the examples to play and
edit, a shelf of community items, and the changelog. `node build.mjs` writes all of it to
`dist/`, and `.github/workflows/site.yml` publishes that to
<https://nekomata-engine.github.io/>.

```sh
npm ci
npm run build   # downloads the latest release once, into ../target/site/
npm run serve   # http://localhost:3536
npm test        # unit tests, and a check of every link in dist/
npm run test:browser   # tries the pages in a browser, by keyboard and touch
npm run test:games     # starts every game on the site
```

## Where things come from

- **The changelog's text** comes from the checkout's `CHANGELOG.md`, at the
  latest release's section, so edits made after the release show. Until `main`
  has that section, it comes from the release's tag.
- **The engine, manual and examples** come from the latest published release,
  not from the checkout, so the site describes what people can install.
  `ENGINE_VERSION=4.0.0 npm run build` picks another release.
  `just site-check` builds and tests the site with the checkout's engine and
  last commit instead, which shows what the next release would break here.
- **The changelog page** shows the newest version in `CHANGELOG.md`: its
  highlights, its breaking changes, then each area. Releases up to 4.0.0 group
  their entries as added, fixed and changed instead. The older versions are
  only in the file.
- **Chapters**: `lib/chapters.mjs` groups the manual's headings. A new heading
  needs no change here: a `###` follows its `##`, and an unknown `##` gets its
  own chapter. A link to a missing heading stops the build.
- **Examples**: `lib/examples.mjs` gives each a title and a line of text. One
  that isn't listed lands under "More", and the build says so.
- **Pictures of games** are in `shots/`, taken by `npm run shots` after a
  build. It needs Playwright (`npm i --no-save playwright`) and only takes the
  missing ones; name a game to retake it. A library's demo with several scenes
  gets a picture of each (`demo` in its `item.json`). The workflow does this
  for new community items, so contributors don't have to. Community games get a
  new picture on every build and it isn't in git, so it always shows the version
  that the page plays.
- **Sounds** are bounced from the factory presets with `nekomata bounce`.
- **Community items** are folders under `community/`: see
  [its README](community/README.md).
- **Community games** are submodules under `community/games/`, which
  `npm run build` fetches with `fetch-games.mjs`. A game whose repository is
  gone is left out with a warning. Each one is bundled by the release its
  `item.json` names and runs on that release's web runtime, from
  `engine/<version>/`. See ADR 0041. To try a newer commit of a game, check it
  out in its `source/` folder: the build leaves it there.

- **A community game's cover** comes from the `controls`, `cover_colors` and
  `cover.png` beside its submodule (`lib/cover.mjs`). A game without `controls`
  shows its picture instead.

The games in `games/` belong to the site: the small one beside the editor, and
the player that wraps a tune. The front page's game is the community game
Rooftops, on the latest release.

## Accepting a community game

A game comes in as an issue from the "Share a game" form, or as a pull request
that its author opened.

1. **The check.** `.github/workflows/community-game.yml` checks a new or edited
   issue, and comments with what to fix, or with links to the source and to what
   changed since the listed version.
2. **Read the game's code**, at the commit the comment links to. Building the
   site exports the game, and exporting runs its Lua with full access to the
   computer. The check only reads the files, so it can't tell you if the code is
   safe.
3. **Accept it**: add the `accept-game` label to the issue. That opens a pull
   request with the submodule and its `item.json`, at the commit that was
   checked. If the author edited the issue since then, nothing is opened and a
   comment says why. `just add-game 123` does it for issue 123 from your
   computer. It takes the commit that the form's tag is at now, and shows you
   that commit and the `item.json` before it opens anything.
4. **Run the checks**: press "Approve and run workflows" on the pull request.
   GitHub asks for it because a workflow opened it, or because it's the
   author's first one. A pull request from `just add-game` doesn't need it.
5. **Play it** from start to end: `just try-game 456` builds pull request 456
   in a temporary folder and opens the game.
6. **Merge it.** That publishes the game and closes the issue.

Only these pull requests move a game to another commit. `ci ok` fails on any
other branch of this repository that adds a game or changes its `source`
(`scripts/check_game_moves.sh`). Removing a game, GitHub's "Revert" button and
an author's own fork are fine.

Accepting an issue again replaces its pull request's branch, and any change
made there by hand.

The workflow needs the labels `community-game` and `accept-game`, and "Allow
GitHub Actions to create and approve pull requests" in the organization's
Actions settings, then in the repository's: the repository's box stays greyed
out until the organization's is ticked. `submission.mjs` is what it and `just add-game` run, and
`lib/submission.mjs` reads the form: a field renamed in the form has to be
renamed there too.

## How a game runs on a page

`src/player.html` hosts the web runtime in an iframe. `src/playground.mjs`
sends it a `.neko` bundle. To run edited code it unpacks the bundle in the
browser, swaps the changed files in, and packs it again (`src/bundle.mjs`).
Only one game runs at a time. "Copy link" puts the edits in the address, so a
snippet can be shared without uploading it anywhere.

The engine freezes a game while its canvas has no focus, and a tap doesn't
give focus the way a click does, so `player.html` hands it over on every
touch. On touch devices a game also gets buttons under its screen, for the
keys its Lua reads (`lib/pad.mjs`). They press the engine's own keys, so a game
with `default_keys` in its `_config` needs `touch_buttons` too. A game that sets `touch_buttons` or
`touch_stick` in `_config` has its own on screen and gets none.

A game on the site can connect to one server, the
[leaderboard server](https://github.com/nekomata-engine/leaderboard), and only
over `wss://` (ADR 0043). `player.html` has a Content Security Policy that blocks
every other address. Without it, a link with code in it (`#code=`) or a community
game could connect from the visitor's browser, to services on the visitor's own
computer too. For a blocked address, the game gets `error`, then `close`, from
`net.connect`. The policy is the same for every game here, and the leaderboard
server refuses the ones it doesn't list. The pages `nekomata export` writes have
no such limit.

## Tests of the pages

`npm run test:browser` opens the built site and plays: by keyboard, by the
touch buttons and by touching the game. It also tries the editor's buttons,
the searches, the sounds and the copy buttons. It needs Playwright, like the
pictures. `SITE_BROWSER=webkit npm run test:browser` picks another browser; the
workflow runs Chromium and WebKit.

`npm run test:games` starts every game once, in Chromium. It fails if a game
doesn't run or the engine reports an error. When an example of the release is
broken, fix it for the site in `build.mjs` or add it to `SKIP` in
`lib/examples.mjs`, or the site can't be published.

A PR that touches the site has to pass these tests to be merged, and the site
is only published when they pass.

## Tests of the libraries

`npm test` also tests the leaderboard, achievements and poly3d libraries of
`community/libraries/`, with `nekomata check` on the latest release, once on each Lua
VM. `just site-check` tests them with the checkout's engine. The tests are
Lua, in `test/<library>/tests/`, and stand in for the leaderboard's server, for a
shop and for `gfx.tri_batch`. `test/<library>-demo/` plays the library's demo by pressing the buttons.
A new library
gets a `test/<library>.test.mjs` that calls `testLibrary` and `testDemo` from
`test/library.mjs`.

## Publishing

GitHub serves that address from the repository `nekomata-engine.github.io`,
so the workflow pushes `dist/` there, as one commit that replaces the last. It
signs in with a deploy key: the public half is on that repository, with write
access, and the private half is this repository's `SITE_DEPLOY_KEY` secret.

The site was first at `/nekomata/`, which is this repository's own Pages.
`npm run forward` writes the pages that send those links to the new address.

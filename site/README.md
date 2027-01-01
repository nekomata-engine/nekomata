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
- **Chapters** come from [the manual's contents page](#the-manuals-contents-page).
  `lib/chapters.mjs` adds the examples to play and the picture of a chapter. A
  release whose manual is still one file works too: the lists `GROUPS` and
  `LEFT_OUT` there group its headings.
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

## The manual's contents page

`NEKOMATA_MANUAL.md` sets the order, groups, titles and descriptions of the
chapters. A group is a `##` heading. Under it is a list with one chapter per
item: a link to the chapter's file, a colon, and a description.

```md
## Sound

- [Synth](manual/synth.md): Instruments, tone and modulators.
- [Samples](manual/samples.md): Playing .wav files.
```

A description can go on over several lines. The site shows titles and
descriptions as plain text. Other text on the page, and headings without
chapters under them, are not on the site.

A chapter is a file directly in `manual/`. Its name is its address:
`manual/synth.md` is `manual/synth.html`. It starts with one `#` heading, and
its sections are `##` headings, which the page lists at its top. Only the line
that says which version wrote the file goes before the `#` heading: the site
leaves out anything there. The site shows the title from the contents page.
`manual/cheatsheet.md` has its list in one code block. The cheatsheet's page shows
that list, under the text that is above it in the file.

Links between chapters are relative: `samples.md#slices` from another chapter,
`../NEKOMATA_MANUAL.md` for the contents page.

The build stops, and lists every mistake, when:

- a link leads to a missing chapter or heading
- a chapter is missing from the contents page, or is on it twice
- a chapter has no file, title or description

### Old addresses

`lib/addresses.mjs` lists the manual's addresses from when it was one file.
A section that is now in another chapter is found by its heading's id, and the
old page sends its link there. A page that went away becomes a small page that
forwards to its new address. The build stops when an old address leads nowhere,
or when several chapters have a heading with that text. Then add a line to
`MOVES` in that file:

```js
export const MOVES = {
  "old-page": "chapter",
  "synth#old-section": "chapter#heading",
};
```

## Accepting a community game

A game comes in as an issue from the "Share a game" form, or as a pull request
that its author opened. A new version of a game with `follow_releases` in its
`item.json` comes in by itself: every hour,
`.github/workflows/community-game-releases.yml` looks for new releases, and opens
the issue that its author would have sent. "Run workflow" on it looks right away.

1. **The check.** `.github/workflows/community-game.yml` checks a new or edited
   issue, and comments with what to fix, or with links to the source and to what
   changed since the listed version.
2. **Read the game's code**, at the commit the comment links to. Building the
   site exports the game, and exporting runs its Lua with full access to the
   computer. The check only reads the files, so it can't tell you if the code is
   safe.
3. **Play it** from start to end: `just try-game 123` builds the game of issue
   123 in a temporary folder, at the commit that was checked, and opens it. It
   takes a pull request's number too.
4. **Accept it**: add the `accept-game` label to the issue. That opens a pull
   request with the submodule and its `item.json`, at the commit that was
   checked. If the author edited the issue since then, nothing is opened and a
   comment says why. `just add-game 123` does it for issue 123 from your
   computer. It takes the commit that the form's tag is at now, and shows you
   that commit and the `item.json` before it opens anything.
5. **Merge the pull request** when its checks have passed. That publishes the
   game and closes the issue. A version whose issue came from a release merges by
   itself, so the label is the last step. It takes someone with write access to add
   it: after anyone else's label, you merge.

Without [the GitHub App](#the-github-app), you merge those too, and the checks don't
start until you press "Approve and run workflows" on the
pull request. GitHub also asks for that on an author's first pull request. One from
`just add-game` starts its checks by itself, and you merge it.

A release that shouldn't go on the site: close its issue, and it isn't asked for
again. When a newer release comes out, an issue that still waits for the label is
closed for you.

Only these pull requests move a game to another commit. `ci ok` fails on any
other branch of this repository that adds a game or changes its `source`
(`scripts/check_game_moves.sh`). Removing a game, GitHub's "Revert" button and
an author's own fork are fine.

Accepting an issue again replaces its pull request's branch, and any change
made there by hand.

The workflow needs the labels `community-game` and `accept-game`, and "Allow
GitHub Actions to create and approve pull requests" in the organization's
Actions settings, then in the repository's: the repository's box stays greyed
out until the organization's is ticked. `submission.mjs` is what it and `just add-game` run.
`lib/acceptance.mjs` has the rules: which commit is accepted, and which version
merges by itself. `test/acceptance.test.mjs` tries each of them with a stand-in
for GitHub. `lib/submission.mjs` reads the form: a field renamed in the form has
to be renamed there too. `nekomata share` (`src/share.rs`) and other links fill the form
in by its fields' ids.

### The GitHub App

GitHub starts no workflow for what a workflow does with its own token. So the pull
request of an accepted game is opened by a GitHub App of the organization, and its
checks start. The App also merges the versions that come from releases. To set it up, once:

1. [Create the App](https://github.com/organizations/nekomata-engine/settings/apps/new)
   with any name and homepage, the webhook off, and the repository permissions
   "Contents", "Issues" and "Pull requests" at "Read and write".
2. Generate a private key on its page, and install it on this repository only.
3. In this repository's Actions settings, add its client ID as the variable
   `GAMES_APP_CLIENT_ID`, and the key file's text as the secret
   `GAMES_APP_PRIVATE_KEY`.
4. Turn on "Allow auto-merge" in the repository's settings.

Only the job that opens the pull request gets the App's token, and it never runs a
game. To go back to merging by hand, delete the variable.

## How a game runs on a page

`src/player.html` hosts the web runtime in an iframe. `src/playground.mjs`
sends it a `.neko` bundle. To run edited code it unpacks the bundle in the
browser, swaps the changed files in, and packs it again (`src/bundle.mjs`).
Only one game runs at a time. "Copy link" puts the edits in the address, so a
snippet can be shared without uploading it anywhere.

The engine freezes a game while its canvas has no focus, and a tap doesn't
give focus the way a click does, so `player.html` hands it over on every
touch.

### Touch buttons

`lib/pad.mjs` decides which buttons a game gets under its screen on a touch
device. It reads the bundle that visitors play, without the project's
`tests.lua` and `tests/`, and the game's `item.json`. The first rule that fits
counts:

1. The game sets `touch_buttons` or `touch_stick` in `_config`: none. The engine
   draws its own (ADR 0047).
2. Its `item.json` lists `touch` controls: none.
3. Any other game gets guessed buttons: one for each action and raw key that its
   Lua names, or none if it names no input. They come with a pause button, which
   presses Esc, unless `_config` has `pause_menu = false`.

Guessed buttons press the engine's default keys, so a game with `default_keys` in
its `_config` needs `touch_buttons` too. Raw keys other than letters, digits,
Space, Enter and Esc get no button, and a game that names more than 8 raw keys
gets buttons for its actions only. The build warns with the keys it left out.

### Phones

On a phone, a running game covers the browser window (`fillWindow` in
`src/playground.mjs`). A phone is a device whose main pointer is a finger and
whose screen's short side is under 600 px. This isn't the browser's full screen,
so it works on iPhones too. The guessed buttons are under the picture, or over
it when the phone is on its side.

Starting a game there adds an entry to the browser's history, so "back" returns
to the page and pauses the game, and another "back" leaves the page. A game that
is still loading ends instead. `player.html` pauses a game by holding the
browser's animation frames and suspending its audio. The engine takes no part in
it, so it also works for games on an older release. The button on the picture
then says "Continue". Stop, Run and starting another game end a paused game.
Reloading the page ends the game too, and shows the page where it was.

"Full screen" starts a game or continues a paused one, in the browser's full
screen. The button is hidden in a browser that has none, like an iPhone's. The
pause menu's Fullscreen option does the same: `player.html` replaces
`requestFullscreen` on the engine's canvas and tells the page, which puts the
game and its buttons in full screen together, or takes them out. This works on
every release of the engine. A browser wants a gesture for full screen, so when
it gets none (the player uses a gamepad), the page waits a second for a touch on
the game. On a phone, the first "back" there leaves full
screen, and the second returns to the page.

### Connections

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
guessed buttons and by touching the game, on a desktop, a tablet, and a phone
upright and sideways. It also tries the editor's buttons,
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

# Add something to the community page

Each item is a folder, `<kind>/<name>/`, with your files and an `item.json`.
A full game works differently: see [Games](#games). Open a pull request that adds yours. If you'd rather not use git, fill in
[the form](https://github.com/nekomata-engine/nekomata/issues/new?template=community_item.yml).

| Kind           | Files it needs                                                                       |
| -------------- | ------------------------------------------------------------------------------------ |
| `snippets`     | a `main.lua` that runs on its own                                                    |
| `libraries`    | the library, and a `main.lua` that shows it at work                                  |
| `sounds`       | one instrument file (`coin.lua`) or one `.wav`                                       |
| `tunes`        | one song in `songs/`, and what it requires, laid out as in a project                 |
| `palettes`     | `palette.png`, one pixel per color; keep Pico-8's slot order if you can              |
| `spritesheets` | `sprites.png`                                                                        |

```json
{
  "title": "Tween",
  "author": "Your name",
  "url": "https://example.com",
  "license": "MIT",
  "description": "One sentence, up to 200 characters.",
  "tags": ["animation", "ui"],
  "files": ["tween.lua"]
}
```

- `url` and `tags` (up to five) are optional.
- `files` is for libraries: what someone copies into their project.
- `demo` is optional, for a snippet or a library whose `main.lua` has several
  scenes. Its `text` says how to change scene, and each of its `scenes` has an
  `id`, a `title`, a `text` and an `alt` that describes its picture. The page
  shows them under the game. `site/shots.mjs` says what to press for each
  picture: see [Poly3D](libraries/poly3d/item.json).
- `sprite_size` is for sprite sheets whose cells aren't 16 pixels.
- `license` is one of `CC0-1.0`, `CC-BY-4.0`, `CC-BY-SA-4.0`, `MIT`,
  `Apache-2.0`, `MIT OR Apache-2.0`, `Zlib` or `Unlicense`.
- Folder names use `a-z`, `0-9` and hyphens. An item can be up to 2 MB.

## Games

The page also has full games, which people play there. A game can be small, but
it has to be playable from start to end. Prototypes and tech demos don't fit.

The game stays in your own public repository, and this one links to it as a
submodule. From the root of this repository:

```sh
git submodule add https://github.com/you/your-game site/community/games/your-game/source
```

Then add `site/community/games/your-game/item.json`:

```json
{
  "title": "Your game",
  "author": "Your name",
  "license": "MIT, art CC-BY-NC-4.0",
  "description": "One sentence, up to 200 characters.",
  "engine": "4.0.0"
}
```

- `engine` is the Nekomata release your game runs on, 4.0.0 or later. The game
  stays on it when new versions come out, so they can't break it.
- `folder` is where `main.lua` is, if it isn't at the root of your repository.
- `license` can be any license. State it in your repository too. By adding the
  game, you let the site host a playable copy of it.
- `url` and `tags` work as for the other items.
- Set `game_id` in the game's `_config`, so its saves don't mix with another
  game's.
- `controls` gives the game a cover on its page: see [Covers](#covers).
- `follow_releases` puts your later versions on the site too: see
  [New versions](#new-versions).
- The bundled game can be up to 20 MB. It can't have symbolic links.

You can also use
[the games form](https://github.com/nekomata-engine/nekomata/issues/new?template=community_game.yml).
`nekomata share`, run in your game's folder, prints a link to it with the first
answers filled in.

### New versions

With `"follow_releases": true` in `item.json`, or "Later versions" ticked in the
form, all you do is publish a release in your game's repository on GitHub. Within
about an hour an issue here asks for it and mentions you. By turning it on, you let
the site host those versions as well.

- The version goes on the site once I accept it, as for a new game.
- The game stays on the Nekomata version it has on the site. To change it, put a
  line like this in the release's notes, before you publish it:
  `Nekomata version: 4.3.0`.
- Pre-releases and drafts are left out.
- The title, controls and the rest of `item.json` stay as they are. Open a pull
  request to change them.

Without it, send the games form again for each version, with only what changed, or
open a pull request that moves the submodule to the version's commit.

### Covers

A cover shows your game's title, its description and its controls, in your
game's colors, until someone presses Play. Lists of games show its picture and
title. Add `controls` to `item.json` to get
one. Without it, both show a screenshot.

```json
  "controls": {
    "keyboard": [["WASD", "Move"], ["Mouse", "Aim"]],
    "gamepad": [["Left stick", "Move"], ["Right stick", "Aim"]],
    "touch": [["Drag", "Move"]]
  },
  "cover_colors": { "background": "#1a1c2c", "accent": "#ffcd75" }
```

- `keyboard` is for the keyboard and mouse. `gamepad` and `touch` are optional,
  and replace it for people who play that way. Each has up to 8 controls.
- `cover_colors` is optional. Without it, the colors come from your
  `palette.png`.
- `cover.png`, next to `item.json`, is an optional picture for the background,
  up to 1 MB. 16:9 fits best, at your game's own pixel size. Without it, the
  background is a screenshot. Text covers the top and the bottom, so keep what
  matters in the middle.
- Listing `touch` controls also stops the site from adding buttons to your
  game: see [Touch buttons](#touch-buttons).

The form asks for the keyboard's controls only. For the rest, open a pull
request.

### Touch buttons

To choose the buttons people get on a phone, set `touch_buttons` in your game's
`_config`, for example `touch_buttons = { input.LEFT, input.RIGHT, input.BTN1 }`.
The engine draws them on the site, in your web export and on Android. They press
actions, so read `input.BTN1` and the others in your game, not only raw keys like
`input.KEY_SPACE`.

Without `touch_buttons` or `touch_stick`, the site guesses: it adds a button for
each action, letter, digit, Space, Enter and Esc that your code names, and
leaves out all raw keys if there are more than 8. It also adds a pause button for
the pause menu, but not to a game with `pause_menu = false` in its `_config`.
Give that game its own way to pause by touch.

These buttons press the engine's default keys. If your game sets `default_keys`,
set `touch_buttons` too, or they press the wrong ones.

If your game is played by touching the picture, list its `touch` controls in
`item.json`, as in [Covers](#covers). Then the site adds no buttons. A game that
needs buttons and lists `touch` controls has to set `touch_buttons` too.

### After you send it

A comment tells you if something has to be fixed. Edit
the issue to fix it, and it's checked again. Then I read the game's code and
play it before I add it. The issue closes when the game is on the site.

If your repository is deleted or made private, the game leaves the site.

## For all of them

Share what you made, or what its license lets you share, and name whoever made
it. Items other than games run on the latest released engine.

To see it on the page, run `npm ci && npm run build && npm run serve` in
`site/`. The same build runs on your pull request and names anything that's
missing. The site takes the item's picture by itself.

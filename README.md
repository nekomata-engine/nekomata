<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/card-logo-dark.png">
  <img alt="Nekomata Engine logo - Rapid 2D Game Dev" src="docs/images/card-logo.png">
</picture>

# Nekomata

[![CI](https://github.com/nekomata-engine/nekomata/actions/workflows/ci.yml/badge.svg)](https://github.com/nekomata-engine/nekomata/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/nekomata-engine/nekomata)](https://github.com/nekomata-engine/nekomata/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

Nekomata is a 2D engine for making pixel-art games in **Lua**. When you save a
file, the running game is updated without losing its state.

It has its own synth, an instrument editor and a tracker (à la Dirtywave M8), so
you can make the sound effects and the music of your game without using another
program. You can also play your own samples. In addition to sprites, it can draw
low-poly 3D scenes (à la Super Nintendo or first PlayStation).

When your game is ready, one command exports it to Linux, macOS, Windows, the web
and Android.

**Website:** <https://nekomata-engine.github.io/> has example games you can
play in the browser, the manual, and snippets, sounds and art to reuse.

![The title NEKOMATA in big colored letters over a spinning cube with nekomata's cat on every side, ginger with a blue flame on each of its two tails, with small colored boxes flying around it and stars behind](docs/images/demo.gif)

The three scenes below are drawn with [`gfx.tri_batch`](manual/3d.md) and
[poly3d](https://nekomata-engine.github.io/community/libraries/poly3d.html), a
Lua library in one file. You can play them on its page.

![Three 3D scenes in pixel art: a spaceship flies through a yellow ring and between two towers, a red kart passes a blue one in a curve, and a walk through a stone temple with fires and an iron gate](docs/images/3d.gif)

## Install

**Linux, macOS:**

```sh
curl -fsSL https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.ps1 | iex
```

The installer fetches the latest release, verifies its SHA-256 checksum, and
installs `nekomata` to `~/.local/bin/` (`%USERPROFILE%\.local\bin\` on
Windows). On Windows it adds that folder to your `PATH`; on Linux and macOS it
prints the line to add to your shell profile if the folder isn't on `PATH` yet.
Or download a binary from
[GitHub Releases](https://github.com/nekomata-engine/nekomata/releases/latest).

## Hello, Nekomata

```sh
nekomata init my_game
cd my_game
nekomata dev
```

`init` writes a `main.lua` with `_init` / `_update` / `_draw` stubs, Lua LSP
setup, the manual for your engine version (`NEKOMATA_MANUAL.md` and its chapters
in `manual/`), and guidance for coding agents. Edit `main.lua`, save, and the
change shows up straight away:

```lua
function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Hello, Nekomata!", 10, 10, gfx.COLOR_WHITE)
end
```

## Features

- **Live reload.** `nekomata dev` watches your code and assets, so you can
  tweak a sprite or a function and see it update without losing game state.
  [More](manual/live-reload.md)
- **One-command export.** `nekomata export` packages your game for Linux,
  macOS, Windows, the web and Android. [More](manual/export.md)
- **Free pause menu.** Sfx and music volume, a fullscreen toggle, and
  per-game keyboard and gamepad remapping, plus your own
  [menu items](manual/saves-and-menu.md).
- **Easy save data.** One function saves and loads your game state as a Lua
  table. [More](manual/saves-and-menu.md)
- **Synth and tracker.** The synth has 23 models, from analog oscillators to
  drums and DX7 voices, with reverb and delay, and plays up to 128 voices at
  once. You write [songs](manual/songs.md) in the tracker or in code, and play
  your own `.wav` files as samples. [More](manual/synth.md)
- **Game feel built in.** Hitstop, screen shake, flash and slow-mo in one call.
  [More](manual/effects.md)
- **Low-poly 3D.** Draw flat-colored or textured triangles with a depth buffer
  and fog, in the same frame as your sprites and text.
  [More](manual/3d.md)
- **Dev tools.** An instrument editor, a tracker for songs, an animation
  editor, a sprite sheet editor, save inspector and colour palette.
  [More](manual/tools.md)
- **Works with coding agents.** Every project carries guidance for coding
  agents, and you choose whether they coach you through the code or write it.
  [More](manual/coding-agents.md)
- **An API that fits in one page.** You can look up every function in the
  [cheatsheet](manual/cheatsheet.md).
- **Constraints that spark ideas.** 320×180 by default, a 16×16 sprite grid,
  and one `sprites.png` for textures.

Bring your own sprite editor, map editor and `.wav` sound tools.

![Pause menu showing Continue, Settings, Clear Save Data, Reset Game, and Quit](docs/images/menu.png)

## In your code editor

Plug-ins for [VS Code](https://marketplace.visualstudio.com/items?itemName=nekomata-engine.nekomata),
[Zed](editors/zed/README.md)
and [Neovim](https://github.com/nekomata-engine/nekomata.nvim) mark script
errors on their line when you save and while `nekomata dev` runs. They also
complete image, music and sample names, show your palette's colors beside
`gfx.COLOR_*`, and add completion snippets.
[More](manual/code-editors.md)

They need nekomata v4.1.0 or later. Each plug-in's README says how to install
it.

## Who it's for

You can use Nekomata to try an idea quickly, then keep working on the same code
until the game is finished. It's a good fit if you're new to game programming, if
you've hit Pico-8's token limit, or if you want something simpler than Love2D.

It's not a fantasy console and it doesn't replace Love2D. It's not the right
engine for big games, 3D games (there are no lights or physics), VR, or mobile
games made only for touch.

## Examples

[`examples/`](examples) has small games and API demos, either a single `.lua`
file or a folder with a `main.lua`. Good places to start:
[`hello_nekomata.lua`](examples/hello_nekomata.lua),
[`snake/`](examples/snake), [`jumper.lua`](examples/jumper.lua) and
[`notetris/`](examples/notetris). From a clone of this repo:

```sh
nekomata dev examples/snake
```

You can also [play some of them in the browser](https://nekomata-engine.github.io/play/).

## Learn more

The manual covers everything, one subject per chapter:
[`NEKOMATA_MANUAL.md`](NEKOMATA_MANUAL.md) is its contents page. You can also
[read it on the website](https://nekomata-engine.github.io/manual/).
Every project carries a copy for its own engine version.

- [Project layout](manual/project-layout.md)
- [Lua API cheatsheet](manual/cheatsheet.md)
- [Coming from Pico-8?](manual/from-pico-8.md)
- [Exporting](manual/export.md), and [to Android](manual/android.md)
- [Debugging](manual/debugging.md)
- [Changelog](CHANGELOG.md)

Found a bug or have a request?
[Open an issue](https://github.com/nekomata-engine/nekomata/issues/new/choose).

## Contributing

The engine is written in Rust and renders with raylib. With
[`just`](https://github.com/casey/just) installed:

```sh
just setup     # once per clone: installs the pre-push hook
just run       # run examples/hello_nekomata.lua in dev mode
just ok        # the full gate: changelog check, fmt, clippy, tests
```

[`DEVELOPING.md`](DEVELOPING.md) covers architecture, the web and Android
builds, and release prep. [`GLOSSARY.md`](GLOSSARY.md) defines the project's
terms, and [`docs/adr/`](docs/adr) records its design decisions.

## Acknowledgements

Nekomata began as a fork of [usagi](https://github.com/brettchalupa/usagi)
(Unlicense) by Brett Chalupa.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at
your option. Third-party dependency notices are in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).

# Export

`nekomata export <path>` packages a game for distribution. Default output is every
platform, an Android APK, and a portable bundle:

```
$ nekomata export examples/snake
$ tree export
export
├── snake-linux.zip          # Linux x86_64 fused exe
├── snake-linux-aarch64.zip  # Linux arm64 fused exe (Pi, ARM SBCs, ARM handhelds)
├── snake-macos.zip          # macOS universal (arm64 + x86_64) fused exe
├── snake-windows.zip        # Windows x86_64 fused exe
├── snake-web.zip            # web export: index.html + nekomata.{js,wasm} + game.neko
├── snake-android.apk        # Android APK (see the Android chapter)
└── snake.neko              # portable bundle (nekomata run snake.neko)
```

Or pick one with `--target`:

```
$ nekomata export examples/snake --target web
$ nekomata export examples/snake --target windows
$ nekomata export examples/snake --target android
$ nekomata export examples/snake --target bundle
```

If a platform's template can't be fetched (offline on first use, or a
development build whose version isn't published), the default export warns,
skips that platform and still writes the others.

## Nekomata's Website

People can play games on [nekomata's website](https://nekomata-engine.github.io/).
To offer yours, put it in a public repository, tag the version, and run
`nekomata share` in the game's folder. It prints a link to the form that asks for
the game, with its name, repository, folder, tag and nekomata version filled in. It
sends nothing itself.
[What a game needs](https://github.com/nekomata-engine/nekomata/blob/main/site/community/README.md#games)
also says how later versions get there.

## Leaving Files Out

An export takes every `.lua` file in the project's folder and all of its
assets, so your tests and development scripts would ship too. List them in
[`_config`](game-loop.md#_config) to leave them out, on every platform:

```lua
function _config()
  return {
    name = "Snake",
    export_exclude = { "tests", "tests.lua", "sfx/draft.wav" },
  }
end
```

- Each entry is a path from the project's folder, with `/` between folders on
  every platform. It names one file, or a folder with everything under it:
  `"tests"` leaves out `tests/`, but not `tests.lua` or `tests_old/`. There are
  no wildcards.
- Anything an export takes can be left out, except the main script: Lua files,
  images, sounds, music, shaders and `data/`.
- `nekomata dev`, `run` on the project's folder, `check` and the tools window
  still see every file.
- An export warns about an entry that matches nothing, and about a file it ships
  that has a `require("tests.helpers")` of a module left out, since that call
  would fail in the exported game. It can't see a name built at runtime, and
  says nothing of `pcall(require, "tests.helpers")`, which copes with a missing
  module. An entry that isn't such a path (absolute, or with `..`) is reported
  and skipped.

## Cross-Platform Templates

Non-host platforms come from "runtime templates" published alongside each Nekomata
release. The CLI fetches them on first use, caches them per-OS, and verifies
each archive against its `sha256` sidecar before extracting.

- **Cache**: Linux `~/.cache/nekomata/templates/`, macOS
  `~/Library/Caches/com.nekomata.nekomata/templates/`, Windows
  `%LOCALAPPDATA%\nekomata\nekomata\cache\templates\`.
- **Inspect / wipe**: `nekomata templates list`, `nekomata templates clear`.
- **Force re-download**: `--no-cache`.
- **Mirror or fork**: set `NEKOMATA_TEMPLATE_BASE` to override the default GitHub
  Releases base URL.

The host platform always works offline. Linux x86_64 running
`nekomata export --target linux` (or the linux slice of `--target all`) fuses
against the running binary directly: no cache lookup, no network. First-time
cross-platform export needs network; subsequent runs are offline.

Override the template source explicitly:

- `--template-path PATH/TO/nekomata-<ver>-<os>.{tar.gz|zip}` to point at a local
  archive. Skips verification and the cache.
- `--template-url https://example.com/nekomata-...` to fetch from an arbitrary URL.
  Verification still runs (the URL must have a sibling `.sha256`).

## Building for Unsupported Platforms

Nekomata publishes binaries for Linux x86_64, Linux aarch64, macOS (universal:
Apple Silicon + Intel), Windows x86_64, and web (wasm). If you're on a platform
outside that set (FreeBSD, etc.) the official downloads won't work, but you can build the engine
from source and export games for yourself:

1. Grab the source for the release you want. Either clone the repo and
   `git checkout v<version>` or download the source archive from the
   [release page](https://github.com/nekomata-engine/nekomata/releases).
2. Build with `cargo build --release`. See
   [DEVELOPING.md](https://github.com/nekomata-engine/nekomata/blob/main/DEVELOPING.md#dependencies) for platform prerequisites
   (Windows in particular needs vcpkg + zlib).
3. Use the resulting binary at `target/release/nekomata` to develop and export:

   ```sh
   target/release/nekomata export path/to/game
   ```

On a host outside the published set, `nekomata export` (default `--target all`)
also produces a host-fuse zip named `<slug>-<os>-<arch>.zip` alongside the
published-platform zips. Use `--target host` if you want only that zip without
fetching the cross-platform templates.

The host zip only runs on the same OS/arch you built on; to ship to multiple
unsupported platforms, build the engine on each one.

## Web Shell

The web export ships a default HTML page that hosts the canvas. To use a custom
page, drop a `shell.html` next to your `main.lua` and `nekomata export` picks it up
automatically. Override per-build with `--web-shell PATH`.

At export, `<title>Nekomata</title>` in the shell is replaced with the game's
name, so the browser tab shows it. A custom shell that uses a different title
keeps its own.

Some browsers turn off their JavaScript optimizer for sites a player rarely
visits: Microsoft Edge's enhanced security mode does, and so does Safari's
Lockdown Mode. The game then runs many times slower, stutters, and its sound
breaks up. The default page checks for this before the player clicks to play
and, if so, tells them to add the site as an exception in Edge's
**Enhance your security on the web** setting.

## Notes

- Native zips contain a single fused executable named after the project (the
  windows zip names it `<name>.exe`). The web zip is unzip-and-serve.
- `<name>` is the project directory name (or the script's stem for flat `.lua`
  files). `-o <path>` overrides the output location.
- Live-reload is disabled in exported artifacts; [Reset](live-reload.md#reset) still re-runs
  `_init()`.
- The fuse format is simple and additive: a magic footer at the end of the exe
  points back to an appended bundle. A `.neko` file is the same bundle bytes
  without the footer; it runs on any platform via `nekomata run`.

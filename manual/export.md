# Export

An export makes the files that players download. They don't need Nekomata.

1. Give the game a `name` and a `game_id` in [`_config`](game-loop.md#_config).
2. In the project's folder, run `nekomata export`. It makes every build at once, in a
   folder `export/`.
3. Try a build. The desktop zips hold the game's program: unzip one and start it. The web
   zip holds the files of a web page, for a web server or for itch.io.

For a game with `name = "Snake"`, that gives:

```
export
├── snake-linux.zip          # Linux x86_64
├── snake-linux-aarch64.zip  # Linux arm64 (Raspberry Pi 4 and 5, ARM boards, ARM handhelds)
├── snake-macos.zip          # macOS, arm64 and x86_64 in one
├── snake-windows.zip        # Windows x86_64
├── snake-web.zip            # web: index.html, nekomata.js, nekomata.wasm and game.neko
├── snake-android.apk        # Android (see the Android chapter)
└── snake.neko               # for people who have Nekomata: nekomata run snake.neko
```

To make only one, name it with `--target`: `linux`, `linux-aarch64`, `macos`,
`windows`, `web`, `android` or `bundle` (the `.neko` file).

```sh
nekomata export --target web
nekomata export path/to/snake --target windows
```

The first export for another platform needs the internet, to download that platform's
[template](#cross-platform-templates). If a template can't be fetched, because you are
offline or your Nekomata is a development build that isn't published, the export of
everything warns, skips that platform and still writes the others.

Android has its own chapter: [Android](android.md).

## Notes

- The files are named after the `name` in `_config`, in lowercase ASCII with dashes.
  Without one, the name is the project folder's, or the script's for a single-file game.
- `-o <path>` puts the output somewhere else.
- A zip for Linux or Windows has one program in it (`<name>.exe` on Windows), and the
  macOS zip an app. Each zip also has the [license files](credits-and-license.md) to
  ship with the game.
- An exported game has no live reload. [Reset](live-reload.md#reset) still works.
- An exported program is Nekomata itself with your game added to its end. A `.neko` file
  is the same game data alone, and runs on any platform with `nekomata run`.

## What Players Need

A game draws with the graphics card, which has to know a certain version of OpenGL:

| Where | What it needs |
| --- | --- |
| Windows, macOS and Linux on x86_64 | OpenGL 3.3 |
| Linux on arm64 | OpenGL ES 3.0: a Raspberry Pi 4 or 5, but **not a Raspberry Pi 3 or older** |
| Android | Android 9 or newer and OpenGL ES 3.0, which almost every phone with Android 9 has |
| The web | a browser with WebGL 2: Chrome and Firefox since 2017, Edge since 2020, Safari since version 15 (2021) |

Where it is missing, the game doesn't start and says why: on the web page, in a short
message on the phone, or in the terminal on a computer. Up to version 4.5, a game was
content with WebGL 1 and OpenGL ES 2.0.

## Leaving Files Out

An export takes every `.lua` file in the project's folder and all of its assets, so your
tests and development scripts would ship too. List them in
[`_config`](game-loop.md#_config) to leave them out, on every platform:

```lua
function _config()
  return {
    name = "Snake",
    export_exclude = { "tests", "tests.lua", "sfx/draft.wav" },
  }
end
```

- Each entry is a path from the project's folder, with `/` between folders on every
  platform. It names one file, or a folder with everything under it: `"tests"` leaves
  out `tests/`, but not `tests.lua` or `tests_old/`. There are no wildcards.
- You can leave out Lua files, images, sounds, music, shaders and `data/`, but not the
  main script.
- `nekomata dev`, `check`, the tools window, and `run` on the project's folder still see
  every file.

An export warns about:

- An entry that matches nothing.
- A file it ships that has a `require("tests.helpers")` of a module left out, since that
  call would fail in the exported game. It can't see a name that the code puts together
  while it runs. It says nothing of `pcall(require, "tests.helpers")`, which copes with a
  missing module.
- An entry that isn't a path inside the project (absolute, or with `..`). It is skipped.

## Nekomata's Website

People can play games on [nekomata's website](https://nekomata-engine.github.io/). To
offer yours:

1. Put the game in a public repository, and tag the version.
2. Run `nekomata share` in the game's folder. It prints a link to the form that asks for
   the game, with its name, repository, folder, tag and nekomata version filled in. It
   sends nothing itself.
3. Open the link and send the form.

[What a game needs](https://github.com/nekomata-engine/nekomata/blob/main/site/community/README.md#games)
also says how later versions get there.

## Web Shell

The web export has a page that shows the game. To use a page of your own, put a
`shell.html` next to `main.lua`: `nekomata export` finds it. For one export, name another
page with `--web-shell PATH`.

At export, `<title>Nekomata</title>` in the page is replaced with the game's name, so that
the browser tab shows it. A page of your own with another title keeps it.

Some browsers turn off their JavaScript optimizer for sites a player rarely visits:
Microsoft Edge with its enhanced security mode, and Safari in Lockdown Mode. The game then
runs many times slower, stutters, and its sound breaks up. The default page checks for this
before the player clicks to play. If it finds it, it tells them to add the site as an
exception in Edge's **Enhance your security on the web** setting.

## Cross-Platform Templates

To export for another platform, Nekomata needs its own program for that platform, a
**template**. Each release has them. `nekomata export` downloads one on first use,
verifies it against its SHA-256 checksum, and keeps it, so later exports work offline.

The platform you are on needs no download: on Linux x86_64, `nekomata export --target
linux` uses the `nekomata` you run. An export of everything does the same for that
platform.

- **Where they are kept**: Linux `~/.cache/nekomata/templates/`, macOS
  `~/Library/Caches/com.nekomata.nekomata/templates/`, Windows
  `%LOCALAPPDATA%\nekomata\nekomata\cache\templates\`.
- `nekomata templates list` shows them, and `nekomata templates clear` deletes them.
- `nekomata templates add FOLDER` keeps a web build of your own as the web template. It is
  for a `nekomata` built from source between two releases, which has nothing to download.
- `--no-cache` downloads them again. It deletes a template you added, so add it again.
- `NEKOMATA_TEMPLATE_BASE`, an environment variable, replaces the address of GitHub's
  releases, for a mirror or a fork.

With one `--target`, you can also choose the template yourself:

- `--template-path PATH/TO/nekomata-<ver>-<os>.{tar.gz|zip}` uses an archive on your
  computer. It isn't verified or kept.
- `--template-url https://example.com/nekomata-...` downloads one from any address. It is
  verified, so there must be a `.sha256` file next to it.

## Building for Unsupported Platforms

Nekomata is published for Linux x86_64, Linux aarch64, macOS (Apple Silicon and Intel),
Windows x86_64, the web and Android. On another platform, such as FreeBSD, build the
engine from its source and export with that:

1. Get the source of the release you want. Clone the repository and run
   `git checkout v<version>`, or download the source archive from the
   [release page](https://github.com/nekomata-engine/nekomata/releases).
2. Build it with `cargo build --release`.
   [DEVELOPING.md](https://github.com/nekomata-engine/nekomata/blob/main/DEVELOPING.md#dependencies)
   says what each platform needs first. Windows in particular needs vcpkg and zlib.
3. Use `target/release/nekomata` to develop and export:

   ```sh
   target/release/nekomata export path/to/game
   ```

There, `nekomata export` also writes a zip for your own platform, named
`<name>-<os>-<arch>.zip`, next to the others. `--target host` writes only that zip, and
downloads no templates.

That zip only runs on the system and processor you built it on. To ship for several such
platforms, build the engine on each one.

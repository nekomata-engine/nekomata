# Credits and license

Your game is yours. You can keep its code and assets closed, and sell it under any terms
you like. This chapter says which license files go with it, and whose work Nekomata is
built on.

## License

Nekomata is dual-licensed. You choose one of:

- [MIT license](https://github.com/nekomata-engine/nekomata/blob/main/LICENSE-MIT)
- [Apache License, Version 2.0](https://github.com/nekomata-engine/nekomata/blob/main/LICENSE-APACHE)

### Shipping games

An exported game contains the engine and the libraries it uses, so their notices have to
ship with it: Nekomata's copyright and license text (`LICENSE-MIT` and `LICENSE-APACHE`)
and `THIRD_PARTY_LICENSES.md`.

`nekomata export` puts all three in a `LICENSES/` folder in every game zip it writes.
The macOS `.app` also has a copy inside, in `Contents/Resources/LICENSES/`, so you can
ship it on its own, as in a dmg or a store upload. An APK has them inside too. If you
repackage another build, such as in an installer or for a store, take the `LICENSES/`
folder with it.

## Credits

Nekomata is built with [Rust](https://rust-lang.org/).

- **Raylib and the sola-raylib Rust bindings**: [Raylib](https://raylib.com) does much of
  the work, from input to drawing to sound.
- **mlua**: the Rust bindings for Lua.
- **monogram-extended**: the built-in font, used by `gfx.text` when the game has no font of
  its own, and by the pause menu, the error screen, the debug overlay and the tools window.
  A 5×7 pixel font with about 500 characters: Basic Latin, Latin-1, Latin Extended-A, and
  parts of Greek and Cyrillic. By [datagoblin](https://datagoblin.itch.io/monogram),
  released under Creative Commons Zero (CC0).
- **Silver**: the font of the
  [`examples/custom_font`](https://github.com/nekomata-engine/nekomata/tree/main/examples/custom_font)
  demo. A pixel font of about 5×9, with
  broad European and partial CJK coverage. By Poppy Works
  ([poppyworks.itch.io/silver](https://poppyworks.itch.io/silver)), licensed under
  [Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/).
- **FreeType**: draws the characters of a TTF or OTF font for `nekomata font bake`. It
  follows the font's TrueType hinting, so pixel fonts hinted with `ttfautohint` come out
  right at their design size. It is part of Nekomata, so there is nothing to install.
  Licensed under the FreeType License (BSD-style).

Every Rust library that Nekomata uses is in
[THIRD_PARTY_LICENSES.md](https://github.com/nekomata-engine/nekomata/blob/main/THIRD_PARTY_LICENSES.md),
with the text of its license. The file is also in every release of the engine, next to the
program, and in the `LICENSES/` folder of every exported game zip.

## Reference and Inspiration

- Pico-8
- Pyxel
- Love2D
- Playdate SDK
- DragonRuby Game Toolkit (DRGTK)

# Credits and license

## License

Nekomata is dual-licensed under either of

- [MIT license](https://github.com/nekomata-engine/nekomata/blob/main/LICENSE-MIT)
- [Apache License, Version 2.0](https://github.com/nekomata-engine/nekomata/blob/main/LICENSE-APACHE)

at your option.

### Shipping games

Your game is yours: its code and assets can be closed-source and sold under any
terms you like. But an exported game is the Nekomata binary with your bundle
appended, so it contains the engine and its third-party dependencies. When you
distribute it, their notices have to ship with it: the Nekomata copyright and
license text (`LICENSE-MIT` and `LICENSE-APACHE`) and `THIRD_PARTY_LICENSES.md`.
`nekomata export` puts all three in a `LICENSES/` folder at the root of every
game zip it writes, for every target. The macOS `.app` also carries a copy in
`Contents/Resources/LICENSES/`, so it stays covered when shipped on its own (a
dmg, a store upload). If you repackage another target (an installer, a store
depot), carry the zip-root folder over.

## Credits

Nekomata is built with [Rust](https://rust-lang.org/).

- **Raylib and the sola-raylib Rust bindings** — Nekomata is powered by
  [Raylib](https://raylib.com), which does so much of the heavy lifting, from
  handling input to rendering to sound.

- **mlua** — the Rust bindings for Lua are essential for Nekomata to work.

- **monogram-extended** — the bundled font (`assets/monogram.png`, a single PNG
  with glyph metadata in a zTXt chunk) used by `gfx.text` (when no custom font
  is dropped in) and by all engine UI overlays (FPS, error overlay, pause menu,
  tools window). 5×7 pixel font, ~500 glyphs covering Basic Latin, Latin-1,
  Latin Extended-A, partial Greek, and partial Cyrillic. By
  [datagoblin](https://datagoblin.itch.io/monogram), released under Creative
  Commons Zero (CC0).

- **Silver** — used by the `examples/custom_font` demo to showcase the custom
  font drop-in (`font.png` at the project root). A 5×9-ish pixel font with broad
  European + partial CJK coverage by Poppy Works
  ([poppyworks.itch.io/silver](https://poppyworks.itch.io/silver)), licensed
  under
  [Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/).

- **FreeType** — used by `nekomata font bake` to rasterize TTF/OTF outlines into
  monochrome bitmaps with TrueType bytecode hinting (so `ttfautohint`-hinted
  pixel fonts render correctly at their design size). Vendored and statically
  linked via the `freetype-rs` crate's `bundled` feature; no system install
  required at user-side. Licensed under the FreeType License (BSD-style).

The full list of every transitive Rust crate Nekomata depends on, with each
license's text, lives at
[GitHub third-parties](https://github.com/nekomata-engine/nekomata/blob/main/THIRD_PARTY_LICENSES.md) (also
bundled in every engine release archive as `THIRD_PARTY_LICENSES.md` next to
the binary, and in every exported game zip under `LICENSES/`).

## Reference and Inspiration

- Pico-8
- Pyxel
- Love2D
- Playdate SDK
- DragonRuby Game Toolkit (DRGTK)

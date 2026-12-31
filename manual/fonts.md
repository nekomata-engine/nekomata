# Fonts

Put a `font.png` at your project root to override the bundled monogram font used
by `gfx.text` / `gfx.text_ex` / `neko.measure_text`. The PNG is a baked glyph
atlas with metadata embedded as a zTXt chunk (see "Baking" below).

Scope of the override is intentionally narrow:

- **Lua-drawn text uses the custom font.** Anything you draw with `gfx.text` or
  `gfx.text_ex`.
- **Engine UI uses the bundled font.** Pause menu, FPS overlay, error overlay,
  tools window. So a wildly-sized custom font can't break engine layout.

The font's natural line height drives `neko.measure_text` and the per-glyph
positioning, so a smaller custom font (e.g., Misaki Gothic 8×8) renders at 8 px
and a larger one (Silver 5×9) renders at 21 px, both crisp at integer scales.

**Baking a font:**

```bash
nekomata font bake <font.ttf> <size>
```

Examples:

```bash
# Drop into the current project (writes font.png in current working directory by default)
nekomata font bake my_font.ttf 12

# Skip the kanji block for a font that covers it
nekomata font bake misaki_gothic.ttf 8 --scripts all,-cjk

# Korean-only atlas (smaller output for a game that doesn't need other scripts)
nekomata font bake silver.ttf 18 --scripts latin,latin-ext,punct,korean

# Write to a specific path
nekomata font bake silver.ttf 18 --out my_proj/font.png
```

Behavior:

- Pass the font's **natural design size** as the size arg. Pixel fonts only
  rasterize crisply at the size their designer drew them at; rendering at other
  sizes goes through FreeType's outline scaler and looks slightly fuzzy. Common
  sizes: monogram at `15`, Silver at `18`, Misaki Gothic at `8`, Geist Pixel at
  `16`.
- By default every supported script is included (Latin, Latin-ext, Greek,
  Cyrillic, punctuation, arrows, math operators, box drawing, geometric shapes,
  miscellaneous symbols, CJK punctuation, Hiragana, Katakana, Hangul,
  Halfwidth/Fullwidth Forms, and CJK Unified Ideographs). Codepoints the font
  doesn't cover are skipped via the font's cmap, so unused scripts cost nothing.
- Use `--scripts` to narrow or expand the set. Pass a comma-separated list of
  names; `all` (default) and `none` are special values, and a `-` prefix
  subtracts. Known names: `latin`, `latin-ext`, `greek`, `cyrillic`, `punct`,
  `arrows`, `math` (alias: `math-ops`), `box-drawing` (alias: `box`),
  `geometric` (alias: `shapes`), `symbols` (alias: `misc-symbols`), `cjk-punct`,
  `hiragana`, `katakana`, `hangul` (alias: `korean`), `cjk` (alias: `han`),
  `halfwidth`. Examples: `--scripts all,-cjk` to drop the Han ideographs (~21k
  codepoints), or `--scripts latin,korean` for a focused atlas. The
  arrows/math/box-drawing/geometric/symbols blocks add only a few KB when the
  font covers them; subtract any you don't need (e.g. `--scripts all,-symbols`).
- `--no-cjk` is a deprecated alias for `--scripts all,-cjk`. It still works but
  prints a warning and will be removed in a future major release.
- Output is a single `font.png` with metadata in a zTXt chunk. Drop it next to
  your `main.lua` and the engine picks it up automatically.
- Bakes are reproducible: the same TTF + scripts + size yields byte-identical
  output.

Behavior of the project drop-in:

- Missing `font.png` → engine uses the bundled monogram font (current default).
- Bundled into `nekomata export` automatically when present.

**Asian-language support:** the bundled monogram font covers Latin and part
of Greek and Cyrillic ([Credits](credits-and-license.md#credits)) but no CJK. For Japanese, Chinese, or Korean text, grab a pixel
font that covers the scripts you need and bake it:

```bash
# Silver: 5x9-ish with broad European + ~8k CJK ideographs + ~2k Hangul.
# Download from https://poppyworks.itch.io/silver (CC-BY-4.0).
nekomata font bake Silver.ttf 18
# Drop the resulting font.png next to your project's main.lua.
```

See
[`examples/custom_font`](https://github.com/nekomata-engine/nekomata/tree/main/examples/custom_font)
for a working Silver-based demo that renders English, Cyrillic, Greek, Japanese,
and Korean on the same screen.

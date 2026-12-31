# Fonts

A `font.png` in your project replaces the built-in font in the text your game draws. You
make it from a `.ttf` or `.otf` file:

1. In your project's folder, run `nekomata font bake <font.ttf> <size>`. It writes
   `font.png` there, next to your `main.lua`:

   ```bash
   nekomata font bake my_font.ttf 12
   ```

2. Start the game again. A running game doesn't reload the font.
3. Draw text as before, with `gfx.text` and `gfx.text_ex`. Nothing changes in your code.

**The size** has to be the one the font was designed at, because a pixel font is only
sharp there. Some of them: monogram `15`, Silver `18`, Misaki Gothic `8`, Geist Pixel `16`.

`nekomata export` includes `font.png`. Without the file, the game uses the built-in font,
monogram. It does so too when `font.png` isn't one that `nekomata font bake` wrote, and
says so in the terminal.

## What uses the font

- **Your game's text:** `gfx.text`, `gfx.text_ex` and `neko.measure_text`.
- **Not Nekomata's own text:** the pause menu, the debug overlay with the FPS, the error
  overlay and the tools window keep the built-in font, so a font of another size can't
  break them.

Each font has its own line height, which `neko.measure_text` returns: Misaki Gothic's is 8
pixels and Silver's is 21. Both stay sharp at a whole `scale`.

## Japanese, Chinese and Korean

The built-in font has Latin letters and part of Greek and Cyrillic
([Credits](credits-and-license.md#credits)), but no Japanese, Chinese or Korean. For
those, bake a pixel font that has them.
[Silver](https://poppyworks.itch.io/silver) (CC-BY-4.0) has letters of about 5×9 pixels
for many European languages, about 8,000 Chinese characters and about 2,000 Korean
syllables:

```bash
nekomata font bake Silver.ttf 18
```

[`examples/custom_font`](https://github.com/nekomata-engine/nekomata/tree/main/examples/custom_font)
uses it to show English, Cyrillic, Greek, Japanese and Korean on one screen.

## Choosing the scripts

`font.png` holds every letter that the font has, from all the scripts below. Letters the
font doesn't have take no space. To make the file smaller, choose with `--scripts`, a list
with commas:

```bash
# Everything but the Chinese characters, about 21,000
nekomata font bake misaki_gothic.ttf 8 --scripts all,-cjk

# Only what a Korean game needs
nekomata font bake silver.ttf 18 --scripts latin,latin-ext,punct,korean
```

`all` is the default, `none` is the empty list, and a `-` in front of a name takes it out.
The list can't start with a `-`.

| Name | Also | What it holds |
| --- | --- | --- |
| `latin` | | the letters, digits and signs of English |
| `latin-ext` | | the accented letters of other languages, Vietnamese too |
| `greek` | | Greek |
| `cyrillic` | | Cyrillic |
| `punct` | | more punctuation, such as curly quotes |
| `arrows` | | arrows |
| `math` | `math-ops` | mathematical signs |
| `box-drawing` | `box` | lines and blocks for drawing boxes |
| `geometric` | `shapes` | geometric shapes |
| `symbols` | `misc-symbols` | other symbols |
| `cjk-punct` | | Japanese and Chinese punctuation |
| `hiragana` | | Hiragana |
| `katakana` | | Katakana |
| `hangul` | `korean` | Korean |
| `halfwidth` | | half-width and full-width forms |
| `cjk` | `han` | Chinese characters, which Japanese uses too |

`arrows`, `math`, `box-drawing`, `geometric` and `symbols` add only a few KB when the font
has them.

## Other options

- `--out <path>` writes the file somewhere else:
  `nekomata font bake silver.ttf 18 --out my_proj/font.png`.
- `--no-cjk` is the old way to write `--scripts all,-cjk`. It still works, with a warning,
  and a future major version removes it.

The same font, size and scripts always make exactly the same file. It holds the picture of
the letters, and their measures in a zTXt chunk of the PNG.

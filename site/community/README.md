# Add something to the community page

Each item is a folder, `<kind>/<name>/`, with your files and an `item.json`.
Open a pull request that adds yours. If you'd rather not use git, fill in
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
- `sprite_size` is for sprite sheets whose cells aren't 16 pixels.
- `license` is one of `CC0-1.0`, `CC-BY-4.0`, `CC-BY-SA-4.0`, `MIT`,
  `Apache-2.0`, `MIT OR Apache-2.0`, `Zlib` or `Unlicense`.
- Folder names use `a-z`, `0-9` and hyphens. An item can be up to 2 MB.

Share what you made, or what its license lets you share, and name whoever made
it. Items run on the latest released engine.

To see it on the page, run `npm ci && npm run build && npm run serve` in
`site/`. The same build runs on your pull request and names anything that's
missing. The site takes the item's picture by itself.

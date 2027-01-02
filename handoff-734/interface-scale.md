# Interface scale (ticket 739, commit 67ce4b6e on spec734/739)

- The rule's one home is `src/ui_scale.rs`: `UiScreen::of(game_resolution)` gives `scale` (1 up to 640 px a side, 4 at 720p, 6 at 1080p,
  12 at 4K) and `res` (320x180 or 180x320 there). `HIGH_RESOLUTIONS` (tests only) lists the sizes to test.
- `render::game_view_transform` can now return a scale below 1: a game larger than the window shrinks to fit.
- For 740: `touch_overlay::layout` takes its sizes from the window's short side, in window pixels, not from the game's resolution.
  Don't multiply it by the interface scale. On the web, `canvas_backing_size` makes the window at least as large as the game.
- Capture script: 739-caps.py in this folder (BINARY OUT WxH@XVFB_SCREEN...). Run one copy for each resolution at a time.
- gate.sh: start it with `bash`, its mount doesn't allow running it directly.

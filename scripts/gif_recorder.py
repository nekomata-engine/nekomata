# Records a game by script, for the README's GIFs: used by record_demo_gif.py and record_3d_gif.py
"""Plays a game for a number of frames and keeps the engine's screenshots (F8).

The game moves on by the same time for every recorded frame, so a GIF has the
right speed on a slow computer too. The engine's own GIF recorder follows the
clock, and has too few colors for fog.

Linux with X11, `cargo build --release` first. Requires Pillow
(`pip install pillow`), xdotool and ffmpeg. Without a screen, start the script
with `xvfb-run -s "-screen 0 1280x800x24"`.
"""

import os
import shutil
import subprocess
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent

# Goes after the Lua of `record`. Each picture stays for four frames, in which
# F8 goes down and up again.
DRAW = """
local frame = 0
function _draw()
  local turn = frame %% 4
  if frame == %d * 4 then os.exit(0) end
  if turn == 0 then
    advance(frame // 4 + 1)
  elseif turn == 1 then
    os.execute("xdotool keydown F8")
  elseif turn == 2 then
    os.execute("xdotool keyup F8")
  end
  draw_frame()
  frame = frame + 1
end
"""


def record(files, lua, count, folder):
    """Runs `lua` as the main.lua of a copy of `files`, and returns `count` pictures.

    `lua` has two local functions: `advance(n)` moves the game on to picture n,
    from 1, and `draw_frame()` draws it. `folder` is a new, empty folder.
    """
    game, home, captures = folder / "game", folder / "home", folder / "captures"
    shutil.copytree(files, game) if files.is_dir() else (game.mkdir(parents=True), shutil.copy(files, game))
    (game / "main.lua").write_text(lua + DRAW % count)
    # Tells the engine that this is the Downloads folder.
    captures.mkdir()
    (home / ".config").mkdir(parents=True)
    (home / ".config/user-dirs.dirs").write_text(f'XDG_DOWNLOAD_DIR="{captures}"\n')
    env = {**os.environ, "HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config")}
    env.setdefault("XAUTHORITY", str(Path.home() / ".Xauthority"))
    subprocess.run([ROOT / "target/release/nekomata", "dev", game], env=env, check=True)
    shots = sorted(captures.glob("*.png"), key=lambda file: file.stat().st_mtime_ns)
    frames = [Image.open(file).convert("RGB") for file in shots]
    assert len(frames) == count, f"{files.name}: recorded {len(frames)} of {count} frames"
    return frames


def write_gif(name, frames, fps, folder):
    """Writes docs/images/`name`, with a palette of its own for each frame."""
    for i, frame in enumerate(frames):
        frame.save(folder / f"{i:04}.png")
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-framerate", str(fps), "-i", folder / "%04d.png", "-filter_complex",
         "split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1:dither=none",
         ROOT / "docs/images" / name], check=True)

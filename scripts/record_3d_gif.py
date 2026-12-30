# Records docs/images/3d.gif, the README's picture of the poly3d demo: python3 scripts/record_3d_gif.py
"""Plays the poly3d demo's three scenes by script, and joins them into one GIF.

Each scene runs in a copy of the demo with RECORDER as its main.lua. It moves
the game on by the same time for every recorded frame, so the GIF has the right
speed on a slow computer too. The engine's screenshots (F8) are the frames: its
GIF recorder has too few colors for the fog in the room.

Linux with X11, `cargo build --release` first. Requires Pillow
(`pip install pillow`), xdotool and ffmpeg. Without a screen, start it with
`xvfb-run -s "-screen 0 1280x800x24"`.
"""

import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
DEMO = ROOT / "site/community/libraries/poly3d"
SCENES = ["flight", "race", "room"]
FPS = 15
FRAMES = 38  # of each scene
COLORS = 256  # of each scene

RECORDER = """
Poly3D = require("poly3d")
Poly3D.set_sheet_columns(8)
local SCENE, STEPS, FRAMES = "%s", 60 // %d, %d
local scene, track = require("scenes." .. SCENE), require("scenes.track")
local held, frame = {}, 0

function _config()
  return { name = "Poly3D", game_id = "engine.nekomata.poly3d.recording", sprite_size = 32 }
end

-- The steps to play before the recording: the karts drive to the first curve.
local WARM_UP = { flight = 0, race = 540, room = 24 }

local function steer(off, slack)
  held[input.LEFT], held[input.RIGHT] = off < -slack, off > slack
end

-- A course for the flight: a ring, two towers to fly between, a dart, a ring.
local COURSE = {
  { kind = "block", x = -12, y = 4.5, z = 45 }, { kind = "ring", x = 7, y = 8, z = 55 },
  { kind = "tower", x = 1, y = 9, z = 85 }, { kind = "tower", x = 15, y = 9, z = 100 },
  { kind = "dart", x = 8, y = 6, z = 165 }, { kind = "ring", x = -3, y = 9, z = 150 },
}

-- Each presses the buttons for one step. `time` is 0 when the recording starts.
local PLAY = {
  flight = function()
    local ship, target = State.ship, nil
    for _, thing in ipairs(State.things) do
      local is_target = thing.kind == "ring" or thing.kind == "dart"
      if is_target and thing.z > 4 and (not target or thing.z < target.z) then target = thing end
    end
    if not target then return end
    steer(target.x - ship.x, 0.8)
    held[input.DOWN], held[input.UP] = target.y - ship.y < -0.8, target.y - ship.y > 0.8
    held[input.BTN1] = target.kind == "dart" and target.z < 90
  end,
  race = function(time)
    local kart = State.karts[1]
    local to = track[math.floor(kart.at + 2) %% #track + 1]
    local dx, dz = to[1] - kart.x, to[2] - kart.z
    local sin, cos = math.sin(kart.yaw), math.cos(kart.yaw)
    steer((dx * cos - dz * sin) / math.max(dx * sin + dz * cos, 1), 0.12)
    held[input.BTN1] = time > 0.3 and time < 1.9
  end,
  room = function(time)
    held[input.UP] = true
    held[input.RIGHT] = time > 1.65 and time < 2.35
  end,
}

local function step(time)
  PLAY[SCENE](time)
  scene.update(1 / 60)
end

function _init()
  input.held = function(action) return held[action] or false end
  input.pressed = function() return false end
  math.randomseed(1)
  scene.start()
  if SCENE == "flight" then
    State.time = 5 -- its hint is gone by then
    for _, thing in ipairs(COURSE) do thing.middle, thing.roll = thing.x, 0 end
    State.things = COURSE
  elseif SCENE == "room" then
    State.time = 6
  end
  for i = -WARM_UP[SCENE], -1 do step(i / 60) end
end

-- Each picture stays for four frames, in which F8 goes down and up again.
function _draw()
  local turn = frame %% 4
  if frame == FRAMES * 4 then os.exit(0) end
  if turn == 0 then
    for i = 1, STEPS do step((frame // 4 * STEPS + i) / 60) end
  elseif turn == 1 then
    os.execute("xdotool keydown F8")
  elseif turn == 2 then
    os.execute("xdotool keyup F8")
  end
  neko.elapsed = State.time -- the fires flicker with it
  scene.draw()
  frame = frame + 1
end
"""


def record(scene, folder):
    game, home = folder / scene, folder / "home"
    shutil.copytree(DEMO, game)
    (game / "main.lua").write_text(RECORDER % (scene, FPS, FRAMES))
    # Tells the engine that this is the Downloads folder.
    captures = folder / f"{scene}-captures"
    captures.mkdir()
    (home / ".config").mkdir(parents=True, exist_ok=True)
    (home / ".config/user-dirs.dirs").write_text(f'XDG_DOWNLOAD_DIR="{captures}"\n')
    env = {**os.environ, "HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config")}
    env.setdefault("XAUTHORITY", str(Path.home() / ".Xauthority"))
    subprocess.run([ROOT / "target/release/nekomata", "dev", game], env=env, check=True)
    files = sorted(captures.glob("*.png"), key=lambda file: file.stat().st_mtime_ns)
    frames = [Image.open(file).convert("RGB") for file in files]
    assert len(frames) == FRAMES, f"{scene}: recorded {len(frames)} of {FRAMES} frames"
    return frames


def palette_of(frames):
    """The demo's own colors, and a choice of those the fog mixes from them.

    Each mixed color counts once, or the walls would leave none for a small fire.
    """
    with Image.open(DEMO / "palette.png") as image:
        own = [color for _, color in image.convert("RGB").getcolors()]
    mixed = sorted({color for frame in frames for _, color in frame.getcolors(1 << 24)} - set(own))
    colors = Image.new("RGB", (len(mixed), 1))
    colors.putdata(mixed)
    chosen = colors.quantize(COLORS - len(own), dither=Image.Dither.NONE).getpalette()
    palette = Image.new("P", (1, 1))
    palette.putpalette([value for color in own for value in color] + chosen)
    return palette


def main():
    with tempfile.TemporaryDirectory() as name:
        folder = Path(name)
        count = 0
        for scene in SCENES:
            frames = record(scene, folder)
            palette = palette_of(frames)
            for frame in frames:
                frame = frame.quantize(palette=palette, dither=Image.Dither.NONE)
                frame.convert("RGB").save(folder / f"{count:04}.png")
                count += 1
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-framerate", str(FPS), "-i", folder / "%04d.png", "-filter_complex",
             "split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1:dither=none",
             ROOT / "docs/images/3d.gif"], check=True)


if __name__ == "__main__":
    main()

# Records docs/images/demo.gif, the README's first picture, from examples/demoscene.lua: python3 scripts/record_demo_gif.py
"""Records one loop of the demoscene example, so the GIF repeats without a jump.

gif_recorder.py says what to install.
"""

import tempfile
from pathlib import Path

from gif_recorder import ROOT, record, write_gif

FPS = 20
SECONDS = 5  # the example's LOOP

RECORDER = """
require("demoscene")
local init, update, draw = _init, _update, _draw
_update = nil

function _init()
  math.randomseed(1)
  init()
end

local function advance() update(1 / %d) end
local function draw_frame() draw(0) end
"""


def main():
    with tempfile.TemporaryDirectory() as name:
        folder = Path(name)
        frames = record(ROOT / "examples/demoscene.lua", RECORDER % FPS, FPS * SECONDS, folder / "demoscene")
        write_gif("demo.gif", frames, FPS, folder)


if __name__ == "__main__":
    main()

# Takes the manual's seven screenshots, docs/images/*.png: python3 scripts/take_screenshots.py [--to FOLDER] [NAME.png ...]
"""Opens the tools window or a game in a hidden display, and pictures it.

PICTURES holds the steps for each picture. Two runs give the same pixels: what
moves is stopped at a fixed moment, and everything is drawn in software.

It builds nekomata first. Linux. Requires Xvfb, xdotool and Pillow
(`pip install pillow`).
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageGrab, features

from gif_recorder import ROOT

IMAGES = ROOT / "docs/images"
NEKOMATA = ROOT / "target/release/nekomata"
PRESS = 0.15  # seconds a key or button stays down, for a frame to see it
TOAST = 3  # seconds: a message in the tools window is gone by then
TIMEOUT = 30  # seconds

# The game behind menu.png: the demoscene example, stopped.
STOPPED_DEMO = """
require("demoscene")
local init, update, draw = _init, _update, _draw
_update = nil

function _init()
  math.randomseed(1)
  init()
  update(2.2) -- the cube shows one cat from the front
end

function _draw() draw(0) end
"""


class CantRun(Exception):
    """The pictures can't be taken, and why."""


def missing():
    """What this computer lacks for taking the pictures, or None."""
    if not sys.platform.startswith("linux"):
        return "it needs Linux"
    for tool in ("Xvfb", "xdotool"):
        if not shutil.which(tool):
            return f"{tool} isn't installed"
    if not features.check("xcb"):
        return "this Pillow can't picture an X11 display (no xcb)"
    return None


class Screen:
    """A hidden display with nekomata's window on it."""

    def __init__(self, folder):
        self.folder = folder
        self.log = open(folder / "log.txt", "w+")
        self.nekomata = None
        self.window = None
        # Xvfb picks a free display, and writes its number.
        read, write = os.pipe()
        self.server = subprocess.Popen(
            ["Xvfb", "-displayfd", str(write), "-screen", "0", "1280x800x24", "-nolisten", "tcp"],
            pass_fds=[write], stderr=subprocess.DEVNULL)
        os.close(write)
        with os.fdopen(read) as pipe:
            number = pipe.readline().strip()
        if not number:
            raise CantRun("Xvfb doesn't start")
        self.display = f":{number}"
        # A home of its own, so the player's settings don't show.
        self.env = {**os.environ, "DISPLAY": self.display, "HOME": str(folder), "LIBGL_ALWAYS_SOFTWARE": "1"}
        for name in ("WAYLAND_DISPLAY", "XAUTHORITY", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            self.env.pop(name, None)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        for process in (self.nekomata, self.server):
            if process:
                process.terminate()
                process.wait()
        self.log.close()

    def xdotool(self, *args):
        self.check_running()
        done = subprocess.run(["xdotool", *map(str, args)], env=self.env, check=True, capture_output=True,
                              text=True, timeout=TIMEOUT)
        return done.stdout.split()

    def open(self, *args):
        """Runs nekomata from the repository's root, and waits for its window."""
        self.nekomata = subprocess.Popen([NEKOMATA, *args], cwd=ROOT, env=self.env, stdout=self.log, stderr=self.log)
        end = time.monotonic() + TIMEOUT
        while not self.window:
            self.check_running()
            if time.monotonic() > end:
                raise CantRun("no window opens")
            time.sleep(0.05)
            # xdotool exits with 1 while there's none.
            found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "."], env=self.env,
                                   capture_output=True, text=True, timeout=TIMEOUT)
            self.window = next(iter(found.stdout.split()), None)
        self.xdotool("windowfocus", "--sync", self.window)
        self.wait(0.5)

    def check_running(self):
        if self.nekomata.poll() is not None:
            self.log.seek(0)
            raise CantRun(f"nekomata stopped:\n{self.log.read()}")

    def press(self, key):
        self.xdotool("keydown", key)
        time.sleep(PRESS)
        self.xdotool("keyup", key)
        time.sleep(PRESS)

    def point(self, x, y):
        self.xdotool("mousemove", "--window", self.window, x, y)
        time.sleep(PRESS)

    def click(self, x, y):
        """Clicks a point of the window, and leaves it: nothing lights up under the mouse."""
        self.point(x, y)
        self.xdotool("mousedown", 1)
        time.sleep(PRESS)
        self.xdotool("mouseup", 1)
        time.sleep(PRESS)
        self.point(1270, 710)

    def picture(self):
        self.check_running()
        place = self.xdotool("getwindowgeometry", "--shell", self.window)
        at = {key: int(value) for key, value in (line.split("=") for line in place)}
        box = (at["X"], at["Y"], at["X"] + at["WIDTH"], at["Y"] + at["HEIGHT"])
        return ImageGrab.grab(box, xdisplay=self.display).convert("RGB")

    def wait(self, seconds):
        """Waits until the window has shown the same picture for `seconds`, and returns it."""
        end = time.monotonic() + TIMEOUT
        last, since = None, 0
        while time.monotonic() < end:
            picture = self.picture()
            drawn = picture.getcolors(1) is None  # not one color all over
            if not drawn or picture != last:
                last, since = picture, time.monotonic()
            elif time.monotonic() - since >= seconds:
                return picture
            time.sleep(0.05)
        raise CantRun("the window never stands still")


def menu(screen):
    """The pause menu over the demoscene example's cube."""
    game = screen.folder / "game"
    game.mkdir()
    shutil.copy(ROOT / "examples/demoscene.lua", game)
    (game / "main.lua").write_text(STOPPED_DEMO)
    screen.open("run", game)
    screen.press("Escape")
    # The dot beside the picked row swings by a few pixels, about once a
    # second. Of a second and a half, take the picture with it furthest left:
    # its row gets bright first, so its pixels are the greatest.
    pictures = []
    end = time.monotonic() + 1.5
    while time.monotonic() < end:
        pictures.append(screen.picture())
        time.sleep(0.03)
    return max(pictures, key=Image.Image.tobytes)


def tools(screen):
    """The Song tab on the band example's chorus."""
    screen.open("tools", "examples/band/songs/chorus.lua")


def songs_phrase(screen):
    """The same, with its bass phrase open."""
    tools(screen)
    screen.press("Return")
    screen.press("Return")


def sheet(screen):
    """The Sheet tab on the spr example, with cell 3 selected."""
    screen.open("tools", "examples/spr")
    screen.click(322, 39)  # the tab
    screen.click(608, 365)  # the cell


def instruments(screen):
    """The Instruments tab on the band example's bass, its first instrument."""
    # Opened as the project: the tab shows the path it was given.
    screen.open("tools", "examples/band")


def anim(screen):
    """The Anim tab on the animation example's cat, stopped at its start."""
    screen.open("tools", "examples/animation")
    screen.click(402, 39)  # the tab
    screen.press("p")
    screen.press("Home")


def palette_tab(screen):
    """The Palette tab on the spr example, with slot 2's dark blue made orange."""
    # The tab writes to the project, so this one is a copy.
    project = screen.folder / "spr"
    shutil.copytree(ROOT / "examples/spr", project)
    screen.open("tools", project)
    screen.click(228, 39)  # the tab
    screen.click(236, 181)  # slot 2
    screen.click(1010, 313)  # its hex
    for _ in range(6):
        screen.press("BackSpace")
    for key in "f0a050":
        screen.press(key)
    screen.press("Return")


PICTURES = {
    "menu.png": menu,
    "tools.png": tools,
    "songs-phrase.png": songs_phrase,
    "sheet.png": sheet,
    "instruments.png": instruments,
    "anim.png": anim,
    "palette-tab.png": palette_tab,
}


def take(name):
    with tempfile.TemporaryDirectory() as folder, Screen(Path(folder)) as screen:
        try:
            picture = PICTURES[name](screen) or screen.wait(TOAST)
        except (CantRun, subprocess.SubprocessError) as error:
            raise CantRun(f"{name}: {error}") from error
    # The tools window's pictures are shown at twice its size.
    if picture.size == (1280, 720):
        picture = picture.resize((2560, 1440), Image.Resampling.NEAREST)
    return picture


def save(picture, file):
    """Writes a PNG with a palette when the picture has few enough colors."""
    colors = picture.getcolors(256)
    if colors:
        small = picture.quantize(len(colors), dither=Image.Dither.NONE)
        if small.convert("RGB") == picture:
            picture = small
    picture.save(file, optimize=True)


def take_all(names, folder):
    """Builds nekomata and takes the pictures `names` into `folder`."""
    if reason := missing():
        raise CantRun(reason)
    if subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=ROOT).returncode:
        raise CantRun("nekomata doesn't build")
    with ThreadPoolExecutor(max_workers=3) as pool:
        for name, picture in zip(names, pool.map(take, names)):
            save(picture, folder / name)


def main():
    parser = argparse.ArgumentParser(description="Takes the manual's screenshots.")
    parser.add_argument("names", nargs="*", metavar="NAME.png", help="only these pictures")
    parser.add_argument("--to", type=Path, default=IMAGES, help="the folder to write to (docs/images)")
    args = parser.parse_args()
    if unknown := set(args.names) - set(PICTURES):
        parser.error(f"no such picture: {', '.join(sorted(unknown))}. There are {', '.join(PICTURES)}")
    try:
        take_all(args.names or list(PICTURES), args.to)
    except CantRun as reason:
        sys.exit(f"can't take the screenshots: {reason}")


if __name__ == "__main__":
    main()

# Checks that the README's and the manual's pictures show the current build: just check-images
"""Takes the screenshots again and names those that differ from docs/images/.

For the two GIFs it only says whether what they show or their script changed
since they were last committed. It writes nothing in the repository. Exits
with 0 when nothing differs and with DIFFERS when something does; any other
status means that the check couldn't run.

take_screenshots.py says what to install.
"""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops

from take_screenshots import IMAGES, PICTURES, ROOT, CantRun, take_all

DIFFERS = 3  # Python itself exits with 1 and 2

# What each GIF is made from.
GIFS = {
    "demo.gif": ["examples/demoscene.lua", "scripts/record_demo_gif.py", "scripts/gif_recorder.py"],
    "3d.gif": ["site/community/libraries/poly3d", "scripts/record_3d_gif.py", "scripts/gif_recorder.py"],
}

# How far a color may be off, of 255: another version of the software renderer
# mixes a see-through color one or two apart.
SHADE = 4


def same(one, other):
    with Image.open(one) as a, Image.open(other) as b:
        if a.size != b.size:
            return False
        difference = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
    return all(most <= SHADE for _, most in difference.getextrema())


def changed_pictures(taken, images):
    """The names of the pictures in the folder `taken` that `images` has otherwise, or not at all."""
    return [file.name for file in sorted(taken.glob("*.png"))
            if not (images / file.name).exists() or not same(file, images / file.name)]


def changed_gifs(root):
    """The GIFs whose example or script is another than when they were last committed."""
    def git(*args):
        return subprocess.run(["git", *args], cwd=root, capture_output=True, text=True)

    changed = []
    for name, sources in GIFS.items():
        commit = git("log", "-1", "--format=%H", "--", f"docs/images/{name}").stdout.strip()
        if not commit or git("diff", "--quiet", commit, "--", *sources).returncode:
            changed.append(name)
    return changed


def main():
    folder = Path(tempfile.mkdtemp(prefix="nekomata-images-"))
    try:
        take_all(list(PICTURES), folder)
    except BaseException as reason:
        shutil.rmtree(folder)
        if isinstance(reason, CantRun):
            sys.exit(f"can't check the pictures: {reason}")
        raise
    pictures, gifs = changed_pictures(folder, IMAGES), changed_gifs(ROOT)
    for file in folder.iterdir():
        if file.name not in pictures:
            file.unlink()
    for name in pictures:
        print(f"docs/images/{name}: differs from the current build, which gives {folder / name}")
    for name in gifs:
        print(f"docs/images/{name}: what it shows or its script changed since it was recorded")
    if not pictures:
        shutil.rmtree(folder)
    if pictures or gifs:
        sys.exit(DIFFERS)
    print("the seven screenshots show the current build, and nothing the two GIFs are made from changed",
          file=sys.stderr)


if __name__ == "__main__":
    main()

# Tests for scripts/check_images.py, on throwaway pictures and a throwaway repository: just test-check-images
import subprocess
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from check_images import GIFS, changed_gifs, changed_pictures


class Pictures(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.taken, self.images = Path(folder.name) / "taken", Path(folder.name) / "images"
        for where in (self.taken, self.images):
            where.mkdir()
            for name in ("menu.png", "anim.png"):
                Image.new("RGB", (8, 8), (40, 40, 40)).save(where / name)

    def retake(self, color, size=(8, 8)):
        picture = Image.new("RGB", size, (40, 40, 40))
        picture.putpixel((3, 3), color)
        picture.save(self.taken / "menu.png")

    def test_the_same_pictures_pass(self):
        self.assertEqual(changed_pictures(self.taken, self.images), [])

    def test_only_the_picture_with_another_pixel_is_named(self):
        self.retake((200, 40, 40))
        self.assertEqual(changed_pictures(self.taken, self.images), ["menu.png"])

    def test_a_shade_from_another_renderer_passes(self):
        self.retake((41, 42, 40))
        self.assertEqual(changed_pictures(self.taken, self.images), [])

    def test_a_picture_of_another_size_is_named(self):
        self.retake((40, 40, 40), size=(8, 9))
        self.assertEqual(changed_pictures(self.taken, self.images), ["menu.png"])

    def test_a_picture_that_isnt_in_docs_yet_is_named(self):
        (self.images / "anim.png").unlink()
        self.assertEqual(changed_pictures(self.taken, self.images), ["anim.png"])


class Gifs(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.git("init", "-q")
        for path in ("examples/demoscene.lua", "site/community/libraries/poly3d/scenes/race.lua",
                     "scripts/gif_recorder.py", "docs/images/demo.gif", "docs/images/3d.gif"):
            self.write(path, "first")
        self.commit()

    def git(self, *args):
        subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=test@example.com", *args],
                       cwd=self.root, check=True)

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def commit(self):
        self.git("add", ".")
        self.git("commit", "-q", "-m", "a change")

    def test_gifs_committed_with_what_they_show_pass(self):
        self.assertEqual(changed_gifs(self.root), [])

    def test_a_gif_is_named_when_its_example_changed_later(self):
        self.write("site/community/libraries/poly3d/scenes/race.lua", "second")
        self.commit()
        self.assertEqual(changed_gifs(self.root), ["3d.gif"])

    def test_a_change_that_isnt_committed_counts(self):
        self.write("examples/demoscene.lua", "second")
        self.assertEqual(changed_gifs(self.root), ["demo.gif"])

    def test_the_recorder_they_share_names_both(self):
        self.write("scripts/gif_recorder.py", "second")
        self.commit()
        self.assertEqual(changed_gifs(self.root), ["demo.gif", "3d.gif"])

    def test_a_gif_recorded_again_passes(self):
        self.write("examples/demoscene.lua", "second")
        self.commit()
        self.write("docs/images/demo.gif", "second")
        self.commit()
        self.assertEqual(changed_gifs(self.root), [])


class Sources(unittest.TestCase):
    def test_every_path_a_gif_is_made_from_exists(self):
        root = Path(__file__).resolve().parent.parent
        for paths in GIFS.values():
            for path in paths:
                self.assertTrue((root / path).exists(), path)


if __name__ == "__main__":
    unittest.main()

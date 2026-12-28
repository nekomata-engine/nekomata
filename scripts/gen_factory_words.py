# Regenerates the factory words: `just factory-words [word ...]` (uv run scripts/gen_factory_words.py)
# /// script
# requires-python = ">=3.10"
# dependencies = ["kokoro-onnx==0.7.0"]
# ///
"""The factory words, spoken words for the speech model (ADR 0022).

Each word of WORDS is spoken by two voices of the Kokoro-82M text-to-speech
model, trimmed of its silence, and encoded with `nekomata word`; a word of
CLEAN_S has the hum under its s taken out first. Name words (`ready`,
`game_over`) to make only those; with none, it makes them all.
Listen to a word after changing it: a program can't tell whether it's clear.

Needs uv, which fetches kokoro-onnx, and cargo to build the engine. The
model files (120 MB) are downloaded once into target/kokoro/.

Writes examples/presets/words/<word>_<m|f>.lua.

Run from anywhere; paths resolve from the repository root.
"""

import hashlib
import re
import subprocess
import sys
import tempfile
import urllib.request
import wave
from pathlib import Path

import numpy as np
from kokoro_onnx import Kokoro

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "examples" / "presets" / "words"
CACHE = ROOT / "target" / "kokoro"

RELEASE = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/"
MODEL = (
    "kokoro-v1.0.int8.onnx",
    "6e742170d309016e5891a994e1ce1559c702a2ccd0075e67ef7157974f6406cb",
)
VOICES_FILE = (
    "voices-v1.0.bin",
    "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d",
)

# File name ending -> Kokoro's voice.
VOICES = {"m": "am_michael", "f": "af_heart"}

# Word -> its take in each voice, in VOICES' order: what the voice is given to
# say, whose punctuation sets the tone, and how fast. The takes differ because
# the speech model blurs some more than others: of twelve, these are the ones a
# speech recognizer understood best, then a person listened. A file is named
# after its word, spaces turned to underscores.
WORDS = {
    "zero": (("Zero.", 1.0), ("Zero.", 1.0)),
    "one": (("One.", 0.8), ("One.", 1.0)),
    "two": (("Two?", 0.9), ("Two?", 1.0)),
    "three": (("Three.", 0.9), ("Three.", 1.0)),
    "four": (("Four.", 0.8), ("Four.", 1.0)),
    "five": (("Five.", 0.9), ("Five.", 0.9)),
    "six": (("Six.", 1.1), ("Six!", 1.0)),
    "seven": (("Seven.", 1.0), ("Seven.", 1.0)),
    "eight": (("Eight!", 1.0), ("Eight.", 0.9)),
    "nine": (("Nine.", 1.0), ("Nine.", 1.0)),
    "ready": (("Ready?", 1.0), ("Ready?", 1.0)),
    "set": (("Set.", 1.0), ("Set.", 1.0)),
    "go": (("Go!", 1.0), ("Go!", 1.0)),
    "start": (("Start!", 0.9), ("Start!", 1.0)),
    "pause": (("Pause!", 1.0), ("Pause.", 1.1)),
    "continue": (("Continue?", 0.9), ("Continue?", 0.9)),
    "game over": (("Game over.", 1.0), ("Game over.", 1.0)),
    "time up": (("Time up!", 0.8), ("Time up?", 1.0)),
    "you win": (("You win!", 1.0), ("You win!", 1.0)),
    "you lose": (("You lose?", 1.0), ("You lose?", 1.1)),
    "level": (("Level.", 1.0), ("Level.", 1.0)),
    "score": (("Score.", 1.0), ("Score!", 1.0)),
    "bonus": (("Bonus!", 1.0), ("Bonus.", 1.0)),
    "high score": (("High score.", 1.0), ("High score!", 1.0)),
    "perfect": (("Perfect!", 1.0), ("Perfect!", 1.0)),
    "warning": (("Warning.", 1.1), ("Warning.", 1.0)),
    "danger": (("Danger!", 1.0), ("Danger!", 1.0)),
    "fire": (("Fire!", 1.0), ("Fire!", 1.0)),
    "jump": (("Jump!", 1.0), ("Jump!", 0.9)),
    "extra life": (("Extra life!", 1.0), ("Extra life!", 1.0)),
    "player": (("Player.", 1.0), ("Player.", 1.0)),
    "power": (("Power.", 1.0), ("Power.", 1.0)),
    "up": (("Up!", 1.0), ("Up?", 1.0)),
    "down": (("Down!", 1.0), ("Down!", 1.0)),
    "speed": (("Speed.", 1.0), ("Speed!", 1.0)),
    "damage": (("Damage.", 1.0), ("Damage.", 1.0)),
    "hurry": (("Hurry!", 1.0), ("Hurry!", 1.0)),
    "laser": (("Laser.", 1.0), ("Laser.", 1.0)),
    "shotgun": (("Shotgun.", 1.0), ("Shotgun.", 1.0)),
    "missile": (("Missile.", 1.0), ("Missile.", 1.0)),
    "save": (("Save.", 1.0), ("Save!", 0.9)),
    "all": (("All.", 1.1), ("All.", 1.1)),
    "your": (("Your.", 1.0), ("Your!", 1.0)),
    "base": (("Base?", 0.8), ("Base.", 1.1)),
    "are": (("Are.", 1.1), ("Are?", 1.0)),
    "belong": (("Belong!", 0.9), ("Belong.", 1.0)),
    "to": (("To!", 1.0), ("To?", 1.0)),
    "us": (("Us!", 1.0), ("Us!", 1.0)),
}

# Words whose closing s needs `clean_s`, per voice: how much of the hiss above
# 4 kHz to fold down, and the gain of the s. Kokoro hums under some, and the
# speech model then voices the s: "us" came out as "asse".
CLEAN_S = {
    "us": ((1.0, 1.5), (1.5, 2.5)),
}

TRIM = 0.01  # quieter than this share of the peak is silence at an end
LEAD, TAIL = 0.02, 0.04  # seconds kept around the word


def fetch(name, sha256):
    """The model file `name`, downloaded once and checked."""
    path = CACHE / name
    if not path.exists():
        CACHE.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix(".part")
        print(f"downloading {name}")
        urllib.request.urlretrieve(RELEASE + name, part)
        part.rename(path)
    if hashlib.sha256(path.read_bytes()).hexdigest() != sha256:
        sys.exit(f"{path} isn't the file expected: delete it and run again")
    return str(path)


def trim(samples, rate):
    """`samples` without the silence at either end, normalized."""
    level = np.abs(samples)
    loud = np.flatnonzero(level > level.max() * TRIM)
    start = max(0, loud[0] - int(LEAD * rate))
    return samples[start : loud[-1] + int(TAIL * rate)] / level.max() * 0.9


def band(samples, rate, low, high):
    """What `samples` holds between `low` and `high` Hz, with soft edges."""
    spectrum = np.fft.rfft(samples)
    hz = np.fft.rfftfreq(len(samples), 1 / rate)
    keep = 1 / (1 + np.exp((hz - high) / 60))
    if low > 0:
        keep /= 1 + np.exp((low - hz) / 60)
    return np.fft.irfft(spectrum * keep, len(samples))


def clean_s(samples, rate, fold, gain):
    """`samples` with only hiss in its closing s, cut where the s ends.

    The speech model hears nothing above 4 kHz, where most of an s is, so
    `fold` times that part is shifted down by 4 kHz.
    """
    step = int(0.01 * rate)
    steps = len(samples) // step

    def loudness(part):
        return np.sqrt((part[: steps * step].reshape(steps, step) ** 2).mean(1))

    voice = loudness(band(samples, rate, 0, 1000))
    hiss = loudness(band(samples, rate, 2500, 12000))
    peak = int(voice.argmax())
    # The s starts where the hiss first beats the voice after the vowel.
    start = peak + int(np.flatnonzero(hiss[peak:] > voice[peak:])[0])
    end = np.flatnonzero(hiss > hiss[start:].max() * 0.2)[-1] + 3

    time = np.arange(len(samples)) / rate
    shifted = band(samples, rate, 4200, 9000) * 2 * np.cos(2 * np.pi * 4000 * time)
    s = band(samples, rate, 1500, 11900) + fold * band(shifted, rate, 1500, 3800)
    fade = np.clip((time - start * step / rate) / 0.015, 0, 1)
    return (samples * (1 - fade) + s * fade * gain)[: end * step]


def encode(engine, samples, rate):
    """The hex digits `nekomata word` makes of a recording."""
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "word.wav"
        with wave.open(str(path), "wb") as wav:
            wav.setparams((1, 2, rate, 0, "NONE", "not compressed"))
            wav.writeframes((samples * 32767).astype("<i2").tobytes())
        done = subprocess.run([engine, "word", path], check=True, capture_output=True, text=True)
    return re.search(r'return "([0-9a-f]+)"', done.stdout)[1]


def main():
    wanted = [w.replace("_", " ") for w in sys.argv[1:]] or list(WORDS)
    unknown = [w for w in wanted if w not in WORDS]
    if unknown:
        sys.exit(f"not in WORDS: {', '.join(unknown)}")
    build = ["cargo", "build", "--quiet", "--release", "--bin", "nekomata"]
    subprocess.run(build, cwd=ROOT, check=True)
    engine = ROOT / "target" / "release" / "nekomata"
    kokoro = Kokoro(fetch(*MODEL), fetch(*VOICES_FILE))
    OUT.mkdir(exist_ok=True)
    for word in wanted:
        s_settings = CLEAN_S.get(word, (None, None))
        for (ending, voice), (text, speed), s in zip(VOICES.items(), WORDS[word], s_settings):
            samples, rate = kokoro.create(text, voice=voice, speed=speed, lang="en-us")
            samples = np.ravel(samples)
            if s:
                samples = clean_s(samples, rate, *s)
            hex_digits = encode(engine, trim(samples, rate), rate)
            path = OUT / f"{word.replace(' ', '_')}_{ending}.lua"
            path.write_text(
                f'-- "{word}", an LPC-10 word for a synth.SPEECH part\'s `words`: a nekomata\n'
                f"-- factory word, spoken by Kokoro-82M's {voice} (Apache License 2.0).\n"
                f'return "{hex_digits}"\n'
            )
            print(path.relative_to(ROOT))


if __name__ == "__main__":
    main()

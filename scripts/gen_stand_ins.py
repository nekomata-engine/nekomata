# Regenerates the factory presets' stand-in samples: `just stand-ins` (python3 scripts/gen_stand_ins.py)
"""Stand-in samples for the drums_sampled_ factory presets (ADR 0022).

Each is a factory preset of nekomata's own synth, never a recording: a
dry `nekomata bounce` of it, cut to length, its end faded out, and
normalized, as the recordings that replace it usually are. Run it after
changing a preset in STAND_INS. Needs only Python's standard library, and
cargo to build the engine.

Writes examples/presets/sfx/<stand-in>.wav: 16-bit mono at 48 kHz.

Run from anywhere; paths resolve from the repository root.
"""

import math
import shutil
import subprocess
import sys
import tempfile
import wave
from array import array
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PRESETS = ROOT / "examples" / "presets"

# (stand-in, the preset it is a bounce of, its longest length in seconds)
STAND_INS = [
    ("crash", "drums_crash_bright", 2.5),
    ("hat", "drums_hat_open", 0.8),
]
FADE = 0.3  # the share of the length that fades out
PEAK_DB = -1.0  # dBFS


def bounce(project, instrument):
    """`instrument`'s dry bounce: its sample rate and samples."""
    command = ["cargo", "run", "--quiet", "--release", "--bin", "nekomata", "--"]
    subprocess.run(command + ["bounce", project, instrument], cwd=ROOT, check=True)
    with wave.open(str(project / "sfx" / f"{instrument}.wav")) as wav:
        assert (wav.getnchannels(), wav.getsampwidth()) == (1, 2), "a mono 16-bit bounce"
        return wav.getframerate(), little_endian(array("h", wav.readframes(wav.getnframes())))


def little_endian(samples):
    """`samples` between this machine's byte order and a WAV file's."""
    if sys.byteorder == "big":
        samples.byteswap()
    return samples


def shape(samples, length):
    """The first `length` samples, faded out and normalized."""
    samples = samples[:length]
    fade = int(len(samples) * FADE)
    start = len(samples) - fade
    faded = [
        s if i < start else s * (0.5 + 0.5 * math.cos(math.pi * (i - start) / fade))
        for i, s in enumerate(samples)
    ]
    gain = 10 ** (PEAK_DB / 20) * 32767 / max(map(abs, faded))
    return array("h", [round(s * gain) for s in faded])


def main():
    with tempfile.TemporaryDirectory() as temp:
        # A copy: a bounce writes into its project's sfx/.
        project = Path(temp) / "presets"
        shutil.copytree(PRESETS, project)
        for name, instrument, seconds in STAND_INS:
            rate, samples = bounce(project, instrument)
            samples = shape(samples, int(seconds * rate))
            path = PRESETS / "sfx" / f"{name}.wav"
            with wave.open(str(path), "wb") as wav:
                wav.setparams((1, 2, rate, 0, "NONE", "not compressed"))
                wav.writeframes(little_endian(samples).tobytes())
            print(f"{path.relative_to(ROOT)}: {instrument}, {len(samples) / rate:.2f} s")


if __name__ == "__main__":
    main()

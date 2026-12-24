// Reads a WAV file's loudness over time, for the waveform on each sound.

/** Peaks of `count` equal slices of a 16-bit PCM WAV, scaled so the loudest is 1. */
export function wavPeaks(bytes, count) {
  let at = 12;
  let channels = 1;
  let data;
  while (at + 8 <= bytes.length) {
    const id = bytes.toString("latin1", at, at + 4);
    const size = bytes.readUInt32LE(at + 4);
    const body = bytes.subarray(at + 8, at + 8 + size);
    if (id === "fmt ") {
      channels = body.readUInt16LE(2);
      if (body.readUInt16LE(0) !== 1 || body.readUInt16LE(14) !== 16) return null;
    }
    if (id === "data") data = body;
    at += 8 + size + (size % 2);
  }
  if (!data) return null;
  const frames = Math.floor(data.length / 2 / channels);
  const peaks = Array.from({ length: count }, (_, i) => {
    let peak = 0;
    const end = Math.floor(((i + 1) * frames) / count);
    for (let f = Math.floor((i * frames) / count); f < end; f++) {
      peak = Math.max(peak, Math.abs(data.readInt16LE(f * 2 * channels)));
    }
    return peak;
  });
  const top = Math.max(...peaks, 1);
  return peaks.map((p) => p / top);
}

// Reads and writes `.neko` bundles (the format is documented in
// `src/bundle.rs`). The playground uses this in the browser to run edited
// files, and the build uses it in node.

const MAGIC = "NEKOMBND";
const VERSION = 1;

/** Parses bundle bytes into a Map of file name to Uint8Array. */
export function readBundle(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const text = new TextDecoder();
  let at = 0;
  const take = (n) => bytes.subarray(at, (at += n));
  if (text.decode(take(8)) !== MAGIC) throw new Error("not a .neko bundle");
  const version = view.getUint32(at, true);
  if (version !== VERSION) throw new Error(`unknown bundle version ${version}`);
  const count = view.getUint32(at + 4, true);
  at += 8;
  const files = new Map();
  for (let i = 0; i < count; i++) {
    const nameLen = view.getUint32(at, true);
    at += 4;
    const name = text.decode(take(nameLen));
    const size = Number(view.getBigUint64(at, true));
    at += 8;
    files.set(name, take(size));
  }
  return files;
}

/** Serializes a Map of file name to Uint8Array into bundle bytes. */
export function writeBundle(files) {
  const encode = new TextEncoder();
  const entries = [...files].map(([name, data]) => [encode.encode(name), data]);
  const size = entries.reduce((n, [name, data]) => n + 12 + name.length + data.length, 16);
  const out = new Uint8Array(size);
  const view = new DataView(out.buffer);
  out.set(encode.encode(MAGIC));
  view.setUint32(8, VERSION, true);
  view.setUint32(12, entries.length, true);
  let at = 16;
  for (const [name, data] of entries) {
    view.setUint32(at, name.length, true);
    out.set(name, at + 4);
    at += 4 + name.length;
    view.setBigUint64(at, BigInt(data.length), true);
    out.set(data, at + 8);
    at += 8 + data.length;
  }
  return out;
}

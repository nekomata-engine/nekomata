import { readFileSync } from "node:fs";
import { PNG } from "pngjs";

/** Every pixel of a PNG in reading order, as `rrggbb`. */
export function pngColors(path) {
  const { data } = PNG.sync.read(readFileSync(path));
  const colors = [];
  for (let i = 0; i < data.length; i += 4) colors.push(data.subarray(i, i + 3).toString("hex"));
  return colors;
}

export function pngSize(path) {
  const { width, height } = PNG.sync.read(readFileSync(path));
  return { width, height };
}

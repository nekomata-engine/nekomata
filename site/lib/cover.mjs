// A community game's cover: what its page shows before the game starts, from
// the optional "controls" and "cover_colors" in its item.json and a cover.png
// beside it. Colors that aren't named come from the game's palette.

import { existsSync } from "node:fs";
import { join } from "node:path";
import { pngColors } from "./png.mjs";

/** What the controls are for. The page shows the one that fits the device. */
export const DEVICES = ["keyboard", "gamepad", "touch"];
const MAX_CONTROLS = 8;
const HEX = /^#[0-9a-f]{6}$/i;
// WCAG's minimum for text.
const READABLE = 4.5;

const channels = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
function luminance(hex) {
  const [r, g, b] = channels(hex).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(a, b) {
  const [dark, light] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (light + 0.05) / (dark + 0.05);
}
const vividness = (hex) => Math.max(...channels(hex)) - Math.min(...channels(hex));

/** The cover's problems, for the list that stops the build. */
export function checkCover({ controls, cover_colors: colors }, problem) {
  if (controls !== undefined) {
    const isText = (v, max) => typeof v === "string" && v.trim() && v.length <= max;
    const isRow = (row) => Array.isArray(row) && row.length === 2 && isText(row[0], 24) && isText(row[1], 40);
    const isList = (rows) => Array.isArray(rows) && rows.length > 0 && rows.length <= MAX_CONTROLS && rows.every(isRow);
    const devices = Object.keys(controls ?? {});
    if (!devices.includes("keyboard") || devices.some((d) => !DEVICES.includes(d) || !isList(controls[d]))) {
      problem(`"controls" needs "keyboard", and can have "gamepad" and "touch": up to ${MAX_CONTROLS} pairs each of an input (24 characters) and what it does (40)`);
    }
  }
  if (colors !== undefined) {
    const { background, accent } = colors ?? {};
    if (![background, accent].every((c) => HEX.test(c))) problem(`"cover_colors" needs a "background" and an "accent", like "#1d2b53"`);
    else if (contrast(background, accent) < READABLE) problem(`"cover_colors": the accent is hard to read on the background`);
  }
}

/** The game's darkest color, and its most vivid one that reads on it. */
export function paletteColors(palette) {
  const background = palette.toSorted((a, b) => luminance(a) - luminance(b))[0];
  const accent = palette.filter((c) => contrast(c, background) >= READABLE).toSorted((a, b) => vividness(b) - vividness(a))[0];
  return accent ? { background, accent } : undefined;
}

/** What the page needs to draw the cover, or undefined for a game without
    controls, which keeps the plain screen. */
export function coverOf({ controls, cover_colors: colors, project }) {
  if (!controls) return undefined;
  const palette = join(project, "palette.png");
  const own = colors ?? (existsSync(palette) ? paletteColors(pngColors(palette).map((c) => `#${c}`)) : undefined);
  const { background, accent } = own ?? { background: "#1d2b53", accent: "#ff77a8" };
  const text = ["#fff1e8", "#121b38"].toSorted((a, b) => contrast(b, background) - contrast(a, background))[0];
  return { controls, background, accent, text };
}

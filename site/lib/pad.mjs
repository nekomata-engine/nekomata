// Decides which buttons the website adds under a game on a touch device.

import { readBundle } from "../src/bundle.mjs";

// The engine's default key for each action, as the browser's key code.
const ARROWS = [["LEFT", "\u25c0", 65], ["UP", "\u25b2", 87], ["DOWN", "\u25bc", 83], ["RIGHT", "\u25b6", 68]];
const BUTTONS = [
  ["BTN1", "J", 74], ["BTN2", "K", 75], ["BTN3", "L", 76], ["BTN4", ";", 59],
  ["L1", "U", 85], ["R1", "O", 79], ["L2", "7", 55], ["R2", "9", 57], ["SELECT", "Tab", 9],
];
const PAUSE = { name: "pause", label: "Pause menu", code: 27 }; // Esc, which a game can't remap
const NAMED = { SPACE: ["Space", 32], ENTER: ["Enter", 13], ESCAPE: ["Esc", 27], TAB: ["Tab", 9], SEMICOLON: [";", 59] };
const MAX_KEYS = 8; // a game that reads more wants a keyboard

/** A bundle's Lua without its comments. The project's tests don't count. */
function codeOf(bundle) {
  const text = new TextDecoder();
  return [...readBundle(bundle)]
    .filter(([name]) => name.endsWith(".lua") && name !== "tests.lua" && !name.startsWith("tests/"))
    .map(([, data]) => text.decode(data).replaceAll(/--.*/g, ""))
    .join("\n");
}

/** Decides a game's buttons from the bundle visitors play and its item.json,
    if it has one. `pad` holds the buttons to add, or is undefined if there
    are none. Its `pause` opens the pause menu, unless the game has that menu
    turned off. `leftOut` names the raw keys that have no button because the
    game reads too many. */
export function touchButtons(bundle, item) {
  const none = { pad: undefined, leftOut: [] };
  const code = codeOf(bundle);
  if (/\btouch_(buttons|stick)\s*=(?!=)/.test(code)) return none; // the engine draws them
  if (item?.controls?.touch) return none; // the author says how it's played
  return guess(code);
}

/** The buttons for the inputs that the code names. */
function guess(code) {
  const reads = new Set([...code.matchAll(/\binput\.([A-Z0-9_]+)/g)].map((m) => m[1]));
  const known = (table) => table.filter(([name]) => reads.has(name)).map(([name, label, code]) => ({ name: name.toLowerCase(), label, code }));
  const arrows = known(ARROWS);
  const keys = known(BUTTONS);
  const actions = [...arrows, ...keys].map((k) => k.code);
  const raw = [...reads]
    .filter((n) => /^KEY_./.test(n))
    .map((n) => {
      const name = n.slice(4);
      const [label, code] = NAMED[name] ?? (/^[A-Z0-9]$/.test(name) ? [name, name.charCodeAt(0)] : []);
      return { name, label, code };
    });
  const missing = raw.filter((k) => !actions.includes(k.code));
  const tooMany = raw.length > MAX_KEYS;
  if (!tooMany) keys.push(...missing.filter((k) => k.code).map((k) => ({ ...k, name: k.name.toLowerCase() })));
  return {
    pad: arrows.length || keys.length ? { arrows, keys, pause: /\bpause_menu\s*=\s*false\b/.test(code) ? undefined : PAUSE } : undefined,
    leftOut: tooMany ? missing.map((k) => k.name) : [],
  };
}

/** What the build says about the keys `touchButtons` left out of a game. */
export const leftOutWarning = (title, leftOut) =>
  `${title} reads more than ${MAX_KEYS} raw keys, so these have no touch button on the site: ${leftOut.map((k) => `KEY_${k}`).join(", ")}. To choose its buttons, set touch_buttons in its _config.`;

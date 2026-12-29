// The buttons a touch device needs to play a game: the keys its code reads,
// by the engine's default keyboard layout and the browser's key codes.

const ARROWS = [["LEFT", "\u25c0", 65], ["UP", "\u25b2", 87], ["DOWN", "\u25bc", 83], ["RIGHT", "\u25b6", 68]];
const BUTTONS = [["BTN1", "J", 74], ["BTN2", "K", 75], ["BTN3", "L", 76], ["BTN4", ";", 59]];
const NAMED = { SPACE: ["Space", 32], ENTER: ["Enter", 13], ESCAPE: ["Esc", 27] };
const MAX_KEYS = 8; // a game that reads more wants a keyboard

/** What to put under the game's screen, or undefined if it needs nothing:
    it reads no buttons, or it has the engine draw its own. */
export function padFor(lua) {
  const code = lua.replaceAll(/--.*/g, "");
  if (/\btouch_(buttons|stick)\s*=(?!=)/.test(code)) return undefined;
  const reads = new Set([...code.matchAll(/\binput\.([A-Z0-9_]+)/g)].map((m) => m[1]));
  const known = (table) => table.filter(([name]) => reads.has(name)).map(([name, label, code]) => ({ name: name.toLowerCase(), label, code }));
  const arrows = known(ARROWS);
  const keys = known(BUTTONS);
  const raw = [...reads].filter((n) => n.startsWith("KEY_")).map((n) => n.slice(4));
  if (raw.length <= MAX_KEYS) {
    for (const name of raw) {
      const [label, code] = NAMED[name] ?? (/^[A-Z0-9]$/.test(name) ? [name, name.charCodeAt(0)] : []);
      if (code && !keys.some((k) => k.code === code)) keys.push({ name: name.toLowerCase(), label, code });
    }
  }
  return arrows.length || keys.length ? { arrows, keys } : undefined;
}

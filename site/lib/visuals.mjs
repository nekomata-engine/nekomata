// The pictures that open some chapters: things the manual can only describe
// in words, drawn, and where possible played or copied.

import { html, raw } from "./html.mjs";

// Pico-8's 16 colors, the engine's default palette, in slot order.
export const COLORS = [
  ["BLACK", "000000"], ["DARK_BLUE", "1d2b53"], ["DARK_PURPLE", "7e2553"], ["DARK_GREEN", "008751"],
  ["BROWN", "ab5236"], ["DARK_GRAY", "5f574f"], ["LIGHT_GRAY", "c2c3c7"], ["WHITE", "fff1e8"],
  ["RED", "ff004d"], ["ORANGE", "ffa300"], ["YELLOW", "ffec27"], ["GREEN", "00e436"],
  ["BLUE", "29adff"], ["INDIGO", "83769c"], ["PINK", "ff77a8"], ["PEACH", "ffccaa"],
];

function palette() {
  return html`<figure class="visual">
    <ul class="swatches">
      ${COLORS.map(([name, hex], i) => html`<li><button type="button" class="swatch" data-copy="gfx.COLOR_${name}" style="--c:#${hex}">
        <span class="chip"></span><span>${i + 1} ${name.toLowerCase().replace("_", " ")}</span></button></li>`)}
    </ul>
    <figcaption>The default palette, by slot. Click a color to copy its constant.</figcaption>
  </figure>`;
}

function loop() {
  const step = (name, note) => html`<li><code>${name}</code><span>${note}</span></li>`;
  return html`<figure class="visual loop">
    <ol>${step("_config()", "once, before the window opens")}${step("_init()", "once, and again on reset")}</ol>
    <ol class="cycle">${step("_update(dt)", "move things")}${step("_draw(dt)", "draw them")}</ol>
    <figcaption>The last two repeat every frame. All four are optional.</figcaption>
  </figure>`;
}

// Default key per action, laid out like the keyboard. A key without an
// action is only there so the others sit where your fingers expect them.
const KEYS = [
  [["1"], ["2"], ["3"], ["4"], ["5"], ["6"], ["7", "L2"], ["8"], ["9", "R2"], ["0"]],
  [["Tab", "SELECT"], ["Q"], ["W", "UP"], ["E"], ["R"], ["T"], ["Y"], ["U", "L1"], ["I"], ["O", "R1"], ["P"]],
  [["A", "LEFT"], ["S", "DOWN"], ["D", "RIGHT"], ["F"], ["G"], ["H"], ["J", "BTN1"], ["K", "BTN2"], ["L", "BTN3"], [";", "BTN4"]],
];

function controls() {
  return html`<figure class="visual">
    <div class="keys" role="img" aria-label="Keyboard: W A S D are the directions, J K L and semicolon are BTN1 to BTN4, U and O are L1 and R1, 7 and 9 are L2 and R2, Tab is SELECT">
      ${KEYS.map((row) => html`<div>${row.map(([key, action]) => html`<span class="key${action ? " on" : ""}"><b>${key}</b>${action && html`<i>${action}</i>`}</span>`)}</div>`)}
    </div>
    <figcaption>The default keys. On a gamepad, BTN1 to BTN4 are the face buttons, starting at the bottom one. Players can remap all of it from the pause menu.</figcaption>
  </figure>`;
}

function targets() {
  const out = [
    ["Linux", "x86_64 and arm64"], ["macOS", "one universal app"], ["Windows", "a single .exe"],
    ["Web", "unzip and serve"], ["Android", "an APK to install"], [".neko", "runs with nekomata run"],
  ];
  return html`<figure class="visual targets">
    <code>nekomata export my_game</code>
    <ul>${out.map(([name, note]) => html`<li><b>${name}</b><span>${note}</span></li>`)}</ul>
  </figure>`;
}

export function soundButton(sound, prefix) {
  const bars = sound.peaks?.map((p, i) => `M${i * 4 + 1.5} ${(16 - p * 14).toFixed(1)}V${(16 + p * 14).toFixed(1)}`).join("");
  return html`<button type="button" class="sound" data-sound="${prefix}${sound.src}">
    <svg viewBox="0 0 ${(sound.peaks?.length ?? 1) * 4} 32" preserveAspectRatio="none" aria-hidden="true"><path d="${raw(bars ?? "")}"/></svg>
    <span>${sound.title}</span></button>`;
}

const FAMILIES = {
  bass: "Basses", drums: "Drums", fx: "Effects", keys: "Keys", lead: "Leads",
  orch: "Orchestra", pad: "Pads", pluck: "Plucks", voice: "Voices",
};

function presets({ sounds, prefix }) {
  const families = Map.groupBy(sounds, (s) => s.name.split("_")[0]);
  return html`<figure class="visual board">
    ${[...families].map(([family, list]) => html`<section><h3>${FAMILIES[family] ?? family}</h3>
      <div class="sounds">${list.map((s) => soundButton(s, prefix))}</div></section>`)}
    <figcaption>The factory instruments, each bounced to a WAV by the engine. The same files come with the instrument editor.</figcaption>
  </figure>`;
}

export const VISUALS = { palette, loop, controls, targets, presets };

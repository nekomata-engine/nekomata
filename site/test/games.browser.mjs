// Starts every game on the site as a visitor would: `npm run build`, then
// `npm run test:games`. Needs Playwright, like shots.mjs.

import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { SITE } from "../lib/engine.mjs";
import { visit } from "./browser.mjs";

const DIST = join(SITE, "dist");

// The first page each bundle is on.
const games = new Map();
for (const page of readdirSync(DIST, { recursive: true }).filter((f) => f.endsWith(".html")).sort()) {
  for (const [, url] of readFileSync(join(DIST, page), "utf8").matchAll(/ data-bundle="([^"]+)"/g)) {
    const bundle = url.replace(/^(\.\.\/)+/, "");
    if (!games.has(bundle)) games.set(bundle, page);
  }
}

// What the engine says when all is well. Anything else it says is a problem;
// a line without its prefix is the game's own print, or raylib's. Off-palette
// pixels are art in colors of its own, which some games have on purpose.
const FINE = /^\[nekomata\] (nekomata v|display: |loaded |\S+: \d+ off-palette pixels )/;
const PROBLEM = /^\[nekomata\] |^ERROR: |^WARNING: SHADER: |^The engine stopped: |panicked at/;

test("every game runs without an error", { concurrency: 4 }, async (t) => {
  assert.ok(games.size > 0, "no games in dist/");
  await Promise.all(
    [...games].map(([bundle, path]) =>
      t.test(bundle, () =>
        visit(path, { viewport: { width: 1280, height: 800 } }, async (page) => {
          await page.locator(`.screen[data-bundle$="${bundle}"] .start`).click();
          // The engine says this once the game's _init is done.
          await page.waitForFunction(() => globalThis.lines.some((l) => l.startsWith("[nekomata] display: ")), null, { timeout: 30000 });
          const player = page.frames().find((f) => f.url().endsWith("player.html"));
          await player.evaluate(async () => {
            for (let i = 0; i < 60; i++) await new Promise(requestAnimationFrame);
          });
          const lines = await page.evaluate(() => globalThis.lines);
          assert.deepEqual(lines.filter((l) => PROBLEM.test(l) && !FINE.test(l)), []);
        }, (page) =>
          page.addInitScript(() => {
            globalThis.lines = [];
            addEventListener("message", (e) => e.data.line && globalThis.lines.push(e.data.line));
          }))),
    ),
  );
});

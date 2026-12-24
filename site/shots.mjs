// Takes each game's picture into shots/, at the game's own size, by playing
// the built site's bundles in Chromium. Run after `npm run build`, then
// build again. Names on the command line pick some; without any, it takes
// the ones that are missing. Needs Playwright: `npm i --no-save playwright`.

import { existsSync, mkdirSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { basename, dirname, join } from "node:path";
import { SITE } from "./lib/engine.mjs";
import { serve } from "./serve.mjs";

const { chromium } = createRequire(import.meta.url)("playwright");

// Games whose first seconds don't show much: what to press, and how long to
// wait after it, in ms.
const SCRIPTS = {
  rooftops: { wait: 4300 },
  notetris: { keys: ["j", "j", "a", "a", "j", "d", "d", "j", "j", "a"], wait: 1500 },
  mouse_physics: { wait: 1500 },
  snake: { keys: ["s"], wait: 500 },
  "community-snippets-iris-wipe": { keys: ["j"], wait: 60 },
  "community-libraries-tween": { keys: ["j"], wait: 100 },
  "community-snippets-typewriter-text": { wait: 1500 },
};

const names = readdirSync(join(SITE, "dist/games"), { recursive: true }).filter((f) => f.endsWith(".neko")).map((f) => basename(f, ".neko"));
const wanted = process.argv.length > 2 ? process.argv.slice(2) : names.filter((n) => !existsSync(join(SITE, "shots", `${n}.png`)));

const server = await serve(0);
const origin = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch();
for (const name of wanted) {
  const page = await browser.newPage({ viewport: { width: 320, height: 180 } });
  // The player talks to the page around it; here it's its own parent.
  await page.addInitScript(() => addEventListener("message", (e) => (globalThis.ready ||= e.data.ready)));
  await page.goto(`${origin}/engine/player.html`);
  await page.waitForFunction(() => globalThis.ready, null, { timeout: 60000 });
  await page.evaluate(async (url) => {
    const bundle = new Uint8Array(await (await fetch(url)).arrayBuffer());
    postMessage({ bundle }, location.origin);
  }, `${origin}/games/${name}.neko`);
  const { keys = [], wait = 1200 } = SCRIPTS[name] ?? {};
  await page.waitForTimeout(700);
  for (const key of keys) {
    await page.keyboard.press(key, { delay: 60 });
    await page.waitForTimeout(150);
  }
  await page.waitForTimeout(wait);
  const path = join(SITE, "shots", `${name}.png`);
  mkdirSync(dirname(path), { recursive: true });
  await page.screenshot({ path });
  await page.close();
  console.log(name);
}
await browser.close();
server.close();

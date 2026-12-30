// Takes each game's picture into shots/, at the game's own size, by playing
// the built site's bundles in Chromium. Run after `npm run build`, then
// build again. Names on the command line pick some; without any, it takes
// the ones that are missing, and those of the community games, whose
// pictures aren't in git: they'd show an old version after an update.
// Needs Playwright: `npm i --no-save playwright`.

import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { gamesOnPages } from "./lib/dist.mjs";
import { SITE } from "./lib/engine.mjs";
import { serve } from "./serve.mjs";

const { chromium } = createRequire(import.meta.url)("playwright");

// Games whose first seconds don't show much: what to press, and how long to
// wait after it, in ms. `size` is for a game that isn't 320x180. `of`
// names the game that this is one more picture of.
const SCRIPTS = {
  rooftops: { wait: 4300 },
  "community-games-rooftops": { wait: 4300 },
  "community-games-tsuki-defender": { keys: ["j"], wait: 6000, size: { width: 320, height: 320 } },
  "community-games-obsi": { keys: ["j"], wait: 5000, size: { width: 480, height: 270 } },
  demoscene: { wait: 3800 },
  notetris: { keys: ["j", "j", "a", "a", "j", "d", "d", "j", "j", "a"], wait: 1500 },
  mouse_physics: { wait: 1500 },
  snake: { keys: ["s"], wait: 500 },
  "community-snippets-iris-wipe": { keys: ["j"], wait: 60 },
  "community-libraries-achievements": { keys: ["s", "j"], wait: 200 },
  "community-libraries-poly3d": { keys: ["k"], wait: 4500 },
  "community-libraries-poly3d-flight": { of: "community-libraries-poly3d", wait: 5500 },
  "community-libraries-poly3d-race": { of: "community-libraries-poly3d", keys: ["k"], wait: 4500 },
  "community-libraries-poly3d-room": { of: "community-libraries-poly3d", keys: ["k", "k"], wait: 6300 },
  "community-libraries-tween": { keys: ["j"], wait: 100 },
  "community-snippets-typewriter-text": { wait: 1500 },
};

const picked = process.argv.slice(2);
const isStale = (name) => name.startsWith("community-games-") || !existsSync(join(SITE, "shots", `${name}.png`));
const games = gamesOnPages();
const more = Object.entries(SCRIPTS).filter(([, { of }]) => of).map(([name, { of }]) => ({ ...games.find((g) => g.name === of), name }));
const wanted = [...games, ...more].filter(({ name }) => (picked.length ? picked.includes(name) : isStale(name)));

const server = await serve(0);
const origin = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch();
for (const { name, bundle, player } of wanted) {
  const { keys = [], wait = 1200, size = { width: 320, height: 180 } } = SCRIPTS[name] ?? {};
  const page = await browser.newPage({ viewport: size });
  // The player talks to the page around it; here it's its own parent.
  await page.addInitScript(() => addEventListener("message", (e) => (globalThis.ready ||= e.data.ready)));
  await page.goto(`${origin}/${player}`);
  await page.waitForFunction(() => globalThis.ready, null, { timeout: 60000 });
  await page.evaluate(async (url) => {
    const bundle = new Uint8Array(await (await fetch(url)).arrayBuffer());
    postMessage({ bundle }, location.origin);
  }, `${origin}/${bundle}`);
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

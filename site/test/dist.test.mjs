// Checks the built site; `npm run build` first.

import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { SITE } from "../lib/engine.mjs";

const DIST = join(SITE, "dist");

test("every link, picture, sound and game on every page exists", { skip: !existsSync(DIST) && "no dist/" }, () => {
  const pages = readdirSync(DIST, { recursive: true }).filter((f) => f.endsWith(".html") && !f.endsWith("player.html") && f !== "404.html");
  const text = new Map(pages.map((p) => [join(DIST, p), readFileSync(join(DIST, p), "utf8")]));
  const ids = new Map([...text].map(([p, t]) => [p, new Set([...t.matchAll(/ id="([^"]+)"/g)].map((m) => m[1]))]));
  const missing = [];
  for (const [page, markup] of text) {
    for (const [, url] of markup.matchAll(/ (?:href|src|data-bundle|data-sound|data-player)="([^"]*)"/g)) {
      if (/^(https?|mailto):/.test(url)) continue;
      const [path, hash] = url.split("#");
      const file = path ? join(dirname(page), path) : page;
      if (!existsSync(file) || (hash && ids.has(file) && !ids.get(file).has(hash))) missing.push(`${page.slice(DIST.length + 1)}: ${url}`);
    }
  }
  assert.deepEqual(missing, []);
});

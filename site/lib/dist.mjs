// What the built site holds, for the scripts that run on it.

import { readFileSync, readdirSync } from "node:fs";
import { basename, join } from "node:path";
import { SITE } from "./engine.mjs";

export const DIST = join(SITE, "dist");

/** Every game on the site: its name, bundle and player, and the first page
    it's on. Paths are from dist/. */
export function gamesOnPages() {
  const games = new Map();
  for (const page of readdirSync(DIST, { recursive: true }).filter((f) => f.endsWith(".html")).sort()) {
    for (const [, ...urls] of readFileSync(join(DIST, page), "utf8").matchAll(/ data-bundle="([^"]+)" data-player="([^"]+)"/g)) {
      const [bundle, player] = urls.map((url) => url.replace(/^(\.\.\/)+/, ""));
      if (!games.has(bundle)) games.set(bundle, { name: basename(bundle, ".neko"), bundle, player, page });
    }
  }
  return [...games.values()];
}

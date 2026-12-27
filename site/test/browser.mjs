// The built site, served and opened in a real browser, for the tests here.

import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { after } from "node:test";
import { serve } from "../serve.mjs";

const { devices, ...browsers } = createRequire(import.meta.url)("playwright");
// Not BROWSER: Linux desktops set that to the default browser.
const engine = process.env.SITE_BROWSER ?? "chromium";
export { devices, engine };

const server = await serve(0);
const origin = `http://127.0.0.1:${server.address().port}/`;
const browser = await browsers[engine].launch();
after(async () => {
  await browser.close();
  server.close();
});

/** Opens a page for `check`, and fails on any script error in it. `prepare`
    gets the page before it loads. */
export async function visit(path, options, check, prepare) {
  const context = await browser.newContext(options);
  try {
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await prepare?.(page);
    await page.goto(new URL(path, origin).href);
    await check(page);
    assert.deepEqual(errors, []);
  } finally {
    await context.close();
  }
}

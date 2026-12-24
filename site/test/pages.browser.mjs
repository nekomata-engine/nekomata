// Opens the built site in a real browser: `npm run build`, then
// `npm run test:browser`. BROWSER picks chromium (the default), webkit
// (Safari's engine) or firefox. Needs Playwright, like shots.mjs.

import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { after, test } from "node:test";
import { serve } from "../serve.mjs";

const { devices, ...browsers } = createRequire(import.meta.url)("playwright");
const engine = process.env.BROWSER ?? "chromium";
const tablet = devices[engine === "webkit" ? "iPad Pro 11 landscape" : "Galaxy Tab S4 landscape"];

const server = await serve(0);
const origin = `http://127.0.0.1:${server.address().port}/`;
const browser = await browsers[engine].launch();
after(async () => {
  await browser.close();
  server.close();
});

/** Opens a page for `check`, and fails on any script error in it. */
async function visit(path, options, check) {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(origin + path);
  await check(page);
  await context.close();
  assert.deepEqual(errors, []);
}

/** Runs `lua` in the page's editor. What it prints shows in the log. */
async function run(page, lua, press) {
  await page.locator(".edit textarea").fill(lua);
  await page.locator('[data-do="run"]')[press]();
  await page.locator(".screen.started").waitFor();
}
const logs = (page, text) => page.locator(".log", { hasText: text }).waitFor({ timeout: 15000 });

// Counts updates, so a frozen game never gets to "running".
const PROBE = `
local n = 0
function _update()
  n = n + 1
  if n == 30 then print("running") end
  if input.pressed(input.BTN1) then print("button down") end
  if input.released(input.BTN1) then print("button up") end
  if input.pressed(input.LEFT) then print("left") end
  if input.mouse_pressed(input.MOUSE_LEFT) then print("tap") end
end
function _draw() gfx.clear(1) end`;

const desktop = { viewport: { width: 1280, height: 800 } };
const phone = { viewport: { width: 390, height: 844 } };

for (const path of ["", "manual/", "manual/input.html", "manual/cheatsheet.html", "play/", "play/snake.html", "community/", "community/snippets/coyote-jump.html"]) {
  test(`/${path} opens, and fits a phone`, () =>
    visit(path, phone, async (page) => {
      assert.ok(await page.locator("h1").first().isVisible());
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
    }));
}

test("a game runs from the play button without another click, and takes the keyboard", () =>
  visit("play/snake.html", desktop, async (page) => {
    await run(page, PROBE, "click");
    await logs(page, "running");
    await page.keyboard.press("j", { delay: 80 });
    await logs(page, "button down");
    assert.equal(await page.locator(".pad").isVisible(), false);
  }));

test("a touch device plays with the buttons under the game", () =>
  visit("play/snake.html", tablet, async (page) => {
    await run(page, PROBE, "tap");
    await logs(page, "running");
    for (const [button, line] of [[".key-btn1", "button down"], [".key-left", "left"]]) {
      const target = page.locator(`.pad ${button}`);
      const { x, y, width, height } = await target.boundingBox();
      const at = { pointerId: 9, pointerType: "touch", bubbles: true, clientX: x + width / 2, clientY: y + height / 2 };
      await target.dispatchEvent("pointerdown", at);
      await logs(page, line);
      await target.dispatchEvent("pointerup", at);
    }
    await logs(page, "button up");
  }));

test("a touch device plays by touching the game", () =>
  visit("play/snake.html", tablet, async (page) => {
    await run(page, PROBE, "tap");
    await logs(page, "running");
    const canvas = page.frames().find((f) => f.url().endsWith("player.html")).locator("canvas");
    // Playwright's tap() is over within a frame of the game, and only a
    // touch that lasts counts. The blur is what a tap has to recover from.
    const touch = (type) =>
      canvas.evaluate((el, type) => {
        const at = { identifier: 1, target: el, clientX: 90, clientY: 90, pageX: 90, pageY: 90, screenX: 90, screenY: 90 };
        const down = type === "touchstart" ? [at] : [];
        const event = new Event(type, { bubbles: true, cancelable: true });
        el.dispatchEvent(Object.assign(event, { touches: down, targetTouches: down, changedTouches: [at] }));
      }, type);
    await canvas.evaluate((el) => el.blur());
    await touch("touchstart");
    await page.waitForTimeout(150);
    await touch("touchend");
    await logs(page, "tap");
  }));

test("the front page's game starts with a tap and moves", () =>
  visit("", tablet, async (page) => {
    await page.locator(".hero .start").tap();
    await page.locator(".hero .screen.started").waitFor();
    const picture = async () => (await page.locator(".hero .screen").screenshot()).toString("base64");
    await page.waitForTimeout(1000);
    const before = await picture();
    await page.waitForTimeout(500);
    assert.notEqual(await picture(), before);
  }));

test("an error in the code shows under the game", () =>
  visit("play/snake.html", desktop, async (page) => {
    await run(page, "function _update() nothing.here = 1 end", "click");
    await logs(page, "nothing");
  }));

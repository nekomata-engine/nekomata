// Opens the built site in a real browser: `npm run build`, then
// `npm run test:browser`. SITE_BROWSER picks chromium (the default), webkit
// (Safari's engine) or firefox. Needs Playwright, like shots.mjs.

import assert from "node:assert/strict";
import { test } from "node:test";
import { touchButtons } from "../lib/pad.mjs";
import { writeBundle } from "../src/bundle.mjs";
import { devices, engine, visit } from "./browser.mjs";

const tablet = devices[engine === "webkit" ? "iPad Pro 11 landscape" : "Galaxy Tab S4 landscape"];

/** Runs `lua` in the page's editor. What it prints shows in the log. */
async function run(page, lua, press) {
  await page.locator(".edit textarea").fill(lua);
  await page.locator('[data-do="run"]')[press]();
  await page.locator(".screen.started").waitFor();
}
/** The frame the running game is in. */
const player = (page) => page.frames().find((f) => f.url().endsWith("player.html"));
/** Sends a finger's pointer event to the element that's under it. */
const point = (page, type, x, y) =>
  page.evaluate(({ type, x, y }) => {
    const at = { pointerId: 9, pointerType: "touch", bubbles: true, clientX: x, clientY: y };
    document.elementFromPoint(x, y).dispatchEvent(new PointerEvent(type, at));
  }, { type, x, y });
/** The middle of an element in the window. */
async function middle(page, selector) {
  const { x, y, width, height } = await page.locator(selector).boundingBox();
  return [x + width / 2, y + height / 2];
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

for (const path of ["", "changelog.html", "manual/", "manual/input.html", "manual/cheatsheet.html", "play/", "play/snake.html", "community/", "community/snippets/coyote-jump.html", "community/libraries/poly3d.html", "community/games/rooftops.html"]) {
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
      const at = await middle(page, `.pad ${button}`);
      await point(page, "pointerdown", ...at);
      await logs(page, line);
      await point(page, "pointerup", ...at);
    }
    await logs(page, "button up");
  }));

/** Adds touch buttons one by one, up to what a game with every action and 8
    keys gets, and lists the counts at which one is too small, over another, or
    outside the strip or the window. The pause button may be outside the strip.
    The buttons stay. */
const crowdPad = (page) =>
  page.evaluate(() => {
    const letters = document.querySelector(".letters");
    const found = [];
    while (letters.children.length < 17) {
      const strip = document.querySelector(".pad").getBoundingClientRect();
      const boxes = [...document.querySelectorAll(".pad button:not(.pause)")].map((b) => b.getBoundingClientRect());
      const pause = document.querySelector(".pause").getBoundingClientRect();
      if (pause.top < 0 || pause.right > innerWidth || pause.width < 50 || pause.height < 50) found.push(`pause at ${letters.children.length}`);
      const inside = (b) => b.top >= strip.top && b.bottom <= strip.bottom && b.left >= 0 && b.right <= innerWidth && b.width >= 50 && b.height >= 50;
      const apart = (a, b) => a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
      const filled = document.querySelector(".fills");
      const inWindow = !filled || (strip.top >= 0 && strip.bottom <= innerHeight);
      if (!inWindow || !boxes.every((b, i) => inside(b) && apart(b, pause) && boxes.slice(i + 1).every((o) => apart(b, o)))) found.push(letters.children.length);
      letters.append(Object.assign(document.createElement("button"), { textContent: "Space" }));
    }
    return found;
  });

test("a game's touch buttons fit under it on a narrow phone, however many it has", () =>
  visit("play/snake.html", { viewport: { width: 360, height: 660 }, hasTouch: true, isMobile: engine !== "firefox" }, async (page) => {
    assert.deepEqual(await crowdPad(page), []);
  }));

test("a tablet has the pause button between the others, and a finger that slides over it doesn't open the menu", () =>
  visit("play/snake.html", tablet, async (page) => {
    await run(page, COUNTER, "tap");
    await logs(page, "update 30");
    assert.deepEqual(await crowdPad(page), []);
    const strip = await page.locator(".pad").boundingBox();
    const pause = await page.locator(".pause").boundingBox();
    assert.ok(pause.y >= strip.y && pause.y + pause.height <= strip.y + strip.height);
    await point(page, "pointerdown", ...(await middle(page, ".key-right")));
    await point(page, "pointermove", ...(await middle(page, ".pause")));
    await page.waitForTimeout(200);
    assert.ok(await page.evaluate(() => document.querySelector(".key-right.down") && !document.querySelector(".pause.down")));
    assert.ok(await goesOn(page));
  }));

test("up to eight touch buttons beside the arrows are full size on a tablet", () =>
  visit("play/snake.html", tablet, async (page) => {
    await run(page, PROBE, "tap");
    const sizes = () =>
      page.evaluate(() => {
        const letters = document.querySelector(".letters");
        while (letters.children.length < 8) letters.append(Object.assign(document.createElement("button"), { textContent: "Space" }));
        const strip = document.querySelector(".pad").getBoundingClientRect();
        const boxes = [...letters.children].map((b) => b.getBoundingClientRect());
        return [...new Set(boxes.map((b) => (b.top >= strip.top && b.bottom <= strip.bottom ? `${b.width} x ${b.height}` : "outside")))];
      });
    assert.deepEqual(await sizes(), ["56 x 56"]);
    if (engine === "webkit") return; // Playwright's has no full screen
    await button(page, "full").tap();
    await isFull(page, true);
    assert.deepEqual(await sizes(), ["56 x 56"]);
  }));

test("the touch button of each action fires that action in the game", () =>
  visit("play/snake.html", tablet, async (page) => {
    const actions = ["LEFT", "RIGHT", "UP", "DOWN", "BTN1", "BTN2", "BTN3", "BTN4", "L1", "L2", "R1", "R2", "SELECT"];
    const lua = `local n = 0
function _update()
  n = n + 1
  if n == 30 then print("running") end
${actions.map((a) => `  if input.pressed(input.${a}) then print("fired ${a}.") end`).join("\n")}
end
function _draw() gfx.clear(1) end`;
    await run(page, lua, "tap");
    await logs(page, "running");
    const { pad } = touchButtons(writeBundle(new Map([["main.lua", new TextEncoder().encode(lua)]])));
    const game = player(page);
    const buttons = [...pad.arrows, ...pad.keys];
    assert.equal(buttons.length, actions.length);
    for (const { name, code } of buttons) {
      await game.evaluate((code) => pressKey(code, true), code);
      await logs(page, `fired ${name.toUpperCase()}.`);
      await game.evaluate((code) => pressKey(code, false), code);
    }
  }));

test("a touch device plays by touching the game", () =>
  visit("play/snake.html", tablet, async (page) => {
    await run(page, PROBE, "tap");
    await logs(page, "running");
    const canvas = player(page).locator("canvas");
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

test("the front page shows games besides the one at its top, and each opens its page", () =>
  visit("", desktop, async (page) => {
    const games = page.locator("#games [data-kind=games]");
    assert.ok((await games.count()) > 0);
    assert.equal(await games.filter({ hasText: "Rooftops" }).count(), 0);
    const title = await games.first().locator("b").textContent();
    await games.first().locator("a").click();
    await page.waitForURL("**/community/games/*.html");
    assert.equal(await page.locator("h1").textContent(), title);
  }));

/** The scenes of poly3d's demo: their titles, once each picture has loaded. */
async function scenesIn(list) {
  const pictures = list.locator("img");
  for (const picture of await pictures.all()) {
    await picture.scrollIntoViewIfNeeded();
    assert.ok(await picture.getAttribute("alt"));
    assert.equal(await picture.evaluate((img) => img.decode().then(() => img.naturalWidth)), 320);
  }
  return list.locator("b").allTextContents();
}
const SCENES = ["Space flight", "Kart race", "Temple room"];

test("the front page shows three 3D scenes under the games, and each opens the library", () =>
  visit("", desktop, async (page) => {
    const section = page.locator("#games + #scenes-3d");
    assert.deepEqual(await scenesIn(section), SCENES);
    for (const title of SCENES) {
      await section.locator("a", { hasText: title }).click();
      await page.waitForURL("**/community/libraries/poly3d.html");
      await page.goBack();
    }
  }));

test("the poly3d page shows its demo's scenes, and says how to switch", () =>
  visit("community/libraries/poly3d.html", desktop, async (page) => {
    assert.ok(await page.getByText("Press K, or touch button 2, to go to the next one.").isVisible());
    assert.deepEqual(await scenesIn(page.locator(".playground + .cards")), SCENES);
  }));

for (const path of ["", "community/libraries/poly3d.html"]) {
  test(`/${path} fits a phone 360 px wide with larger text`, () =>
    visit(path, { viewport: { width: 360, height: 780 } }, async (page) => {
      await page.evaluate(() => {
        const sizes = [...document.querySelectorAll("main *")].map((el) => [el, parseFloat(getComputedStyle(el).fontSize)]);
        for (const [el, size] of sizes) el.style.fontSize = `${size * 1.2}px`;
      });
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
      for (const text of await page.locator(".cards.three :is(b, span)").all()) {
        const { x, width } = await text.boundingBox();
        assert.ok(x >= 0 && x + width <= 360);
      }
    }));
}

test("a community game runs on the engine it names, until Stop", () =>
  visit("community/games/rooftops.html", desktop, async (page) => {
    await page.locator(".start").click();
    await page.locator(".screen.started").waitFor();
    assert.ok(page.frames().some((f) => /\/engine\/\d+\.\d+\.\d+\/player\.html$/.test(f.url())));
    await page.locator('[data-do="stop"]').click();
    assert.equal(await page.locator(".screen iframe").count(), 0);
    assert.ok(await page.locator(".start").isVisible());
  }));

test("a game's cover shows the controls of the device, and all of it on a phone", async () => {
  const controls = (page) => page.locator(".controls:visible").evaluateAll((lists) => lists.map((l) => l.className));
  await visit("community/games/obsi.html", desktop, async (page) => {
    assert.deepEqual(await controls(page), ["controls for-keyboard"]);
    await page.evaluate(() => dispatchEvent(new Event("gamepadconnected")));
    assert.deepEqual(await controls(page), ["controls for-gamepad"]);
  });
  await visit("community/games/obsi.html", { ...phone, hasTouch: true, isMobile: engine !== "firefox" }, async (page) => {
    await page.locator("h1").tap();
    assert.deepEqual(await controls(page), ["controls for-touch"]);
    const cover = await page.locator(".cover").boundingBox();
    const list = await page.locator(".controls:visible").boundingBox();
    assert.ok((await page.locator("h1").boundingBox()).y >= cover.y);
    assert.ok(list.y + list.height <= cover.y + cover.height);
    await page.locator(".start").tap();
    await page.locator(".screen.started").waitFor();
    assert.equal(await page.locator(".cover").isVisible(), false);
  });
});

test("an error in the code shows under the game", () =>
  visit("play/snake.html", desktop, async (page) => {
    await run(page, "function _update() nothing.here = 1 end", "click");
    await logs(page, "nothing");
  }));

test("a game connects to the leaderboard server and nowhere else", () =>
  visit("play/snake.html", desktop, async (page) => {
    await run(page, PROBE, "click");
    await logs(page, "running");
    const allowed = "wss://leaderboard.nekomata-engine.workers.dev/";
    const refused = ["wss://example.com/", "wss://other.nekomata-engine.workers.dev/", "ws://localhost:8787/"];
    const connect = (url) => `net.connect("${url}")`;
    await run(page, `
function _config() return { name = "Online", network = true } end
function _init()
  State = { links = { ${[...refused, allowed].map(connect).join(", ")} }, closed = 0 }
end
function _update()
  for _, link in ipairs(State.links) do
    for event in link:events() do
      if event.type == "open" then print("one opened") end
      if event.type == "close" then
        State.closed = State.closed + 1
        if State.closed == ${refused.length + 1} then print("all closed") end
      end
    end
  end
end
function _draw() gfx.clear(1) end`, "click");
    await logs(page, "all closed");
    assert.deepEqual(await player(page).evaluate(() => globalThis.blocked), refused);
  }, async (page) => {
    // The browser reports what the page's policy blocks, before it uses the network.
    await page.addInitScript(() => {
      globalThis.blocked = [];
      document.addEventListener("securitypolicyviolation", (e) => globalThis.blocked.push(new URL(e.blockedURI).href));
    });
  }));

// --- A phone: a running game fills the window, and "back" pauses it ---

const PHONES = Object.entries({ upright: { width: 360, height: 660 }, sideways: { width: 740, height: 320 } }).map(([name, viewport]) => ({
  name,
  viewport,
  turned: { width: viewport.height, height: viewport.width },
  options: { viewport, hasTouch: true, isMobile: engine !== "firefox" },
}));
const [upright, sideways] = PHONES;

/** Playwright's Chromium says that a phone's pointer is a finger. The others
    may not, so the page is told. */
const coarse = (page) =>
  page.addInitScript(() => {
    const real = globalThis.matchMedia.bind(globalThis);
    if (real("(pointer: coarse)").matches) return;
    globalThis.matchMedia = (query) => (query === "(pointer: coarse)" ? { matches: true } : real(query));
  });
const visitOnPhone = (path, phone, check) => visit(path, phone.options, check, coarse);

/** Asserts that the game and nothing else is in the window: the game's own
    frame, or a button for it. */
async function assertFills(page, size) {
  await page.waitForFunction(({ width, height }) => innerWidth === width && innerHeight === height, size);
  const { x, y, width, height } = await page.locator(".screen.fills").boundingBox();
  assert.deepEqual({ x, y, width, height }, { x: 0, y: 0, ...size });
  assert.equal(await page.locator(".screen.started").evaluateAll((all) => all.some((el) => getComputedStyle(el, "::after").display !== "none")), false, "the loading text is gone");
  const strangers = await page.evaluate(() => {
    const points = [0.01, 0.25, 0.5, 0.75, 0.99].flatMap((x) => [0.01, 0.25, 0.5, 0.75, 0.99].map((y) => [x * innerWidth, y * innerHeight]));
    return points.map((p) => document.elementFromPoint(...p)).filter((el) => !el.closest(".screen.fills")).map((el) => el.outerHTML.slice(0, 80));
  });
  assert.deepEqual(strangers, []);
}

/** Holds a guessed button for a moment, with the element that's really under
    the finger. */
async function hold(page, selector) {
  const { x, y, width, height } = await page.locator(`.pad ${selector}`).boundingBox();
  const size = page.viewportSize();
  assert.ok(x >= 0 && y >= 0 && x + width <= size.width && y + height <= size.height, `${selector} is in the window`);
  const at = [x + width / 2, y + height / 2];
  await point(page, "pointerdown", ...at);
  await page.waitForTimeout(150);
  await point(page, "pointerup", ...at);
}

/** Holds a finger on the game's picture, at a place in the window. */
async function touchGame(page, x, y) {
  const over = await page.evaluate((at) => document.elementFromPoint(...at).tagName, [x, y]);
  assert.equal(over, "IFRAME");
  const box = await page.locator(".screen.fills iframe").boundingBox();
  const send = (type) =>
    player(page).locator("canvas").evaluate((el, { type, x, y }) => {
      const at = { identifier: 1, target: el, clientX: x, clientY: y, pageX: x, pageY: y, screenX: x, screenY: y };
      const down = type === "touchstart" ? [at] : [];
      const event = new Event(type, { bubbles: true, cancelable: true });
      el.dispatchEvent(Object.assign(event, { touches: down, targetTouches: down, changedTouches: [at] }));
    }, { type, x: x - box.x, y: y - box.y });
  await send("touchstart");
  await page.waitForTimeout(200);
  await send("touchend");
  await page.waitForTimeout(100);
}

const PROBE_OWN = `function _config() return { touch_buttons = { input.BTN1, input.LEFT } } end\n${PROBE}`;
/** The middle of a button that the engine draws in a window, by the
    proportions in src/touch_overlay.rs: from a side of the window, in parts of
    its short side. */
function engineButton(name, { width, height }) {
  const short = Math.min(width, height);
  return {
    BTN1: [width - short * 0.255, height - short * 0.115],
    DOWN: [short * 0.23, height - short * 0.11],
    PAUSE: [width / 2, short * 0.09],
  }[name];
}

for (const phone of PHONES) {
  test(`a running game fills a phone ${phone.name}, turns with it, and gets the guessed buttons`, () =>
    visitOnPhone("play/snake.html", phone, async (page) => {
      await run(page, PROBE, "tap");
      await logs(page, "running");
      await assertFills(page, phone.viewport);
      await hold(page, ".key-btn1");
      await logs(page, "button up");
      const frame = await page.locator(".screen iframe").elementHandle();
      await page.setViewportSize(phone.turned);
      await assertFills(page, phone.turned);
      await hold(page, ".key-left");
      await logs(page, "left");
      assert.ok(await frame.evaluate((el) => el.isConnected));
      assert.equal((await page.locator(".log").textContent()).split("running").length, 2, "it started once");
    }));

  test(`a game's touch buttons fit on a phone ${phone.name} that the game fills, however many it has`, () =>
    visitOnPhone("play/snake.html", phone, async (page) => {
      await page.locator(".start").tap();
      await page.locator(".screen.fills.started").waitFor();
      assert.deepEqual(await crowdPad(page), []);
    }));

  test(`the engine's own buttons reach the game on a phone ${phone.name}`, () =>
    visitOnPhone("play/jumper.html", phone, async (page) => {
      await run(page, PROBE_OWN, "tap");
      await logs(page, "running");
      assert.equal(await page.locator(".pad").count(), 0);
      await touchGame(page, phone.viewport.width / 2, phone.viewport.height / 2); // shows the buttons
      await touchGame(page, ...engineButton("BTN1", phone.viewport));
      await logs(page, "button up");
      await page.setViewportSize(phone.turned);
      await assertFills(page, phone.turned);
      await page.waitForTimeout(300);
      await touchGame(page, ...engineButton("BTN1", phone.turned));
      await page.waitForFunction(() => document.querySelector(".log").textContent.split("button up").length === 3);
    }));

  for (const [path, screen] of [["", ".hero .screen"], ["community/games/obsi.html", ".screen"], ["community/games/rooftops.html", ".screen"], ["community/palettes/moss-garden.html", ".screen"]]) {
    test(`the game of /${path} fills a phone ${phone.name}, and going back shows the page`, async () => {
      await visitOnPhone(path, phone, async (page) => {
        await page.locator(`${screen} .start`).tap();
        await page.locator(`${screen}.started`).waitFor();
        await assertFills(page, phone.viewport);
        await page.goBack();
        assert.equal(await page.locator(".fills").count(), 0);
        assert.equal(await page.locator(`${screen} .start`).textContent(), "Continue");
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
      });
    });
  }
}

// Upright, the buttons are under the picture.
test("the many buttons of Tsuki Defender cover at most a tenth of its picture on a phone sideways", () =>
  visitOnPhone("community/games/tsuki-defender.html", sideways, async (page) => {
    await page.locator(".start").tap();
    await page.locator(".screen.fills.started").waitFor();
    const covered = await page.evaluate(() => {
      const size = innerHeight; // the picture is a square, as tall as the window
      const left = (innerWidth - size) / 2;
      const over = (b) => Math.max(0, Math.min(b.right, left + size) - Math.max(b.left, left)) * b.height;
      const buttons = [...document.querySelectorAll(".pad button")].map((b) => b.getBoundingClientRect());
      return buttons.reduce((sum, b) => sum + over(b), 0) / size ** 2;
    });
    assert.ok(covered > 0 && covered <= 0.1, `they cover ${Math.round(covered * 100)}%`);
  }));

// Counts its updates and plays a note over and over.
const COUNTER = `
local n = 0
function _update()
  n = n + 1
  if n % 10 == 0 then print("update " .. n) end
  if n % 30 == 1 then synth.sfx({ parts = { { model = "va" } } }) end
end
function _draw() gfx.clear(1) end`;
const updates = async (page) => Number((await page.locator(".log").textContent()).trim().split("\n").at(-1).split(" ")[1]);
const sound = (page) => player(page).evaluate(() => __nekoAudioCtxs.filter((a) => a.state !== "closed").map((a) => a.state));

test("going back pauses the game and its sound where the page was, and Continue goes on", () =>
  visitOnPhone("play/snake.html", upright, async (page) => {
    await editor(page).fill(COUNTER);
    await button(page, "run").scrollIntoViewIfNeeded();
    const at = await page.evaluate(() => scrollY);
    assert.ok(at > 0);
    await button(page, "run").tap();
    await logs(page, "update 30");
    assert.ok((await sound(page)).includes("running"));
    await page.goBack();
    assert.equal(await page.locator(".fills").count(), 0);
    assert.equal(await page.evaluate(() => scrollY), at);
    assert.ok(await page.locator(".edit").isVisible());
    assert.ok(await page.locator(".log").isVisible());
    await page.waitForTimeout(200);
    const paused = await updates(page);
    assert.deepEqual([...new Set(await sound(page))], ["suspended"]);
    // The engine starts its sound when the player returns to the tab.
    await player(page).evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await page.waitForTimeout(500);
    assert.equal(await updates(page), paused);
    assert.deepEqual([...new Set(await sound(page))], ["suspended"]);

    await page.locator(".start", { hasText: "Continue" }).tap();
    await assertFills(page, upright.viewport);
    await logs(page, `update ${paused + 10}\nupdate ${paused + 20}`);
    assert.ok((await sound(page)).includes("running"));

    // Paused again: Run starts from the beginning.
    await page.goBack();
    await page.locator('[data-do="run"]').tap();
    await page.locator(".screen.started").waitFor();
    await page.waitForFunction(() => document.querySelector(".log").textContent.startsWith("update 10\n"));
  }));

// Playwright can't turn the wheel in a mobile WebKit, so Safari's engine gets
// the same window with isMobile off.
test("the page behind a game that fills the window stays still", () =>
  visit("play/snake.html", { ...upright.options, isMobile: engine === "chromium" }, async (page) => {
    const scrolls = async () => {
      const before = await page.evaluate(() => scrollY);
      await page.mouse.wheel(0, 400);
      await page.waitForTimeout(300);
      return (await page.evaluate(() => scrollY)) !== before;
    };
    await page.mouse.move(180, 330);
    assert.ok(await scrolls(), "the wheel scrolls the page before the game starts");
    await button(page, "run").tap();
    await page.locator(".screen.fills.started").waitFor();
    assert.equal(await scrolls(), false);
  }, coarse));

/** How many times the engine draws in 400 ms. */
const draws = (page) =>
  player(page).evaluate(async () => {
    const gl = document.querySelector("canvas").getContext("webgl2") ?? document.querySelector("canvas").getContext("webgl");
    const { drawElements } = Object.getPrototypeOf(gl);
    let count = 0;
    gl.drawElements = function (...args) {
      count++;
      return drawElements.apply(this, args);
    };
    await new Promise((done) => setTimeout(done, 400));
    delete gl.drawElements;
    return count;
  });

test("a community game on an older engine pauses and goes on too", () =>
  visitOnPhone("community/games/rooftops.html", upright, async (page) => {
    await page.locator(".start").tap();
    await page.locator(".screen.started").waitFor();
    assert.match(player(page).url(), /\/engine\/\d+\.\d+\.\d+\//);
    assert.ok((await draws(page)) > 0);
    await page.goBack();
    assert.equal(await draws(page), 0);
    assert.deepEqual([...new Set(await sound(page))], ["suspended"]);
    await page.locator(".start").tap();
    assert.ok((await draws(page)) > 0);
    assert.ok((await sound(page)).includes("running"));
  }));

test("a button held while going back isn't stuck", () =>
  visitOnPhone("play/snake.html", upright, async (page) => {
    await run(page, `function _update() print(input.held(input.BTN1) and "held" or "free") end\nfunction _draw() end`, "tap");
    await point(page, "pointerdown", ...(await middle(page, ".pad .key-btn1")));
    await logs(page, "held");
    await page.goBack();
    await page.locator(".start").tap();
    await page.waitForFunction(() => document.querySelector(".log").textContent.trim().endsWith("free"));
  }));

test("after a turn, going back shows the Continue button", () =>
  visitOnPhone("play/snake.html", upright, async (page) => {
    await page.locator(".start").tap();
    await page.locator(".screen.started").waitFor();
    await page.setViewportSize(sideways.viewport);
    await assertFills(page, sideways.viewport);
    await page.goBack();
    await page.waitForTimeout(200);
    const { y, height } = await page.locator(".start").boundingBox();
    assert.ok(y >= 0 && y + height <= sideways.viewport.height);
  }));

test("Stop ends a paused game, and another back leaves the page", () =>
  visitOnPhone("play/", upright, async (page) => {
    await page.locator('a[href$="snake.html"]').first().tap();
    await page.waitForURL("**/play/snake.html");
    await page.locator(".start").tap();
    await page.locator(".screen.started").waitFor();
    await page.goBack();
    assert.match(page.url(), /snake\.html$/);
    await page.locator('[data-do="stop"]').tap();
    assert.equal(await page.locator("iframe").count(), 0);
    assert.equal(await page.locator(".start").textContent(), "Play");
    // There's no game to go forward to any more.
    await page.evaluate(() => history.forward());
    await page.waitForTimeout(300);
    assert.equal(await page.locator(".fills").count(), 0);
    await page.goBack();
    await page.waitForURL("**/play/");
  }));

test("starting another game ends a paused one", () =>
  visitOnPhone("", upright, async (page) => {
    await page.locator(".hero .start").tap();
    await page.locator(".hero .screen.started").waitFor();
    await page.goBack();
    await page.locator(".playground .start").tap();
    await page.locator(".playground .screen.started").waitFor();
    await assertFills(page, upright.viewport);
    assert.equal(await page.locator(".hero iframe").count(), 0);
    assert.equal(await page.locator(".hero .start").textContent(), "Play Rooftops");
  }));

test("the loading screen on a phone says how to leave, and leaving there ends the game", async () => {
  const says = (page) => page.locator(".screen").evaluate((el) => getComputedStyle(el, "::after").content);
  let finish;
  const slow = (page) => page.route("**/nekomata.wasm", (route) => new Promise((done) => (finish = () => done(route.continue()))));
  await visit("play/snake.html", upright.options, async (page) => {
    await page.locator(".start").tap();
    await page.locator("iframe").waitFor({ state: "attached" });
    assert.match(await says(page), /go back/);
    await assertFills(page, upright.viewport);
    await page.goBack();
    assert.equal(await page.locator("iframe").count(), 0);
    assert.equal(await page.locator(".start").textContent(), "Play");
    await finish?.();
  }, async (page) => {
    await coarse(page);
    await slow(page);
  });
});

/** Waits until the game is in the browser's full screen, or no longer is. */
const isFull = (page, yes) => page.waitForFunction((yes) => Boolean(document.fullscreenElement?.matches(".screen")) === yes, yes);

// --- Starting, leaving and downloads that take long ---

/** Holds what the page asks for at `path`. `next()` gives the first held
    request that no one took yet. */
async function holdRequests(page, path) {
  const held = [];
  await page.route(path, (route) => void held.push(route));
  return {
    async next() {
      while (!held.length) await page.waitForTimeout(20);
      return held.shift();
    },
  };
}

for (const [name, options] of [["phone", upright.options], ["computer", desktop]]) {
  test(`a game started while another still loads stays, on a ${name}`, async () => {
    let bundles;
    await visit("", options, async (page) => {
      const bundle = await bundles.next();
      const press = (selector) => page.locator(selector).evaluate((el) => el.click()); // also behind a game
      await press('.playground [data-do="run"]');
      await press(".hero .start");
      await page.locator(".hero .screen.started").waitFor();
      await bundle.continue();
      await page.waitForTimeout(500);
      assert.equal(await page.locator(".hero .screen.started iframe").count(), 1);
      assert.equal(await page.locator(".playground iframe").count(), 0);
      if (name === "computer") return;
      await assertFills(page, upright.viewport);
      await page.goBack();
      assert.equal(await page.locator(".hero .start").textContent(), "Continue");
      assert.equal(await page.locator(".fills").count(), 0);
    }, async (page) => {
      await coarse(page);
      bundles = await holdRequests(page, "**/games/bounce.neko");
    });
  });
}

test("Run shows the loading screen while the game downloads, and going back there stays on the page", async () => {
  let bundles;
  await visit("play/snake.html", upright.options, async (page) => {
    await button(page, "run").tap();
    await assertFills(page, upright.viewport);
    await page.goBack();
    assert.match(page.url(), /snake\.html$/);
    assert.equal(await page.locator(".fills").count(), 0);
    await (await bundles.next()).continue();
    await page.waitForTimeout(500);
    assert.equal(await page.locator("iframe").count(), 0, "the game doesn't start any more");
    assert.equal(await page.locator(".start").textContent(), "Play");
  }, async (page) => {
    await coarse(page);
    bundles = await holdRequests(page, "**/games/snake.neko");
  });
});

test("a download that fails after its start was given up doesn't end the running game", async () => {
  let bundles;
  await visit("community/games/rooftops.html", desktop, async (page) => {
    await page.locator(".start").click();
    const first = await bundles.next();
    await button(page, "stop").click();
    await page.locator(".start").click();
    await (await bundles.next()).continue();
    await page.locator(".screen.started").waitFor();
    await first.fulfill({ status: 500 });
    await page.waitForTimeout(300);
    assert.equal(await page.locator(".screen.started iframe").count(), 1);
    assert.equal(await page.locator(".log").isVisible(), false);
  }, async (page) => (bundles = await holdRequests(page, "**/games/*rooftops.neko")));
});

test("a download that fails shows the page again, with the reason", () =>
  visit("community/games/rooftops.html", upright.options, async (page) => {
    await page.locator(".start").tap();
    await logs(page, "didn't load (500)");
    await page.waitForFunction(() => !document.querySelector(".fills") && !history.state?.game);
    assert.equal(await page.locator(".start").isVisible(), true);
  }, async (page) => {
    await coarse(page);
    await page.route("**/games/*rooftops.neko", (route) => route.fulfill({ status: 500 }));
  }));

test("after going forward to the game and a turn, going back shows the Continue button", () =>
  visitOnPhone("play/snake.html", upright, async (page) => {
    await page.locator(".start").tap();
    await page.locator(".screen.started").waitFor();
    await page.goBack();
    // The browser keeps this place for the page.
    await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
    await page.waitForTimeout(300);
    await page.goForward();
    await page.locator(".screen.fills.started").waitFor();
    await page.setViewportSize(sideways.viewport);
    await assertFills(page, sideways.viewport);
    await page.goBack();
    await page.waitForTimeout(300);
    const { y, height } = await page.locator(".start").boundingBox();
    assert.ok(y >= 0 && y + height <= sideways.viewport.height, `the button is at ${y}`);
  }));

test("a page reloaded during a game is where it was, and remembers its place again", () =>
  visitOnPhone("play/snake.html", upright, async (page) => {
    await button(page, "run").scrollIntoViewIfNeeded();
    const at = await page.evaluate(() => scrollY);
    assert.ok(at > 0);
    await button(page, "run").tap();
    await page.locator(".screen.started").waitFor();
    await page.reload();
    await page.waitForFunction(() => !history.state?.game);
    await page.waitForTimeout(200);
    assert.equal(await page.locator(".fills").count(), 0);
    assert.equal(await page.evaluate(() => scrollY), at);
    assert.equal(await page.evaluate(() => history.scrollRestoration), "auto");
  }));

// Playwright's WebKit has no full screen.
test("a full screen the browser wants a gesture for waits a moment for a touch on the game", { skip: engine === "webkit" }, () =>
  visit("play/snake.html", tablet, async (page) => {
    await run(page, PROBE, "tap");
    await logs(page, "running");
    const ask = () => player(page).evaluate(() => void document.querySelector("canvas").requestFullscreen());
    const stays = async (what) => {
      await page.waitForTimeout(400);
      assert.equal(await page.evaluate(() => document.fullscreenElement), null, what);
    };
    const pad = page.locator(".pad .key-btn1");
    await ask();
    await page.locator("h1").tap();
    await stays("a touch beside the game");
    await page.waitForTimeout(1000);
    await pad.tap();
    await stays("a touch much later");
    await ask();
    await ask();
    await pad.tap();
    await stays("asked twice");
    await ask();
    await pad.tap();
    await isFull(page, true);
  }, (page) => page.addInitScript(() => Object.defineProperty(navigator, "userActivation", { value: { isActive: false } }))));

// Playwright's WebKit has no full screen.
test("Full screen starts or continues the game, and the first back leaves only full screen", { skip: engine === "webkit" }, async () => {
  for (const path of ["play/snake.html", "community/games/rooftops.html"]) {
    await visitOnPhone(path, upright, async (page) => {
      await button(page, "full").tap();
      await page.locator(".screen.started").waitFor();
      await isFull(page, true);
      const frame = await page.locator(".screen iframe").elementHandle();
      // Android's "back" leaves full screen by itself.
      await page.evaluate(() => document.exitFullscreen());
      await isFull(page, false);
      await page.locator(".screen.fills").waitFor();
      await page.goBack();
      await page.locator(".screen:not(.fills)").waitFor();
      await button(page, "full").tap();
      await isFull(page, true);
      assert.ok(await frame.evaluate((el) => el.isConnected), "it went on");
      // A browser where "back" also goes back in the history.
      await page.evaluate(() => history.back());
      await isFull(page, false);
      await page.waitForFunction(() => history.state?.game);
      assert.equal(await page.locator(".screen.fills.started").count(), 1);
      await page.goBack();
      assert.equal(await page.locator(".start").textContent(), "Continue");
    });
  }
});

// --- The pause menu ---

/** Whether the counting game updates. The pause menu stops it. */
async function goesOn(page) {
  await page.waitForTimeout(200);
  const before = await updates(page);
  await page.waitForTimeout(600);
  return (await updates(page)) > before;
}

/** Chooses Fullscreen in the pause menu of a running game, with its guessed
    buttons. */
async function menuFullScreen(page) {
  for (const button of [".pause", ".key-down", ".key-btn1", ".key-down", ".key-down", ".key-btn1"]) {
    await hold(page, button);
    await page.waitForTimeout(100);
  }
}
async function closeMenu(page) {
  for (let i = 0; i < 2; i++) { // the settings, then the menu
    await hold(page, ".pause");
    await page.waitForTimeout(100);
  }
}
for (const phone of PHONES) {
  test(`the pause button opens and closes the pause menu on a phone ${phone.name}`, () =>
    visitOnPhone("play/snake.html", phone, async (page) => {
      await run(page, COUNTER, "tap");
      await logs(page, "update 30");
      await hold(page, ".pause");
      assert.equal(await goesOn(page), false);
      await hold(page, ".pause");
      assert.equal(await goesOn(page), true);
    }));

  test(`the menu's Fullscreen keeps the guessed buttons on a phone ${phone.name}, and turns off again`, { skip: engine === "webkit" }, () =>
    visitOnPhone("play/snake.html", phone, async (page) => {
      await run(page, COUNTER.replace("n = n + 1", 'n = n + 1 if input.pressed(input.BTN1) then print("button down") print("update " .. n) end'), "tap");
      await logs(page, "update 30");
      await menuFullScreen(page);
      await isFull(page, true);
      assert.deepEqual(await crowdPad(page), []);
      await closeMenu(page);
      assert.equal(await goesOn(page), true);
      await hold(page, ".key-btn1");
      await logs(page, "button down");
      await menuFullScreen(page);
      await isFull(page, false);
      await assertFills(page, phone.viewport);
      await closeMenu(page);
      assert.equal(await goesOn(page), true);

      // The first "back" leaves full screen, the second returns to the page.
      await menuFullScreen(page);
      await isFull(page, true);
      await page.evaluate(() => history.back());
      await isFull(page, false);
      await page.waitForFunction(() => history.state?.game);
      assert.equal(await page.locator(".screen.fills.started").count(), 1);
      await page.goBack();
      assert.equal(await page.locator(".start").textContent(), "Continue");
    }));
}

test("the menu's Fullscreen works in a community game on an older engine", { skip: engine === "webkit" }, () =>
  visitOnPhone("community/games/geoarena.html", upright, async (page) => {
    await page.locator(".start").tap();
    await page.locator(".screen.started").waitFor();
    assert.match(player(page).url(), /\/engine\/\d+\.\d+\.\d+\//);
    while (!(await draws(page))) await page.waitForTimeout(100);
    await page.waitForTimeout(300);
    await menuFullScreen(page);
    await isFull(page, true);
    await assertFills(page, upright.viewport);
    await hold(page, ".key-btn1");
    await isFull(page, false);
  }));

test("the menu's Fullscreen works on a tablet, with many buttons at the bottom", { skip: engine === "webkit" }, () =>
  visit("play/snake.html", tablet, async (page) => {
    await run(page, COUNTER, "tap");
    await logs(page, "update 30");
    await menuFullScreen(page);
    await isFull(page, true);
    await crowdPad(page);
    const { y, height } = await page.locator(".letters").boundingBox();
    assert.ok(tablet.viewport.height - y - height < 20, `the letters end at ${y + height}`);
    await hold(page, ".key-btn1");
    await isFull(page, false);
  }));

test("the menu's Fullscreen works by keyboard on a computer", { skip: engine === "webkit" }, () =>
  visit("play/snake.html", desktop, async (page) => {
    await run(page, COUNTER, "click");
    await logs(page, "update 30");
    const press = async (...keys) => {
      for (const key of keys) {
        await page.keyboard.press(key, { delay: 80 });
        await page.waitForTimeout(80);
      }
    };
    await press("Escape", "s", "j", "s", "s", "j");
    await isFull(page, true);
    assert.equal(await page.locator(".pad").isVisible(), false);
    await press("j");
    await isFull(page, false);
    await press("p", "p");
    assert.equal(await goesOn(page), true);
  }));

// Chromium's own touches: a browser takes one as a gesture, which full screen
// needs, only when the finger lifts. The engine acts when it lands.
test("the menu's Fullscreen works with the engine's own buttons, also long after the last touch", { skip: engine !== "chromium" }, () =>
  visitOnPhone("play/jumper.html", upright, async (page) => {
    await run(page, PROBE_OWN.replace("input.LEFT }", "input.LEFT, input.DOWN }"), "tap");
    await logs(page, "running");
    const cdp = await page.context().newCDPSession(page);
    const touch = async (x, y) => {
      await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
      await page.waitForTimeout(200);
      await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      await page.waitForTimeout(200);
    };
    const { width, height } = upright.viewport;
    const [pause, down, btn1] = ["PAUSE", "DOWN", "BTN1"].map((name) => engineButton(name, upright.viewport));
    await touch(width / 2, height / 2); // shows the buttons
    for (const at of [pause, down, btn1, down, down]) await touch(...at);
    await page.waitForFunction(() => !navigator.userActivation.isActive, undefined, { polling: 200 });
    await touch(...btn1);
    await isFull(page, true);
    await touch(...btn1);
    await isFull(page, false);
    assert.equal(await page.locator(".screen.fills.started").count(), 1);
  }));

test("the page has no Full screen button where the browser has no full screen", async () => {
  const off = (page) => page.addInitScript(() => {
    for (const name of ["fullscreenEnabled", "webkitFullscreenEnabled"]) Object.defineProperty(Document.prototype, name, { get: () => undefined });
  });
  for (const path of ["play/snake.html", "community/games/rooftops.html"]) {
    await visit(path, upright.options, async (page) => {
      assert.equal(await button(page, "full").isVisible(), false);
      assert.equal(await button(page, "stop").isVisible(), true);
    }, off);
    if (engine !== "webkit") await visit(path, desktop, async (page) => assert.equal(await button(page, "full").isVisible(), true));
  }
});

test("a tablet and a desktop keep the game in the page", async () => {
  for (const [options, press] of [[tablet, "tap"], [desktop, "click"]]) {
    await visit("play/snake.html", options, async (page) => {
      const before = await page.locator(".screen").boundingBox();
      const entries = await page.evaluate(() => history.length);
      await page.locator(".start")[press]();
      await page.locator(".screen.started").waitFor();
      assert.deepEqual(await page.locator(".screen").boundingBox(), before);
      assert.equal(await page.evaluate(() => history.length), entries);
    });
  }
});

// --- The editor's buttons ---

const editor = (page) => page.locator(".edit textarea");
const button = (page, action) => page.locator(`[data-do="${action}"]`);

/** Keeps what the page copies in `copied`: a test can't read the clipboard
    in every browser. */
const catchCopies = (page) =>
  page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => void (globalThis.copied = text) } });
  });
async function copied(page) {
  await page.waitForFunction(() => globalThis.copied !== undefined);
  return page.evaluate(() => globalThis.copied);
}

test("a copied link opens the edited code, and Undo edits brings back the original", async () => {
  const code = `-- é "quotes" <b>\n${PROBE}`;
  let link;
  await visit("play/snake.html", desktop, async (page) => {
    await page.locator('.tabs [role="tab"]').first().waitFor();
    await editor(page).fill(code);
    await button(page, "link").click();
    link = await copied(page);
  }, catchCopies);
  await visit(link, desktop, async (page) => {
    await logs(page, "different from the original");
    assert.equal(await editor(page).inputValue(), code);
    assert.equal(await page.locator("iframe").count(), 0, "it waits for Run");
    await button(page, "run").click();
    await logs(page, "running");
    await button(page, "reset").click();
    await page.waitForFunction(() => !location.hash);
    assert.match(await editor(page).inputValue(), /snake/i);
  });
});

test("a link with broken code opens the original", () =>
  visit("play/snake.html#code=broken", desktop, async (page) => {
    await logs(page, "couldn't read the code");
    assert.match(await editor(page).inputValue(), /snake/i);
  }));

test("Stop ends the game and shows its picture again", () =>
  visit("play/snake.html", desktop, async (page) => {
    await run(page, PROBE, "click");
    await button(page, "stop").click();
    await page.locator("iframe").waitFor({ state: "detached" });
    assert.ok(await page.locator(".screen .start").isVisible());
  }));

test("each file tab keeps its edits, and Ctrl+Enter runs them all", () =>
  visit("play/multifile.html", desktop, async (page) => {
    const tab = (name) => page.locator('.tabs [role="tab"]', { hasText: name });
    const other = page.locator('.tabs [aria-selected="false"]').first();
    await other.waitFor();
    const name = await other.textContent();
    await tab(name).click();
    await editor(page).fill(`print("from the other file")\n${await editor(page).inputValue()}`);
    await tab("main.lua").click();
    await editor(page).fill(`print("from main")\n${await editor(page).inputValue()}`);
    await tab(name).click();
    assert.match(await editor(page).inputValue(), /^print\("from the other file"\)/);
    await editor(page).press("Control+Enter");
    await logs(page, "from main");
    await logs(page, "from the other file");
  }));

test("starting a second game stops the first", () =>
  visit("", desktop, async (page) => {
    await page.locator(".hero .start").click();
    await page.locator(".hero .screen.started").waitFor();
    await page.locator(".playground .start").click();
    await page.locator(".playground .screen.started").waitFor();
    assert.equal(await page.locator(".hero iframe").count(), 0);
  }));

// --- The other controls ---

test("a sound plays, and pressing it again stops it", () =>
  visit("manual/synth.html", desktop, async (page) => {
    const sound = page.locator('.sound[data-sound*="pad_"]').first();
    await sound.click();
    await page.waitForFunction(() => globalThis.heard?.currentTime > 0);
    assert.match(await sound.getAttribute("class"), /playing/);
    await sound.click();
    assert.ok(await page.evaluate(() => globalThis.heard.paused));
    assert.doesNotMatch(await sound.getAttribute("class"), /playing/);
  }, (page) =>
    page.addInitScript(() => {
      const { play } = HTMLMediaElement.prototype;
      HTMLMediaElement.prototype.play = function () {
        globalThis.heard = this;
        return play.call(this);
      };
    })));

test("the community page finds items by word and by kind", () =>
  visit("community/", desktop, async (page) => {
    const shown = page.locator("[data-kind]:visible");
    const all = await shown.count();
    await page.locator("#item-search").fill("coyote");
    assert.equal(await shown.count(), 1);
    await page.locator('[data-filter="palettes"]').click();
    assert.equal(await shown.count(), 0);
    assert.ok(await page.locator("#item-none").isVisible());
    await page.locator("#item-search").fill("");
    const kinds = await shown.evaluateAll((items) => [...new Set(items.map((i) => i.dataset.kind))]);
    assert.deepEqual(kinds, ["palettes"]);
    await page.locator('[data-filter=""]').click();
    assert.equal(await shown.count(), all);
  }));

test("the menu's Games link shows the games, also after a search hid them", () =>
  visit("community/", desktop, async (page) => {
    const games = page.locator("#games");
    await page.locator("#item-search").fill("coyote");
    await page.locator('[data-filter="palettes"]').click();
    assert.equal(await games.isVisible(), false);
    await page.locator(".top nav a", { hasText: "Games" }).click();
    assert.ok(await games.isVisible());
    assert.equal(new URL(page.url()).hash, "#games");
  }));

for (const [name, size] of Object.entries({ desktop, phone })) {
  test(`the menu stays at the top while the page scrolls, clear of the heading a link goes to, on a ${name}`, () =>
    visit("manual/input.html", size, async (page) => {
      const link = page.locator(".toc a").last();
      const heading = page.locator(`[id="${(await link.getAttribute("href")).slice(1)}"]`);
      await link.click();
      await page.waitForFunction(() => scrollY > 200);
      const menu = await page.locator(".top nav").boundingBox();
      assert.ok(menu.y >= 0 && menu.y + menu.height < 100, `the menu is at ${menu.y}`);
      assert.ok((await heading.boundingBox()).y >= menu.y + menu.height);
    }));
}

for (const width of [360, 390, 412]) {
  test(`the menu's links stay apart on a phone ${width} px wide with larger text`, () =>
    visit("manual/input.html", { viewport: { width, height: 780 } }, async (page) => {
      // What Android's font size setting does to a page.
      const enlarge = (by) => page.locator(".top nav").evaluate((nav, by) => {
        nav.style.fontSize = "";
        nav.style.fontSize = `${parseFloat(getComputedStyle(nav).fontSize) * by}px`;
      }, by);
      const links = () => page.locator(".top nav a").evaluateAll((all) => all.map((a) => {
        const range = document.createRange();
        range.selectNodeContents(a);
        const { left, right, top } = range.getBoundingClientRect();
        return { left, right, top };
      }));
      for (const [by, rows] of [[1, 1], [1.2, 1], [1.6, 2]]) {
        await enlarge(by);
        const all = await links();
        assert.equal(new Set(all.map((l) => l.top)).size, rows, `rows at ${by}`);
        for (const [i, l] of all.entries()) {
          assert.ok(l.right <= width);
          if (i && l.top === all[i - 1].top) assert.ok(l.left - all[i - 1].right >= 5, `link ${i} at ${by}`);
        }
      }
      const link = page.locator(".toc a").last();
      const heading = page.locator(`[id="${(await link.getAttribute("href")).slice(1)}"]`);
      await link.click();
      await page.waitForFunction(() => scrollY > 200);
      const menu = await page.locator(".top").boundingBox();
      assert.ok((await heading.boundingBox()).y >= menu.y + menu.height);
    }));
}

test("the menu scrolls away on a phone held sideways", () =>
  visit("manual/input.html", { viewport: { width: 844, height: 390 } }, async (page) => {
    await page.evaluate(() => scrollTo(0, 900));
    await page.waitForFunction(() => scrollY > 200);
    assert.ok((await page.locator(".top").boundingBox()).y < -100);
  }));

test("the cheatsheet's search narrows it", () =>
  visit("manual/cheatsheet.html", desktop, async (page) => {
    const shown = page.locator(".sheet dl > div:visible");
    const all = await shown.count();
    await page.locator("#sheet-search").fill("gfx.clear");
    const found = await shown.allTextContents();
    assert.ok(found.length > 0 && found.length < all);
    assert.ok(found.every((text) => text.includes("gfx.clear")));
    await page.locator("#sheet-search").fill("no such thing");
    assert.ok(await page.locator("#sheet-none").isVisible());
  }));

test("Copy takes the code beside it, and a color its constant", () =>
  visit("manual/graphics.html", desktop, async (page) => {
    const code = page.locator(".code").first();
    await code.locator(".copy").click();
    assert.equal(await copied(page), await code.locator("pre").textContent());
    await page.locator(".swatch").first().click();
    await page.waitForFunction(() => globalThis.copied === "gfx.COLOR_BLACK");
  }, catchCopies));

test("the install command follows its tab, and Windows gets its own", async () => {
  const unix = "#install-unix";
  const windows = "#install-windows";
  await visit("", { ...desktop, userAgent: "Mozilla/5.0 (X11; Linux x86_64)" }, async (page) => {
    assert.ok(await page.locator(unix).isVisible());
    await page.locator('[data-tab="install-windows"]').click();
    assert.ok(await page.locator(windows).isVisible());
    assert.equal(await page.locator(unix).isVisible(), false);
  });
  await visit("", { ...desktop, userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" }, async (page) => {
    assert.ok(await page.locator(windows).isVisible());
  });
});

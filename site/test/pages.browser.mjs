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
      const target = page.locator(`.pad ${button}`);
      const { x, y, width, height } = await target.boundingBox();
      const at = { pointerId: 9, pointerType: "touch", bubbles: true, clientX: x + width / 2, clientY: y + height / 2 };
      await target.dispatchEvent("pointerdown", at);
      await logs(page, line);
      await target.dispatchEvent("pointerup", at);
    }
    await logs(page, "button up");
  }));

test("a game's touch buttons fit under it on a narrow phone, however many it has", () =>
  visit("play/snake.html", { viewport: { width: 360, height: 660 }, hasTouch: true, isMobile: engine !== "firefox" }, async (page) => {
    // More buttons than Snake's own, as a game with every action and 8 keys gets.
    const misplaced = await page.evaluate(() => {
      const letters = document.querySelector(".letters");
      const found = [];
      while (letters.children.length < 17) {
        const strip = document.querySelector(".pad").getBoundingClientRect();
        const boxes = [...document.querySelectorAll(".pad button")].map((b) => b.getBoundingClientRect());
        const inside = (b) => b.top >= strip.top && b.bottom <= strip.bottom && b.left >= 0 && b.right <= innerWidth && b.width >= 50 && b.height >= 50;
        const apart = (a, b) => a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
        if (!boxes.every((b, i) => inside(b) && boxes.slice(i + 1).every((o) => apart(b, o)))) found.push(letters.children.length);
        letters.append(Object.assign(document.createElement("button"), { textContent: "Space" }));
      }
      return found;
    });
    assert.deepEqual(misplaced, []);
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
    const game = page.frames().find((f) => f.url().endsWith("player.html"));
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
    assert.ok(await page.getByText("Press K to go to the next one.").isVisible());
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
    const player = page.frames().find((f) => f.url().endsWith("player.html"));
    assert.deepEqual(await player.evaluate(() => globalThis.blocked), refused);
  }, async (page) => {
    // The browser reports what the page's policy blocks, before it uses the network.
    await page.addInitScript(() => {
      globalThis.blocked = [];
      document.addEventListener("securitypolicyviolation", (e) => globalThis.blocked.push(new URL(e.blockedURI).href));
    });
  }));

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

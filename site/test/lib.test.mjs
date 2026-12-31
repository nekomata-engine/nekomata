import assert from "node:assert/strict";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { PNG } from "pngjs";
import { changelogFrom, entryText, parseChangelog } from "../lib/changelog.mjs";
import { loadCommunity } from "../lib/community.mjs";
import { paletteColors } from "../lib/cover.mjs";
import { SITE, moveInto, submodules } from "../lib/engine.mjs";
import { html } from "../lib/html.mjs";
import { makeSlugger, parseCheatsheet, parseManual } from "../lib/manual.mjs";
import { leftOutWarning, touchButtons } from "../lib/pad.mjs";
import { wavPeaks } from "../lib/wav.mjs";
import { readBundle, writeBundle } from "../src/bundle.mjs";
import { highlight } from "../src/highlight.mjs";
import { byTabOrder } from "../src/tab-order.mjs";

const GROUPS = [{ title: "Start", chapters: [{ slug: "begin", title: "Begin", blurb: "", take: ["Install"] }] }];
const manual = (text, groups = GROUPS) => parseManual(text, groups, []);

test("a bundle reads back as it was written", () => {
  const files = new Map([["main.lua", new TextEncoder().encode("-- é")], ["data/a.json", new Uint8Array()]]);
  assert.deepEqual(readBundle(writeBundle(files)), files);
});

test("of two downloads of one release at the same time, the first stays", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "download-"));
  t.after(() => rmSync(dir, { recursive: true }));
  for (const name of ["first", "second"]) {
    mkdirSync(join(dir, name));
    writeFileSync(join(dir, name, "engine"), name);
    moveInto(join(dir, name), join(dir, "4.3.0/host"));
    assert.ok(!existsSync(join(dir, name)));
  }
  assert.equal(readFileSync(join(dir, "4.3.0/host/engine"), "utf8"), "first");
  assert.throws(() => moveInto(join(dir, "missing"), join(dir, "4.4.0/host")), /ENOENT/);
});

test("bytes that aren't a bundle are refused", () => {
  assert.throws(() => readBundle(new Uint8Array(20)), /not a \.neko/);
});

test("html escapes values but not nested html", () => {
  assert.equal(String(html`<p>${"<b>"}${html`<i>${'"'}</i>`}${false}${["a", "&"]}</p>`), "<p>&lt;b&gt;<i>&quot;</i>a&amp;</p>");
});

test("highlighting keeps the code's text and escapes it", () => {
  const code = 'local s = "<b>" -- a > b\nif x < 2 then gfx.clear(1) end';
  const plain = highlight(code, "lua").replace(/<\/?span[^>]*>/g, "");
  assert.equal(plain, code.replaceAll("<", "&lt;").replaceAll(">", "&gt;"));
  assert.match(highlight(code, "lua"), /<span class="t-e">gfx<\/span>/);
});

test("heading anchors match GitHub's", () => {
  const slug = makeSlugger();
  assert.equal(slug("Coming from Pico-8?"), "coming-from-pico-8");
  assert.equal(slug("Custom palettes (palette.png)"), "custom-palettes-palettepng");
  assert.equal(slug("Reset"), "reset");
  assert.equal(slug("Reset"), "reset-1");
});

test("a manual link finds its section in another chapter", () => {
  const { chapters } = manual("## Install\n\nSee [New](#new-thing).\n\n## New thing\n\nHi.\n");
  assert.match(String(chapters[0].body), /href="new-thing\.html#new-thing"/);
});

test("a section no chapter takes gets a chapter of its own", () => {
  const { groups } = manual("## Install\n\nA\n\n## New thing\n\nB\n\n### Part\n\nC\n");
  assert.deepEqual(groups.at(-1).chapters.map((c) => c.title), ["New thing"]);
  assert.match(String(groups.at(-1).chapters[0].body), /id="part"/);
});

test("a manual link to a missing section stops the build", () => {
  assert.throws(() => manual("## Install\n\n[x](#nowhere)\n"), /#nowhere/);
});

test("the cheatsheet splits into titled groups", () => {
  const groups = parseCheatsheet("-- Graphics\n\ngfx.clear(color) -- wipe\ngfx.px(x, y)\n\n-- Empty\n\n-- Sound\nmusic.stop()");
  assert.deepEqual(groups.map((g) => [g.title, g.entries.length]), [["Graphics", 2], ["Sound", 1]]);
  assert.deepEqual(groups[0].entries[0], { text: "gfx.clear(color)", note: "wipe" });
});

test("a file that isn't 16-bit PCM has no waveform", () => {
  assert.equal(wavPeaks(Buffer.from("RIFF0000WAVE"), 4), null);
});

test("every community item in the repo is valid", () => {
  const repos = new Map([...submodules()].map(([path, url]) => [path.slice("site/community/".length, -"/source".length), url]));
  assert.ok(loadCommunity(join(SITE, "community"), repos).length > 0);
});

/** The problems loadCommunity finds after `change` edits the coin sound. */
function problemsAfter(change) {
  const root = mkdtempSync(join(tmpdir(), "community-"));
  const dir = join(root, "sounds/coin");
  cpSync(join(SITE, "community/sounds/coin"), dir, { recursive: true });
  try {
    change(dir);
    loadCommunity(root);
    return "";
  } catch (e) {
    return e.message;
  } finally {
    rmSync(root, { recursive: true });
  }
}
const meta = { title: "Coin", author: "A", license: "MIT", description: "d" };
const setMeta = (more) => (dir) => writeFileSync(join(dir, "item.json"), JSON.stringify({ ...meta, ...more }));

test("an item's mistakes are named", () => {
  assert.equal(problemsAfter(setMeta({})), "");
  assert.match(problemsAfter(setMeta({ license: "mine" })), /sounds\/coin: "license" must be one of/);
  assert.match(problemsAfter(setMeta({ license: "toString" })), /"license" must be one of/);
  assert.match(problemsAfter(setMeta({ url: "javascript:alert(1)" })), /"url" must start with https/);
  assert.match(problemsAfter(setMeta({ title: undefined })), /needs "title"/);
  const scene = { id: "race", title: "Race", text: "t", alt: "a" };
  assert.equal(problemsAfter(setMeta({ demo: { text: "Press K.", scenes: [scene] } })), "");
  for (const demo of [{ scenes: [scene] }, { text: "t" }, { text: "t", scenes: [{ ...scene, alt: "" }] }, { text: "t", scenes: [{ ...scene, id: "../race" }] }, { text: "t", scenes: [null] }]) {
    assert.match(problemsAfter(setMeta({ demo })), /"demo" needs a "text" and "scenes"/);
  }
  assert.match(problemsAfter((dir) => writeFileSync(join(dir, "run.exe"), "")), /run\.exe: only/);
  assert.match(problemsAfter((dir) => writeFileSync(join(dir, "two.wav"), "")), /needs one instrument/);
  assert.match(problemsAfter((dir) => rmSync(join(dir, "item.json"))), /item\.json is missing/);
});

/** Loads a game after `change` edits it: the item, or the problems found. */
function gameAfter({ more, repo = "https://example.com/hop.git", change = () => {} } = {}) {
  const root = mkdtempSync(join(tmpdir(), "community-"));
  const dir = join(root, "games/hop");
  mkdirSync(join(dir, "source/src"), { recursive: true });
  writeFileSync(join(dir, "source/main.lua"), "");
  setMeta({ license: "All rights reserved", engine: "4.0.0", ...more })(dir);
  try {
    change(dir);
    return loadCommunity(root, new Map(repo && [["games/hop", repo]]))[0];
  } catch (e) {
    return e.message;
  } finally {
    rmSync(root, { recursive: true });
  }
}

test("a game takes any license and stays on the engine it names", () => {
  const game = gameAfter();
  assert.equal(game.license, "All rights reserved");
  assert.equal(game.engine, "4.0.0");
  assert.equal(game.missing, undefined);
});

test("a game whose repository isn't there is marked, not refused", () => {
  assert.equal(gameAfter({ change: (dir) => rmSync(join(dir, "source"), { recursive: true }) }).missing, true);
});

test("a game's mistakes are named", () => {
  assert.match(gameAfter({ repo: null }), /git submodule add/);
  assert.match(gameAfter({ repo: "git@github.com:a/hop.git" }), /must start with https/);
  assert.match(gameAfter({ more: { engine: undefined } }), /"engine" is the release/);
  assert.match(gameAfter({ more: { engine: "3.0.0" } }), /"4\.0\.0" or later/);
  assert.match(gameAfter({ more: { engine: "../../4.0.0" } }), /"engine" is the release/);
  assert.match(gameAfter({ more: { folder: "src" } }), /has no main\.lua in src/);
  assert.match(gameAfter({ more: { folder: "../../.." } }), /must be inside/);
  assert.match(gameAfter({ change: (dir) => writeFileSync(join(dir, "main.lua"), "") }), /belong in its own repository/);
  assert.match(gameAfter({ change: (dir) => symlinkSync("/etc/hosts", join(dir, "source/src/hosts.txt")) }), /src.hosts\.txt: a game can't have symbolic links/);
});

test("a game's cover needs controls it can show, and colors that can be read", () => {
  const controls = { keyboard: [["WASD", "Move"]] };
  const png = PNG.sync.write(new PNG({ width: 1, height: 1 }));
  const withPicture = (bytes) => (dir) => writeFileSync(join(dir, "cover.png"), bytes);
  assert.deepEqual(gameAfter({ more: { controls }, change: withPicture(png) }).controls, controls);
  assert.match(gameAfter({ change: withPicture(png) }), /cover\.png needs "controls"/);
  assert.match(gameAfter({ more: { controls }, change: withPicture("") }), /cover\.png: not a readable PNG/);
  for (const wrong of [null, [], {}, { touch: [["Tap", "Jump"]] }, { keyboard: [] }, { keyboard: [["WASD"]] }, { ...controls, wheel: controls.keyboard }]) {
    assert.match(gameAfter({ more: { controls: wrong } }), /"controls" needs "keyboard"/);
  }
  assert.match(gameAfter({ more: { controls, cover_colors: { background: "red", accent: "#ffffff" } } }), /"cover_colors" needs/);
  assert.match(gameAfter({ more: { controls, cover_colors: { background: "#ffffff", accent: "#ffff00" } } }), /hard to read/);
});

test("a cover without its own colors takes them from the palette", () => {
  assert.deepEqual(paletteColors(["#888888", "#101010", "#ff2020", "#300000", "#ffffff"]), { background: "#101010", accent: "#ff2020" });
  assert.equal(paletteColors(["#101010", "#202020"]), undefined);
});

// --- A game's touch buttons ---

const NINE_KEYS = [..."QERTYUIOP"].map((k) => `input.key_held(input.KEY_${k})`).join(" ");
/** The answer for a game that gets no buttons and no warning. */
const NONE = { pad: undefined, leftOut: [] };

/** What the site decides for a game with these files. */
const decide = (files, item) =>
  touchButtons(writeBundle(new Map(Object.entries(files).map(([name, text]) => [name, new TextEncoder().encode(text)]))), item);
/** The labels and key codes of the buttons a game with this main.lua gets. */
const buttons = (lua) => {
  const { pad } = decide({ "main.lua": lua });
  return pad && [...pad.arrows, ...pad.keys].map(({ label, code }) => [label, code]);
};

test("a game gets touch buttons for the inputs its code names", () => {
  assert.deepEqual(buttons("input.held(input.LEFT) input.held(input.BTN1) input.key_held(input.KEY_4)"), [["\u25c0", 65], ["J", 74], ["4", 52]]);
  assert.deepEqual(decide({ "main.lua": "", "src/ship.lua": "input.held(input.BTN2)" }).pad.keys.map((k) => k.label), ["K"]);
});

test("a game that reads no input gets no touch buttons", () => {
  assert.deepEqual(decide({ "main.lua": "gfx.clear(0) -- input.BTN1" }), NONE);
});

test("a project's tests neither add nor remove a touch button", () => {
  const main = "input.held(input.BTN1)";
  for (const file of ["tests.lua", "tests/ship.lua", "tests/more/ship.lua"]) {
    for (const lua of ["input.held(input.LEFT)", "return { touch_buttons = { input.BTN2 } }"]) {
      assert.deepEqual(decide({ "main.lua": main, [file]: lua }), decide({ "main.lua": main }), `${file}: ${lua}`);
    }
  }
  assert.deepEqual(decide({ "main.lua": main, "src/tests.lua": "input.held(input.BTN2)" }).pad.keys.map((k) => k.label), ["J", "K"], "only the project's own");
});

test("guessed buttons come with a pause button, unless the game turned the pause menu off", () => {
  const read = "input.held(input.BTN1)";
  assert.equal(decide({ "main.lua": read }).pad.pause.code, 27);
  assert.equal(decide({ "main.lua": `function _config() return { pause_menu = false } end ${read}` }).pad.pause, undefined);
  assert.equal(decide({ "main.lua": `-- pause_menu = false\n${read}`, "tests.lua": "pause_menu = false" }).pad.pause.code, 27);
});

test("a game that has the engine draw its buttons gets none from the site", () => {
  for (const setting of ["touch_buttons = { input.BTN1 }", "touch_stick = true"]) {
    assert.deepEqual(decide({ "main.lua": `function _config() return { ${setting} } end ${NINE_KEYS}` }), NONE, setting);
  }
  assert.deepEqual(buttons("if _config().touch_buttons ~= nil or config.touch_buttons == true then input.pressed(input.BTN1) end"), [["J", 74]]);
});

test("a game whose item.json lists touch controls gets no buttons, and no warning", () => {
  const game = { "main.lua": `input.held(input.BTN1) ${NINE_KEYS}` };
  const controls = { keyboard: [["J", "Fire"]] };
  assert.deepEqual(decide(game, { controls: { ...controls, touch: [["Tap", "Fire"]] } }), NONE);
  for (const item of [{}, { controls }]) assert.deepEqual(decide(game, item), decide(game));
  assert.equal(decide(game).pad.keys.length, 1);
});

test("the shoulder buttons and Select get touch buttons that press the engine's default keys", () => {
  assert.deepEqual(buttons("input.L1 input.R1 input.L2 input.R2 input.SELECT"), [["U", 85], ["O", 79], ["7", 55], ["9", 57], ["Tab", 9]]);
  assert.deepEqual(buttons("input.L1 input.KEY_U input.LEFT input.KEY_A"), [["\u25c0", 65], ["U", 85]], "one button for each key");
});

test("a raw key the site has no button for is in the build's warning, unless an action's button presses it", () => {
  const { pad, leftOut } = decide({ "main.lua": "input.KEY_X input.KEY_LSHIFT input.KEY_F1 input.KEY_TAB input.KEY_SEMICOLON" });
  assert.deepEqual(pad.keys.map((k) => k.label), ["X"]);
  assert.deepEqual(leftOut, ["LSHIFT", "F1", "TAB", "SEMICOLON"]);
  assert.deepEqual(decide({ "main.lua": "input.BTN4 input.SELECT input.KEY_TAB input.KEY_SEMICOLON" }).leftOut, []);
  assert.deepEqual(decide({ "main.lua": "input.KEY_F1" }), { pad: undefined, leftOut: ["F1"] });
});

test("a game that names more than 8 raw keys gets none of them, and the build says which", () => {
  const eight = NINE_KEYS.replace("input.KEY_Q", "0");
  assert.equal(buttons(eight).length, 8);
  assert.deepEqual(decide({ "main.lua": eight }).leftOut, []);

  const { pad, leftOut } = decide({ "main.lua": `input.held(input.L1) ${NINE_KEYS} input.key_held(input.KEY_SPACE)` });
  assert.deepEqual(pad.keys.map((k) => k.label), ["U"]);
  assert.deepEqual(leftOut, ["Q", "E", "R", "T", "Y", "I", "O", "P", "SPACE"], "U has L1's button");
  assert.deepEqual(decide({ "main.lua": NINE_KEYS }).pad, undefined);
  const others = decide({ "main.lua": `input.BTN4 input.SELECT ${NINE_KEYS} input.KEY_SEMICOLON input.KEY_TAB input["KEY_" .. k] "input.KEY_"` });
  assert.deepEqual(others.leftOut, [..."QERTYUIOP"], "BTN4 and SELECT press ; and Tab");

  const warning = leftOutWarning("Geoarena", ["E", "SPACE"]);
  assert.match(warning, /Geoarena/);
  assert.match(warning, /KEY_E, KEY_SPACE/);
  assert.match(warning, /set touch_buttons/);
});

const CHANGELOG = `# Changelog

## [2.0.0] - 2026-12-11

### Added

- **gfx:** draw \`circ\`
- **Breaking:** drop the old names

### Fixed

- plain

### Chores

- **deps:** bump
- **build:** **Breaking:** ask for a newer compiler

## [1.0.0] - 2026-06-04

### Added

- old
`;

test("the changelog keeps the newest version, its breaking changes first and its chores out", () => {
  assert.deepEqual(parseChangelog(CHANGELOG), {
    version: "2.0.0",
    date: "2026-12-11",
    groups: [
      { id: "breaking-changes", title: "Breaking changes", entries: [{ scope: undefined, text: "drop the old names" }, { scope: "build", text: "ask for a newer compiler" }] },
      { id: "added", title: "Added", entries: [{ scope: "gfx", text: "draw `circ`" }] },
      { id: "fixed", title: "Fixed", entries: [{ scope: undefined, text: "plain" }] },
    ],
  });
});

test("the changelog shows highlights, breaking changes, then areas in the file's order", () => {
  const markdown = `# Changelog

## [5.0.0] - 2027-01-01

### Highlights

- **\`nekomata check\`:** runs a game

### Breaking changes

- drop the old names

### Tools window

- a new tab
- **Fixed:** the old tab

### Lua API

- a new call
`;
  assert.deepEqual(parseChangelog(markdown).groups, [
    { id: "highlights", title: "Highlights", entries: [{ scope: "`nekomata check`", text: "runs a game" }] },
    { id: "breaking-changes", title: "Breaking changes", entries: [{ scope: undefined, text: "drop the old names" }] },
    { id: "tools-window", title: "Tools window", entries: [{ scope: undefined, text: "a new tab" }, { scope: "Fixed", text: "the old tab" }] },
    { id: "lua-api", title: "Lua API", entries: [{ scope: undefined, text: "a new call" }] },
  ]);
});

test("a changelog without a dated version stops the build", () => {
  assert.throws(() => parseChangelog("# Changelog\n\n## Unreleased\n"), /dated version: Unreleased/);
});

test("a changelog entry marks up its code and nothing else", () => {
  assert.equal(String(html`${entryText("`a<b>` in Option<T>, sfx/*.wav")}`), "<code>a&lt;b&gt;</code> in Option&lt;T&gt;, sfx/*.wav");
});

test("the changelog page shows the published release, with main's wording when main has it", () => {
  const section = (version, text) => `\n## [${version}] - 2027-01-01\n\n### Added\n\n- ${text}\n`;
  const main = `# Changelog\n${section("2.0.0", "next")}${section("1.0.0", "edited")}`;
  const tag = `# Changelog\n${section("1.0.0", "as tagged")}`;
  const shown = (files, version) => {
    const { version: found, groups } = parseChangelog(changelogFrom(files, version));
    return [found, groups[0].entries[0].text];
  };
  assert.deepEqual(shown([main, tag], "1.0.0"), ["1.0.0", "edited"]);
  assert.deepEqual(shown([tag, main], "2.0.0"), ["2.0.0", "next"]);
  assert.deepEqual(shown([main, tag], "3.0.0-dev"), ["2.0.0", "next"]);
});

test("the editor lists the code before the instruments and songs", () => {
  const names = ["instruments/kick.lua", "scenes/race.lua", "sends.lua", "songs/race.lua", "poly3d.lua", "sprites/edits.lua", "main.lua", "models/cat.lua"];
  assert.deepEqual(names.sort(byTabOrder), [
    "main.lua",
    "poly3d.lua",
    "models/cat.lua",
    "scenes/race.lua",
    "instruments/kick.lua",
    "sends.lua",
    "songs/race.lua",
    "sprites/edits.lua",
  ]);
});

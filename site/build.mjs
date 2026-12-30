// Builds the website into dist/. See README.md.

import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, extname, join } from "node:path";
import { changelogFrom, parseChangelog } from "./lib/changelog.mjs";
import { GROUPS, LEFT_OUT } from "./lib/chapters.mjs";
import { loadCommunity } from "./lib/community.mjs";
import { coverOf } from "./lib/cover.mjs";
import { pngColors, pngSize } from "./lib/png.mjs";
import { CACHE, ROOT, SITE, loadEngine, loadPinnedEngine, submodules } from "./lib/engine.mjs";
import { EXAMPLE_GROUPS, SKIP } from "./lib/examples.mjs";
import { parseManual } from "./lib/manual.mjs";
import { padFor } from "./lib/pad.mjs";
import * as pages from "./lib/pages.mjs";
import { wavPeaks } from "./lib/wav.mjs";
import { zip } from "./lib/zip.mjs";

const OUT = join(SITE, "dist");
const HOME_SOUNDS = ["fx_coin", "fx_laser", "fx_powerup", "fx_explosion", "keys_epiano", "bass_acid", "pluck_mallet", "voice_robot"];
const HOME_EXAMPLES = ["snake", "notetris", "jumper", "band", "scrolling", "mouse_physics", "effect", "demoscene"];

const repos = new Map([...submodules()].map(([path, url]) => [path.match(/^site\/community\/(.+)\/source$/)?.[1], url]));
const allItems = loadCommunity(join(SITE, "community"), repos);
const community = allItems.filter((i) => !i.missing);
for (const i of allItems) if (i.missing) console.warn(`left out, its repository isn't here: ${i.id}`);
const engine = loadEngine();
const { version } = engine;
console.log(`nekomata ${version}`);
rmSync(OUT, { recursive: true, force: true });

function write(path, data) {
  const file = join(OUT, path);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, data);
}
const copy = (from, to) => cpSync(from, join(OUT, to), { recursive: true });

/** The page that hosts a game, and the web runtime it loads. */
function copyRuntime(engine, to) {
  copy(join(SITE, "src/player.html"), `${to}/player.html`);
  for (const f of ["nekomata.js", "nekomata.wasm", "THIRD_PARTY_LICENSES.md"]) copy(join(engine.web, f), `${to}/${f}`);
}

// A picture is taken with `npm run shots`; until then a game shows the
// placeholder, and the build says which ones are missing.
const missingShots = [];
function shotOf(name) {
  if (existsSync(join(SITE, "shots", `${name}.png`))) return `shots/${name}.png`;
  missingShots.push(name);
  return "images/no-shot.png";
}

/** All the Lua of a game, a file or a folder. */
function luaText(path) {
  const files = extname(path) === ".lua" ? [path] : readdirSync(path, { recursive: true }).filter((f) => f.endsWith(".lua")).map((f) => join(path, f));
  return files.map((f) => readFileSync(f, "utf8")).join("\n");
}

/** Bundles a game and describes it for the pages. */
function makeGame({ id, path, title, blurb = "", page, extra, on = engine, player = "engine/player.html" }) {
  const bundle = `games/${id}.neko`;
  on.bundle(path, join(OUT, bundle), extra);
  const file = extname(path) === ".lua" ? path : join(path, "main.lua");
  return { id, title, blurb, bundle, player, page, shot: shotOf(id), pad: padFor(luaText(path)), source: { name: "main.lua", text: readFileSync(file, "utf8") } };
}

// --- Examples ---

const exampleDir = join(engine.source, "examples");
const available = new Map(readdirSync(exampleDir).map((f) => [basename(f, extname(f)), f]));
const makeExample = (id, [title, blurb]) => ({
  ...makeGame({ id, path: join(exampleDir, available.get(id)), title, blurb, page: `play/${id}.html` }),
  path: available.get(id),
});
const exampleGroups = EXAMPLE_GROUPS.map((g) => ({
  title: g.title,
  games: Object.entries(g.examples).filter(([id]) => available.has(id)).map(([id, text]) => makeExample(id, text)),
}));
const listed = new Set(EXAMPLE_GROUPS.flatMap((g) => Object.keys(g.examples)));
const unlisted = [...available.keys()].filter((id) => !listed.has(id) && !SKIP.includes(id));
if (unlisted.length) {
  console.warn(`examples without a title in lib/examples.mjs: ${unlisted.join(", ")}`);
  exampleGroups.push({ title: "More", games: unlisted.map((id) => makeExample(id, [id.replaceAll("_", " "), ""])) });
}
const examples = new Map(exampleGroups.flatMap((g) => g.games.map((e) => [e.id, e])));

// --- Sounds ---

function writeSound(name, wav) {
  const src = `sounds/${name}.wav`;
  write(src, wav);
  return { src, peaks: wavPeaks(wav, 40) };
}
const sounds = [...engine.bounce(join(exampleDir, "presets"))].map(([name, wav]) => ({
  name,
  title: name.split("_").slice(1).join(" "),
  ...writeSound(name, wav),
}));

// --- Community ---

// The front page's game is a community game too. There it runs on the latest
// release, like the rest of the site.
const rooftops = community.find((i) => i.id === "games/rooftops");
if (!rooftops) throw new Error("the front page needs Rooftops: git submodule update --init site/community/games/rooftops/source");
const ROOFTOPS = rooftops.project;
const pinned = new Map(); // version to its engine
function pinnedEngine(version) {
  if (!pinned.has(version)) {
    const engine = loadPinnedEngine(version);
    copyRuntime(engine, `engine/${version}`);
    pinned.set(version, engine);
  }
  return pinned.get(version);
}

function describe(item) {
  const file = (name) => join(item.dir, name);
  item.page = `community/${item.id}.html`;
  const shared = { id: `community-${item.kind.id}-${item.slug}`, title: item.title };
  if (item.kind.id === "games") {
    item.game = makeGame({ ...shared, path: item.project, on: pinnedEngine(item.engine), player: `engine/${item.engine}/player.html` });
    item.shot = item.game.shot;
    item.cover = coverOf(item);
    if (item.cover) {
      const picture = `community/${item.id}.png`;
      if (existsSync(file("cover.png"))) copy(file("cover.png"), picture);
      item.cover.picture = existsSync(file("cover.png")) ? picture : item.shot;
    }
    return;
  }
  item.zip = `community/${item.id}.zip`;
  write(item.zip, zip(item.files.map((f) => [`${item.slug}/${f}`, readFileSync(file(f))])));

  switch (item.kind.id) {
    case "snippets":
    case "libraries":
      item.game = makeGame({ ...shared, path: item.dir });
      for (const scene of item.demo?.scenes ?? []) scene.shot = shotOf(`${shared.id}-${scene.id}`);
      break;
    case "palettes":
      item.colors = pngColors(file("palette.png"));
      item.game = makeGame({ ...shared, path: ROOFTOPS, extra: { "palette.png": file("palette.png") } });
      break;
    case "tunes": {
      const songFile = item.files.find((f) => f.startsWith("songs/"));
      item.song = basename(songFile, ".lua");
      const extra = Object.fromEntries(item.files.map((f) => [f === songFile ? "songs/tune.lua" : f, file(f)]));
      item.game = makeGame({ ...shared, path: join(SITE, "games/tune"), extra });
      break;
    }
    case "spritesheets": {
      const { width, height } = pngSize(file("sprites.png"));
      const size = item.sprite_size ?? 16;
      const src = `community/${item.id}.png`;
      copy(file("sprites.png"), src);
      item.sheet = { src, width, cols: Math.floor(width / size), rows: Math.floor(height / size) };
      break;
    }
    case "sounds": {
      const name = item.files.find((f) => /\.(lua|wav)$/.test(f));
      const id = `community-${item.slug}`;
      if (name.endsWith(".wav")) {
        item.sound = writeSound(id, readFileSync(file(name)));
      } else {
        item.instrument = { name, text: readFileSync(file(name), "utf8").trim() };
        const scratch = join(CACHE, "bounce");
        rmSync(scratch, { recursive: true, force: true });
        mkdirSync(join(scratch, "instruments"), { recursive: true });
        writeFileSync(join(scratch, "main.lua"), "");
        cpSync(file(name), join(scratch, "instruments", name));
        const wav = engine.bounce(scratch).get(basename(name, ".lua"));
        if (!wav) throw new Error(`${item.id}: ${name} makes no sound`);
        item.sound = writeSound(id, wav);
      }
    }
  }
  if (item.game) item.shot = item.game.shot;
}
community.forEach(describe);

// --- Pages ---

const manual = parseManual(readFileSync(join(engine.source, "NEKOMATA_MANUAL.md"), "utf8"), GROUPS, LEFT_OUT);
for (const c of manual.chapters) c.games = (c.games ?? []).map((id) => examples.get(id)).filter(Boolean);

const hero = makeGame({ id: "rooftops", path: ROOFTOPS, title: "Rooftops" });
const demo = makeGame({ id: "bounce", path: join(SITE, "games/bounce"), title: "Bouncing cats" });
write("index.html", pages.homePage({
  hero, demo, version, items: community,
  sounds: HOME_SOUNDS.map((n) => sounds.find((s) => s.name === n)).filter(Boolean),
  examples: HOME_EXAMPLES.map((id) => examples.get(id)).filter(Boolean),
}));
write("404.html", pages.notFoundPage({ version, base: process.env.SITE_BASE ?? "/" }));
// The checkout's changelog first: a release's notes can be edited after its
// tag. A release is published before main has its section, so then the tag's.
const changelogs = [ROOT, engine.source].map((dir) => readFileSync(join(dir, "CHANGELOG.md"), "utf8"));
const changelog = parseChangelog(changelogFrom(changelogs, version));
write("changelog.html", pages.changelogPage({ changelog, version }));
write("manual/index.html", pages.manualIndex({ groups: manual.groups, version }));
write("manual/cheatsheet.html", pages.cheatsheetPage({ ...manual, version }));
manual.chapters.forEach((chapter, i) => {
  write(`manual/${chapter.slug}.html`, pages.chapterPage({ chapter, groups: manual.groups, next: manual.chapters[i + 1], sounds, version }));
});
write("play/index.html", pages.examplesIndex({ groups: exampleGroups, version }));
for (const game of examples.values()) write(`play/${game.id}.html`, pages.examplePage({ game, version }));
write("community/index.html", pages.communityIndex({ items: community, version }));
for (const item of community) write(item.page, pages.itemPage({ item, version }));

// --- Files served as they are ---

for (const f of ["site.css", "site.js", "playground.mjs", "bundle.mjs", "highlight.mjs"]) copy(join(SITE, "src", f), f);
copyRuntime(engine, "engine");
copy(join(engine.source, "docs/images"), "images");
copy(join(engine.source, "assets/icon.png"), "images/icon.png");
copy(join(SITE, "src/art"), "images");
copy(join(engine.source, "assets/monogram-extended.ttf"), "fonts/monogram.ttf");
copy(join(SITE, "shots"), "shots");
const font = (family, file, to) => copy(join(SITE, "node_modules/@fontsource", family, "files", file), `fonts/${to}.woff2`);
font("atkinson-hyperlegible", "atkinson-hyperlegible-latin-400-normal.woff2", "text");
font("atkinson-hyperlegible", "atkinson-hyperlegible-latin-700-normal.woff2", "text-bold");
font("jetbrains-mono", "jetbrains-mono-latin-400-normal.woff2", "code");

if (missingShots.length) console.warn(`no picture yet (npm run shots): ${missingShots.join(", ")}`);
console.log(`${examples.size} examples, ${manual.chapters.length} chapters, ${community.length} community items`);

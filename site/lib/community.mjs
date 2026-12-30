// Community items: community/<kind>/<slug>/ holds an item.json and the
// item's files. This reads and checks them; a mistake stops the build with
// every problem listed, so a pull request that adds one is checked by CI.
// A community game is an item.json beside its repository, a submodule.

import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { extname, join, relative, sep } from "node:path";
import { checkCover } from "./cover.mjs";
import { pngSize } from "./png.mjs";

export const LICENSES = {
  "CC0-1.0": "https://creativecommons.org/publicdomain/zero/1.0/",
  "CC-BY-4.0": "https://creativecommons.org/licenses/by/4.0/",
  "CC-BY-SA-4.0": "https://creativecommons.org/licenses/by-sa/4.0/",
  MIT: "https://opensource.org/license/mit",
  "Apache-2.0": "https://www.apache.org/licenses/LICENSE-2.0",
  "MIT OR Apache-2.0": "https://opensource.org/license/mit",
  Zlib: "https://opensource.org/license/zlib",
  Unlicense: "https://unlicense.org/",
};

const MAX_BYTES = 2 * 1024 * 1024;
const MAX_COVER_BYTES = 1024 * 1024;
const MAX_GAME_BYTES = 20 * 1024 * 1024;
// The first release a game can stay on.
const FIRST_ENGINE = 4;
const EXTENSIONS = [".lua", ".png", ".wav", ".ogg", ".mp3", ".json", ".txt", ".csv", ".fs", ".md"];

const files = (ext, folder = "") => (item) => item.files.filter((f) => f.startsWith(folder) && extname(f) === ext);

/** The kinds, in the order the page lists them. `check` returns a problem or nothing. */
export const KINDS = [
  {
    id: "games",
    title: "Games",
    one: "Game",
    blurb: "Full games made with Nekomata. You can play them here and read their source.",
    read: readGame,
  },
  {
    id: "snippets",
    title: "Snippets",
    one: "Snippet",
    blurb: "Short examples you can copy into your game.",
    check: (item) => !item.files.includes("main.lua") && "needs a main.lua that runs",
  },
  {
    id: "libraries",
    title: "Libraries",
    one: "Library",
    blurb: "Lua files you can add to a project and require.",
    check: (item) => {
      if (!item.files.includes("main.lua")) return "needs a main.lua that shows the library at work";
      if (!item.library?.length) return `needs "files" in item.json, naming what to copy into a project`;
      const missing = item.library.find((f) => !item.files.includes(f));
      return missing && `"files" names ${missing}, which isn't there`;
    },
  },
  {
    id: "sounds",
    title: "Sound effects",
    one: "Sound effect",
    blurb: "Instrument files and .wav samples.",
    check: (item) => files(".lua")(item).length + files(".wav")(item).length !== 1 && "needs one instrument .lua or one .wav",
  },
  {
    id: "tunes",
    title: "Tunes",
    one: "Tune",
    blurb: "Song files with their instruments.",
    check: (item) => files(".lua", "songs/")(item).length !== 1 && "needs one song file under songs/",
  },
  {
    id: "palettes",
    title: "Palettes",
    one: "Palette",
    blurb: "Palettes to use as palette.png.",
    check: (item) => !item.files.includes("palette.png") && "needs a palette.png",
  },
  {
    id: "spritesheets",
    title: "Sprite sheets",
    one: "Sprite sheet",
    blurb: "Tiles and characters to use as sprites.png.",
    check: (item) => !item.files.includes("sprites.png") && "needs a sprites.png",
  },
];

function walk(dir, base = dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    return e.isDirectory() ? walk(path, base) : [relative(base, path).split(sep).join("/")];
  });
}

/** The first symbolic link under `dir`: it could bundle a file from outside
    the game. */
function findLink(dir) {
  const entries = readdirSync(dir, { withFileTypes: true, recursive: true }).filter((e) => e.name !== ".git");
  const link = entries.find((e) => e.isSymbolicLink());
  return link && relative(dir, join(link.parentPath, link.name));
}

/** Whether a game can name this version as its pinned engine. */
export const canPin = (version) => /^\d+\.\d+\.\d+$/.test(version) && parseInt(version) >= FIRST_ENGINE;

// What the engine bundles from a project: `Bundle::from_project` in
// src/bundle.rs.
const BUNDLED = /\.lua$|^(sprites|palette|font)\.png$|^sfx\/[^/]+\.wav$|^images\/[^/]+\.png$|^shaders\/[^/]+\.(fs|vs)$|^music\/[^/]+\.(ogg|mp3|wav|flac)$|^data\//i;

/** The size of what a bundle takes from a game's folder. Counted from the
    files, because exporting a game runs its Lua, so the files its
    `export_exclude` setting leaves out count too. */
function bundledBytes(project) {
  return walk(project)
    .filter((f) => BUNDLED.test(f))
    .reduce((n, f) => n + statSync(join(project, f)).size, 0);
}

function checkPng(path, name, problem) {
  try {
    pngSize(path);
  } catch (e) {
    problem(`${name}: not a readable PNG (${e.message})`);
  }
}

/** Checks a game. `missing` marks one whose repository wasn't fetched. */
function readGame(item, repos, problem) {
  const extra = readdirSync(item.dir).filter((f) => !["item.json", "cover.png", "source"].includes(f));
  if (extra.length) problem(`${extra.join(", ")}: the game's files belong in its own repository`);
  checkCover(item, problem);
  const picture = join(item.dir, "cover.png");
  if (existsSync(picture)) {
    if (!item.controls) problem(`cover.png needs "controls" in item.json, to show with it`);
    if (statSync(picture).size > MAX_COVER_BYTES) problem(`cover.png is over ${MAX_COVER_BYTES / 1024 / 1024} MB`);
    checkPng(picture, "cover.png", problem);
  }
  const repo = repos.get(item.id);
  if (!repo) problem(`needs the game's repository: git submodule add <address> site/community/${item.id}/source`);
  else if (!/^https:\/\//.test(repo)) problem("the submodule's address must start with https://");
  if (item.follow_releases !== undefined && typeof item.follow_releases !== "boolean") problem(`"follow_releases" is true or false`);
  else if (item.follow_releases && !/^https:\/\/github\.com\//i.test(repo)) problem(`"follow_releases" only works for a repository on github.com`);
  if (!canPin(item.engine)) {
    problem(`"engine" is the release the game runs on, "${FIRST_ENGINE}.0.0" or later`);
  }
  const folder = item.folder ?? ".";
  const source = join(item.dir, "source");
  const game = { ...item, repo, project: join(source, String(folder)) };
  if (!existsSync(source) || readdirSync(source).length === 0) return { ...game, missing: true };
  const link = findLink(source);
  if (link) problem(`${link}: a game can't have symbolic links`);
  else if (relative(source, game.project).startsWith("..")) problem(`"folder" must be inside the game's repository`);
  else if (!existsSync(join(game.project, "main.lua"))) problem(`has no main.lua in ${folder === "." ? "its repository" : folder}: "folder" says where it is`);
  else if (bundledBytes(game.project) > MAX_GAME_BYTES) {
    problem(`the game is ${(bundledBytes(game.project) / 1024 / 1024).toFixed(1)} MB, over ${MAX_GAME_BYTES / 1024 / 1024} MB`);
  }
  return game;
}

function readItem(root, repos, kind, slug, problem) {
  const dir = join(root, kind.id, slug);
  const file = join(dir, "item.json");
  if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(slug)) problem(`${slug}: folder names use a-z, 0-9 and single hyphens`);
  if (!existsSync(file)) return void problem("item.json is missing");
  let meta;
  try {
    meta = JSON.parse(readFileSync(file, "utf8"));
  } catch (e) {
    return void problem(`item.json: ${e.message}`);
  }

  const text = (key, max) => {
    if (typeof meta[key] !== "string" || !meta[key].trim()) problem(`item.json needs "${key}"`);
    else if (meta[key].length > max) problem(`"${key}" is over ${max} characters`);
  };
  text("title", 40);
  text("author", 60);
  text("description", 200);
  // A game is there to be played, not reused, so it can have any license.
  if (kind.read) text("license", 60);
  else if (!Object.hasOwn(LICENSES, meta.license)) problem(`"license" must be one of ${Object.keys(LICENSES).join(", ")}`);
  if (meta.url !== undefined && !/^https:\/\//.test(meta.url)) problem(`"url" must start with https://`);
  const tags = meta.tags ?? [];
  if (!Array.isArray(tags) || tags.length > 5 || tags.some((t) => typeof t !== "string" || t.length > 20)) {
    problem(`"tags" is a list of up to 5 short words`);
  }
  if (kind.read) return kind.read({ ...meta, tags, kind, slug, dir, id: `${kind.id}/${slug}` }, repos, problem);
  const { demo } = meta;
  const isText = (t) => typeof t === "string" && t.trim();
  if (demo !== undefined && !(isText(demo?.text) && Array.isArray(demo.scenes) && demo.scenes.every((s) => isText(s?.id) && /^[a-z0-9-]+$/.test(s.id) && [s.title, s.text, s.alt].every(isText)))) {
    problem(`"demo" needs a "text" and "scenes", each with an "id" in a-z, 0-9 and hyphens, a "title", a "text" and an "alt"`);
  }
  if (meta.files !== undefined && !(Array.isArray(meta.files) && meta.files.every((f) => typeof f === "string"))) {
    return void problem(`"files" is a list of file names`);
  }

  const names = walk(dir).filter((f) => f !== "item.json").sort();
  for (const f of names) {
    if (!EXTENSIONS.includes(extname(f))) problem(`${f}: only ${EXTENSIONS.join(" ")} files are taken`);
  }
  const bytes = names.reduce((n, f) => n + statSync(join(dir, f)).size, 0);
  if (bytes > MAX_BYTES) problem(`its files are over ${MAX_BYTES / 1024 / 1024} MB`);

  const item = { ...meta, tags, kind, slug, dir, id: `${kind.id}/${slug}`, files: names, library: meta.files };
  const wrong = kind.check(item);
  if (wrong) problem(wrong);
  for (const png of names.filter((f) => f.endsWith(".png"))) {
    checkPng(join(dir, png), png, problem);
  }
  return item;
}

/** Reads every item. `repos` maps a game's id to its repository's address. */
export function loadCommunity(root, repos = new Map()) {
  const problems = [];
  for (const e of readdirSync(root, { withFileTypes: true })) {
    if (e.isDirectory() && !KINDS.some((k) => k.id === e.name)) problems.push(`${e.name}/: not a kind of item`);
  }
  const items = KINDS.flatMap((kind) => {
    const dir = join(root, kind.id);
    if (!existsSync(dir)) return [];
    return readdirSync(dir, { withFileTypes: true })
      .filter((e) => e.isDirectory())
      .map((e) => readItem(root, repos, kind, e.name, (p) => problems.push(`${kind.id}/${e.name}: ${p}`)));
  });
  if (problems.length) throw Object.assign(new Error(`community items need fixing:\n  ${problems.join("\n  ")}`), { problems });
  return items;
}

// The engine side of the build: the latest published release's binary, web
// runtime and source tree. The site documents what people can install, so the
// manual and the examples come from the release's tag, not from the checkout.
// `ENGINE=checkout` builds it from the checkout instead, to try a release
// before it is tagged.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const SITE = dirname(dirname(fileURLToPath(import.meta.url)));
export const ROOT = dirname(SITE);
export const REPO = "https://github.com/nekomata-engine/nekomata";
// Under target/, which git and `just lint-lua` skip.
export const CACHE = join(ROOT, "target/site");

// curl rather than fetch: it honours the machine's proxy settings.
const curl = (...args) => execFileSync("curl", ["-fsSL", "--retry", "3", ...args], { encoding: "utf8" });

/** Where each submodule of the checkout at `root` comes from: its path to its
    repository's address. */
export function submodules(root = ROOT) {
  const file = join(root, ".gitmodules");
  if (!existsSync(file)) return new Map();
  const entries = git("config", "-z", "-f", file, "--list").toString().split("\0").filter(Boolean).map((entry) => {
    const [key, value] = entry.split("\n");
    const [, name, field] = key.match(/^submodule\.(.+)\.([^.]+)$/) ?? [];
    return { name, field, value };
  });
  const urls = new Map(entries.filter((e) => e.field === "url").map((e) => [e.name, e.value]));
  return new Map(entries.filter((e) => e.field === "path").map((e) => [e.value, urls.get(e.name)]));
}

/** The commit a checkout has a submodule at. */
export const submoduleCommit = (root, path) => execFileSync("git", ["-C", root, "ls-files", "-s", "--", path], { encoding: "utf8" }).split(/\s/)[1];

const NOWHERE = process.platform === "win32" ? "NUL" : "/dev/null";

/** The latest published release's version, such as "3.0.0". */
function latestVersion() {
  const url = curl("-I", "-o", NOWHERE, "-w", "%{url_effective}", `${REPO}/releases/latest`);
  const version = url.trim().match(/\/tag\/v(\d[^/]*)$/)?.[1];
  if (!version) throw new Error(`no published release found at ${url}`);
  return version;
}

/** Whether a version is a published release with a web runtime. */
export function isRelease(version) {
  try {
    curl("--no-show-error", "-o", NOWHERE, "-w", "%{http_code}", `${REPO}/releases/download/v${version}/nekomata-${version}-wasm.tar.gz.sha256`);
    return true;
  } catch (e) {
    if (e.stdout === "404") return false;
    throw e; // GitHub didn't say
  }
}

/**
 * Moves the finished folder `partial` to `dest`. Test files run at the same
 * time and may need the same one: the first to finish it wins.
 */
export function moveInto(partial, dest) {
  mkdirSync(dirname(dest), { recursive: true });
  try {
    renameSync(partial, dest);
  } catch (e) {
    // Windows says EPERM for a folder that is there.
    if (!["ENOTEMPTY", "EEXIST", "EPERM"].includes(e.code) || !existsSync(dest)) throw e;
    rmSync(partial, { recursive: true });
  }
}

/** Downloads a release archive, checks its SHA-256 and unpacks it into `dest`. */
function unpackRelease(version, archive, dest) {
  if (existsSync(dest)) return;
  mkdirSync(CACHE, { recursive: true });
  const base = `${REPO}/releases/download/v${version}`;
  const download = mkdtempSync(join(CACHE, "download-"));
  const file = join(download, archive);
  curl("-o", file, `${base}/${archive}`);
  const expected = curl(`${base}/${archive}.sha256`).trim().split(/\s+/)[0].toLowerCase();
  const actual = createHash("sha256").update(readFileSync(file)).digest("hex");
  if (actual !== expected) throw new Error(`${archive}: SHA-256 is ${actual}, expected ${expected}`);
  const partial = mkdtempSync(join(CACHE, "unpack-"));
  execFileSync("tar", ["-xf", file, "-C", partial]);
  rmSync(download, { recursive: true });
  moveInto(partial, dest);
}

const gitIn = (root) => (...args) => execFileSync("git", ["-C", root, ...args], { maxBuffer: 1 << 28 });
const git = gitIn(ROOT);

// What the site takes from the source tree. A release with the manual's
// chapters has `manual/` too.
const SOURCES = ["NEKOMATA_MANUAL.md", "CHANGELOG.md", "examples", "docs/images", "assets"];

/** Checks the release tag's `SOURCES` out into `dest`. */
function unpackSource(version, dest) {
  if (SOURCES.every((path) => existsSync(join(dest, path)))) return;
  // It may be there from before a path joined the list.
  rmSync(dest, { recursive: true, force: true });
  const tag = `v${version}`;
  try {
    git("rev-parse", "-q", "--verify", `refs/tags/${tag}`);
  } catch {
    git("fetch", "-q", "--depth=1", "origin", `refs/tags/${tag}:refs/tags/${tag}`);
  }
  unpackCommit(tag, dest);
}

/** Checks a commit's `SOURCES`, and its `manual/` if it has one, out into
    `dest`. */
export function unpackCommit(commit, dest, root = ROOT) {
  const git = gitIn(root);
  // `git archive` fails on a path the commit doesn't have.
  const manual = git("ls-tree", "--name-only", commit, "manual").toString().trim();
  // Beside `dest`: a rename can't move a folder to another filesystem.
  mkdirSync(dirname(dest), { recursive: true });
  const partial = mkdtempSync(join(dirname(dest), "source-"));
  const tar = git("archive", "--format=tar", commit, ...SOURCES, ...(manual ? [manual] : []));
  execFileSync("tar", ["-xf", "-", "-C", partial], { input: tar });
  moveInto(partial, dest);
}

const HOSTS = {
  "linux-x64": "linux-x86_64.tar.gz",
  "linux-arm64": "linux-aarch64.tar.gz",
  "darwin-x64": "macos.tar.gz",
  "darwin-arm64": "macos-aarch64.tar.gz",
  "win32-x64": "windows-x86_64.zip",
};

// The hosts that have LuaJIT, and the release archive with their `nekomata-jit`.
const LUAJIT_HOSTS = {
  "linux-x64": "linux-x86_64-luajit.tar.gz",
  "win32-x64": "windows-x86_64-luajit.zip",
};

/** Puts a release's `nekomata-jit` next to its `nekomata`, which looks for it
    there to run a LuaJIT game. */
function addLuaJit(version, binary) {
  const host = LUAJIT_HOSTS[`${process.platform}-${process.arch}`];
  if (!host) return;
  const name = process.platform === "win32" ? "nekomata-jit.exe" : "nekomata-jit";
  const beside = join(dirname(binary), name);
  if (existsSync(beside)) return;
  const dir = join(CACHE, version, "luajit");
  unpackRelease(version, `nekomata-${version}-${host}`, dir);
  // Test files run at the same time: none may see half a copy.
  const partial = `${beside}.${process.pid}`;
  cpSync(join(dir, name), partial);
  renameSync(partial, beside);
}

const checkoutBinary = () => join(ROOT, "target/release", process.platform === "win32" ? "nekomata.exe" : "nekomata");

/**
 * The engine as the checkout has it: the release builds `just site-check`
 * leaves in target/, and the last commit's `SOURCES`.
 */
function loadCheckout() {
  const version = readFileSync(join(ROOT, "Cargo.toml"), "utf8").match(/^version = "(.*)"/m)[1];
  const runtime = join(ROOT, "target/wasm32-unknown-emscripten/release");
  const dir = join(CACHE, "checkout");
  const web = join(dir, "web");
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(web, { recursive: true });
  for (const f of ["nekomata.js", "nekomata.wasm"]) cpSync(join(runtime, f), join(web, f));
  cpSync(join(ROOT, "THIRD_PARTY_LICENSES.md"), join(web, "THIRD_PARTY_LICENSES.md"));
  unpackCommit("HEAD", join(dir, "source"));
  return new Engine(version, checkoutBinary(), web, join(dir, "source"));
}

const pickedVersion = () => process.env.ENGINE_VERSION?.replace(/^v/, "") || latestVersion();

/**
 * The binary of the engine that `loadEngine` picks, and nothing else of it.
 * For `ENGINE=checkout` it writes nothing, so test files that run at the same
 * time can call it.
 */
export function loadBinary() {
  if (process.env.ENGINE === "checkout") return checkoutBinary();
  const version = pickedVersion();
  const [binary] = unpackRuntimes(version);
  addLuaJit(version, binary);
  return binary;
}

/**
 * Fetches everything the build needs from the release. `ENGINE_VERSION`
 * picks another release than the latest, `ENGINE=checkout` this checkout.
 */
export function loadEngine() {
  if (process.env.ENGINE === "checkout") return loadCheckout();
  const version = pickedVersion();
  const source = join(CACHE, version, "source");
  unpackSource(version, source);
  const [binary, web] = unpackRuntimes(version);
  addLuaJit(version, binary);
  return new Engine(version, binary, web, source);
}

/** A release's engine alone, for the community games that stay on it. */
export function loadPinnedEngine(version) {
  return new Engine(version, ...unpackRuntimes(version));
}

/** Fetches a release's binary for this machine and its web runtime. */
function unpackRuntimes(version) {
  const host = HOSTS[`${process.platform}-${process.arch}`];
  if (!host) throw new Error(`no nekomata release for ${process.platform}-${process.arch}`);
  const dirs = {
    host: join(CACHE, version, "host"),
    web: join(CACHE, version, "web"),
  };
  unpackRelease(version, `nekomata-${version}-${host}`, dirs.host);
  unpackRelease(version, `nekomata-${version}-wasm.tar.gz`, dirs.web);
  return [join(dirs.host, process.platform === "win32" ? "nekomata.exe" : "nekomata"), dirs.web];
}

class Engine {
  constructor(version, binary, web, source) {
    Object.assign(this, { version, binary, web, source });
  }

  #run(...args) {
    try {
      return execFileSync(this.binary, args, { encoding: "utf8", stdio: "pipe" });
    } catch (e) {
      throw new Error(`nekomata ${args.join(" ")} failed:\n${e.stdout}${e.stderr}`);
    }
  }

  /**
   * Bundles a game: a project folder or a single `.lua` file. `extra` maps
   * file names to paths laid over the project first.
   */
  bundle(game, dest, extra = {}) {
    const work = stage(game, extra);
    mkdirSync(dirname(dest), { recursive: true });
    this.#run("export", work, "--target", "bundle", "-o", dest);
    rmSync(dirname(work), { recursive: true });
  }

  /** Bounces a project's instruments. Returns a Map of name to WAV bytes. */
  bounce(project) {
    const work = stage(project);
    this.#run("bounce", work);
    // sfx/ also holds the samples some instruments play: leave those out.
    const names = readdirSync(join(work, "instruments")).filter((f) => f.endsWith(".lua")).map((f) => basename(f, ".lua")).sort();
    const wavs = new Map(names.map((n) => [n, join(work, "sfx", `${n}.wav`)]).filter(([, f]) => existsSync(f)).map(([n, f]) => [n, readFileSync(f)]));
    rmSync(dirname(work), { recursive: true });
    return wavs;
  }
}

/** Copies a game into a scratch project folder, so the source stays clean. */
function stage(game, extra = {}) {
  const work = join(mkdtempSync(join(tmpdir(), "nekomata-site-")), basename(game, ".lua"));
  if (statSync(game).isDirectory()) {
    cpSync(game, work, { recursive: true });
  } else {
    // A single-file example shares its folder's sprite sheet. Exporting it
    // in place would bundle every other example beside it.
    mkdirSync(work);
    cpSync(game, join(work, "main.lua"));
    const sheet = join(dirname(game), "sprites.png");
    if (existsSync(sheet)) cpSync(sheet, join(work, "sprites.png"));
  }
  for (const [name, path] of Object.entries(extra)) {
    mkdirSync(dirname(join(work, name)), { recursive: true });
    cpSync(path, join(work, name), { recursive: true });
  }
  return work;
}

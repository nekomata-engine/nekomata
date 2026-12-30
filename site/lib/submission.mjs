// Games submitted with the "Share a game" form. This reads an issue's text,
// checks the game it names, and adds it to a checkout. Everything in an issue
// was typed by a stranger, and so was the game: its files are only read,
// never run. Exporting a game runs its Lua with full access to the machine,
// so this doesn't even bundle it.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { canPin, loadCommunity } from "./community.mjs";
import { ROOT, isRelease as isPublished, submoduleCommit, submodules } from "./engine.mjs";

/** The labels of the form's fields, by what they fill in. */
export const FIELDS = {
  what: "What is it?",
  title: "Title",
  repo: "Repository",
  folder: "Folder",
  ref: "Commit or tag to publish",
  engine: "Nekomata version it runs on",
  description: "What it is, in a sentence",
  author: "Name to credit",
  url: "Your link",
  tags: "Tags",
  license: "License",
  controls: "Controls",
};
export const UPDATE = "A new version of a game on the site";
// What goes into item.json, in the order it's written.
const ITEM = ["title", "author", "url", "license", "description", "tags", "engine", "folder", "controls", "cover_colors"];

const GAMES = "site/community/games";
const sourceOf = (slug) => `${GAMES}/${slug}/source`;

// Without the machine's sign-ins, because a game has to be public, and only
// over https, also when the address redirects.
const git = (dir, ...args) =>
  execFileSync("git", ["-C", dir, "-c", "credential.helper=", "-c", "core.hooksPath=/dev/null", ...args], {
    encoding: "utf8",
    stdio: "pipe",
    env: { ...process.env, GIT_TERMINAL_PROMPT: "0", GIT_ALLOW_PROTOCOL: process.env.GIT_ALLOW_PROTOCOL ?? "https" },
  }).trim();

/** The form's fields as an issue holds them: a heading, then the answer. */
function parseForm(text) {
  const answers = new Map();
  for (const part of text.replaceAll("\r\n", "\n").split(/^### /m).slice(1)) {
    const [label, ...lines] = part.split("\n");
    const answer = lines.join("\n").trim();
    if (!answers.has(label.trim())) answers.set(label.trim(), answer === "_No response_" ? "" : answer);
  }
  return Object.fromEntries(Object.entries(FIELDS).map(([key, label]) => [key, answers.get(label) ?? ""]));
}

const slugOf = (title) => title.slice(0, 40).normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const sameRepo = (a, b) => [a, b].map((url) => url.toLowerCase().replace(/\/+$/, "").replace(/\.git$/, "")).every((url, _, [first]) => url === first);

/** The games a checkout lists: slug to repository, commit and item.json. */
function listedGames(root) {
  const games = new Map();
  for (const [path, repo] of submodules(root)) {
    const slug = path.match(/^site\/community\/games\/([^/]+)\/source$/)?.[1];
    if (!slug) continue;
    const commit = submoduleCommit(root, path);
    games.set(slug, { repo, commit, item: JSON.parse(readFileSync(join(root, GAMES, slug, "item.json"), "utf8")) });
  }
  return games;
}

/** Fetches a game into `dir` at a commit, tag or branch. Returns the full
    commit, or what's wrong. */
function fetchGame(repo, ref, dir) {
  mkdirSync(dir, { recursive: true });
  git(dir, "init", "-q");
  git(dir, "remote", "add", "origin", repo);
  try {
    // Every branch and tag, but only the files of the commit that is used.
    git(dir, "fetch", "-q", "--filter=blob:none", "origin", "+refs/heads/*:refs/remotes/origin/*", "+refs/tags/*:refs/tags/*");
  } catch {
    return { problem: `${repo} can't be read. Check the address, and that the repository is public` };
  }
  const names = [`refs/tags/${ref}`, `refs/remotes/origin/${ref}`, ...(/^[0-9a-f]{7,40}$/i.test(ref) ? [ref] : [])];
  for (const name of names) {
    let commit;
    try {
      commit = git(dir, "rev-parse", "--verify", "-q", `${name}^{commit}`);
    } catch {
      continue;
    }
    // GitHub also gives out the commits of a stranger's pull request.
    if (!git(dir, "for-each-ref", "--count=1", `--contains=${commit}`)) break;
    git(dir, "checkout", "-q", "--detach", commit);
    return { commit };
  }
  return { problem: `the repository has no branch or tag with the commit ${ref}` };
}

/** The problems the site's build would have with the game in `dir`, told in
    the form's words. */
function problemsIn(dir, slug, repo) {
  try {
    loadCommunity(dir, new Map([[`games/${slug}`, repo]]));
    return [];
  } catch (e) {
    if (!e.problems) throw e;
    return e.problems.map((p) => p.replace(`games/${slug}: `, "").replace(/^item\.json needs ("\w+")$/, "$1 is empty").replace(/"(\w+)"/g, (quoted, key) => (FIELDS[key] ? `"${FIELDS[key]}"` : quoted)));
  }
}

/**
 * Reads the text of a submission's issue. Returns every problem with it, and
 * without any, the game to add to the checkout at `root`. `commit` takes the
 * place of the form's commit or tag.
 */
export function readSubmission(text, { root = ROOT, commit, isRelease = isPublished } = {}) {
  const form = parseForm(text);
  // "WASD: Move" on each line.
  const keyboard = form.controls.split("\n").filter((line) => line.trim()).map((line) => line.split(/:(?=\s)(.*)/, 2).map((part) => part.trim()));
  for (const key of Object.keys(form)) form[key] = form[key].replace(/\s+/g, " ").trim();
  const ref = commit ?? form.ref;
  const problems = [];
  if (keyboard.some((row) => row.length < 2)) problems.push(`"${FIELDS.controls}" has a line that isn't like "WASD: Move"`);

  let repo;
  try {
    const url = new URL(form.repo);
    if (url.protocol === "https:" && !url.username && !url.password) repo = `${url.origin}${url.pathname}`.replace(/\/+$/, "");
  } catch {}
  if (!repo) problems.push(`"${FIELDS.repo}" must be an address that starts with https://`);
  const canFetch = /^\w[\w./+-]*$/.test(ref);
  if (!canFetch) problems.push(`"${FIELDS.ref}" must name one commit or tag`);

  const games = listedGames(root);
  const known = repo && [...games].find(([, game]) => sameRepo(game.repo, repo));
  const update = form.what === UPDATE;
  const slug = known?.[0] ?? slugOf(form.title);
  if (known && !update) problems.push(`this game is on the site already: choose "${UPDATE}"`);
  if (repo && update && !known) problems.push("no game on the site comes from this repository: choose \"A new game\"");
  if (!known && games.has(slug)) problems.push(`the site has another game called ${form.title}: choose another title`);
  if (!slug && form.title) problems.push(`"${FIELDS.title}" needs a letter from a to z or a number, for the game's address`);

  const answers = {
    ...form,
    engine: form.engine.replace(/^v/i, ""),
    folder: form.folder.replace(/^(\.?\/)+|\/+$/g, ""),
    tags: form.tags.split(",").map((t) => t.trim()).filter(Boolean),
  };
  const before = known?.[1];
  // The form only has the keyboard's. A pull request can add the others.
  answers.controls = keyboard.length ? { ...before?.item.controls, keyboard } : [];
  answers.cover_colors = [];
  const item = Object.fromEntries(ITEM.map((key) => [key, answers[key].length !== 0 ? answers[key] : before?.item[key]]).filter(([, value]) => value !== undefined));

  const scratch = mkdtempSync(join(tmpdir(), "nekomata-game-"));
  try {
    const dir = join(scratch, "games", slug || "game");
    mkdirSync(dir, { recursive: true });
    const fetched = repo && canFetch ? fetchGame(before?.repo ?? repo, ref, join(dir, "source")) : {};
    if (fetched.problem) {
      // Without the game's files, only the form's answers can be checked.
      problems.push(fetched.problem);
      rmSync(join(dir, "source"), { recursive: true, force: true });
    }
    writeFileSync(join(dir, "item.json"), `${JSON.stringify(item, null, 2)}\n`);
    problems.push(...problemsIn(scratch, slug || "game", repo ?? "https://"));
    if (canPin(item.engine) && !isRelease(item.engine)) problems.push(`there is no Nekomata release ${item.engine}`);
    if (before && before.commit === fetched.commit && JSON.stringify(before.item) === JSON.stringify(item)) problems.push("the site already has this version");
    if (problems.length) return { problems };
    return { problems, game: { slug, repo: before?.repo ?? repo, commit: fetched.commit, item, before } };
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

/** Adds the game to the checkout at `root`, or moves it, ready to commit. */
export function applySubmission({ slug, repo, commit, item, before }, root = ROOT) {
  const source = sourceOf(slug);
  const file = `${GAMES}/${slug}/item.json`;
  mkdirSync(join(root, GAMES, slug), { recursive: true });
  // Unchanged answers leave the file as someone may have laid it out.
  if (JSON.stringify(before?.item) !== JSON.stringify(item)) writeFileSync(join(root, file), `${JSON.stringify(item, null, 2)}\n`);
  git(root, "config", "-f", ".gitmodules", `submodule.${source}.path`, source);
  git(root, "config", "-f", ".gitmodules", `submodule.${source}.url`, repo);
  git(root, "update-index", "--add", "--cacheinfo", `160000,${commit},${source}`);
  git(root, "add", "--", ".gitmodules", file);
}

const fingerprint = (text) => createHash("sha256").update(text.replaceAll("\r\n", "\n")).digest("hex");
// The first line of a check's comment. Accepting reads it back.
const MARK = /^<!-- community-game (\{.*\}) -->$/;

/** The commit to accept for the event that added the label, or why there is none.
    `findCheck` gets the check's comment and `wait` gives a running check time.

    A check that ran after the label may have passed a commit that the maintainer
    never read, so it doesn't count, unless the maintainer sent the game: then it
    is their own code, and the label waits for the check. */
export async function commitToAccept({ issue, sender }, findCheck, wait, tries = 24) {
  const text = issue.body ?? "";
  const own = sender.login === issue.user.login;
  for (;;) {
    const checked = findCheck();
    const verdict = approvedCommit(checked?.body, text);
    if (own && verdict.unchecked && --tries > 0) await wait();
    else if (!own && checked?.updated_at > issue.updated_at) return { problem: "it was checked again after the label was added" };
    else return verdict;
  }
}

/** Where to read a game's source at its commit, and what changed in it. */
export function sourceLinks({ repo, commit, before }) {
  const base = repo.replace(/\.git$/, "");
  const [tree, compare] = { "github.com": ["tree", "compare"], "gitlab.com": ["-/tree", "-/compare"], "codeberg.org": ["src/commit", "compare"] }[new URL(base).host] ?? [];
  if (!tree) return [`${base} at ${commit}`];
  const links = [`[Source at ${commit.slice(0, 10)}](${base}/${tree}/${commit})`];
  if (before && before.commit !== commit) links.push(`[Changes since the listed version](${base}/${compare}/${before.commit}...${commit})`);
  return links;
}

/** Problems as a list for a comment. They quote what the author typed, so
    without its markup, and mentioning nobody. */
export const problemList = (problems) =>
  problems.map((p) => `- ${p.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll("@", "@\u200b").replace(/[`*_[\]]/g, "\\$&")}`).join("\n");

/** The comment that tells an issue's author and the maintainer what the check
    of `text` found. */
export function report({ problems, game }, text) {
  const mark = `<!-- community-game ${JSON.stringify({ commit: game?.commit ?? null, text: fingerprint(text) })} -->`;
  if (!game) {
    return `${mark}\nThis game can't be added yet:\n\n${problemList(problems)}\n\nEdit the issue to fix it, and it will be checked again.\n`;
  }
  return `${mark}
This game can be added. It now waits for a person to read its code and play it.

${sourceLinks(game).map((l) => `- ${l}`).join("\n")}

\`site/community/games/${game.slug}/item.json\` would be:

\`\`\`json
${JSON.stringify(game.item, null, 2)}
\`\`\`
`;
}

/** The commit a check's comment approved for an issue that still says `text`,
    or why there is none. `unchecked` says that a check of `text` can still come. */
export function approvedCommit(comment, text) {
  const mark = comment?.split(/\r?\n/)[0].match(MARK)?.[1];
  if (!mark) return { problem: "it hasn't been checked yet", unchecked: true };
  const checked = JSON.parse(mark);
  if (checked.text !== fingerprint(text)) return { problem: "it changed since it was checked", unchecked: true };
  if (!checked.commit) return { problem: "its check has problems" };
  return { commit: checked.commit };
}

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, beforeEach, test } from "node:test";
import { FIELDS, UPDATE, applySubmission, approvedCommit, commitToAccept, readSubmission, report } from "../lib/submission.mjs";

// A checkout of this repository, and an author's repository that stands in
// for https://example.com/hop, both in a temporary folder.
const scratch = mkdtempSync(join(tmpdir(), "submission-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
const site = join(scratch, "site");
const hop = join(scratch, "hop");
Object.assign(process.env, {
  GIT_ALLOW_PROTOCOL: "file",
  GIT_CONFIG_COUNT: "1",
  GIT_CONFIG_KEY_0: `url.${scratch}/.insteadOf`,
  GIT_CONFIG_VALUE_0: "https://example.com/",
});
const git = (repo, ...args) => execFileSync("git", ["-C", repo, "-c", "user.name=T", "-c", "user.email=t@example.com", ...args], { encoding: "utf8", stdio: "pipe" }).trim();

function commit(repo, files) {
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(repo, name)), { recursive: true });
    writeFileSync(join(repo, name), text);
  }
  git(repo, "add", "-A");
  git(repo, "commit", "-q", "--allow-empty", "-m", "x");
  return git(repo, "rev-parse", "HEAD");
}
beforeEach(() => {
  for (const repo of [site, hop]) {
    rmSync(repo, { recursive: true, force: true });
    mkdirSync(repo);
    git(repo, "init", "-q", "-b", "main");
  }
  commit(site, { "README.md": "" });
  commit(hop, { "main.lua": "-- hop" });
  git(hop, "tag", "v1");
});

const FORM = {
  "What is it?": "A new game",
  Title: "Hop!",
  Repository: "https://example.com/hop",
  "Commit or tag to publish": "v1",
  "Nekomata version it runs on": "4.0.0",
  "What it is, in a sentence": "A frog hops.",
  "Name to credit": "Ada",
  License: "All rights reserved",
};
/** An issue's text as GitHub writes it from the form. */
const issue = (more = {}) => Object.entries({ ...FORM, ...more }).map(([label, value]) => `### ${label}\n\n${value || "_No response_"}`).join("\n\n");
const read = (more, options) => readSubmission(issue(more), { root: site, isRelease: (v) => v === "4.0.0", ...options });
/** What the checkout has for a game: its item.json and its commit. */
const listed = (slug) => ({
  item: JSON.parse(readFileSync(join(site, `site/community/games/${slug}/item.json`), "utf8")),
  commit: git(site, "ls-files", "-s", `site/community/games/${slug}/source`).split(/\s/)[1],
  repo: git(site, "config", "-f", ".gitmodules", `submodule.site/community/games/${slug}/source.url`),
});

test("a new game is added as a submodule at its tag's commit, with its item.json", () => {
  const { problems, game } = read();
  assert.deepEqual(problems, []);
  applySubmission(game, site);
  assert.deepEqual(listed("hop"), {
    item: { title: "Hop!", author: "Ada", license: "All rights reserved", description: "A frog hops.", engine: "4.0.0" },
    commit: git(hop, "rev-parse", "v1"),
    repo: "https://example.com/hop",
  });
});

const problems = (more, options) => read(more, options).problems.join("\n");

test("the form's controls are the keyboard's, and an update keeps the others", () => {
  const { problems, game } = read({ Controls: "WASD: Move\nSpace: Jump: twice" });
  assert.deepEqual(problems, []);
  assert.deepEqual(game.item.controls, { keyboard: [["WASD", "Move"], ["Space", "Jump: twice"]] });
  const touch = [["Tap", "Jump"]];
  applySubmission({ ...game, item: { ...game.item, controls: { ...game.item.controls, touch } } }, site);
  git(site, "commit", "-qm", "x");
  const update = (more) => read({ "What is it?": UPDATE, "Commit or tag to publish": commit(hop, { "main.lua": "-- new" }), ...more }).game.item.controls;
  assert.deepEqual(update({ Controls: "J: Jump" }), { keyboard: [["J", "Jump"]], touch });
  assert.deepEqual(update({}), { ...game.item.controls, touch });
  assert.match(read({ Controls: "Move with WASD" }).problems.join(), /"Controls" has a line that isn't like/);
});

test("each mistake in a submission is named", () => {
  assert.match(problems({ Repository: "git@example.com:hop" }), /"Repository" must be an address that starts with https/);
  assert.match(problems({ Repository: "https://me:secret@example.com/hop" }), /"Repository" must be/);
  assert.match(problems({ Repository: "https://example.com/gone" }), /example\.com\/gone can't be read/);
  assert.match(problems({ "Commit or tag to publish": "v9" }), /no branch or tag with the commit v9/);
  assert.match(problems({ "Commit or tag to publish": "abcdef1" }), /no branch or tag with the commit abcdef1/);
  assert.match(problems({ "Commit or tag to publish": "--upload-pack=x" }), /must name one commit or tag/);
  assert.match(problems({ "Nekomata version it runs on": "4.9.0" }), /no Nekomata release 4\.9\.0/);
  assert.match(problems({ "Nekomata version it runs on": "3.0.0" }), /"4\.0\.0" or later/);
  assert.match(problems({ Folder: "src" }), /no main\.lua in src/);
  assert.match(problems({ Folder: "../.." }), /inside the game's repository/);
  assert.match(problems({ "Name to credit": "" }), /^"Name to credit" is empty$/);
  assert.match(problems({ "What it is, in a sentence": "" }), /^"What it is, in a sentence" is empty$/);
  assert.match(problems({ Title: "猫" }), /"Title" needs a letter/);
  assert.match(problems({ "Your link": "http://example.com" }), /"Your link" must start with https/);
});

test("a title too long for a folder is a mistake like any other", () => {
  assert.match(problems({ Title: "a".repeat(300) }), /^"Title" is over 40 characters$/);
});

test("a commit that is on none of the repository's branches or tags is refused", () => {
  // As GitHub keeps the commits of a pull request from someone else.
  git(hop, "checkout", "-q", "--detach");
  const stranger = commit(hop, { "main.lua": "-- not Ada's" });
  git(hop, "update-ref", "refs/pull/1/head", stranger);
  git(hop, "checkout", "-q", "main");
  assert.match(problems({ "Commit or tag to publish": stranger }), /no branch or tag with the commit/);
});

test("all the mistakes are listed at once", () => {
  const found = read({ Repository: "hop", "Name to credit": "", "Nekomata version it runs on": "4.9.0", "Commit or tag to publish": "" }).problems;
  assert.equal(found.length, 4, found.join("\n"));
});

test("a game with symbolic links or over 20 MB is refused", () => {
  symlinkSync("/etc/hosts", join(hop, "hosts.lua"));
  commit(hop, { "music/long.ogg": Buffer.alloc(21 * 1024 * 1024) });
  assert.match(problems({ "Commit or tag to publish": "main" }), /symbolic links/);
  rmSync(join(hop, "hosts.lua"));
  commit(hop, {});
  assert.match(problems({ "Commit or tag to publish": "main" }), /21\.0 MB, over 20 MB/);
});

test("files that aren't bundled don't count towards the size", () => {
  commit(hop, { "art/cover.psd": Buffer.alloc(11 * 1024 * 1024), "sfx/project.aup3": Buffer.alloc(11 * 1024 * 1024) });
  assert.equal(problems({ "Commit or tag to publish": "main" }), "");
});

test("the optional answers go in item.json as typed", () => {
  commit(hop, { "game/main.lua": "" });
  const { game } = read({ "Commit or tag to publish": "main", Folder: "/game/", "Your link": "https://ada.example", Tags: "frogs,  one button ,", Title: 'Hop "the" $(rm -rf ~) `x`' });
  applySubmission(game, site);
  const { item } = listed("hop-the-rm-rf-x");
  assert.equal(item.title, 'Hop "the" $(rm -rf ~) `x`');
  assert.equal(item.folder, "game");
  assert.equal(item.url, "https://ada.example");
  assert.deepEqual(item.tags, ["frogs", "one button"]);
});

test("a form with Windows line endings and a shortened commit reads the same", () => {
  const sha = git(hop, "rev-parse", "HEAD");
  const { game } = readSubmission(issue({ "Commit or tag to publish": sha.slice(0, 8) }).replaceAll("\n", "\r\n"), { root: site, isRelease: () => true });
  assert.equal(game.commit, sha);
});

/** Lists Hop on the site, then commits a second version of it. */
function hopIsListed() {
  applySubmission(read({ Tags: "frogs", "Your link": "https://ada.example" }).game, site);
  git(site, "commit", "-q", "-m", "add");
  return commit(hop, { "main.lua": "-- hop 2" });
}

test("a new version moves the game and keeps what the form leaves empty", () => {
  const second = hopIsListed();
  const { problems, game } = read({
    "What is it?": UPDATE, Title: "Hop 2", Repository: "https://EXAMPLE.com/hop.git/", "Commit or tag to publish": "main",
    "What it is, in a sentence": "", "Name to credit": "",
  });
  assert.deepEqual(problems, []);
  assert.equal(game.before.commit, git(hop, "rev-parse", "v1"));
  applySubmission(game, site);
  assert.deepEqual(listed("hop"), {
    item: { title: "Hop 2", author: "Ada", url: "https://ada.example", license: "All rights reserved", description: "A frog hops.", tags: ["frogs"], engine: "4.0.0" },
    commit: second,
    repo: "https://example.com/hop",
  });
});

test("a game can't be listed twice, take another's name or update one that isn't there", () => {
  assert.match(problems({ "What is it?": UPDATE }), /no game on the site comes from this repository/);
  hopIsListed();
  assert.match(problems(), /on the site already/);
  assert.match(problems({ "What is it?": UPDATE }), /already has this version/);
  execFileSync("cp", ["-r", hop, join(scratch, "other")]);
  assert.match(problems({ Repository: "https://example.com/other" }), /another game called Hop!/);
});

test("accepting takes the commit that was checked, not where its tag went since", () => {
  const first = git(hop, "rev-parse", "v1");
  const comment = report(read(), issue());
  commit(hop, { "main.lua": "-- something else" });
  git(hop, "tag", "-f", "v1");
  const { commit: approved } = approvedCommit(comment, issue());
  assert.equal(approved, first);
  assert.equal(read({}, { commit: approved }).game.commit, first);
});

test("an issue can't be accepted without a passing check of its current text", () => {
  assert.match(approvedCommit(undefined, issue()).problem, /hasn't been checked/);
  const passed = report(read(), issue());
  assert.match(approvedCommit(passed, issue({ Title: "Other" })).problem, /changed since/);
  const missing = { Folder: "src" };
  assert.match(approvedCommit(report(read(missing), issue(missing)), issue(missing)).problem, /has problems/);
});

test("the label accepts what the maintainer read, or waits for the check of their own game", async () => {
  const labelled = (sender) => ({ sender: { login: sender }, issue: { body: issue(), user: { login: "author" }, updated_at: "2026-01-01T00:00:10Z" } });
  const passed = (time) => ({ body: report(read(), issue()), updated_at: `2026-01-01T00:00:${time}Z` });
  const stale = { ...passed("05"), body: report(read(), issue({ Title: "Other" })) };
  // The check's comments as each look finds them, and how often it waited.
  const accept = async (sender, comments) => {
    let waits = 0;
    const result = await commitToAccept(labelled(sender), () => comments[Math.min(waits, comments.length - 1)], async () => { waits++; }, 3);
    return { ...result, waits };
  };
  const { commit } = read().game;

  assert.deepEqual(await accept("maintainer", [passed("05")]), { commit, waits: 0 });
  assert.match((await accept("maintainer", [passed("12")])).problem, /checked again after/);
  assert.match((await accept("maintainer", [stale])).problem, /changed since/);
  assert.equal((await accept("maintainer", [undefined, passed("12")])).waits, 0);

  assert.deepEqual(await accept("author", [passed("12")]), { commit, waits: 0 });
  assert.deepEqual(await accept("author", [undefined, stale, passed("12")]), { commit, waits: 2 });
  assert.match((await accept("author", [stale])).problem, /changed since/);
  const missing = { ...passed("12"), body: report(read({ Folder: "src" }), issue()) };
  assert.deepEqual(await accept("author", [missing]), { problem: "its check has problems", waits: 0 });
});

test("what an author types can't pass for a check or mention anyone in its comment", () => {
  const forged = { Folder: `x\n${report(read(), issue()).split("\n")[0]} @someone` };
  const comment = report(read(forged), issue(forged));
  assert.match(approvedCommit(comment, issue(forged)).problem, /has problems/);
  assert.doesNotMatch(comment, /[^\u200b]@someone|@someone/);
});

test("a passing check links to the source, and to the changes of a new version", () => {
  const game = { slug: "hop", repo: "https://github.com/ada/hop.git", commit: "b".repeat(40), item: { title: "Hop" } };
  assert.match(report({ problems: [], game }, ""), new RegExp(`https://github\\.com/ada/hop/tree/${"b".repeat(40)}`));
  const update = { ...game, before: { commit: "a".repeat(40) } };
  assert.match(report({ problems: [], game: update }, ""), new RegExp(`https://github\\.com/ada/hop/compare/${"a".repeat(40)}\\.\\.\\.${"b".repeat(40)}`));
});

test("the form has every field that is read from it", () => {
  const form = readFileSync(new URL("../../.github/ISSUE_TEMPLATE/community_game.yml", import.meta.url), "utf8");
  const labels = [...form.matchAll(/^      label: (.+)$/gm)].map((m) => m[1]);
  assert.deepEqual(Object.values(FIELDS).filter((label) => !labels.includes(label)), []);
  assert.ok(form.includes(`- ${UPDATE}\n`));
});

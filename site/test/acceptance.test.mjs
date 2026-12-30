import assert from "node:assert/strict";
import { rmSync, symlinkSync } from "node:fs";
import { join } from "node:path";
import { beforeEach, mock, test } from "node:test";
import { accept, add, addCheckedGame, check } from "../lib/acceptance.mjs";
import { github as real, BOT } from "../lib/github.mjs";
import { commit, git, hop, issue, scratch, site } from "./submission-fixtures.mjs";

// Stands in for GitHub: what it holds, and what was done to it.
let hub;
const print = mock.method(console, "log", () => {}).mock;
const printed = () => print.calls.map((c) => c.arguments[0]);
const origin = join(scratch, "origin");
beforeEach(() => {
  print.resetCalls();
  hub = { now: 0, issues: {}, comments: [], unlabelled: [], pulls: [], merges: [], app: true, mergers: ["andrea"] };
  rmSync(origin, { recursive: true, force: true });
  git(scratch, "clone", "-q", "--bare", site, origin);
  git(site, "remote", "add", "origin", origin);
  for (const [key, value] of [["user.name", BOT], ["user.email", "bot@example.com"]]) git(site, "config", key, value);
});
const time = () => new Date(Date.UTC(2026, 0, 1) + 1000 * hub.now++).toISOString().replace(".000", "");
const github = {
  issue: (number) => hub.issues[number],
  comments: (number) => hub.comments.filter((c) => c.issue === number),
  comment(number, body) {
    hub.comments.push({ id: hub.comments.length + 1, issue: number, body, user: { login: BOT }, updated_at: time() });
  },
  updateComment: (id, body) => Object.assign(hub.comments.find((c) => c.id === id), { body, updated_at: time() }),
  removeLabel: (number, label) => hub.unlabelled.push([number, label]),
  pullOf: (branch) => hub.pulls.find((p) => p.branch === branch),
  openPull(branch, title, body) {
    if (hub.isDown) throw Object.assign(new Error("gh failed"), { stderr: "gh: Server Error (HTTP 500)" });
    if (hub.pullsAreOff) throw Object.assign(new Error("gh failed"), { stderr: "gh: GitHub Actions is not permitted to create or approve pull requests. (HTTP 403)" });
    const number = 50 + hub.pulls.length;
    hub.pulls.push({ number, html_url: `https://example.com/pull/${number}`, branch, title, body });
    return hub.pulls.at(-1);
  },
  updatePull: (number, title, body) => Object.assign(hub.pulls.find((p) => p.number === number), { title, body }),
  mergeWhenChecked(number, commit) {
    if (hub.mergesAreOff) throw Object.assign(new Error("gh failed"), { stderr: "" });
    hub.merges.push([number, commit]);
  },
  isAppSetUp: () => hub.app,
  canMerge: (login) => hub.mergers.includes(login),
  isRelease: (version) => version === "4.0.0",
};
/** Sends the form, or edits what it sent. */
function submit(more, { number = 7, by = "ada" } = {}) {
  hub.issues[number] = { number, body: issue(more), user: { login: by }, updated_at: time() };
}
const comments = () => hub.comments.map((c) => c.body);

test("the stand-in for GitHub has only what the real one has", () => {
  assert.deepEqual(Object.keys(github).filter((name) => typeof real[name] !== "function"), []);
});

test("a check says that a game can be added, and shows its source and its item.json", () => {
  submit();
  assert.ok(check(7, github, site).game);
  const [comment, ...others] = comments();
  assert.equal(others.length, 0);
  assert.match(comment, /This game can be added/);
  assert.ok(comment.includes(`https://example.com/hop at ${git(hop, "rev-parse", "v1")}`));
  assert.match(comment, /"title": "Hop!"/);
});

test("an edited issue updates the check's comment, and leaves anyone else's alone", () => {
  submit({ Folder: "src" });
  hub.comments.push({ id: 1, issue: 7, body: "<!-- community-game {} -->\nNice game", user: { login: "ada" }, updated_at: time() });
  github.comment(7, "Thanks!");
  check(7, github, site);
  assert.match(comments()[2], /can't be added yet:\n\n- has no main\.lua in src/);
  submit();
  check(7, github, site);
  assert.deepEqual(comments().slice(0, 2), ["<!-- community-game {} -->\nNice game", "Thanks!"]);
  assert.match(comments()[2], /This game can be added/);
  assert.equal(comments().length, 3);
});

test("a check links to the source, and to the changes of a new version", () => {
  // An address that ends in .git, which the links leave out.
  rmSync(`${hop}.git`, { force: true });
  symlinkSync(hop, `${hop}.git`);
  const first = git(hop, "rev-parse", "v1");
  submit({ Repository: "https://github.com/ada/hop.git" });
  check(7, github, site);
  assert.ok(comments()[0].includes(`https://github.com/ada/hop/tree/${first}`));
  assert.doesNotMatch(comments()[0], /compare/);

  const second = commit(hop, { "main.lua": "-- hop 2" });
  git(site, "submodule", "--quiet", "add", "https://github.com/ada/hop.git", "site/community/games/hop/source");
  git(site, "-C", "site/community/games/hop/source", "checkout", "-q", first);
  commit(site, { "site/community/games/hop/item.json": JSON.stringify({ title: "Hop!" }) });
  submit({ Repository: "https://github.com/ada/hop.git", "Commit or tag to publish": "main" });
  check(7, github, site);
  assert.ok(comments()[0].includes(`https://github.com/ada/hop/compare/${first}...${second}`));
});

const v1 = () => git(hop, "rev-parse", "v1");
/** The event of the accept-game label, with the issue as it is now. */
const label = ({ number = 7, by = "andrea" } = {}) => {
  hub.issues[number].updated_at = time();
  return { issue: structuredClone(hub.issues[number]), sender: { login: by } };
};
const acceptIt = (event = label()) => accept(event, github, site);
/** What an issue's branch has for Hop, on GitHub. */
const pushed = (number = 7) => {
  const show = (file) => git(origin, "show", `community-game/${number}:site/community/games/hop/${file}`);
  return { commit: git(origin, "rev-parse", `community-game/${number}:site/community/games/hop/source`), item: JSON.parse(show("item.json")) };
};
const branches = () => git(origin, "branch", "--format=%(refname:short)").split("\n");

test("accepting a new game opens a pull request with it, which waits for a person", async () => {
  submit();
  check(7, github, site);
  await acceptIt();
  const [pull, ...others] = hub.pulls;
  assert.equal(others.length, 0);
  assert.deepEqual(printed(), [pull.html_url]);
  assert.equal(pull.branch, "community-game/7");
  assert.equal(pull.title, "feat(site): a new community game, hop");
  assert.match(pull.body, /^Closes #7\n/);
  assert.equal(pushed().commit, v1());
  assert.equal(pushed().item.title, "Hop!");
  assert.deepEqual(hub.merges, []);
  assert.deepEqual(hub.unlabelled, []);
  assert.equal(comments().length, 1);
});

/** Nothing was pushed or opened, the label is off, and a comment says why. */
function isRefused(why) {
  assert.deepEqual([branches(), hub.pulls, hub.merges], [["main"], [], []]);
  assert.deepEqual(hub.unlabelled, [[7, "accept-game"]]);
  assert.match(comments().at(-1), /^This game wasn't accepted: /);
  assert.match(comments().at(-1), why);
}

test("a game that was never checked is refused", async () => {
  submit();
  hub.comments.push({ id: 1, issue: 7, body: "This game can be added", user: { login: "ada" }, updated_at: time() });
  await acceptIt();
  isRefused(/it hasn't been checked yet/);
});

test("someone else's copy of a passing check doesn't count", async () => {
  submit();
  check(7, github, site);
  hub.comments[0].user.login = "ada";
  await acceptIt();
  isRefused(/it hasn't been checked yet/);
});

test("a game whose check has problems is refused", async () => {
  submit({ Folder: "src" });
  check(7, github, site);
  await acceptIt();
  isRefused(/its check has problems/);
});

test("a game is refused when its issue changed since the check", async () => {
  submit();
  check(7, github, site);
  submit({ Title: "Other" });
  await acceptIt();
  isRefused(/it changed since it was checked/);
});

test("a game is refused when it was checked again after the label was added", async () => {
  submit();
  check(7, github, site);
  const event = label();
  check(7, github, site);
  await acceptIt(event);
  isRefused(/checked again after the label was added/);
});

test("a game is refused when its check wouldn't pass any more", async () => {
  submit();
  check(7, github, site);
  rmSync(hop, { recursive: true });
  await acceptIt();
  isRefused(/the check doesn't pass any more\.\n\n- https:\/\/example\.com\/hop can't be read/);
});

test("accepting takes the issue as it was when the label was added", async () => {
  submit();
  check(7, github, site);
  const event = label();
  submit({ Title: "Other" });
  await acceptIt(event);
  assert.equal(pushed().item.title, "Hop!");
});

test("accepting takes the commit that was checked, not where its tag went since", async () => {
  const first = v1();
  submit();
  check(7, github, site);
  commit(hop, { "main.lua": "-- something else" });
  git(hop, "tag", "-f", "v1");
  await acceptIt();
  assert.equal(pushed().commit, first);
});

test("what an author types can't pass for a check or mention anyone in its comment", async () => {
  submit();
  check(7, github, site);
  const [mark] = comments()[0].split("\n");
  submit({ Folder: `x\n${mark} @someone` });
  check(7, github, site);
  assert.doesNotMatch(comments()[0], /@someone/);
  await acceptIt();
  isRefused(/its check has problems/);
});

test("accepting again updates the pull request", async () => {
  submit();
  check(7, github, site);
  await acceptIt();
  const second = commit(hop, { "main.lua": "-- hop 2" });
  submit({ "Commit or tag to publish": "main", Title: "Hop" });
  check(7, github, site);
  await acceptIt();
  assert.equal(hub.pulls.length, 1);
  assert.ok(hub.pulls[0].body.includes(second));
  assert.deepEqual([pushed().commit, pushed().item.title], [second, "Hop"]);
});

test("a repository where GitHub Actions can't open pull requests says which setting to turn on", async () => {
  submit();
  check(7, github, site);
  hub.pullsAreOff = true;
  await acceptIt();
  assert.match(comments().at(-1), /Allow GitHub Actions to create and approve pull requests/);
  assert.deepEqual(hub.unlabelled, [[7, "accept-game"]]);
});

test("any other error from GitHub ends the command, and isn't a refusal", async () => {
  submit();
  check(7, github, site);
  hub.isDown = true;
  await assert.rejects(acceptIt(), { stderr: /HTTP 500/ });
  assert.equal(comments().length, 1);
  assert.deepEqual(hub.unlabelled, []);
});

test("an issue that only differs in its line endings hasn't changed since its check", async () => {
  submit();
  check(7, github, site);
  hub.issues[7].body = hub.issues[7].body.replaceAll("\n", "\r\n");
  await acceptIt();
  assert.equal(pushed().commit, v1());
});

/** Lists Hop on the site, and submits its second version. */
async function update({ by = BOT } = {}) {
  submit();
  check(7, github, site);
  await acceptIt();
  git(origin, "update-ref", "refs/heads/main", "community-game/7");
  git(site, "pull", "-q", "origin", "main");
  hub.pulls = [];
  const second = commit(hop, { "main.lua": "-- hop 2" });
  submit({ "Commit or tag to publish": "main" }, { number: 8, by });
  check(8, github, site);
  return second;
}

test("a version that came from a release merges once its checks pass, at the commit that was pushed", async () => {
  const second = await update();
  await acceptIt(label({ number: 8 }));
  assert.equal(hub.pulls[0].title, "feat(site): a new version of hop");
  assert.equal(pushed(8).commit, second);
  assert.deepEqual(hub.merges, [[hub.pulls[0].number, git(origin, "rev-parse", "community-game/8")]]);
});

test("a new version that a person asked for waits for a person", async () => {
  await update({ by: "ada" });
  await acceptIt(label({ number: 8 }));
  assert.equal(hub.pulls.length, 1);
  assert.deepEqual(hub.merges, []);
});

test("a new game waits for a person, also when the workflow opened its issue", async () => {
  submit({}, { by: BOT });
  check(7, github, site);
  await acceptIt();
  assert.equal(hub.pulls.length, 1);
  assert.deepEqual(hub.merges, []);
});

test("a label from someone who can't merge opens the pull request, and merges nothing", async () => {
  await update();
  await acceptIt(label({ number: 8, by: "triager" }));
  assert.equal(hub.pulls.length, 1);
  assert.deepEqual(hub.merges, []);
});

test("without the GitHub App, a version from a release waits for a person", async () => {
  await update();
  hub.app = false;
  await acceptIt(label({ number: 8 }));
  assert.equal(hub.pulls.length, 1);
  assert.deepEqual(hub.merges, []);
});

test("a merge that GitHub refuses leaves the pull request to a person", async () => {
  await update();
  hub.mergesAreOff = true;
  await acceptIt(label({ number: 8 }));
  assert.equal(hub.pulls.length, 1);
  assert.match(comments().at(-1), new RegExp(`Merge ${hub.pulls[0].html_url} by hand`));
  assert.deepEqual(hub.unlabelled, []);
});

test("adding from a terminal shows the game, and opens its pull request after a yes", async () => {
  submit();
  const asked = [];
  const yes = async () => (asked.push([printed().join("\n"), branches()]), true);
  const { pull } = await add(7, yes, github, site);
  assert.deepEqual(hub.pulls, [pull]);
  assert.equal(pushed().commit, v1());
  const [[shown, before], ...others] = asked;
  assert.equal(others.length, 0);
  assert.deepEqual(before, ["main"]);
  assert.ok(shown.startsWith(`hop, from https://example.com/hop at ${v1()}\n{\n  "title": "Hop!"`), shown);
  assert.deepEqual([hub.merges, comments()], [[], []]);
});

test("adding from a terminal takes the commit that the tag is at now", async () => {
  submit();
  check(7, github, site);
  const second = commit(hop, { "main.lua": "-- hop 2" });
  git(hop, "tag", "-f", "v1");
  await add(7, async () => true, github, site);
  assert.equal(pushed().commit, second);
});

test("anything but a yes adds nothing", async () => {
  submit();
  assert.deepEqual(await add(7, async () => false, github, site), { problems: [] });
  assert.deepEqual([branches(), hub.pulls], [["main"], []]);
});

test("a game with problems can't be added from a terminal", async () => {
  submit({ Folder: "src" });
  const { problems, pull } = await add(7, () => assert.fail("it asked"), github, site);
  assert.match(problems.join("\n"), /^has no main\.lua in src/);
  assert.equal(pull, undefined);
  assert.deepEqual(branches(), ["main"]);
});

/** What a checkout has for Hop. */
const inCheckout = () => git(site, "ls-files", "-s", "site/community/games/hop/source").split(/\s/)[1];

test("the game to try is the one that accepting would take", () => {
  const first = v1();
  submit();
  check(7, github, site);
  commit(hop, { "main.lua": "-- something else" });
  git(hop, "tag", "-f", "v1");
  assert.deepEqual(addCheckedGame(7, site, github), { slug: "hop", links: [`https://example.com/hop at ${first}`] });
  assert.equal(inCheckout(), first);
});

test("a game that can't be tried says why", () => {
  const why = () => addCheckedGame(7, site, github).problem;
  submit();
  assert.equal(why(), "#7 can't be played: it hasn't been checked yet");
  check(7, github, site);
  submit({ Title: "Other" });
  assert.equal(why(), "#7 can't be played: it changed since it was checked");
  submit();
  rmSync(hop, { recursive: true });
  assert.match(why(), /^#7 can't be played, because the check doesn't pass any more:\n- https:\/\/example\.com\/hop can't be read/);
  assert.equal(inCheckout(), undefined);
});

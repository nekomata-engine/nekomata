import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { askForReleases } from "../lib/releases.mjs";
import { parseForm } from "../lib/submission.mjs";

const REPO = "https://github.com/ada/hop.git";
const LISTED = "a".repeat(40);
const listed = (more = {}) => new Map([["hop", { repo: REPO, commit: LISTED, item: { title: "Hop", engine: "4.0.0", follow_releases: true, ...more } }]]);

// Stands in for GitHub: what it holds, and what was done to it.
let hub;
beforeEach(() => {
  hub = { release: { tag_name: "v2", body: "Faster frogs." }, status: "ahead", issues: [], checked: [], closed: [] };
});
const github = {
  latestRelease: (repo) => (assert.equal(repo, "ada/hop"), hub.release),
  compare: (repo, base, head) => (assert.deepEqual([repo, base, head], ["ada/hop", LISTED, hub.release.tag_name]), hub.status),
  issues: () => hub.issues,
  openIssue(title, body) {
    const issue = { number: 100 + hub.issues.length, title, body, state: "open", user: { login: "github-actions[bot]" }, labels: [{ name: "community-game" }] };
    hub.issues.push(issue);
    return issue.number;
  },
  check: (number) => hub.checked.push(number),
  isChecked: (number) => hub.checked.includes(number),
  closeIssue: (number, why) => hub.closed.push([number, why]),
};
const ask = (games = listed()) => askForReleases(games, github);

test("a new release of a game that follows them opens an issue, and checks it", () => {
  assert.deepEqual(ask(), { failed: [] });
  assert.equal(hub.issues.length, 1);
  assert.equal(hub.issues[0].title, "Game: Hop v2");
  const { repo, ref, engine, title, license } = parseForm(hub.issues[0].body);
  // What the form leaves empty stays as it's listed.
  assert.deepEqual({ repo, ref, engine, title, license }, { repo: "https://github.com/ada/hop", ref: "v2", engine: "4.0.0", title: "", license: "" });
  assert.match(hub.issues[0].body, /@ada\b/);
  assert.deepEqual(hub.checked, [100]);
});

test("a game that didn't ask for it is left alone", () => {
  ask(listed({ follow_releases: undefined }));
  ask(listed({ follow_releases: false }));
  assert.deepEqual(hub.issues, []);
});

test("a game without a release, or whose latest one isn't newer than the site's, is left alone", () => {
  hub.status = "identical";
  ask();
  hub.status = "behind";
  ask();
  hub.release = undefined;
  ask();
  assert.deepEqual(hub.issues, []);
});

test("a release is asked for once, also when its issue was closed or a person opened it", () => {
  ask();
  hub.issues[0].state = "closed";
  ask();
  assert.equal(hub.issues.length, 1);
  hub.issues = [{ number: 7, state: "open", user: { login: "ada" }, labels: [], body: "### Repository\n\nhttps://github.com/Ada/hop/\n\n### Commit or tag to publish\n\nv2" }];
  ask();
  assert.equal(hub.issues.length, 1);
});

test("the release's notes name the Nekomata version it was tested on", () => {
  for (const [notes, engine] of [
    ["New levels.\r\n\r\nNekomata version: 4.3.0\r\n", "4.3.0"],
    ["- **Nekomata version:** v4.3.0", "4.3.0"],
    ["nekomata version: `4.3.0`.", "4.3.0"],
    ["The Nekomata version: 4.3.0 broke this, so it's still on the old one.", "4.0.0"],
    [null, "4.0.0"],
  ]) {
    hub.issues = [];
    hub.release = { tag_name: "v2", body: notes };
    ask();
    assert.equal(parseForm(hub.issues[0].body).engine, engine, notes);
  }
});

test("a newer release replaces the one still waiting, unless that was accepted or a person asked", () => {
  ask();
  const waiting = hub.issues[0];
  const accepted = { ...waiting, number: 50, labels: [{ name: "accept-game" }] };
  const byHand = { ...waiting, number: 51, user: { login: "ada" } };
  const done = { ...waiting, number: 52, state: "closed" };
  hub.issues.push(accepted, byHand, done);
  hub.release = { tag_name: "v3", body: "" };
  ask();
  assert.equal(hub.issues.length, 5);
  assert.deepEqual(hub.closed.map(([number]) => number), [100]);
  assert.match(hub.closed[0][1], /v3.*#104/);
});

test("a stranger's issue for the release doesn't stop it once it's closed", () => {
  hub.issues = [{ number: 7, state: "closed", user: { login: "eve" }, labels: [], body: "### Repository\n\nhttps://github.com/ada/hop\n\n### Commit or tag to publish\n\nv2" }];
  ask();
  assert.equal(hub.issues.length, 2);
});

test("a check that failed is tried again on the next run, in the same issue", () => {
  const check = () => {
    throw new Error("HTTP 503");
  };
  assert.match(askForReleases(listed(), { ...github, check }).failed.join(), /hop: HTTP 503/);
  assert.deepEqual(ask(), { failed: [] });
  ask();
  assert.equal(hub.issues.length, 1);
  assert.deepEqual(hub.checked, [100]);
});

test("a version named in the notes of a release that still waits holds for the next one", () => {
  hub.release.body = "Nekomata version: 4.3.0";
  ask();
  hub.release = { tag_name: "v3", body: "" };
  ask();
  assert.equal(parseForm(hub.issues[1].body).engine, "4.3.0");
});

test("a tag that git could read as something else is skipped", () => {
  hub.release.tag_name = "--upload-pack=x";
  assert.deepEqual(askForReleases(listed(), { ...github, compare: () => assert.fail() }), { failed: [] });
  assert.deepEqual(hub.issues, []);
});

test("a game that GitHub can't answer for doesn't stop the others", () => {
  const games = new Map([["gone", { ...listed().get("hop"), repo: "https://github.com/ada/gone" }], ...listed()]);
  const latestRelease = (repo) => {
    if (repo === "ada/gone") throw new Error("HTTP 500");
    return hub.release;
  };
  const { failed } = askForReleases(games, { ...github, latestRelease });
  assert.match(failed.join(), /gone: HTTP 500/);
  assert.equal(hub.issues.length, 1);
});

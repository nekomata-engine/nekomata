// Handles a game submitted with the "Share a game" form, by its issue's
// number. .github/workflows/community-game.yml runs the first two
// and comments if one crashes:
//
//   node submission.mjs check 123    comments on what the check found
//   node submission.mjs accept 123   opens the pull request that adds it
//   node submission.mjs add 123      the same from a terminal, at the commit
//                                    the form names now (`just add-game`)

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { REPO, ROOT } from "./lib/engine.mjs";
import { applySubmission, commitToAccept, problemList, readSubmission, report, sourceLinks } from "./lib/submission.mjs";
import { confirm, git, withCheckout } from "./lib/maintain.mjs";

const API = `repos/${new URL(REPO).pathname.slice(1)}`;
const OWNER = API.split("/")[1];

/** Calls GitHub's API. `body` goes in as JSON, so nothing in it is read as an
    option or by a shell. */
function api(method, path, body) {
  const args = ["api", "-X", method, `${API}/${path}`, ...(body ? ["--input", "-"] : [])];
  const out = execFileSync("gh", args, { encoding: "utf8", input: body && JSON.stringify(body), stdio: "pipe", maxBuffer: 1 << 26 });
  return out ? JSON.parse(out) : undefined;
}

const comment = (issue, body) => api("POST", `issues/${issue}/comments`, { body });

/** The check's comment on an issue. Only the workflow's own account counts:
    anyone can write one that looks the same. */
function checkComment(issue) {
  for (let page = 1; ; page++) {
    const comments = api("GET", `issues/${issue}/comments?per_page=100&page=${page}`);
    const found = comments.find((c) => c.user.login === "github-actions[bot]" && c.body.startsWith("<!-- community-game "));
    if (found || comments.length < 100) return found;
  }
}

function check(issue) {
  const text = api("GET", `issues/${issue}`).body ?? "";
  const result = readSubmission(text);
  const body = report(result, text);
  const before = checkComment(issue);
  if (before) api("PATCH", `issues/comments/${before.id}`, { body });
  else comment(issue, body);
  console.log(result.game ? "The game can be added." : result.problems.join("\n"));
}

/** Pushes the issue's branch, and opens its pull request or updates it. */
function propose(issue, game, dir) {
  const branch = `community-game/${issue}`;
  applySubmission(game, dir);
  // The game's slug and not its title: GitHub acts on words like "[skip ci]"
  // or "closes #1" in a commit.
  const title = `feat(site): ${game.before ? "a new version of" : "a new community game,"} ${game.slug}`;
  const identity = ["user.name", "user.email"].flatMap((key) => ["-c", `${key}=${git(ROOT, "config", key)}`]);
  git(dir, ...identity, "commit", "-q", "-m", `${title}\n\nFrom issue #${issue}.\n\nChangelog: skip`);
  // From ROOT, which may be signed in to GitHub where the copy isn't.
  git(ROOT, "fetch", "-q", "--update-shallow", dir, "HEAD");
  git(ROOT, "push", "-q", "--force", "origin", `${git(dir, "rev-parse", "HEAD")}:refs/heads/${branch}`);

  const body = `Closes #${issue}\n\n${sourceLinks(game).map((l) => `- ${l}`).join("\n")}\n
Before merging, read the game's code at that commit and play it from start to end: \`just try-game <this pull request>\`. Merging publishes it.\n`;
  const [open] = api("GET", `pulls?state=open&head=${OWNER}:${branch}`);
  if (open) return api("PATCH", `pulls/${open.number}`, { title, body });
  return api("POST", "pulls", { title, body, head: branch, base: "main" });
}

async function accept(issue) {
  // The label comes off, so that adding it again tries again.
  const refuse = (why) => {
    comment(issue, `This game wasn't accepted: ${why}`);
    api("DELETE", `issues/${issue}/labels/accept-game`);
  };
  // The issue as it was when the label was added.
  const event = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, "utf8"));
  const text = event.issue.body ?? "";
  const { commit, problem } = await commitToAccept(event, () => checkComment(issue), () => sleep(5000));
  if (problem) return refuse(`${problem}. Read the check's comment, and add the label again when it passes.`);
  await withCheckout("main", (dir) => {
    const { problems, game } = readSubmission(text, { root: dir, commit });
    if (!game) return refuse(`the check doesn't pass any more.\n\n${problemList(problems)}`);
    try {
      const pull = propose(issue, game, dir);
      // GitHub holds back the checks of a pull request that a workflow opened,
      // until someone approves them. It does run what a workflow starts by name.
      api("POST", "actions/workflows/ci.yml/dispatches", { ref: pull.head.ref });
      console.log(pull.html_url);
    } catch (e) {
      if (!/not permitted to create or approve pull requests/.test(e.stderr)) throw e;
      refuse(`GitHub Actions can't open pull requests here. Turn on "Allow GitHub Actions to create and approve pull requests" in the [organization's settings](https://github.com/organizations/nekomata-engine/settings/actions), then in the [repository's](${REPO}/settings/actions), and add the label again.`);
    }
  });
}

async function add(issue) {
  const text = api("GET", `issues/${issue}`).body ?? "";
  await withCheckout("main", async (dir) => {
    const { problems, game } = readSubmission(text, { root: dir });
    if (!game) {
      console.error(`This game can't be added yet:\n${problems.map((p) => `- ${p}`).join("\n")}`);
      process.exitCode = 1;
      return;
    }
    console.log(`${game.slug}, from ${game.repo} at ${game.commit}\n${JSON.stringify(game.item, null, 2)}`);
    if (await confirm("Open a pull request with it?")) console.log(propose(issue, game, dir).html_url);
  });
}

const [command, issue] = process.argv.slice(2);
const run = { check, accept, add }[command];
if (!run || !/^\d+$/.test(issue)) {
  console.error("usage: node submission.mjs check|accept|add <issue number>");
  process.exit(2);
}
await run(issue);

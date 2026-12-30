// Handles a game submitted with the "Share a game" form, by its issue's
// number. .github/workflows/community-game.yml runs the first two
// and comments if one crashes. community-game-releases.yml runs `releases`:
//
//   node submission.mjs check 123    comments on what the check found
//   node submission.mjs accept 123   opens the pull request that adds it
//   node submission.mjs add 123      the same from a terminal, at the commit
//                                    the form names now (`just add-game`)
//   node submission.mjs releases     opens and checks an issue for each new
//                                    release of the games that follow theirs

import { readFileSync } from "node:fs";
import { REPO, ROOT } from "./lib/engine.mjs";
import { BOT, OWNER, api, canMerge, checkComment, comment, gh, releasesHub } from "./lib/github.mjs";
import { confirm, git, withCheckout } from "./lib/maintain.mjs";
import { askForReleases } from "./lib/releases.mjs";
import { applySubmission, approvedCommit, listedGames, problemList, readSubmission, report, sourceLinks } from "./lib/submission.mjs";

// The GitHub App's token, when there is one. A pull request it opens runs its
// checks right away, and one it merges publishes the site: GitHub starts no
// workflow for what a workflow's own token does.
const APP_TOKEN = process.env.APP_TOKEN || undefined;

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
Before this is merged, someone has to have read the game's code at that commit and played it from start to end: \`just try-game ${issue}\`. Merging publishes it.\n`;
  const [open] = api("GET", `pulls?state=open&head=${OWNER}:${branch}`);
  if (open) return api("PATCH", `pulls/${open.number}`, { title, body }, APP_TOKEN);
  return api("POST", "pulls", { title, body, head: branch, base: "main" }, APP_TOKEN);
}

/** Has GitHub merge an accepted update once its checks pass. */
function mergeWhenChecked(issue, { number, html_url: url }, commit) {
  try {
    gh(["pr", "merge", String(number), "--repo", REPO, "--auto", "--merge", "--match-head-commit", commit], { token: APP_TOKEN });
  } catch (e) {
    console.error(e.stderr);
    comment(issue, `This version is accepted, but GitHub couldn't be told to merge it. Merge ${url} by hand once its checks pass. "Allow auto-merge" has to be on in the [repository's settings](${REPO}/settings).`);
  }
}

async function accept(issue) {
  // The label comes off, so that adding it again tries again.
  const refuse = (why) => {
    comment(issue, `This game wasn't accepted: ${why}`);
    api("DELETE", `issues/${issue}/labels/accept-game`);
  };
  // The issue as it was when the label was added: a check that ran since
  // then may have passed something nobody read.
  const { issue: labelled, sender } = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, "utf8"));
  const text = labelled.body ?? "";
  const checked = checkComment(issue);
  const { commit, problem } = checked?.updated_at > labelled.updated_at ? { problem: "it was checked again after the label was added" } : approvedCommit(checked?.body, text);
  if (problem) return refuse(`${problem}. Read the check's comment, and add the label again when it passes.`);
  await withCheckout("main", (dir) => {
    const { problems, game } = readSubmission(text, { root: dir, commit });
    if (!game) return refuse(`the check doesn't pass any more.\n\n${problemList(problems)}`);
    try {
      const pull = propose(issue, game, dir);
      console.log(pull.html_url);
      // Any other issue's author can change what it asks for between the
      // reading and the label, so a person merges that one.
      if (APP_TOKEN && game.before && labelled.user.login === BOT && canMerge(sender.login)) mergeWhenChecked(issue, pull, git(dir, "rev-parse", "HEAD"));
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

function releases() {
  const { failed } = askForReleases(listedGames(ROOT), { ...releasesHub, check });
  for (const line of failed) console.error(`::error::${line}`);
  if (failed.length) process.exitCode = 1;
}

const [command, issue] = process.argv.slice(2);
const run = { check, accept, add, releases }[command];
if (!run || (run !== releases && !/^\d+$/.test(issue))) {
  console.error("usage: node submission.mjs check|accept|add <issue number>, or releases");
  process.exit(2);
}
await run(issue);

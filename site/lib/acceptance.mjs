// A community game's submission, from its check to its acceptance: every rule
// that decides which commit is published, and whether it's merged without
// another look. `github` is what lib/github.mjs exports, or the tests'
// stand-in. `root` is the checkout that has the listed games.
//
// Everything in an issue was typed by a stranger, and so was the game.

import { createHash } from "node:crypto";
import { REPO, ROOT } from "./engine.mjs";
import { BOT } from "./github.mjs";
import { git, withCheckout } from "./maintain.mjs";
import { applySubmission, readSubmission } from "./submission.mjs";

const fingerprint = (text) => createHash("sha256").update(text.replaceAll("\r\n", "\n")).digest("hex");
// The first line of a check's comment. Accepting reads it back.
const MARK = "<!-- community-game ";

/** Where to read a game's source at its commit, and what changed in it. */
function sourceLinks({ repo, commit, before }) {
  const base = repo.replace(/\.git$/, "");
  const [tree, compare] = { "github.com": ["tree", "compare"], "gitlab.com": ["-/tree", "-/compare"], "codeberg.org": ["src/commit", "compare"] }[new URL(base).host] ?? [];
  if (!tree) return [`${base} at ${commit}`];
  const links = [`[Source at ${commit.slice(0, 10)}](${base}/${tree}/${commit})`];
  if (before && before.commit !== commit) links.push(`[Changes since the listed version](${base}/${compare}/${before.commit}...${commit})`);
  return links;
}

/** Problems as a list for a comment. They quote what the author typed, so
    without its markup, and mentioning nobody. */
const problemList = (problems) =>
  problems.map((p) => `- ${p.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll("@", "@\u200b").replace(/[`*_[\]]/g, "\\$&")}`).join("\n");

/** The comment that tells an issue's author and the maintainer what the check
    of `text` found. */
function report({ problems, game }, text) {
  const mark = `${MARK}${JSON.stringify({ commit: game?.commit ?? null, text: fingerprint(text) })} -->`;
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
    or why there is none. */
function approvedCommit(comment, text) {
  const mark = comment?.split(/\r?\n/)[0].slice(MARK.length).match(/^(\{.*\}) -->$/)?.[1];
  if (!mark) return { problem: "it hasn't been checked yet" };
  const checked = JSON.parse(mark);
  if (checked.text !== fingerprint(text)) return { problem: "it changed since it was checked" };
  if (!checked.commit) return { problem: "its check has problems" };
  return { commit: checked.commit };
}

/** The check's comment on an issue. Only the workflow's own account counts:
    anyone can write one that looks the same. */
function checkComment(issue, github) {
  for (const c of github.comments(issue)) if (c.user.login === BOT && c.body.startsWith(MARK)) return c;
}

/** Whether an issue was checked, whatever the check found. */
export const isChecked = (issue, github) => checkComment(issue, github) !== undefined;

/** Checks an issue, and comments with what it found. Returns that too. */
export function check(issue, github, root = ROOT) {
  const text = github.issue(issue).body ?? "";
  const result = readSubmission(text, { root, isRelease: github.isRelease });
  const body = report(result, text);
  const before = checkComment(issue, github);
  if (before) github.updateComment(before.id, body);
  else github.comment(issue, body);
  return result;
}

/** Pushes the issue's branch, with the game added to the checkout at `dir`,
    and opens its pull request or updates it. */
function propose(issue, game, dir, github, root) {
  const branch = `community-game/${issue}`;
  applySubmission(game, dir);
  // The game's slug and not its title: GitHub acts on words like "[skip ci]"
  // or "closes #1" in a commit.
  const title = `feat(site): ${game.before ? "a new version of" : "a new community game,"} ${game.slug}`;
  const identity = ["user.name", "user.email"].flatMap((key) => ["-c", `${key}=${git(root, "config", key)}`]);
  git(dir, ...identity, "commit", "-q", "-m", `${title}\n\nFrom issue #${issue}.\n\nChangelog: skip`);
  // From `root`, which may be signed in to GitHub where the copy isn't.
  git(root, "fetch", "-q", "--update-shallow", dir, "HEAD");
  git(root, "push", "-q", "--force", "origin", `${git(dir, "rev-parse", "HEAD")}:refs/heads/${branch}`);

  const body = `Closes #${issue}\n\n${sourceLinks(game).map((l) => `- ${l}`).join("\n")}\n
Before this is merged, someone has to have read the game's code at that commit and played it from start to end: \`just try-game ${issue}\`. Merging publishes it.\n`;
  const open = github.pullOf(branch);
  return open ? github.updatePull(open.number, title, body) : github.openPull(branch, title, body);
}

/** Has GitHub merge an accepted version once its checks pass. */
function mergeWhenChecked(issue, { number, html_url: url }, commit, github) {
  try {
    github.mergeWhenChecked(number, commit);
  } catch (e) {
    console.error(e.stderr);
    github.comment(issue, `This version is accepted, but GitHub couldn't be told to merge it. Merge ${url} by hand once its checks pass. "Allow auto-merge" has to be on in the [repository's settings](${REPO}/settings).`);
  }
}

/**
 * Accepts a submission: opens its pull request, or comments with why not.
 * Takes the event of the `accept-game` label, because it has the issue as it
 * was when the label was added: a check that ran since then may have passed
 * something nobody read. Returns the pull request, if there is one.
 */
export async function accept({ issue: labelled, sender }, github, root = ROOT) {
  const issue = labelled.number;
  // The label comes off, so that adding it again tries again.
  const refuse = (why) => {
    github.comment(issue, `This game wasn't accepted: ${why}`);
    github.removeLabel(issue, "accept-game");
    return {};
  };
  const text = labelled.body ?? "";
  const checked = checkComment(issue, github);
  const { commit, problem } = checked?.updated_at > labelled.updated_at ? { problem: "it was checked again after the label was added" } : approvedCommit(checked?.body, text);
  if (problem) return refuse(`${problem}. Read the check's comment, and add the label again when it passes.`);
  return withCheckout("main", (dir) => {
    const { problems, game } = readSubmission(text, { root: dir, commit, isRelease: github.isRelease });
    if (!game) return refuse(`the check doesn't pass any more.\n\n${problemList(problems)}`);
    let pull;
    try {
      pull = propose(issue, game, dir, github, root);
    } catch (e) {
      if (!/not permitted to create or approve pull requests/.test(e.stderr)) throw e;
      return refuse(`GitHub Actions can't open pull requests here. Turn on "Allow GitHub Actions to create and approve pull requests" in the [organization's settings](https://github.com/organizations/nekomata-engine/settings/actions), then in the [repository's](${REPO}/settings/actions), and add the label again.`);
    }
    // Any other issue's author can change what it asks for between the
    // reading and the label, so a person merges that one.
    if (github.isAppSetUp() && game.before && labelled.user.login === BOT && github.canMerge(sender.login)) mergeWhenChecked(issue, pull, git(dir, "rev-parse", "HEAD"), github);
    return { pull };
  }, root);
}

/**
 * Opens the pull request of a submission from a terminal, at the commit that
 * its form names now, if `confirm` answers yes to the question it's given.
 * Returns the problems, and the pull request if there is one.
 */
export async function add(issue, confirm, github, root = ROOT) {
  const text = github.issue(issue).body ?? "";
  return withCheckout("main", async (dir) => {
    const { problems, game } = readSubmission(text, { root: dir, isRelease: github.isRelease });
    if (!game) return { problems };
    const shown = `${game.slug}, from ${game.repo} at ${game.commit}\n${JSON.stringify(game.item, null, 2)}`;
    if (!(await confirm(`${shown}\nOpen a pull request with it?`))) return { problems };
    return { problems, pull: propose(issue, game, dir, github, root) };
  }, root);
}

/**
 * Adds a submission's game to the checkout at `dir`, at the commit that was
 * checked: accepting it takes the same one. Returns its slug, and links to its
 * source, or the problem.
 */
export function checkedGame(issue, dir, github) {
  const text = github.issue(issue).body ?? "";
  const { commit, problem } = approvedCommit(checkComment(issue, github)?.body, text);
  if (problem) return { problem: `#${issue} can't be played: ${problem}` };
  const { problems, game } = readSubmission(text, { root: dir, commit, isRelease: github.isRelease });
  if (!game) return { problem: `#${issue} can't be played, because the check doesn't pass any more:\n${problemList(problems)}` };
  applySubmission(game, dir);
  return { slug: game.slug, links: sourceLinks(game) };
}

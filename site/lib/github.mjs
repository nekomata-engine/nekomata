// This repository on GitHub, through `gh`, for the maintainer's commands and
// the workflows that handle community games.

import { execFileSync } from "node:child_process";
import { REPO, isRelease } from "./engine.mjs";

const API = `repos/${new URL(REPO).pathname.slice(1)}`;
const OWNER = API.split("/")[1];

/** Who the workflows' own token acts as. */
export const BOT = "github-actions[bot]";

// The GitHub App's token, when there is one. A pull request it opens runs its
// checks right away, and one it merges publishes the site: GitHub starts no
// workflow for what a workflow's own token does.
const APP_TOKEN = process.env.APP_TOKEN || undefined;

/** Runs `gh`. `token` signs in as someone else than the environment does. */
const gh = (args, { input, token } = {}) =>
  execFileSync("gh", args, { encoding: "utf8", input, stdio: "pipe", maxBuffer: 1 << 26, env: { ...process.env, ...(token && { GH_TOKEN: token }) } });

/** Calls GitHub's API. `body` goes in as JSON, so nothing in it is read as an
    option or by a shell. */
function api(method, path, body, token) {
  const out = gh(["api", "-X", method, `${API}/${path}`, ...(body ? ["--input", "-"] : [])], { input: body && JSON.stringify(body), token });
  return out ? JSON.parse(out) : undefined;
}

/** Every item of a list that comes in pages. */
function* all(path) {
  for (let page = 1; ; page++) {
    const items = api("GET", `${path}${path.includes("?") ? "&" : "?"}per_page=100&page=${page}`);
    yield* items;
    if (items.length < 100) return;
  }
}

/** What the site's commands do on GitHub. The tests of lib/acceptance.mjs and
    lib/releases.mjs stand in for it. */
export const github = {
  issue: (number) => api("GET", `issues/${number}`),
  /** Every issue that asks for a community game, closed ones too. */
  issues: () => [...all("issues?labels=community-game&state=all")],
  openIssue: (title, body) => api("POST", "issues", { title, body, labels: ["community-game"] }).number,
  closeIssue(issue, why) {
    github.comment(issue, why);
    api("PATCH", `issues/${issue}`, { state: "closed", state_reason: "not_planned" });
  },

  comment: (issue, body) => api("POST", `issues/${issue}/comments`, { body }),
  updateComment: (id, body) => api("PATCH", `issues/comments/${id}`, { body }),
  /** An issue's comments, oldest first. */
  comments: (issue) => all(`issues/${issue}/comments`),
  removeLabel: (issue, label) => api("DELETE", `issues/${issue}/labels/${label}`),

  /** The open pull request of a branch, if it has one. */
  pullOf: (branch) => api("GET", `pulls?state=open&head=${OWNER}:${branch}`)[0],
  openPull: (branch, title, body) => api("POST", "pulls", { title, body, head: branch, base: "main" }, APP_TOKEN),
  updatePull: (number, title, body) => api("PATCH", `pulls/${number}`, { title, body }, APP_TOKEN),
  /** Has GitHub merge a pull request once its checks pass, if it's still at
      `commit`. */
  mergeWhenChecked: (number, commit) => gh(["pr", "merge", String(number), "--repo", REPO, "--auto", "--merge", "--match-head-commit", commit], { token: APP_TOKEN }),
  isAppSetUp: () => APP_TOKEN !== undefined,
  /** Whether someone can merge here. Adding a label takes less. */
  canMerge: (login) => ["admin", "write"].includes(api("GET", `collaborators/${encodeURIComponent(login)}/permission`).permission),

  /** Whether a Nekomata version is a published release. */
  isRelease,
  /** The latest release of another repository, as "owner/name". */
  latestRelease(repo) {
    try {
      return JSON.parse(gh(["api", `repos/${repo}/releases/latest`]));
    } catch (e) {
      if (/HTTP 404/.test(e.stderr)) return undefined; // no release, or no repository any more
      throw e;
    }
  },
  /** How `head` stands to `base` in another repository: "ahead", "behind"... */
  compare(repo, base, head) {
    try {
      return JSON.parse(gh(["api", `repos/${repo}/compare/${base}...${encodeURIComponent(head)}?per_page=1`])).status;
    } catch (e) {
      if (/HTTP 404/.test(e.stderr)) return "diverged"; // the listed commit is gone from its history
      throw e;
    }
  },
};

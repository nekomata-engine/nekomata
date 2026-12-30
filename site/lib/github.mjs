// This repository on GitHub, through `gh`, for the maintainer's commands and
// the workflows that handle community games.

import { execFileSync } from "node:child_process";
import { REPO } from "./engine.mjs";

const API = `repos/${new URL(REPO).pathname.slice(1)}`;
export const OWNER = API.split("/")[1];

/** Who the workflows' own token acts as. */
export const BOT = "github-actions[bot]";

/** Runs `gh`. `token` signs in as someone else than the environment does. */
export const gh = (args, { input, token } = {}) =>
  execFileSync("gh", args, { encoding: "utf8", input, stdio: "pipe", maxBuffer: 1 << 26, env: { ...process.env, ...(token && { GH_TOKEN: token }) } });

/** Calls GitHub's API. `body` goes in as JSON, so nothing in it is read as an
    option or by a shell. */
export function api(method, path, body, token) {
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

export const comment = (issue, body) => api("POST", `issues/${issue}/comments`, { body });

/** The check's comment on an issue. Only the workflow's own account counts:
    anyone can write one that looks the same. */
export function checkComment(issue) {
  for (const c of all(`issues/${issue}/comments`)) {
    if (c.user.login === BOT && c.body.startsWith("<!-- community-game ")) return c;
  }
}

/** Whether someone can merge here. Adding a label takes less. */
export const canMerge = (login) => ["admin", "write"].includes(api("GET", `collaborators/${encodeURIComponent(login)}/permission`).permission);

/** What `askForReleases` needs from GitHub, except the check itself. `repo` is
    another repository, as "owner/name". */
export const releasesHub = {
  latestRelease(repo) {
    try {
      return JSON.parse(gh(["api", `repos/${repo}/releases/latest`]));
    } catch (e) {
      if (/HTTP 404/.test(e.stderr)) return undefined; // no release, or no repository any more
      throw e;
    }
  },
  compare(repo, base, head) {
    try {
      return JSON.parse(gh(["api", `repos/${repo}/compare/${base}...${encodeURIComponent(head)}?per_page=1`])).status;
    } catch (e) {
      if (/HTTP 404/.test(e.stderr)) return "diverged"; // the listed commit is gone from its history
      throw e;
    }
  },
  isChecked: (issue) => checkComment(issue) !== undefined,
  issues: () => [...all("issues?labels=community-game&state=all")],
  open: (title, body) => api("POST", "issues", { title, body, labels: ["community-game"] }).number,
  close(issue, why) {
    comment(issue, why);
    api("PATCH", `issues/${issue}`, { state: "closed", state_reason: "not_planned" });
  },
};

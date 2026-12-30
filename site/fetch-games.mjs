// Fetches the community games' repositories, which are submodules, before a
// build. A game whose repository is gone is left out of the site with a
// warning, so it can't stop the site. On a pull request that adds or moves
// the game, it's an error.

import { execFileSync } from "node:child_process";
import { ROOT } from "./lib/engine.mjs";

const git = (...args) => execFileSync("git", ["-C", ROOT, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });

/** Whether this is CI on a pull request that changes `path`. */
function inThisPullRequest(path) {
  const { GITHUB_EVENT_NAME: event, GITHUB_REF_NAME: branch } = process.env;
  // community-game.yml starts CI by hand on the branch of its pull request.
  if (event !== "pull_request" && !branch?.startsWith("community-game/")) return false;
  // CI checks out the merge commit, whose first parent is the base. The branch
  // of an accepted game is one commit on top of it.
  return git("diff", "--name-only", "HEAD^1", "HEAD", "--", path).trim() !== "";
}

function fetchGame(path) {
  for (let attempt = 1; ; attempt++) {
    try {
      return git("submodule", "update", "--init", "--depth", "1", "--", path);
    } catch (e) {
      if (attempt === 3) throw e;
    }
  }
}

// Submodules that aren't fetched yet are listed with a "-". One that is
// there is left at the commit it's on, so a game can be tried before the
// submodule is moved.
const missing = git("submodule", "status", "--", "site/community/games")
  .split("\n")
  .filter((line) => line.startsWith("-"))
  .map((line) => line.split(" ")[1]);

for (const path of missing) {
  try {
    fetchGame(path);
  } catch {
    const message = `${path}: its repository or commit can't be fetched`;
    if (inThisPullRequest(path)) {
      console.error(`::error::${message}`);
      process.exitCode = 1;
    } else {
      console.warn(`::warning::${message}, so the site leaves the game out`);
    }
  }
}

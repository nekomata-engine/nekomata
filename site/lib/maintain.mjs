// What the maintainer's commands share: a second checkout of this repository
// in a temporary folder, which leaves their own alone, and a question.

import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline/promises";
import { ROOT } from "./engine.mjs";

// Without the pre-push hook, which builds and tests the engine.
export const git = (dir, ...args) => execFileSync("git", ["-C", dir, "-c", "core.hooksPath=/dev/null", ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim();

/** Fetches `ref` from the origin of the checkout at `root`, and runs `work`
    with the path of a checkout of it, which is gone afterwards. */
export async function withCheckout(ref, work, root = ROOT) {
  git(root, "fetch", "-q", "origin", ref);
  const commit = git(root, "rev-parse", "FETCH_HEAD");
  const scratch = mkdtempSync(join(tmpdir(), "nekomata-checkout-"));
  const dir = join(scratch, "nekomata");
  // Ctrl+C stops the command that is running, and then this cleans up.
  const wait = () => {};
  process.on("SIGINT", wait);
  try {
    // A clone, not a worktree: that one shares its settings with root, and
    // fetching a submodule changes them.
    git(root, "clone", "-q", "--no-checkout", root, dir);
    git(dir, "fetch", "-q", "--update-shallow", "origin", commit);
    git(dir, "remote", "set-url", "origin", git(root, "remote", "get-url", "origin"));
    git(dir, "checkout", "-q", "--detach", commit);
    return await work(dir);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
    process.off("SIGINT", wait);
  }
}

/** Asks a yes or no question in the terminal. Anything but yes is no. */
export async function confirm(question) {
  const terminal = createInterface({ input: process.stdin, output: process.stdout });
  const stop = new AbortController();
  terminal.on("close", () => stop.abort());
  try {
    return /^y(es)?$/i.test((await terminal.question(`${question} [y/N] `, { signal: stop.signal })).trim());
  } catch {
    return false; // the input ended
  } finally {
    terminal.close();
  }
}

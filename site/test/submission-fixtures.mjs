// What the tests of submissions share: two temporary repositories, made again
// before each test, and the text of an issue from the "Share a game" form.
// Importing it points git at those repositories.

import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, beforeEach } from "node:test";

// A checkout of this repository, and an author's repository that stands in
// for https://example.com/hop, both in a temporary folder.
export const scratch = mkdtempSync(join(tmpdir(), "submission-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
export const site = join(scratch, "site");
export const hop = join(scratch, "hop");
Object.assign(process.env, {
  GIT_ALLOW_PROTOCOL: "file",
  GIT_CONFIG_COUNT: "2",
  GIT_CONFIG_KEY_0: `url.${scratch}/.insteadOf`,
  GIT_CONFIG_VALUE_0: "https://example.com/",
  GIT_CONFIG_KEY_1: `url.${scratch}/.insteadOf`,
  GIT_CONFIG_VALUE_1: "https://github.com/ada/",
});
export const git = (repo, ...args) => execFileSync("git", ["-C", repo, "-c", "user.name=T", "-c", "user.email=t@example.com", ...args], { encoding: "utf8", stdio: "pipe" }).trim();

/** Writes the files and commits them. */
export function commit(repo, files) {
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
  Title: "Hop!",
  Repository: "https://example.com/hop",
  "Commit or tag to publish": "v1",
  "Nekomata version it runs on": "4.0.0",
  "What it is, in a sentence": "A frog hops.",
  "Name to credit": "Ada",
  License: "All rights reserved",
};
/** An issue's text as GitHub writes it from the form. */
export const issue = (more = {}) => Object.entries({ ...FORM, ...more }).map(([label, value]) => `### ${label}\n\n${value || "_No response_"}`).join("\n\n");

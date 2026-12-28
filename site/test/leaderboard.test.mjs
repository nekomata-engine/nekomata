// The leaderboard library, with a stand-in for its server. The tests are Lua
// games in leaderboard/, which `nekomata check` runs without a window, on the
// release that the site is built with.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { cpSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { SITE, loadEngine } from "../lib/engine.mjs";

const LIBRARY = join(SITE, "community/libraries/leaderboard");
const { binary } = loadEngine();

/** Runs a game for some frames. Returns what it printed, and fails on a script error. */
function check(project, frames = 1) {
  try {
    return execFileSync(binary, ["check", project, "--frames", String(frames)], { encoding: "utf8", stdio: "pipe" });
  } catch (e) {
    assert.fail(`${e.stdout}${e.stderr}`);
  }
}

test("the leaderboard library", async (t) => {
  const project = mkdtempSync(join(tmpdir(), "leaderboard-"));
  t.after(() => rmSync(project, { recursive: true }));
  cpSync(join(SITE, "test/leaderboard"), project, { recursive: true });
  cpSync(join(LIBRARY, "leaderboard.lua"), join(project, "leaderboard.lua"));

  const results = [...check(project).matchAll(/^(pass|fail)\t(.+?)(?:\t(.+))?$/gm)];
  assert.ok(results.length > 0, "no test ran");
  for (const [, result, name, problem] of results) {
    await t.test(name, () => assert.equal(result, "pass", problem));
  }
});

test("the leaderboard library's demo goes through all it shows, without the network", (t) => {
  const project = mkdtempSync(join(tmpdir(), "leaderboard-demo-"));
  t.after(() => rmSync(project, { recursive: true }));
  cpSync(join(SITE, "test/leaderboard-demo/main.lua"), join(project, "main.lua"));
  cpSync(join(LIBRARY, "leaderboard.lua"), join(project, "leaderboard.lua"));
  cpSync(join(LIBRARY, "main.lua"), join(project, "demo.lua"));
  assert.match(check(project, 2000), /played to the end/);
});

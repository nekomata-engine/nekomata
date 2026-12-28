// Tests a community library written in Lua. `nekomata check` runs its tests and
// its demo without a window, on the release that the site is built with.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { cpSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { test } from "node:test";
import { SITE, loadEngine } from "../lib/engine.mjs";

const { binary } = loadEngine();
const TESTS = join(SITE, "test");

/** Runs a game for some frames. Returns what it printed, and fails on a script error. */
function check(project, frames = 1) {
  try {
    return execFileSync(binary, ["check", project, "--frames", String(frames)], { encoding: "utf8", stdio: "pipe" });
  } catch (e) {
    assert.fail(`${e.stdout}${e.stderr}`);
  }
}

/** Makes a project that holds the library's file, for as long as the test `t` runs. */
function projectWith(t, name) {
  const project = mkdtempSync(join(tmpdir(), `${name}-`));
  t.after(() => rmSync(project, { recursive: true }));
  cpSync(join(SITE, `community/libraries/${name}/${name}.lua`), join(project, `${name}.lua`));
  return project;
}

/** Runs the Lua tests in test/<name>/tests/, each as a test of its own. */
export function testLibrary(name) {
  test(`the ${name} library`, async (t) => {
    const project = projectWith(t, name);
    cpSync(join(TESTS, "lua-tests"), project, { recursive: true });
    cpSync(join(TESTS, name), project, { recursive: true });
    const files = readdirSync(join(project, "tests")).map((file) => `"tests.${basename(file, ".lua")}"`);
    writeFileSync(join(project, "test_files.lua"), `return { ${files.sort().join(", ")} }\n`);

    const results = [...check(project).matchAll(/^(pass|fail)\t(.+?)(?:\t(.+))?$/gm)];
    assert.ok(results.length > 0, "no test ran");
    for (const [, result, title, problem] of results) {
      await t.test(title, () => assert.equal(result, "pass", problem));
    }
  });
}

/** Plays the library's demo with test/<name>-demo/, which presses its buttons and prints when it's done. */
export function testDemo(name, title) {
  test(title, (t) => {
    const project = projectWith(t, name);
    cpSync(join(TESTS, "lua-tests/demo_player.lua"), join(project, "demo_player.lua"));
    cpSync(join(TESTS, `${name}-demo/main.lua`), join(project, "main.lua"));
    cpSync(join(SITE, `community/libraries/${name}/main.lua`), join(project, "demo.lua"));
    assert.match(check(project, 2000), /played to the end/);
  });
}

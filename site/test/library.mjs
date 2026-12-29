// Tests a community library written in Lua. `nekomata check` runs its tests and
// its demo without a window, on the release that the site is built with, once
// on each Lua VM.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { appendFileSync, cpSync, mkdtempSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { test } from "node:test";
import { SITE, loadBinary } from "../lib/engine.mjs";

const binary = loadBinary();
const TESTS = join(SITE, "test");
export const VMS = ["lua55", "luajit"];

/** Has a project declare its Lua VM: `nekomata check` hands a LuaJIT game to
    `nekomata-jit`, which it takes from its own folder or downloads. */
function runOn(vm, project) {
  appendFileSync(join(project, "main.lua"), `
local declared = _config
function _config()
  local config = declared and declared() or {}
  config.lua_vm = "${vm}"
  return config
end
`);
}

/** Runs a game for some frames. Returns what it printed, and fails on a script error. */
function check(project, frames = 1) {
  try {
    return execFileSync(binary, ["check", project, "--frames", String(frames)], { encoding: "utf8", stdio: "pipe" });
  } catch (e) {
    assert.fail(`${e.stdout}${e.stderr}`);
  }
}

/** Makes a project that holds the library and the demo's files, for as long as
    the test `t` runs. The demo's own main.lua becomes demo.lua. */
function projectWith(t, name) {
  const project = mkdtempSync(join(tmpdir(), `${name}-`));
  t.after(() => rmSync(project, { recursive: true }));
  cpSync(join(SITE, `community/libraries/${name}`), project, { recursive: true });
  renameSync(join(project, "main.lua"), join(project, "demo.lua"));
  return project;
}

/** Runs the Lua tests in test/<name>/tests/, each as a test of its own. */
export function testLibrary(name) {
  for (const vm of VMS) {
    test(`the ${name} library on ${vm}`, async (t) => {
      const project = projectWith(t, name);
      cpSync(join(TESTS, "lua-tests"), project, { recursive: true });
      cpSync(join(TESTS, name), project, { recursive: true });
      const files = readdirSync(join(project, "tests")).map((file) => `"tests.${basename(file, ".lua")}"`);
      writeFileSync(join(project, "test_files.lua"), `return { ${files.sort().join(", ")} }\n`);
      runOn(vm, project);

      const results = [...check(project).matchAll(/^(pass|fail)\t(.+?)(?:\t(.+))?$/gm)];
      assert.ok(results.length > 0, "no test ran");
      for (const [, result, title, problem] of results) {
        await t.test(title, () => assert.equal(result, "pass", problem));
      }
    });
  }
}

/** Runs `main`, a game's code, for some frames in a project with the library. */
export function checkWith(t, name, vm, main) {
  const project = projectWith(t, name);
  writeFileSync(join(project, "main.lua"), `${main}\n`);
  runOn(vm, project);
  return check(project, 10);
}

/** Plays the library's demo with test/<name>-demo/, which presses its buttons and prints when it's done. */
export function testDemo(name, title) {
  for (const vm of VMS) {
    test(`${title}, on ${vm}`, (t) => {
      const project = projectWith(t, name);
      cpSync(join(TESTS, "lua-tests/demo_player.lua"), join(project, "demo_player.lua"));
      cpSync(join(TESTS, `${name}-demo/main.lua`), join(project, "main.lua"));
      runOn(vm, project);
      assert.match(check(project, 3000), /played to the end/);
    });
  }
}

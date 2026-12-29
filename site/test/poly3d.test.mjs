// Tests the poly3d library in community/libraries/poly3d, written in Lua.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { SITE } from "../lib/engine.mjs";
import { VMS, checkWith, testDemo, testLibrary } from "./library.mjs";

testLibrary("poly3d");
testDemo("poly3d", "the poly3d demo's three scenes can be played");

// The code in the guide is what is indented under a step's text.
const guide = readFileSync(join(SITE, "community/libraries/poly3d/poly3d.lua"), "utf8").split("\nlocal Poly3D = {}")[0];
const steps = guide.split(/^-- (?=\d\. |Good to know)/m).slice(1).map((step) =>
  [...step.matchAll(/^--( {6}.*)?$/gm)].map(([, code]) => code?.slice(6) ?? "").join("\n").trim());

for (const vm of VMS) {
  test(`the poly3d guide's code runs as written, on ${vm}`, async (t) => {
    assert.equal(steps.length, 6);
    for (let last = 3; last <= steps.length; last++) {
      await t.test(last > 5 ? "to the end" : `up to step ${last}`, (t) => {
        checkWith(t, "poly3d", vm, steps.slice(0, last).join("\n"));
      });
    }
  });
}

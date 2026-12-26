// Plays the community game of a pull request before it's merged:
// `just try-game 123`. Builds the site in a temporary checkout of the pull
// request, serves it and opens the game's page.

import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, symlinkSync } from "node:fs";
import { join } from "node:path";
import { CACHE, submoduleCommit, submodules } from "./lib/engine.mjs";
import { confirm, git, withCheckout } from "./lib/maintain.mjs";

const PORT = process.env.PORT ?? "3536";
const OPEN = { darwin: ["open"], win32: ["cmd", "/c", "start"] }[process.platform] ?? ["xdg-open"];

const number = process.argv[2];
if (!/^\d+$/.test(number)) {
  console.error("usage: node try-game.mjs <pull request number>");
  process.exit(2);
}

await withCheckout(`pull/${number}/head`, async (dir) => {
  git(dir, "fetch", "-q", "origin", "main");
  // Names are printed as JSON: a control character could hide a line.
  const changed = git(dir, "diff", "--no-renames", "--name-only", "-z", "FETCH_HEAD...HEAD").split("\0").filter(Boolean);
  const slugs = [...new Set(changed.map((f) => f.match(/^site\/community\/games\/([a-z0-9-]+)\//)?.[1]).filter(Boolean))];
  if (!slugs.length) {
    console.error(`#${number} changes no community game`);
    process.exitCode = 1;
    return;
  }
  const repos = submodules(dir);
  for (const slug of slugs) {
    const source = `site/community/games/${slug}/source`;
    console.log(`${slug}: ${JSON.stringify(repos.get(source))} at ${submoduleCommit(dir, source)}`);
  }
  const others = changed.filter((f) => f !== ".gitmodules" && !f.startsWith("site/community/games/"));
  if (others.length) console.log(`\nIt also changes files that aren't games, and the build may run them:\n${others.map((f) => `  ${JSON.stringify(f)}`).join("\n")}`);
  console.log("\nBuilding the site runs the game's Lua on this computer, with access to your files.");
  if (!(await confirm("Have you read its code?"))) return;

  // The engine releases that are downloaded already.
  mkdirSync(CACHE, { recursive: true });
  mkdirSync(join(dir, "target"), { recursive: true });
  symlinkSync(CACHE, join(dir, "target/site"), "junction");
  const site = join(dir, "site");
  const npm = (...args) => execFileSync("npm", args, { cwd: site, stdio: "inherit", shell: process.platform === "win32" });
  npm("ci", "--silent");
  npm("run", "build");

  const page = `community/games/${slugs[0]}.html`;
  if (!existsSync(join(site, "dist", page))) {
    console.error(`\nThe site was built without ${slugs[0]}: see the warnings above`);
    process.exitCode = 1;
    return;
  }
  const url = `http://localhost:${PORT}/${page}`;
  const server = spawn(process.execPath, ["serve.mjs"], { cwd: site, stdio: ["ignore", "pipe", "inherit"], env: { ...process.env, PORT } });
  // It prints a line once it's up.
  server.stdout.once("data", () => {
    console.log(`\n${url}\nCtrl+C stops it.`);
    spawn(OPEN[0], [...OPEN.slice(1), url], { stdio: "ignore" }).on("error", () => {}); // no browser to open: the address is above
  });
  await once(server, "exit");
});

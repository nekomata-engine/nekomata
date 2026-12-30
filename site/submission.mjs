// Handles a game submitted with the "Share a game" form, by its issue's
// number. .github/workflows/community-game.yml runs the first two
// and comments if one crashes. community-game-releases.yml runs `releases`:
//
//   node submission.mjs check 123    comments on what the check found
//   node submission.mjs accept 123   opens the pull request that adds it. The
//                                    issue comes from the label's event
//   node submission.mjs add 123      the same from a terminal, at the commit
//                                    the form names now (`just add-game`)
//   node submission.mjs releases     opens and checks an issue for each new
//                                    release of the games that follow theirs
//
// lib/acceptance.mjs has the rules.

import { readFileSync } from "node:fs";
import * as acceptance from "./lib/acceptance.mjs";
import { ROOT } from "./lib/engine.mjs";
import { github } from "./lib/github.mjs";
import { confirm } from "./lib/maintain.mjs";
import { askForReleases } from "./lib/releases.mjs";
import { listedGames } from "./lib/submission.mjs";

function check(issue) {
  const { problems, game } = acceptance.check(issue, github);
  console.log(game ? "The game can be added." : problems.join("\n"));
}

const accept = () => acceptance.accept(JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, "utf8")), github);

async function add(issue) {
  const { problems, pull } = await acceptance.add(issue, confirm, github);
  if (pull) console.log(pull.html_url);
  if (!problems.length) return;
  console.error(`This game can't be added yet:\n${problems.map((p) => `- ${p}`).join("\n")}`);
  process.exitCode = 1;
}

function releases() {
  const isChecked = (issue) => acceptance.isChecked(issue, github);
  const { failed } = askForReleases(listedGames(ROOT), { ...github, check, isChecked });
  for (const line of failed) console.error(`::error::${line}`);
  if (failed.length) process.exitCode = 1;
}

const [command, issue] = process.argv.slice(2);
const run = { check, accept, add, releases }[command];
if (!run || (run !== releases && !/^\d+$/.test(issue))) {
  console.error("usage: node submission.mjs check|accept|add <issue number>, or releases");
  process.exit(2);
}
await run(issue);

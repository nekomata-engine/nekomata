// New versions of the listed games that follow their releases: for each new
// release on GitHub this opens the issue its developer would have sent with
// the "Share a game" form. A release's tag and notes are a stranger's text.

import { BOT } from "./github.mjs";
import { FIELDS, bareAddress, isRef, parseForm, sameRepo } from "./submission.mjs";

/** The Nekomata version a release's notes name, on a line of its own:
    "Nekomata version: 4.3.0", with any Markdown around it. */
const engineIn = (notes) => notes?.match(/^[\s*_-]*nekomata version[\s*_:`]+v?(\d+\.\d+\.\d+)[\s*_`.]*$/im)?.[1];

/** The issue's text. The form's answers it leaves out stay as they're listed.
    `named` is the version the release's notes name, `engine` the one to use. */
function issueText(repo, tag, named, engine) {
  const answers = { repo: `https://github.com/${repo}`, ref: tag, engine };
  return `@${repo.split("/")[0]}, this game has a new release. It follows its releases (\`follow_releases\` in its \`item.json\`), so nobody has to fill in the form.

${named ? "The release's notes name the Nekomata version." : "The release's notes have no line like `Nekomata version: 4.3.0`, so the game stays on the last version it asked for."} If the comment below asks for a fix, publish another release with it: only the maintainer can edit this issue.

${Object.entries(answers).map(([key, answer]) => `### ${FIELDS[key]}\n\n${answer}`).join("\n\n")}
`;
}

/**
 * Opens and checks an issue for each game's latest release, unless the site
 * has it or someone asked for it. `games` is what `listedGames` returns, and
 * `github` does what has to be done there. Returns what went wrong, a line
 * for each game.
 */
export function askForReleases(games, github) {
  const failed = [];
  let issues;
  for (const [slug, { repo: address, commit, item }] of games) {
    if (!item.follow_releases) continue;
    try {
      const repo = new URL(bareAddress(address)).pathname.slice(1);
      const release = github.latestRelease(repo);
      if (!release) continue;
      const tag = release.tag_name;
      if (!isRef(tag)) {
        console.warn(`::warning::${slug}: the form can't take the tag ${encodeURIComponent(tag)}`);
        continue;
      }
      if (["identical", "behind"].includes(github.compare(repo, commit, tag))) continue;

      issues ??= github.issues();
      const asked = issues.map((issue) => ({ ...issue, form: parseForm(issue.body ?? "") })).filter(({ form }) => sameRepo(form.repo, address));
      // Anyone can open an issue for a game, so a closed one only counts
      // when it was opened here.
      const same = asked.find(({ form, state, user }) => form.ref === tag && (state === "open" || user.login === BOT));
      if (same) {
        // The run that opened it may have failed before its check.
        if (same.state === "open" && same.user.login === BOT && !github.isChecked(same.number)) github.check(same.number);
        continue;
      }
      const waiting = asked.filter(({ state, user, labels }) => state === "open" && user.login === BOT && !labels.some((label) => label.name === "accept-game"));
      const named = engineIn(release.body);
      const number = github.openIssue(`Game: ${item.title} ${tag}`, issueText(repo, tag, named, named ?? waiting[0]?.form.engine ?? item.engine));
      console.log(`${slug}: #${number} asks for ${tag}`);
      for (const old of waiting) github.closeIssue(old.number, `The game has a newer release, ${tag}: see #${number}.`);
      github.check(number);
    } catch (e) {
      failed.push(`${slug}: ${e.message}`);
    }
  }
  return { failed };
}

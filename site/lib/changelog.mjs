// Reads the newest version's section of CHANGELOG.md, which git-cliff writes
// from commit subjects (../cliff.toml).

import { html } from "./html.mjs";

// The groups the page shows. The others (documentation, tests, chores) are
// about the repository, so they stay in the file.
const SHOWN = ["Added", "Fixed", "Changed"];
const BREAKING = "Breaking changes";

/**
 * The newest version's `{ version, date, groups }`, each group
 * `{ id, title, entries }` and each entry `{ scope, text }`. Breaking
 * changes, from any group, come first in a group of their own.
 *
 * The version is the file's own: before a release is tagged,
 * `just site-check` builds a checkout whose version has no section yet.
 */
export function parseChangelog(markdown) {
  const [heading, ...lines] = markdown.split(/^## /m)[1]?.split("\n") ?? [];
  const [, version, date] = heading?.match(/^\[(.+)\] - (\d{4}-\d{2}-\d{2})$/) ?? [];
  if (!version) throw new Error(`CHANGELOG.md doesn't start with a dated version: ${heading}`);
  const groups = new Map([BREAKING, ...SHOWN].map((title) => [title, []]));
  let title;
  for (const line of lines) {
    title = line.match(/^### (.+)/)?.[1] ?? title;
    const entry = line.match(/^- (?:\*\*([^*:]+):\*\* )?(\*\*Breaking:\*\* )?(.+)/);
    if (!entry) continue;
    const [, scope, breaking, text] = entry;
    // Without a scope, the first bold word is "Breaking" itself.
    const unscoped = scope === "Breaking";
    groups.get(breaking || unscoped ? BREAKING : title)?.push({ scope: unscoped ? undefined : scope, text });
  }
  return {
    version,
    date,
    groups: [...groups].filter(([, entries]) => entries.length).map(([title, entries]) => ({ id: title.toLowerCase().replaceAll(" ", "-"), title, entries })),
  };
}

/**
 * An entry's text with its `code` marked up. Nothing else counts as
 * Markdown: a subject can name `Option<T>` or sfx/*.wav without backticks.
 */
export const entryText = (text) => text.split(/`([^`]+)`/).map((part, i) => (i % 2 ? html`<code>${part}</code>` : part));

/**
 * The changelog from `version`'s section on, taken from the first of `files`
 * (their text) that has it. If none does, the first file as it is.
 */
export function changelogFrom(files, version) {
  const heading = `\n## [${version}] `;
  const file = files.find((text) => text.includes(heading));
  return file ? file.slice(file.indexOf(heading)) : files[0];
}

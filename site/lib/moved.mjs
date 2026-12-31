// Keeps the manual's old addresses working after pages and sections moved.
// A web server never sees the part after `#`, so the old page is still there
// and a script on it goes to the section's new page.

import { escape, raw } from "./html.mjs";

/**
 * Finds where each old address leads now. `addresses` maps an old page to its
 * sections' ids, the page's title first; `moves` says where to look for what
 * can't be found by its id. Both are in addresses.mjs. Returns a Map of page
 * to `{ to, sections }`: `to` is the new page of one that went away, and
 * `sections` maps the ids that aren't on the page any more to their address.
 */
export function findMoved(chapters, addresses, moves) {
  const bySlug = new Map(chapters.map((c) => [c.slug, c]));
  const problems = [];
  const used = new Set();

  /** The address `moves` gives for `key`, if it has one. */
  const chosen = (key) => {
    if (!Object.hasOwn(moves, key)) return undefined;
    used.add(key);
    const [slug, id] = moves[key].split("#");
    const chapter = bySlug.get(slug);
    if (!chapter || (id && !chapter.ids.has(id))) problems.push(`${key} moved to ${moves[key]}, which isn't there`);
    return `${slug}.html${id ? `#${id}` : ""}`;
  };

  const moved = new Map();
  for (const [page, [title, ...ids]] of Object.entries(addresses)) {
    const here = bySlug.get(page);
    const to = here ? undefined : chosen(page);
    if (!here && !to) problems.push(`${page}.html`);
    const sections = {};
    // The title's own link opens the page at its top, wherever that is now.
    const titled = chosen(`${page}#${title}`);
    if (titled) sections[title] = titled;
    for (const id of ids) {
      let address = chosen(`${page}#${id}`);
      if (!address) {
        if (here?.ids.has(id)) continue;
        const found = chapters.filter((c) => c.ids.has(id)).map((c) => c.slug);
        if (found.length !== 1) {
          problems.push(`${page}.html#${id}${found.length ? `: in ${found.join(" and ")}` : ""}`);
          continue;
        }
        address = `${found[0]}.html#${id}`;
      }
      // The top of the page it was on: it opens there without help.
      if (address !== `${page}.html`) sections[id] = address;
    }
    if (to || Object.keys(sections).length) moved.set(page, { to, sections });
  }
  for (const key of Object.keys(moves)) if (!used.has(key)) problems.push(`${key} isn't an old address`);
  if (problems.length) throw new Error(`old addresses of the manual without a new place (site/lib/addresses.mjs):\n  ${problems.join("\n  ")}`);
  return moved;
}

/** Where an old address such as "synth.html#samples" leads now. */
export function newAddress(moved, address) {
  const [, page, id] = address.match(/^(.+)\.html(?:#(.*))?$/);
  const { to, sections } = moved.get(page) ?? { sections: {} };
  return (Object.hasOwn(sections, id) ? sections[id] : to) ?? address;
}

/** The script that sends a page's old links on. */
export function forwardScript({ to, sections }) {
  const json = (value) => JSON.stringify(value ?? null).replaceAll("<", "\\u003c");
  return raw(`<script>{
  const to = ${json(to)}, sections = ${json(sections)};
  const go = () => {
    const id = location.hash.slice(1);
    const url = Object.hasOwn(sections, id) ? sections[id] : to;
    if (url) location.replace(url);
  };
  go();
  addEventListener("hashchange", go);
}</script>`);
}

/** The page left at the address of one that went away. */
export const forwardPage = (moved) => `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>This page has moved · Nekomata</title>
<link rel="canonical" href="${escape(moved.to)}">
${forwardScript(moved)}
<meta http-equiv="refresh" content="1; url=${escape(moved.to)}">
</head>
<body><p>This page is now at <a href="${escape(moved.to)}">${escape(moved.to)}</a>.</p></body>
</html>
`;

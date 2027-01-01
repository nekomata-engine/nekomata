// Reads a manual made of chapters: NEKOMATA_MANUAL.md is its contents page,
// and each chapter is a file in manual/. README.md says how the contents page
// is written.

import { posix } from "node:path";
import { Marked } from "marked";
import { raw } from "./html.mjs";
import { makeSlugger, parseCheatsheet, renderer } from "./manual.mjs";
import { findMoved } from "./moved.mjs";

const CONTENTS = "NEKOMATA_MANUAL.md";
const slugOf = (path) => path.match(/^manual\/([^/]+)\.md$/)?.[1];

/** Inline markup as plain text, on one line. */
const plain = (tokens) => tokens.map((t) => (t.tokens ? plain(t.tokens) : t.type === "br" ? " " : t.text)).join("").replace(/\s+/g, " ").trim();

/**
 * Reads the contents page's `##` headings and the chapters listed under them,
 * as `{ title, chapters: [{ slug, title, blurb }] }`. A heading without
 * chapters isn't a group.
 */
function readGroups(tokens, problems) {
  const groups = [];
  const seen = new Set();
  for (const token of tokens) {
    if (token.type === "heading" && token.depth <= 2) groups.push({ title: plain(token.tokens), chapters: [] });
    if (token.type !== "list") continue;
    for (const item of token.items) {
      const [link, ...rest] = item.tokens[0]?.tokens ?? [];
      const slug = link?.type === "link" && slugOf(link.href);
      if (!slug) continue;
      const blurb = plain(rest).match(/^: *(.+)$/)?.[1];
      if (!blurb) problems.push(`${link.href}: needs a description, as in "- [Title](${link.href}): Description."`);
      if (seen.has(slug)) problems.push(`${link.href}: listed twice`);
      seen.add(slug);
      groups.at(-1)?.chapters.push({ slug, title: plain(link.tokens), blurb });
    }
  }
  return groups.filter((g) => g.chapters.length);
}

/**
 * Reads the manual. `contents` is the contents page's text, and `files` a Map
 * of each chapter's name to its text. The rest is the site's own: `extras`
 * maps a chapter to its `games` and `visual` (chapters.mjs), and `addresses`
 * and `moves` are the old addresses (addresses.mjs). Returns the `groups`, all
 * their `chapters`, the `cheatsheet`'s list and `cheatsheetIntro`, what its
 * chapter says above it, `moved` (moved.mjs), and `unknown`, the names in
 * `extras` that no chapter has. The cheatsheet's chapter has `isCheatsheet`: it
 * gets a page of its own.
 */
export function parseChapters(contents, files, { extras = {}, addresses = {}, moves = {} } = {}) {
  const marked = new Marked();
  const problems = [];
  const contentsTokens = marked.lexer(contents);
  const groups = readGroups(contentsTokens, problems);
  const chapters = groups.flatMap((g) => g.chapters);
  const listed = new Map(chapters.map((c) => [c.slug, c]));
  for (const slug of files.keys()) if (!listed.has(slug)) problems.push(`manual/${slug}.md: not listed in ${CONTENTS}`);

  for (const c of chapters) {
    Object.assign(c, extras[c.slug], { isCheatsheet: c.slug === "cheatsheet", ids: new Set(), tokens: [] });
    if (!files.has(c.slug)) {
      problems.push(`manual/${c.slug}.md: no such file`);
      continue;
    }
    const tokens = marked.lexer(files.get(c.slug));
    const slug = makeSlugger();
    const headings = tokens.filter((t) => t.type === "heading");
    for (const t of headings) t.id = slug(t.text.replaceAll("`", ""));
    const [title, ...sections] = headings;
    if (title?.depth !== 1) {
      problems.push(`manual/${c.slug}.md: needs a title, one "# Heading" before its sections`);
      continue;
    }
    // The page shows the title from the contents page in its place. Before it
    // is only the line that says which version wrote the file.
    c.tokens = tokens.slice(tokens.indexOf(title) + 1);
    c.id = title.id;
    c.toc = sections.map((t) => ({ id: t.id, depth: t.depth, text: t.text.replaceAll("`", "") }));
    // The cheatsheet's page is a list to search, with no headings to go to.
    c.ids = new Set(c.isCheatsheet ? [title.id] : headings.map((t) => t.id));
  }

  let from; // the file whose links are being read
  const link = (href) => {
    if (/^([a-z][a-z\d+.-]*:|\/\/)/i.test(href)) return href;
    const [path, id] = href.split("#");
    const file = path ? posix.join(posix.dirname(from), path) : from;
    if (file === CONTENTS) return "index.html";
    const chapter = listed.get(slugOf(file));
    if (!chapter || (id && !chapter.ids.has(id))) problems.push(`${from}: ${href} leads nowhere`);
    return `${slugOf(file)}.html${id ? `#${id}` : ""}`;
  };
  from = CONTENTS;
  marked.walkTokens(contentsTokens, (t) => void (t.type === "link" && link(t.href)));
  marked.use({ renderer: renderer(link) });
  for (const c of chapters) {
    from = `manual/${c.slug}.md`;
    c.body = raw(marked.parser(c.tokens).trim());
  }

  const sheet = chapters.find((c) => c.isCheatsheet);
  from = `manual/${sheet?.slug}.md`;
  const code = sheet?.tokens.find((t) => t.type === "code");
  // What stands above the list says how to read it.
  const intro = sheet?.tokens.slice(0, sheet.tokens.indexOf(code)).filter((t) => t.type !== "html") ?? [];
  if (sheet && !code) problems.push(`${from} needs its list in a code block`);
  if (problems.length) throw new Error(`the manual has mistakes:\n  ${[...new Set(problems)].join("\n  ")}`);
  return {
    groups,
    chapters,
    cheatsheet: code ? parseCheatsheet(code.text) : [],
    cheatsheetIntro: raw(marked.parser(intro).trim()),
    moved: findMoved(chapters, addresses, moves),
    unknown: Object.keys(extras).filter((slug) => !listed.has(slug)),
  };
}

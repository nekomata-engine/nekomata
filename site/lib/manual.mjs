// Turns a single-file NEKOMATA_MANUAL.md into chapters: splits it at its
// headings, groups the sections (chapters.mjs), and renders them with the
// manual's own links and pictures pointing at the site's pages. contents.mjs
// reads a manual that is chapters already, and shares the rendering here.

import { Marked, Renderer } from "marked";
import { highlight } from "../src/highlight.mjs";
import { escape, html, raw } from "./html.mjs";

const PICTURES = "https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/";

/** GitHub's heading anchors, so links written for GitHub keep working. */
export function makeSlugger() {
  const seen = new Map();
  return (text) => {
    const base = text.toLowerCase().trim().replace(/[^\p{L}\p{N}\p{M}\s_-]/gu, "").replace(/\s/g, "-");
    const n = seen.get(base) ?? 0;
    seen.set(base, n + 1);
    return n ? `${base}-${n}` : base;
  };
}

/**
 * Splits the manual at its `##` and `###` headings. Each section is
 * `{ name, depth, parent, tokens }`, `tokens` without the heading itself.
 */
function split(tokens) {
  const slug = makeSlugger();
  const sections = [];
  let parent;
  for (const token of tokens) {
    if (token.type === "heading") token.id = slug(token.text.replaceAll("`", ""));
    if (token.type === "heading" && (token.depth === 2 || token.depth === 3)) {
      const section = { name: token.text, id: token.id, depth: token.depth, tokens: [] };
      if (token.depth === 2) parent = section;
      else section.parent = parent;
      sections.push(section);
    } else {
      sections.at(-1)?.tokens.push(token);
    }
  }
  return sections;
}

/** Groups sections into chapters; see chapters.mjs for the rules. */
function group(sections, groups, leftOut) {
  const named = new Set([...leftOut, ...groups.flatMap((g) => g.chapters.flatMap((c) => c.take))]);
  const collect = (name) => {
    const section = sections.find((s) => s.name === name);
    if (!section) return [];
    return [section, ...sections.filter((s) => s.parent === section && !named.has(s.name))];
  };
  const filled = groups.map((g) => ({
    title: g.title,
    chapters: g.chapters
      .map((c) => ({ ...c, sections: c.take.flatMap(collect) }))
      .filter((c) => c.sections.length),
  }));
  const more = sections
    .filter((s) => s.depth === 2 && !named.has(s.name))
    .map((s) => ({ slug: s.id, title: s.name.replaceAll("`", ""), blurb: "", take: [s.name], sections: collect(s.name) }));
  if (more.length) filled.push({ title: "More", chapters: more });
  return filled.filter((g) => g.chapters.length);
}

/** A project's folder listing, drawn as a tree with its notes alongside. */
function fileTree(code) {
  const rows = code.split("\n").filter((l) => l.trim()).map((line) => {
    const [, indent, name, note] = line.match(/^(\s*)(\S+)(?:\s+--\s*(.*))?/);
    const kind = name.endsWith("/") ? "folder" : name.split(".").at(-1);
    return html`<li style="--depth:${indent.length / 2}"><span class="file" data-kind="${kind}">${name}</span><span>${note}</span></li>`;
  });
  return html`<ul class="tree">${rows}</ul>`;
}

export function codeBlock(code, lang) {
  return html`<div class="code"><button class="copy" type="button">Copy</button><pre><code>${raw(highlight(code, lang))}</code></pre></div>`;
}

/** How the manual's tokens become the site's markup. `link` gives the
    address a link's target has here. */
export const renderer = (link) => ({
  heading(t) {
    return `<h${t.depth} id="${t.id}"><a href="#${t.id}">${this.parser.parseInline(t.tokens)}</a></h${t.depth}>`;
  },
  link(t) {
    return `<a href="${escape(link(t.href))}">${this.parser.parseInline(t.tokens)}</a>`;
  },
  image(t) {
    const src = t.href.startsWith(PICTURES) ? `../images/${t.href.slice(PICTURES.length)}` : t.href;
    return `<img src="${escape(src)}" alt="${escape(t.text)}" loading="lazy">`;
  },
  code(t) {
    if (/^\w+\/\n {2}main\.lua/.test(t.text)) return String(fileTree(t.text));
    return String(codeBlock(t.text, t.lang));
  },
  table(t) {
    const table = Renderer.prototype.table.call(this, t);
    return `<div class="scroll">${table}</div>`;
  },
});

/** Reads a manual that is one file, as releases had it before the chapters. */
export function parseManual(markdown, groups, leftOut) {
  const marked = new Marked();
  const sections = split(marked.lexer(markdown));
  const filled = group(sections, groups, leftOut);
  const chapters = filled.flatMap((g) => g.chapters);

  // Every anchor's new address, so `#samples` finds the Synth chapter.
  const anchors = new Map();
  for (const c of chapters) {
    for (const s of c.sections) {
      anchors.set(s.id, `${c.slug}.html#${s.id}`);
      for (const t of s.tokens) if (t.type === "heading") anchors.set(t.id, `${c.slug}.html#${t.id}`);
    }
  }
  for (const s of sections) {
    if (s.name === "Cheatsheet") anchors.set(s.id, "cheatsheet.html");
    if (s.name === "Examples") anchors.set(s.id, "../play/index.html");
    if (s.name === "Features") anchors.set(s.id, "../index.html");
  }

  const broken = [];
  const link = (href) => {
    if (!href.startsWith("#")) return href;
    const to = anchors.get(href.slice(1));
    if (!to) broken.push(href);
    return to ?? href;
  };

  marked.use({ renderer: renderer(link) });

  for (const c of chapters) {
    // The chapter's own title replaces its first section's heading; the
    // heading's anchor moves to the title.
    c.id = c.sections[0].id;
    c.toc = [];
    c.body = raw(
      c.sections
        .map((s, i) => {
          const heading = i ? [{ type: "heading", depth: 2, id: s.id, text: s.name, tokens: marked.Lexer.lexInline(s.name) }] : [];
          // Inside a chapter, `####` headings sit right under the title.
          const shift = s.depth === 3 && i === 0 ? 2 : 1;
          const body = s.tokens.map((t) => (t.type === "heading" ? { ...t, depth: Math.max(2, t.depth - shift) } : t));
          const all = [...heading, ...body];
          for (const t of all) if (t.type === "heading") c.toc.push({ id: t.id, depth: t.depth, text: t.text.replaceAll("`", "") });
          return marked.parser(all);
        })
        .join("\n"),
    );
  }
  if (broken.length) throw new Error(`the manual links to missing sections: ${[...new Set(broken)].join(", ")}`);

  const sheet = sections.find((s) => s.name === "Cheatsheet")?.tokens.find((t) => t.type === "code");
  return { groups: filled, chapters, cheatsheet: sheet ? parseCheatsheet(sheet.text) : [], moved: new Map(), unknown: [] };
}

/**
 * Reads the cheatsheet's code block into groups of entries. A comment line
 * alone after a blank line titles a group; any other line is an entry, with
 * its trailing comment as the note.
 */
export function parseCheatsheet(code) {
  const groups = [];
  let blank = true;
  for (const line of code.split("\n")) {
    const title = line.match(/^--\s*(.+)$/);
    if (!line.trim()) {
      blank = true;
    } else if (title && blank) {
      groups.push({ title: title[1], entries: [] });
      blank = false;
    } else {
      const [, text, note] = line.match(/^(.*?)(?:\s*--\s*(.*))?$/);
      const entries = groups.at(-1)?.entries;
      // A comment under a title, or carried over from the line above it.
      if (!text.trim() && entries) entries.push({ text: "", note });
      else entries?.push({ text: text.trim(), note });
      blank = false;
    }
  }
  return groups.filter((g) => g.entries.length);
}

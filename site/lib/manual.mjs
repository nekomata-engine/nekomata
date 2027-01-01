// How the manual's Markdown becomes the site's markup, and how its cheatsheet is
// read. contents.mjs reads the chapters with these.

import { Renderer } from "marked";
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

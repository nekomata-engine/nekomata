// Every page's markup. Each function returns a whole document; `prefix` is
// the way back to the site's root, so the site works at any address.

import { REPO } from "./engine.mjs";
import { html, raw } from "./html.mjs";
import { KINDS, LICENSES } from "./community.mjs";
import { codeBlock } from "./manual.mjs";
import { highlight } from "../src/highlight.mjs";
import { VISUALS, soundButton } from "./visuals.mjs";

const NAV = [
  ["manual", "Manual", "manual/index.html"],
  ["play", "Examples", "play/index.html"],
  ["community", "Community", "community/index.html"],
];

function page({ title, description, prefix = "", here, body, version }) {
  const full = title ? `${title} · Nekomata` : "Nekomata, a 2D pixel-art game engine for Lua";
  return `<!DOCTYPE html>\n${html`<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>${full}</title>
<meta name="description" content="${description}">
<meta property="og:title" content="${full}">
<meta property="og:description" content="${description}">
<link rel="icon" href="${prefix}images/icon.png">
<link rel="preload" href="${prefix}fonts/monogram.ttf" as="font" type="font/ttf" crossorigin>
<link rel="stylesheet" href="${prefix}site.css">
<script type="module" src="${prefix}site.js"></script>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="top">
  <a class="logo" href="${prefix}index.html"><img src="${prefix}images/icon.png" alt="" width="32" height="32">Nekomata</a>
  <nav aria-label="Site">
    ${NAV.map(([id, name, href]) => html`<a href="${prefix}${href}"${id === here && raw(' aria-current="page"')}>${name}</a>`)}
    <a href="${REPO}">GitHub</a>
  </nav>
</header>
<main id="main">${body}</main>
<footer class="bottom">
  <div>
    <p>Nekomata ${version} is free and open source, under MIT or Apache-2.0. It began as a fork of <a href="https://github.com/brettchalupa/usagi">usagi</a> by Brett Chalupa.</p>
    <ul>
      <li><a href="${prefix}manual/index.html">Manual</a></li>
      <li><a href="${prefix}manual/cheatsheet.html">Cheatsheet</a></li>
      <li><a href="${REPO}/releases/latest">Downloads</a></li>
      <li><a href="${REPO}/blob/main/CHANGELOG.md">Changelog</a></li>
      <li><a href="${REPO}/issues/new/choose">Report a bug</a></li>
    </ul>
  </div>
</footer>
</body>
</html>`}\n`;
}

/** A game's screen: its picture, and a button that swaps in the real thing. */
function screen(game, prefix, label = "Play") {
  return html`<div class="screen" data-bundle="${prefix}${game.bundle}" data-player="${prefix}engine/player.html" data-title="${game.title}">
    <img src="${prefix}${game.shot}" alt="${game.title}, a screenshot" width="640" height="360">
    <button type="button" class="start">${label}</button>
    ${game.pad && touchPad(game.pad)}
  </div>`;
}

/** Buttons under the screen on touch devices, for a game without its own. */
function touchPad({ arrows, keys }) {
  const button = ({ name, label, code }) => html`<button type="button" tabindex="-1" class="key-${name}" data-key="${code}">${label}</button>`;
  return html`<div class="pad" role="group" aria-label="Touch buttons">
    <div class="arrows">${arrows.map(button)}</div>
    <div class="letters">${keys.map(button)}</div>
  </div>`;
}

/** A screen beside its source, which can be edited and run again. */
function playground(game, prefix) {
  return html`<div class="playground">
    <div class="stage">
      ${screen(game, prefix)}
      <div class="bar">
        <button type="button" data-do="run">Run</button>
        <button type="button" data-do="stop">Stop</button>
        <button type="button" data-do="full">Full screen</button>
        <button type="button" data-do="reset">Undo edits</button>
        <button type="button" data-do="link">Copy link</button>
      </div>
      <p class="hint">Edit the code and press Run, or Ctrl+Enter. Click the game to give it the keyboard; Esc opens its pause menu.</p>
      <pre class="log" hidden></pre>
    </div>
    <div class="editor">
      <div class="tabs" role="tablist"><button type="button" role="tab" aria-selected="true">${game.source.name}</button></div>
      <div class="edit"><pre aria-hidden="true"><code>${raw(highlight(game.source.text, game.source.name.split(".").at(-1)))}</code></pre></div>
    </div>
  </div>`;
}

const card = (game, prefix) => html`<li><a class="card" href="${prefix}${game.page}">
  <img src="${prefix}${game.shot}" alt="" loading="lazy" width="320" height="180"><b>${game.title}</b><span>${game.blurb}</span></a></li>`;

const install = (id, name, command, on) => html`<div class="install"${!on && raw(" hidden")} id="install-${id}" data-name="${name}">${codeBlock(command, "sh")}</div>`;

export function homePage({ hero, demo, sounds, examples, items, version }) {
  // One of each kind that has a picture.
  const picks = KINDS.map((k) => items.find((i) => i.kind.id === k.id)).filter((i) => i && !i.sound).slice(0, 5);
  return page({
    version,
    description: "Make 2D pixel-art games in Lua: live reload, a synth and editors built in, and one command to export to desktop, web and Android.",
    body: html`
<section class="hero">
  <div class="wrap">
    <div class="pitch">
      <h1>Make <span>pixel-art</span> games in Lua</h1>
      <p>Save a file and the running game picks it up. When it's fun, one command exports it to Linux, macOS, Windows, the web and Android.</p>
      <div class="installer">
        <div class="tabs" role="tablist">
          <button type="button" role="tab" aria-selected="true" data-tab="install-unix">Linux, macOS</button>
          <button type="button" role="tab" aria-selected="false" data-tab="install-windows">Windows</button>
        </div>
        ${install("unix", "Linux, macOS", `curl -fsSL ${REPO}/raw/main/scripts/install.sh | sh`, true)}
        ${install("windows", "Windows", `irm ${REPO}/raw/main/scripts/install.ps1 | iex`, false)}
      </div>
      <p><a class="button" href="manual/getting-started.html">Get started</a> <a class="button quiet" href="play/index.html">Try the examples</a></p>
    </div>
    <div class="frame">${screen(hero, "", "Play Rooftops")}</div>
  </div>
  <div class="street" role="presentation"></div>
</section>

<section class="wrap">
  <h2>Change a line and run it</h2>
  <p class="lead">This is the real engine, in your browser. On your machine it's quicker still: <code>nekomata dev</code> reloads code, sprites and sounds as you save them, and your game keeps its state.</p>
  ${playground(demo, "")}
</section>

<section class="field">
  <div class="wrap split">
    <div>
      <h2>A synth, not a folder of samples</h2>
      <p>More than twenty synthesis models, ported from Mutable Instruments Plaits, play your effects and songs. Shape an instrument in the tools window, or write it as a small Lua table. Your own .wav and .ogg files play too.</p>
      <p><a href="manual/synth.html">Hear every factory sound</a></p>
    </div>
    <div class="sounds big">${sounds.map((s) => soundButton(s, ""))}</div>
  </div>
</section>

<section class="wrap">
  <h2>The tools come with it</h2>
  <p class="lead">Run <code>nekomata tools</code> beside your game. Each edit is saved as plain Lua, and the running game picks it up.</p>
  <div class="shelf">
    <figure><img src="images/tools.png" alt="The song editor: five tracks of chains with an overview of the whole song" loading="lazy"><figcaption><b>Songs</b> Arrange phrases in chains, on up to eight tracks.</figcaption></figure>
    <figure><img src="images/instruments.png" alt="The instrument editor: a part's envelope and knobs" loading="lazy"><figcaption><b>Instruments</b> Turn knobs and play it on your keyboard.</figcaption></figure>
    <figure><img src="images/anim.png" alt="The animation editor: timelines of a cat's sprites" loading="lazy"><figcaption><b>Animations</b> Lay sprites on a timeline and tag events.</figcaption></figure>
  </div>
</section>

<section class="wrap split">
  <div>
    <h2>The dull parts are done</h2>
    <dl class="facts">
      <dt>Pause menu</dt><dd>Volume, full screen, and keys and pads your players can remap.</dd>
      <dt>Saves</dt><dd>Hand <code>neko.save</code> a table. Get it back with <code>neko.load</code>.</dd>
      <dt>Game feel</dt><dd>Hitstop, screen shake, flash and slow-mo, one call each.</dd>
      <dt>Limits that help</dt><dd>320×180, a 16×16 sprite grid and 16 colors, all changeable.</dd>
    </dl>
  </div>
  <figure class="frame"><img src="images/menu.png" alt="The built-in pause menu: Continue, Settings, Clear Save Data, Reset Game, Quit" loading="lazy"></figure>
</section>

<section class="wrap">
  <h2>Play the examples</h2>
  <ul class="cards">${examples.map((g) => card(g, ""))}</ul>
  <p><a href="play/index.html">All the examples</a></p>
</section>

<section class="field">
  <div class="wrap">
    <h2>Take something, leave something</h2>
    <p class="lead">Snippets, libraries, sounds, tunes, palettes and sprite sheets to use in your own games. Everything runs on the page before you copy it.</p>
    <ul class="cards items">${picks.map((i) => itemCard(i, ""))}</ul>
    <p><a href="community/index.html">Browse the community shelf</a></p>
  </div>
</section>

<section class="wrap split">
  <div>
    <h2>Is it for you?</h2>
    <p>Yes, if you want to try an idea tonight, if you're new to making games, if you've hit Pico-8's token limit, or if Love2D asks for more setup than you'd like.</p>
  </div>
  <div class="aside">
    <h3>When to pick something else</h3>
    <p>It isn't a fantasy console, and it isn't built for touch-first phone games, VR, or large polished productions.</p>
  </div>
</section>`,
  });
}

export function manualIndex({ groups, version }) {
  return page({
    title: "Manual",
    description: "The Nekomata manual: drawing, input, sound, tools and export, with examples to play on the page.",
    prefix: "../",
    here: "manual",
    version,
    body: html`<div class="wrap">
  <h1>Manual</h1>
  <p class="lead">For Nekomata ${version}. Chapters with a picture have something to play. Looking for one function? The <a href="cheatsheet.html">cheatsheet</a> lists them all.</p>
  ${groups.map((g) => html`<section><h2>${g.title}</h2><ul class="cards chapters">
    ${g.chapters.map((c) => html`<li><a class="card" href="${c.slug}.html">${c.games[0] ? html`<img src="../${c.games[0].shot}" alt="" loading="lazy" width="320" height="180">` : html`<span class="blank" aria-hidden="true">${c.title}</span>`}
      <b>${c.title}</b><span>${c.blurb}</span></a></li>`)}
  </ul></section>`)}
</div>`,
  });
}

const sidebar = (groups, here) => html`<details class="contents" open><summary>Contents</summary><nav aria-label="Manual">
  <a href="cheatsheet.html"${here === "cheatsheet" && raw(' aria-current="page"')}>Cheatsheet</a>
  ${groups.map((g) => html`<h2>${g.title}</h2>${g.chapters.map((c) => html`<a href="${c.slug}.html"${c.slug === here && raw(' aria-current="page"')}>${c.title}</a>`)}`)}
</nav></details>`;

export function chapterPage({ chapter, groups, next, sounds, version }) {
  const toc = chapter.toc.filter((t) => t.depth === 2);
  return page({
    title: chapter.title,
    description: chapter.blurb || `${chapter.title}, from the Nekomata manual.`,
    prefix: "../",
    here: "manual",
    version,
    body: html`<div class="wrap manual">
  ${sidebar(groups, chapter.slug)}
  <article>
    <h1 id="${chapter.id}">${chapter.title}</h1>
    ${chapter.blurb && html`<p class="lead">${chapter.blurb}</p>`}
    ${toc.length > 1 && html`<nav class="toc" aria-label="On this page">${toc.map((t) => html`<a href="#${t.id}">${t.text}</a>`)}</nav>`}
    ${chapter.visual && VISUALS[chapter.visual]({ sounds, prefix: "../" })}
    ${chapter.games.length > 0 && html`<aside class="try"><h2>Play with it</h2><ul class="cards small">${chapter.games.map((g) => card(g, "../"))}</ul></aside>`}
    <div class="prose">${chapter.body}</div>
    ${next && html`<p class="next"><a class="button" href="${next.slug}.html">Next: ${next.title}</a></p>`}
  </article>
</div>`,
  });
}

export function cheatsheetPage({ cheatsheet, groups, version }) {
  return page({
    title: "Cheatsheet",
    description: "Every function and constant of the Nekomata Lua API on one searchable page.",
    prefix: "../",
    here: "manual",
    version,
    body: html`<div class="wrap manual">
  ${sidebar(groups, "cheatsheet")}
  <article class="sheet">
    <h1 id="cheatsheet">Cheatsheet</h1>
    <label class="search">Find a function <input type="search" id="sheet-search" placeholder="shake, spr, camera…" autocomplete="off"></label>
    <p id="sheet-none" hidden>Nothing by that name.</p>
    ${cheatsheet.map((g) => html`<section><h2>${g.title}</h2><dl>
      ${g.entries.map((e) => html`<div>${e.text && html`<dt><code>${raw(highlight(e.text, "lua"))}</code></dt>`}${e.note && html`<dd>${e.note}</dd>`}</div>`)}
    </dl></section>`)}
  </article>
</div>`,
  });
}

export function examplesIndex({ groups, version }) {
  return page({
    title: "Examples",
    description: "Play Nekomata's examples in the browser, and change their code as they run.",
    prefix: "../",
    here: "play",
    version,
    body: html`<div class="wrap">
  <h1>Examples</h1>
  <p class="lead">Each one opens beside its code. Change something and run it again.</p>
  ${groups.map((g) => html`<section><h2>${g.title}</h2><ul class="cards">${g.games.map((e) => card(e, "../"))}</ul></section>`)}
</div>`,
  });
}

export function examplePage({ game, version }) {
  return page({
    title: game.title,
    description: game.blurb || `${game.title}, a Nekomata example to play and edit.`,
    prefix: "../",
    here: "play",
    version,
    body: html`<div class="wrap">
  <p class="crumb"><a href="index.html">Examples</a></p>
  <h1>${game.title}</h1>
  <p class="lead">${game.blurb} <a href="${REPO}/tree/v${version}/examples/${game.path}">See it on GitHub</a></p>
  ${playground(game, "../")}
</div>`,
  });
}

const strip = (colors) => html`<span class="strip" aria-hidden="true">${colors.map((c) => html`<i style="--c:#${c}"></i>`)}</span>`;

/** An item in a list: its picture, colors or waveform, and what it is. */
function itemCard(item, prefix) {
  const picture = item.sheet
    ? html`<span class="tilebox"><img src="${prefix}${item.sheet.src}" alt="" loading="lazy"></span>`
    : item.sound
      ? null
      : html`<img src="${prefix}${item.shot}" alt="" loading="lazy" width="320" height="180">`;
  return html`<li data-kind="${item.kind.id}" data-text="${[item.title, item.author, item.description, ...item.tags].join(" ").toLowerCase()}">
    ${item.sound && soundButton({ ...item.sound, title: "Listen" }, prefix)}
    <a class="card" href="${prefix}${item.page}">${picture}${item.colors && strip(item.colors)}
    <b>${item.title}</b><span>${item.kind.one} by ${item.author}</span></a></li>`;
}

const SHARE = `${REPO}/issues/new?template=community_item.yml`;
const GUIDE = `${REPO}/blob/main/site/community/README.md`;

export function communityIndex({ items, version }) {
  const kinds = KINDS.map((k) => ({ ...k, items: items.filter((i) => i.kind.id === k.id) })).filter((k) => k.items.length);
  return page({
    title: "Community",
    description: "Snippets, libraries, sound effects, tunes, palettes and sprite sheets for Nekomata games.",
    prefix: "../",
    here: "community",
    version,
    body: html`<div class="wrap">
  <h1>Community</h1>
  <p class="lead">Things to use in your game. Play them here, take the files, and check the license on each.</p>
  <div class="filters">
    <label class="search">Search <input type="search" id="item-search" placeholder="jump, night, loop…" autocomplete="off"></label>
    <div class="chips" role="group" aria-label="Kind">
      <button type="button" aria-pressed="true" data-filter="">Everything</button>
      ${kinds.map((k) => html`<button type="button" aria-pressed="false" data-filter="${k.id}">${k.title}</button>`)}
    </div>
  </div>
  <p id="item-none" hidden>Nothing matches. Maybe it's yours to make?</p>
  ${kinds.map((k) => html`<section class="kind"><h2>${k.title}</h2><p>${k.blurb}</p><ul class="cards items">${k.items.map((i) => itemCard(i, "../"))}</ul></section>`)}
</div>
<section class="field" id="share">
  <div class="wrap">
    <h2>Share yours</h2>
    <div class="split">
      <div><h3>With a form</h3><p>Fill in a GitHub issue and drop your files on it. A maintainer adds it to the shelf with your name on it.</p><p><a class="button" href="${SHARE}">Open the form</a></p></div>
      <div><h3>With a pull request</h3><p>Add a folder with your files and a short <code>item.json</code>. The checks tell you if something's missing.</p><p><a class="button quiet" href="${GUIDE}">Read how</a></p></div>
    </div>
  </div>
</section>`,
  });
}

export function itemPage({ item, version }) {
  const { kind } = item;
  const use = {
    snippets: html`<p>Copy the parts you need into your game.</p>`,
    libraries: html`<p>Copy ${item.library?.map((f, i) => html`${i ? ", " : ""}<code>${f}</code>`)} into your project, then <code>require</code> it.</p>`,
    sounds: item.instrument
      ? html`<p>Save it as <code>instruments/${item.instrument.name}</code> and play it:</p>${codeBlock(`synth.sfx(require("instruments.${item.instrument.name.replace(/\.lua$/, "")}"))`, "lua")}`
      : html`<p>Put the .wav in your project's <code>sfx/</code> folder.</p>`,
    tunes: html`<p>Copy its folders into your project, then:</p>${codeBlock(`local tune = song.compile(require("songs.${item.song}"))\nsong.play(tune)`, "lua")}`,
    palettes: html`<p>Put <code>palette.png</code> beside your <code>main.lua</code>. The first 16 colors take the <code>gfx.COLOR_</code> names.</p>`,
    spritesheets: html`<p>Save it as <code>sprites.png</code> beside your <code>main.lua</code>. The numbers are what <code>gfx.spr</code> takes.</p>`,
  }[kind.id];

  const show = item.sheet
    ? html`<div class="sheetview" style="--cols:${item.sheet.cols};--w:${item.sheet.width}"><img src="../../${item.sheet.src}" alt="${item.title}, the whole sheet">
        <ol>${Array.from({ length: item.sheet.cols * item.sheet.rows }, (_, i) => html`<li>${i + 1}</li>`)}</ol></div>`
    : item.sound
      ? html`<div class="sounds one">${soundButton({ ...item.sound, title: "Listen" }, "../../")}</div>${item.instrument && codeBlock(item.instrument.text, "lua")}`
      : kind.id === "snippets" || kind.id === "libraries"
        ? playground(item.game, "../../")
        : html`<div class="frame">${screen(item.game, "../../", item.colors ? "See it on Rooftops" : "Listen")}</div>`;

  const swatches = item.colors && html`<ul class="swatches">${item.colors.map((c, i) => html`<li><button type="button" class="swatch" data-copy="#${c}" style="--c:#${c}"><span class="chip"></span><span>${i + 1} #${c}</span></button></li>`)}</ul>`;
  const side = html`<div class="about">
    <h2>Use it</h2>${use}
    <p><a class="button" href="../../${item.zip}" download>Download .zip</a></p>
    <dl class="facts">
      <dt>By</dt><dd>${item.url ? html`<a href="${item.url}" rel="nofollow ugc">${item.author}</a>` : item.author}</dd>
      <dt>License</dt><dd><a href="${LICENSES[item.license]}">${item.license}</a></dd>
      ${item.tags.length > 0 && html`<dt>Tags</dt><dd>${item.tags.join(", ")}</dd>`}
      <dt>Files</dt><dd><a href="${REPO}/tree/main/site/community/${item.id}">On GitHub</a></dd>
    </dl>
  </div>`;
  const wide = kind.id === "snippets" || kind.id === "libraries";
  return page({
    title: item.title,
    description: item.description,
    prefix: "../../",
    here: "community",
    version,
    body: html`<div class="wrap">
  <p class="crumb"><a href="../index.html">Community</a> / ${kind.title}</p>
  <h1>${item.title}</h1>
  <p class="lead">${item.description}</p>
  ${wide ? html`${show}${side}` : html`<div class="split item"><div>${show}${swatches}</div>${side}</div>`}
</div>`,
  });
}

export function notFoundPage({ version, base }) {
  return page({
    title: "Not here",
    description: "This page doesn't exist.",
    prefix: base,
    version,
    body: html`<div class="wrap"><h1>Nothing here</h1><p class="lead">The page moved, or never was. Try the <a href="${base}manual/index.html">manual</a> or the <a href="${base}play/index.html">examples</a>.</p></div>`,
  });
}

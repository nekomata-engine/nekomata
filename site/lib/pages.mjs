// Every page's markup. Each function returns a whole document; `prefix` is
// the way back to the site's root, so the site works at any address.

import { REPO } from "./engine.mjs";
import { entryText } from "./changelog.mjs";
import { html, raw } from "./html.mjs";
import { KINDS, LICENSES } from "./community.mjs";
import { DEVICES } from "./cover.mjs";
import { codeBlock } from "./manual.mjs";
import { forwardScript } from "./moved.mjs";
import { highlight } from "../src/highlight.mjs";
import { VISUALS, soundButton } from "./visuals.mjs";

const NAV = [
  ["manual", "Manual", "manual/index.html"],
  ["play", "Examples", "play/index.html"],
  ["games", "Games", "community/index.html#games"],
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
<link rel="icon" href="${prefix}images/cat-ginger.png">
<link rel="preload" href="${prefix}fonts/monogram.ttf" as="font" type="font/ttf" crossorigin>
<link rel="stylesheet" href="${prefix}site.css">
<script type="module" src="${prefix}site.js"></script>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="top">
  <a class="logo" href="${prefix}index.html"><img src="${prefix}images/cat-ginger.png" alt="" width="32" height="32">Nekomata</a>
  <nav aria-label="Site">
    ${NAV.map(([id, name, href]) => html`<a href="${prefix}${href}"${id === here && raw(' aria-current="page"')}>${name}</a>`)}
    <a href="${REPO}">GitHub</a>
  </nav>
</header>
<main id="main">${body}</main>
<footer class="bottom">
  <div>
    <p>Nekomata ${version} is open source (MIT or Apache-2.0). It started as a fork of <a href="https://github.com/brettchalupa/usagi">usagi</a> by Brett Chalupa.</p>
    <ul>
      <li><a href="${prefix}manual/index.html">Manual</a></li>
      <li><a href="${prefix}manual/cheatsheet.html">Cheatsheet</a></li>
      <li><a href="${REPO}/releases/latest">Downloads</a></li>
      <li><a href="${prefix}changelog.html">Changelog</a></li>
      <li><a href="${REPO}/issues/new/choose">Report a bug</a></li>
    </ul>
  </div>
</footer>
</body>
</html>`}\n`;
}

/** A game's screen: its picture or its cover, and a button that swaps in the
    real thing. */
function screen(game, prefix, label = "Play", cover) {
  const start = html`<button type="button" class="start">${label}</button>`;
  return html`<div class="screen" data-bundle="${prefix}${game.bundle}" data-player="${prefix}${game.player}" data-title="${game.title}">
    ${cover ? cover(start) : html`<img src="${prefix}${game.shot}" alt="${game.title}, a screenshot" width="640" height="360">
    ${start}`}
    ${game.pad && touchPad(game.pad)}
  </div>`;
}

const coverStyle = ({ cover }) => `--paper:${cover.background};--accent:${cover.accent};--text:${cover.text}`;

/** What a community game shows before it starts: its title, what it is and
    how to play it, in its own colors. `start` is the play button. */
const cover = (item, prefix) => (start) => html`<div class="cover" style="${coverStyle(item)}">
    <img src="${prefix}${item.cover.picture}" alt="">
    <div><h1>${item.title}</h1><p>${item.description}</p></div>
    <div class="go">${start}</div>
    ${DEVICES.filter((d) => item.cover.controls[d]).map((d) => html`<ul class="controls for-${d}" aria-label="Controls, ${d}">${item.cover.controls[d].map(([input, action]) => html`<li><kbd>${input}</kbd> ${action}</li>`)}</ul>`)}
  </div>`;

const pauseIcon = (label) => html`<svg viewBox="0 0 10 10" width="20" height="20" role="img" aria-label="${label}"><path d="M1 0h3v10H1zM6 0h3v10H6z" fill="currentColor"/></svg>`;

/** The guessed buttons, which touch devices show: under the picture, or over
    it. The pause button is missing in a game without the pause menu. */
function touchPad({ arrows, keys, pause }) {
  const press = (kind, code, label) => html`<button type="button" tabindex="-1" class="${kind}" data-key="${code}">${label}</button>`;
  const button = ({ name, label, code }) => press(`key-${name}`, code, label);
  return html`<div class="pad" role="group" aria-label="Touch buttons">
    <div class="arrows">${arrows.map(button)}</div>
    ${pause && press("pause", pause.code, pauseIcon(pause.label))}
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
      <p class="hint">Press Run or Ctrl+Enter to run your changes. Click the game to use the keyboard. Esc opens the pause menu.</p>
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

/** A picture of each scene of an item's demo. `link` is the page they open, if any. */
const sceneCards = (scenes, prefix, link) => html`<ul class="cards three">${scenes.map((s) => {
  const inside = html`<img src="${prefix}${s.shot}" alt="${s.alt}" loading="lazy" width="320" height="180"><b>${s.title}</b><span>${s.text}</span>`;
  return html`<li>${link ? html`<a class="card" href="${prefix}${link}">${inside}</a>` : html`<div class="card">${inside}</div>`}</li>`;
})}</ul>`;

const install = (id, name, command, on) => html`<div class="install"${!on && raw(" hidden")} id="install-${id}" data-name="${name}">${codeBlock(command, "sh")}</div>`;

export function homePage({ hero, demo, sounds, examples, items, about3d, version }) {
  // One of each kind that has a picture and can be used in a game.
  const picks = KINDS.map((k) => items.find((i) => i.kind.id === k.id)).filter((i) => i && !i.sound && i.kind.id !== "games").slice(0, 5);
  const poly3d = items.find((i) => i.id === "libraries/poly3d");
  // Rooftops already plays at the top of the page.
  const games = items.filter((i) => i.kind.id === "games" && i.id !== "games/rooftops").slice(0, 4);
  return page({
    version,
    description: "A small 2D engine for pixel-art games in Lua, with live reload, a built-in synth and export to desktop, web and Android.",
    body: html`
<section class="hero">
  <div class="wrap">
    <div class="pitch">
      <h1>Make <span>pixel-art</span> games in Lua</h1>
      <p>Nekomata is a small 2D engine for prototyping games. Code, sprites and sounds reload when you save, and one command exports the game to Linux, macOS, Windows, web and Android.</p>
      <div class="installer">
        <div class="tabs" role="tablist">
          <button type="button" role="tab" aria-selected="true" data-tab="install-unix">Linux, macOS</button>
          <button type="button" role="tab" aria-selected="false" data-tab="install-windows">Windows</button>
        </div>
        ${install("unix", "Linux, macOS", `curl -fsSL ${REPO}/raw/main/scripts/install.sh | sh`, true)}
        ${install("windows", "Windows", `irm ${REPO}/raw/main/scripts/install.ps1 | iex`, false)}
      </div>
      <p><a class="button" href="manual/getting-started.html">Get started</a> <a class="button quiet" href="play/index.html">Try the examples</a> <a class="button quiet" href="community/index.html#games">Play the games</a></p>
    </div>
    <div class="frame">${screen(hero, "", "Play Rooftops")}</div>
  </div>
  <div class="street" role="presentation"></div>
</section>

${games.length > 0 && html`<section class="wrap" id="games">
  <h2>Games made with Nekomata</h2>
  <p class="lead">These are full games. You can play them in the browser and read their source.</p>
  <ul class="cards">${games.map((i) => itemCard(i, ""))}</ul>
  <p><a href="community/index.html#games">See all the games</a></p>
</section>`}

${poly3d && html`<section class="wrap" id="scenes-3d">
  <h2>Simple 3D</h2>
  <p class="lead">Nekomata is a 2D engine, but it can also draw simple 3D scenes. These three use poly3d, a library in one Lua file that you can copy into your game. They are all in one demo, which you can play in the browser. Press K in the demo, or touch button 2, to go to the next scene.</p>
  ${sceneCards(poly3d.demo.scenes, "", poly3d.page)}
  <p><a href="${about3d}">Read about 3D in the manual</a></p>
</section>`}

<section class="wrap">
  <h2>Try it here</h2>
  <p class="lead">The engine runs in this page: edit the code and press Run. On your computer, <code>nekomata dev</code> reloads the game when you save a file, without losing its state.</p>
  ${playground(demo, "")}
</section>

<section class="field">
  <div class="wrap split">
    <div>
      <h2>Built-in synth</h2>
      <p>You can make sound effects and songs without audio files. The synth has over 20 models ported from Mutable Instruments Plaits. You can edit instruments in the tools window or write them as Lua tables. It also plays .wav and .ogg files.</p>
      <p><a href="manual/synth.html">Listen to all the factory sounds</a></p>
    </div>
    <div class="sounds big">${sounds.map((s) => soundButton(s, ""))}</div>
  </div>
</section>

<section class="wrap">
  <h2>Tools</h2>
  <p class="lead"><code>nekomata tools</code> opens a window with the editors. They save Lua files, and the running game reloads them.</p>
  <div class="shelf">
    <figure><img src="images/tools.png" alt="The song editor: five tracks of chains with an overview of the whole song" loading="lazy"><figcaption><b>Songs</b> Up to eight tracks, with phrases grouped in chains.</figcaption></figure>
    <figure><img src="images/instruments.png" alt="The instrument editor: a part's envelope and knobs" loading="lazy"><figcaption><b>Instruments</b> Edit a sound with knobs and play it with the keyboard.</figcaption></figure>
    <figure><img src="images/anim.png" alt="The animation editor: timelines of a cat's sprites" loading="lazy"><figcaption><b>Animations</b> Put sprites on a timeline and add event tags.</figcaption></figure>
  </div>
</section>

<section class="wrap split">
  <div>
    <h2>Also included</h2>
    <dl class="facts">
      <dt>Pause menu</dt><dd>Volume, fullscreen, and remapping for keyboard and gamepad.</dd>
      <dt>Saves</dt><dd><code>neko.save</code> saves a Lua table and <code>neko.load</code> loads it.</dd>
      <dt>Effects</dt><dd>Functions for hitstop, screen shake, flash and slow-mo.</dd>
      <dt>Defaults</dt><dd>320×180 screen, 16×16 sprites and 16 colors. You can change all of them.</dd>
    </dl>
  </div>
  <figure class="frame"><img src="images/menu.png" alt="The built-in pause menu: Continue, Settings, Clear Save Data, Reset Game, Quit" loading="lazy"></figure>
</section>

<section class="wrap">
  <h2>Examples</h2>
  <ul class="cards">${examples.map((g) => card(g, ""))}</ul>
  <p><a href="play/index.html">See all the examples</a></p>
</section>

<section class="field">
  <div class="wrap">
    <h2>Community</h2>
    <p class="lead">Games to play, and snippets, libraries, sounds, tunes, palettes and sprite sheets you can use in your own. You can also share yours.</p>
    <ul class="cards items">${picks.map((i) => itemCard(i, ""))}</ul>
    <p><a href="community/index.html">See everything</a></p>
  </div>
</section>

<section class="wrap split">
  <div>
    <h2>Who it's for</h2>
    <p>It's for prototyping 2D pixel-art games quickly. It's also a good fit if you're new to game programming, if you've hit Pico-8's token limit, or if you want something simpler than Love2D.</p>
  </div>
  <div class="aside">
    <h3>What it's not for</h3>
    <p>It's not a fantasy console. I wouldn't use it for touch-first mobile games, VR, or medium to large polished games.</p>
  </div>
</section>`,
  });
}

export function manualIndex({ groups, version }) {
  return page({
    title: "Manual",
    description: "The Nekomata manual, with examples you can play in the browser.",
    prefix: "../",
    here: "manual",
    version,
    body: html`<div class="wrap">
  <h1>Manual</h1>
  <p class="lead">This is the manual for Nekomata ${version}. Chapters with a picture have examples you can play. The <a href="cheatsheet.html">cheatsheet</a> lists all the functions.</p>
  ${groups.map((g) => html`<section><h2>${g.title}</h2><ul class="cards chapters">
    ${g.chapters.map((c) => html`<li><a class="card" href="${c.slug}.html">${c.games[0] ? html`<img src="../${c.games[0].shot}" alt="" loading="lazy" width="320" height="180">` : html`<span class="blank" aria-hidden="true">${c.title}</span>`}
      <b>${c.title}</b><span>${c.blurb}</span></a></li>`)}
  </ul></section>`)}
</div>`,
  });
}

const hasCheatsheet = (groups) => groups.some((g) => g.chapters.some((c) => c.isCheatsheet));

// The cheatsheet comes first, unless the manual lists it as a chapter.
const sidebar = (groups, here) => html`<details class="contents" open><summary>Contents</summary><nav aria-label="Manual">
  ${!hasCheatsheet(groups) && html`<a href="cheatsheet.html"${here === "cheatsheet" && raw(' aria-current="page"')}>Cheatsheet</a>`}
  ${groups.map((g) => html`<h2>${g.title}</h2>${g.chapters.map((c) => html`<a href="${c.slug}.html"${c.slug === here && raw(' aria-current="page"')}>${c.title}</a>`)}`)}
</nav></details>`;

export function chapterPage({ chapter, groups, next, moved, sounds, version }) {
  const toc = chapter.toc.filter((t) => t.depth === 2);
  return page({
    title: chapter.title,
    description: chapter.blurb || `${chapter.title}, from the Nekomata manual.`,
    prefix: "../",
    here: "manual",
    version,
    body: html`<div class="wrap manual">
  ${sidebar(groups, chapter.slug)}${moved && forwardScript(moved)}
  <article>
    <h1 id="${chapter.id}">${chapter.title}</h1>
    ${chapter.blurb && html`<p class="lead">${chapter.blurb}</p>`}
    ${toc.length > 1 && html`<nav class="toc" aria-label="On this page">${toc.map((t) => html`<a href="#${t.id}">${t.text}</a>`)}</nav>`}
    ${chapter.visual && VISUALS[chapter.visual]({ sounds, prefix: "../" })}
    ${chapter.games.length > 0 && html`<aside class="try"><h2>Examples</h2><ul class="cards small">${chapter.games.map((g) => card(g, "../"))}</ul></aside>`}
    <div class="prose">${chapter.body}</div>
    ${next && html`<p class="next"><a class="button" href="${next.slug}.html">Next: ${next.title}</a></p>`}
  </article>
</div>`,
  });
}

export function cheatsheetPage({ cheatsheet, cheatsheetIntro, groups, version }) {
  return page({
    title: "Cheatsheet",
    description: "All the functions and constants of the Nekomata Lua API.",
    prefix: "../",
    here: "manual",
    version,
    body: html`<div class="wrap manual">
  ${sidebar(groups, "cheatsheet")}
  <article class="sheet">
    <h1 id="cheatsheet">Cheatsheet</h1>
    ${cheatsheetIntro && html`<div class="prose">${cheatsheetIntro}</div>`}
    <label class="search">Find a function <input type="search" id="sheet-search" placeholder="shake, spr, camera…" autocomplete="off"></label>
    <p id="sheet-none" hidden>No results.</p>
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
    description: "Nekomata examples you can play and edit in the browser.",
    prefix: "../",
    here: "play",
    version,
    body: html`<div class="wrap">
  <h1>Examples</h1>
  <p class="lead">Open an example to play it. You can edit its code and run it again.</p>
  ${groups.map((g) => html`<section><h2>${g.title}</h2><ul class="cards">${g.games.map((e) => card(e, "../"))}</ul></section>`)}
</div>`,
  });
}

export function examplePage({ game, version }) {
  return page({
    title: game.title,
    description: game.blurb || `${game.title}, a Nekomata example.`,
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
      : item.cover
        ? html`<span class="poster" style="${coverStyle(item)}"><img src="${prefix}${item.cover.picture}" alt="" loading="lazy"><em aria-hidden="true">${item.title}</em></span>`
        : html`<img src="${prefix}${item.shot}" alt="" loading="lazy" width="320" height="180">`;
  return html`<li data-kind="${item.kind.id}" data-text="${[item.title, item.author, item.description, ...item.tags].join(" ").toLowerCase()}">
    ${item.sound && soundButton({ ...item.sound, title: "Listen" }, prefix)}
    <a class="card" href="${prefix}${item.page}">${picture}${item.colors && strip(item.colors)}
    <b>${item.title}</b><span>${item.kind.one} by ${item.author}</span></a></li>`;
}

const SHARE = `${REPO}/issues/new?template=community_item.yml`;
const SHARE_GAME = `${REPO}/issues/new?template=community_game.yml`;
const GUIDE = `${REPO}/blob/main/site/community/README.md`;

export function communityIndex({ items, version }) {
  const kinds = KINDS.map((k) => ({ ...k, items: items.filter((i) => i.kind.id === k.id) })).filter((k) => k.items.length);
  return page({
    title: "Community",
    description: "Games made with Nekomata, and snippets, libraries, sound effects, tunes, palettes and sprite sheets to use in yours.",
    prefix: "../",
    here: "community",
    version,
    body: html`<div class="wrap">
  <h1>Community</h1>
  <p class="lead">Games made with Nekomata, and code, sounds and art you can use in your own. Each one has its own license, so check it before you use it.</p>
  <div class="filters">
    <label class="search">Search <input type="search" id="item-search" placeholder="jump, night, loop…" autocomplete="off"></label>
    <div class="chips" role="group" aria-label="Kind">
      <button type="button" aria-pressed="true" data-filter="">Everything</button>
      ${kinds.map((k) => html`<button type="button" aria-pressed="false" data-filter="${k.id}">${k.title}</button>`)}
    </div>
  </div>
  <p id="item-none" hidden>No results.</p>
  ${kinds.map((k) => html`<section class="kind" id="${k.id}"><h2>${k.title}</h2><p>${k.blurb}</p><ul class="cards items">${k.items.map((i) => itemCard(i, "../"))}</ul></section>`)}
</div>
<section class="field" id="share">
  <div class="wrap">
    <h2>Share yours</h2>
    <div class="split">
      <div><h3>With a form</h3><p>Open a GitHub issue with the form and attach your files. I'll add them to the site with your name.</p><p>For a full game, give me the address of its public repository instead.</p><p><a class="button" href="${SHARE}">Open the form</a> <a class="button quiet" href="${SHARE_GAME}">Share a game</a></p></div>
      <div><h3>With a pull request</h3><p>Add a folder with your files and an <code>item.json</code>. A game's repository goes in as a submodule. The checks will tell you if something is missing.</p><p><a class="button quiet" href="${GUIDE}">Read the guide</a></p></div>
    </div>
  </div>
</section>`,
  });
}

const credit = (item) => html`<dt>By</dt><dd>${item.url ? html`<a href="${item.url}" rel="nofollow ugc">${item.author}</a>` : item.author}</dd>`;
const tagList = (item) => item.tags.length > 0 && html`<dt>Tags</dt><dd>${item.tags.join(", ")}</dd>`;

function gamePage({ item, version }) {
  return page({
    title: item.title,
    description: item.description,
    prefix: "../../",
    here: "games",
    version,
    body: html`<div class="wrap">
  <p class="crumb"><a href="../index.html">Community</a> / <a href="../index.html#games">${item.kind.title}</a>${item.cover && html` / ${item.title}`}</p>
  ${!item.cover && html`<h1>${item.title}</h1>
  <p class="lead">${item.description}</p>`}
  <div class="theater">
    ${screen(item.game, "../../", "Play", item.cover && cover(item, "../../"))}
    <div class="bar">
      <button type="button" data-do="full">Full screen</button>
      <button type="button" data-do="stop">Stop</button>
    </div>
    <pre class="log" hidden></pre>
  </div>
  <div class="about">
    <dl class="facts">
      ${credit(item)}
      <dt>Source</dt><dd><a href="${item.repo}" rel="nofollow ugc">${item.repo.replace(/^https:\/\/|\.git$/g, "")}</a></dd>
      <dt>License</dt><dd>${item.license}</dd>
      ${tagList(item)}
      <dt>Engine</dt><dd>Nekomata ${item.engine}</dd>
    </dl>
  </div>
</div>`,
  });
}

export function itemPage({ item, version }) {
  if (item.kind.id === "games") return gamePage({ item, version });
  const { kind } = item;
  const use = {
    snippets: html`<p>Copy the parts you need into your game.</p>`,
    libraries: html`<p>Copy ${item.library?.map((f, i) => html`${i ? ", " : ""}<code>${f}</code>`)} into your project, then <code>require</code> it.</p>`,
    sounds: item.instrument
      ? html`<p>Save it as <code>instruments/${item.instrument.name}</code> and play it:</p>${codeBlock(`synth.sfx(require("instruments.${item.instrument.name.replace(/\.lua$/, "")}"))`, "lua")}`
      : html`<p>Put the .wav in your project's <code>sfx/</code> folder.</p>`,
    tunes: html`<p>Copy the folders into your project, then:</p>${codeBlock(`local tune = song.compile(require("songs.${item.song}"))\nsong.play(tune)`, "lua")}`,
    palettes: html`<p>Put <code>palette.png</code> next to your <code>main.lua</code>. The <code>gfx.COLOR_</code> constants will use its first 16 colors.</p>`,
    spritesheets: html`<p>Save it as <code>sprites.png</code> next to your <code>main.lua</code>. The numbers are the sprite indexes for <code>gfx.spr</code>.</p>`,
  }[kind.id];

  const show = item.sheet
    ? html`<div class="sheetview" style="--cols:${item.sheet.cols};--w:${item.sheet.width}"><img src="../../${item.sheet.src}" alt="${item.title}, the whole sheet">
        <ol>${Array.from({ length: item.sheet.cols * item.sheet.rows }, (_, i) => html`<li>${i + 1}</li>`)}</ol></div>`
    : item.sound
      ? html`<div class="sounds one">${soundButton({ ...item.sound, title: "Listen" }, "../../")}</div>${item.instrument && codeBlock(item.instrument.text, "lua")}`
      : kind.id === "snippets" || kind.id === "libraries"
        ? playground(item.game, "../../")
        : html`<div class="frame">${screen(item.game, "../../", item.colors ? "Try it in Rooftops" : "Listen")}</div>`;

  const swatches = item.colors && html`<ul class="swatches">${item.colors.map((c, i) => html`<li><button type="button" class="swatch" data-copy="#${c}" style="--c:#${c}"><span class="chip"></span><span>${i + 1} #${c}</span></button></li>`)}</ul>`;
  const side = html`<div class="about">
    <h2>Use it</h2>${use}
    <p><a class="button" href="../../${item.zip}" download>Download .zip</a></p>
    <dl class="facts">
      ${credit(item)}
      <dt>License</dt><dd><a href="${LICENSES[item.license]}">${item.license}</a></dd>
      ${tagList(item)}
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
  ${wide && item.demo && html`<p>${item.demo.text}</p>`}
  ${wide ? html`${show}${item.demo && sceneCards(item.demo.scenes, "../../")}${side}` : html`<div class="split item"><div>${show}${swatches}</div>${side}</div>`}
</div>`,
  });
}

/** The newest release's changes. The older versions' are on GitHub. */
export function changelogPage({ changelog, version }) {
  const { date, groups } = changelog;
  const day = new Date(date).toLocaleDateString("en-US", { dateStyle: "long", timeZone: "UTC" });
  return page({
    title: "Changelog",
    description: `What changed in Nekomata ${changelog.version}.`,
    version,
    body: html`<div class="wrap">
  <h1>Changelog</h1>
  <p class="lead">These are the changes in Nekomata ${changelog.version}, released on <time datetime="${date}">${day}</time>. The older versions are in <a href="${REPO}/blob/main/CHANGELOG.md">the full changelog on GitHub</a>.</p>
  <nav class="toc" aria-label="On this page">${groups.map((g) => html`<a href="#${g.id}">${g.title} (${g.entries.length})</a>`)}</nav>
  <div class="prose">${groups.map((g) => html`<h2 id="${g.id}"><a href="#${g.id}">${g.title}</a></h2>
  <ul>${g.entries.map((e) => html`<li>${e.scope && html`<b>${entryText(e.scope)}:</b> `}${entryText(e.text)}</li>`)}</ul>`)}</div>
</div>`,
  });
}

export function notFoundPage({ version, base }) {
  return page({
    title: "Page not found",
    description: "This page doesn't exist.",
    prefix: base,
    version,
    body: html`<div class="wrap"><h1>Page not found</h1><p class="lead">This page doesn't exist. Try the <a href="${base}manual/index.html">manual</a> or the <a href="${base}play/index.html">examples</a>.</p></div>`,
  });
}

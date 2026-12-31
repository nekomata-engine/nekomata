// Runs games on the page: a screen that swaps its picture for the engine,
// and an editor that changes a bundle's text files before it runs.

import { readBundle, writeBundle } from "./bundle.mjs";
import { highlight } from "./highlight.mjs";
import { byTabOrder } from "./tab-order.mjs";

const EDITABLE = /\.(lua|fs|json|csv|txt)$/;
// What the engine prints on every start; anything else is worth showing.
const ROUTINE = /^(INFO|DEBUG|TRACE|WARNING): |^\[nekomata\] (nekomata v|display:)/;

let running; // the one screen with a game in it, playing or paused

/** A phone: its main pointer is a finger, and its screen is small. A game
    fills the window there, and going back pauses it. */
const onPhone = () => matchMedia("(pointer: coarse)").matches && Math.min(screen.width, screen.height) < 600;

const inFullScreen = () => document.fullscreenElement ?? document.webkitFullscreenElement;
const canFullScreen = () => document.fullscreenEnabled ?? document.webkitFullscreenEnabled ?? false;
const leaveFullScreen = () => (document.exitFullscreen ?? document.webkitExitFullscreen).call(document);

class Screen {
  constructor(el) {
    this.el = el;
    this.onLine = () => {};
    /** Starts the game from the beginning. A playground runs its edits instead. */
    this.start = () => this.play();
    this.button = el.querySelector(".start");
    this.label = this.button.textContent;
    this.button.addEventListener("click", () => (this.paused ? this.resume() : this.start()));
    const pad = el.querySelector(".pad");
    if (pad) this.watchPad(pad);
  }

  /** Presses a pad button's key while a finger is on it. Fingers can slide
      from one button to the next. */
  watchPad(pad) {
    const fingers = new Map(); // pointer id to the button under it
    const move = (id, button) => {
      const before = fingers.get(id);
      if (button === before) return;
      if (button) fingers.set(id, button);
      else fingers.delete(id);
      const held = [...fingers.values()];
      if (before && !held.includes(before)) this.press(before, false);
      if (button && held.filter((b) => b === button).length === 1) this.press(button, true);
    };
    const under = (e) => {
      const button = document.elementFromPoint(e.clientX, e.clientY)?.closest("[data-key]");
      return pad.contains(button) ? button : undefined;
    };
    this.releasePad = () => [...fingers.keys()].forEach((id) => move(id));
    pad.addEventListener("pointerdown", (e) => move(e.pointerId, under(e)));
    pad.addEventListener("pointermove", (e) => {
      if (!fingers.has(e.pointerId)) return;
      const button = under(e);
      // Only a finger that lands on the pause button presses it, as in the engine.
      if (button && !button.matches(".pause")) move(e.pointerId, button);
    });
    for (const end of ["pointerup", "pointercancel"]) addEventListener(end, (e) => move(e.pointerId));
    // Keeps the browser from selecting, zooming or taking the game's focus.
    for (const start of ["touchstart", "mousedown", "contextmenu"]) pad.addEventListener(start, (e) => e.preventDefault(), { passive: false });
  }

  press(button, down) {
    button.classList.toggle("down", down);
    if (this.el.classList.contains("started")) this.frame.contentWindow.pressKey(Number(button.dataset.key), down);
  }

  async bundle() {
    this.bytes ??= await fetch(this.el.dataset.bundle).then((r) => {
      if (!r.ok) throw new Error(`The game didn't load (${r.status})`);
      return r.arrayBuffer();
    });
    return new Uint8Array(this.bytes);
  }

  /** Starts the game, or starts it over. `bundle` replaces the page's own. */
  async play(bundle) {
    if (running && running !== this) running.stop();
    this.end();
    running = this;
    if (onPhone()) this.fillWindow();
    this.el.classList.add("on");
    const frame = document.createElement("iframe");
    this.frame = frame;
    frame.title = this.el.dataset.title;
    frame.allow = "autoplay; fullscreen; gamepad";
    frame.src = this.el.dataset.player;
    try {
      const bytes = bundle ?? (await this.bundle());
      if (this.frame !== frame) return; // stopped or restarted meanwhile
      this.pending = bytes;
      this.el.append(frame);
    } catch (e) {
      this.stop();
      this.onLine(e.message);
    }
  }

  /** Ends the game and shows its picture. */
  stop() {
    this.end();
    if (!this.away) return;
    this.showPage();
    history.back();
  }

  end() {
    this.lift?.abort();
    this.frame?.remove();
    this.frame = undefined;
    this.paused = false;
    this.button.textContent = this.label;
    this.el.classList.remove("on", "started");
    if (running === this) running = undefined;
  }

  /** Covers the page with the game, and adds the step in the browser's
      history that "back" undoes. */
  fillWindow() {
    if (this.away) return;
    // The browser would scroll a turned phone to the wrong place.
    history.scrollRestoration = "manual";
    this.away = { y: scrollY, width: innerWidth };
    this.el.classList.add("fills");
    if (!history.state?.game) history.pushState({ game: true }, "");
  }

  /** Shows the page again, where it was. After a turn of the phone, that
      place is another part of the page, so it shows the button to continue. */
  showPage() {
    const { y, width } = this.away;
    this.away = undefined;
    this.el.classList.remove("fills");
    if (innerWidth === width) scrollTo(0, y);
    else this.button.scrollIntoView({ block: "center" });
    requestAnimationFrame(() => (history.scrollRestoration = "auto"));
  }

  /** Returns to the page. The game waits for "Continue", unless it was
      still loading. */
  leave() {
    if (!this.el.classList.contains("started")) this.end();
    else {
      this.releasePad?.();
      this.lift?.abort();
      this.frame.contentWindow.pauseGame();
      this.paused = true;
      this.button.textContent = "Continue";
      this.el.classList.remove("on", "started");
    }
    this.showPage();
  }

  /** Goes on with a paused game. */
  resume() {
    this.paused = false;
    this.el.classList.add("on", "started");
    this.fillWindow();
    this.frame.focus({ preventScroll: true });
    this.frame.contentWindow.resumeGame();
  }

  /** Shows the game in the browser's full screen, and starts it if needed. */
  fullScreen() {
    if (this.paused) this.resume();
    else if (!this.frame) this.start();
    this.enlarge();
  }

  /** Puts the game and its buttons in the browser's full screen. */
  enlarge() {
    (this.el.requestFullscreen ?? this.el.webkitRequestFullscreen)?.call(this.el);
  }

  /** What the Fullscreen option in the game's pause menu does. */
  toggleFullScreen() {
    this.lift?.abort();
    if (inFullScreen()) return void leaveFullScreen();
    if (navigator.userActivation?.isActive ?? true) return this.enlarge();
    // The browser wants a gesture, and a touch counts as one when the finger
    // lifts. The engine acts when it lands.
    this.lift = new AbortController();
    const once = { capture: true, signal: this.lift.signal };
    for (const page of [window, this.frame.contentWindow]) {
      page.addEventListener("pointerup", () => {
        this.lift.abort();
        this.enlarge();
      }, once);
    }
  }

  hear(message) {
    if (message.ready) {
      // Before the game starts: later, this would take the canvas's focus,
      // and the engine freezes a game without it.
      this.frame.focus({ preventScroll: true });
      this.frame.contentWindow.postMessage({ bundle: this.pending }, location.origin);
    }
    if (message.started) this.el.classList.add("started");
    if (message.fullScreen && !this.paused) this.toggleFullScreen();
    if (message.line && !ROUTINE.test(message.line)) this.onLine(message.line);
  }
}

addEventListener("message", (e) => {
  if (e.origin === location.origin && running?.frame && e.source === running.frame.contentWindow) running.hear(e.data);
});

// Back, and forward again, between the page and the game that fills the window.
addEventListener("popstate", () => {
  if (history.state?.game) {
    if (running?.paused) running.resume();
    else if (!running?.away) history.back(); // the game has ended
  } else if (running?.away) {
    // Android's "back" only leaves full screen. Where it also goes back in
    // the history, this makes up for it.
    if (inFullScreen()) {
      leaveFullScreen();
      history.forward();
    } else running.leave();
  }
});

const pack = async (text) => {
  const stream = new Blob([text]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  const bytes = new Uint8Array(await new Response(stream).arrayBuffer());
  let binary = "";
  for (const b of bytes) binary += String.fromCharCode(b);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
};
const unpack = (packed) => {
  const binary = atob(packed.replaceAll("-", "+").replaceAll("_", "/"));
  const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  return new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate-raw"))).text();
};

/** Shows what a game prints in `log`, the last 40 lines of it. */
const logTo = (log) => (line) => {
  log.hidden = false;
  log.textContent = `${log.textContent}${line}\n`.split("\n").slice(-40).join("\n");
  log.scrollTop = log.scrollHeight;
};

class Playground {
  constructor(el, screen) {
    this.screen = screen;
    this.tabs = el.querySelector(".editor .tabs");
    this.code = el.querySelector(".edit code");
    this.log = el.querySelector(".log");
    this.edits = new Map(); // file name to its changed text

    this.area = document.createElement("textarea");
    Object.assign(this.area, { spellcheck: false, autocapitalize: "off", autocomplete: "off", value: this.code.textContent });
    this.area.setAttribute("aria-label", "Code");
    el.querySelector(".edit").append(this.area);
    this.area.addEventListener("input", () => this.changed());
    this.area.addEventListener("keydown", (e) => this.key(e));

    const actions = { run: () => this.run(), stop: () => screen.stop(), full: () => screen.fullScreen(), reset: () => this.reset(), link: (b) => this.link(b) };
    el.querySelector(".bar").addEventListener("click", (e) => actions[e.target.dataset.do]?.(e.target));
    screen.onLine = logTo(this.log);
    // The play button on the picture runs the edited code too.
    screen.start = () => this.run();

    this.name = "main.lua";
    this.ready = this.load();
    this.ready.catch((e) => screen.onLine(e.message));
  }

  async load() {
    this.files = readBundle(await this.screen.bundle());
    const names = [...this.files.keys()].filter((n) => EDITABLE.test(n)).sort(byTabOrder);
    this.tabs.replaceChildren(
      ...names.map((name) => {
        const tab = document.createElement("button");
        Object.assign(tab, { type: "button", textContent: name });
        tab.setAttribute("role", "tab");
        tab.setAttribute("aria-selected", name === this.name);
        tab.addEventListener("click", () => this.open(name));
        return tab;
      }),
    );
    const shared = location.hash.match(/^#code=(.+)/)?.[1];
    if (shared) await this.openShared(shared);
  }

  async openShared(packed) {
    try {
      for (const [name, text] of Object.entries(JSON.parse(await unpack(packed)))) {
        if (this.files.has(name) && EDITABLE.test(name)) this.edits.set(name, String(text));
      }
      this.open(this.edits.keys().next().value ?? this.name);
      this.screen.onLine("The code in this link is different from the original. Read it before you press Run.");
    } catch {
      this.screen.onLine("I couldn't read the code in this link, so this is the original.");
    }
  }

  original(name) {
    return new TextDecoder().decode(this.files.get(name));
  }

  open(name) {
    this.name = name;
    for (const tab of this.tabs.children) tab.setAttribute("aria-selected", tab.textContent === name);
    this.area.value = this.edits.get(name) ?? this.original(name);
    this.paint();
    this.area.parentElement.scrollTo(0, 0);
  }

  paint() {
    // A last empty line takes no height in a <pre> without this.
    this.code.innerHTML = `${highlight(this.area.value, this.name.split(".").at(-1))}\n`;
  }

  changed() {
    this.edits.set(this.name, this.area.value);
    this.paint();
  }

  key(e) {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      this.run();
    } else if (e.key === "Enter") {
      // Keep the line's indent.
      const line = this.area.value.slice(0, this.area.selectionStart).split("\n").at(-1);
      e.preventDefault();
      this.insert(`\n${line.match(/^\s*/)[0]}`);
    } else if (e.key === "Tab" && !e.shiftKey && !this.escaped) {
      e.preventDefault();
      this.insert("  ");
    }
    // Escape, then Tab, leaves the editor by keyboard.
    this.escaped = e.key === "Escape";
  }

  insert(text) {
    // execCommand keeps the browser's undo history; setRangeText doesn't.
    if (document.execCommand("insertText", false, text)) return;
    this.area.setRangeText(text, this.area.selectionStart, this.area.selectionEnd, "end");
    this.changed();
  }

  async run() {
    try {
      await this.ready;
    } catch {
      return; // already in the log
    }
    this.log.textContent = "";
    this.log.hidden = true;
    const files = new Map(this.files);
    for (const [name, text] of this.edits) files.set(name, new TextEncoder().encode(text));
    await this.screen.play(writeBundle(files));
  }

  async reset() {
    await this.ready;
    this.edits.clear();
    this.open(this.name);
    if (location.hash.startsWith("#code=")) history.replaceState(null, "", location.pathname);
  }

  async link(button) {
    const url = new URL(location.href);
    url.hash = this.edits.size ? `code=${await pack(JSON.stringify(Object.fromEntries(this.edits)))}` : "";
    await copyText(url.href, button);
  }
}

export async function copyText(text, button) {
  const label = (button.label ??= button.textContent);
  try {
    await navigator.clipboard.writeText(text);
    button.textContent = "Copied";
  } catch {
    button.textContent = "Couldn't copy";
  }
  clearTimeout(button.timer);
  button.timer = setTimeout(() => (button.textContent = label), 1500);
}

export function startScreens() {
  // Also shows the pads on a laptop with a touch screen, once it's used.
  addEventListener("touchstart", () => document.documentElement.classList.add("touch"), { once: true, passive: true });
  // A page that was reloaded during a game starts without it.
  if (history.state?.game) history.back();
  if (!canFullScreen()) for (const button of document.querySelectorAll('[data-do="full"]')) button.hidden = true;
  for (const el of document.querySelectorAll(".screen")) {
    const screen = new Screen(el);
    const around = el.closest(".playground");
    if (around) new Playground(around, screen);
    const theater = el.closest(".theater");
    if (theater) {
      screen.onLine = logTo(theater.querySelector(".log"));
      theater.querySelector('[data-do="full"]').addEventListener("click", () => screen.fullScreen());
      theater.querySelector('[data-do="stop"]').addEventListener("click", () => screen.stop());
    }
  }
}

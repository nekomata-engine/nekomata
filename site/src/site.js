import { copyText, startScreens } from "./playground.mjs";

startScreens();

// --- Copy buttons ---

document.addEventListener("click", (e) => {
  const button = e.target.closest(".copy");
  if (button) copyText(button.nextElementSibling.textContent, button);
  const swatch = e.target.closest(".swatch");
  if (swatch) copyText(swatch.dataset.copy, swatch.lastElementChild);
});

// --- Tabs that show one of several panels (the install commands) ---

for (const tabs of document.querySelectorAll(".installer .tabs")) {
  const all = [...tabs.children];
  const pick = (tab) => {
    for (const t of all) {
      t.setAttribute("aria-selected", t === tab);
      document.getElementById(t.dataset.tab).hidden = t !== tab;
    }
  };
  for (const tab of all) tab.addEventListener("click", () => pick(tab));
  if (/Windows/.test(navigator.userAgent)) pick(all.find((t) => t.dataset.tab === "install-windows"));
}

// --- Sounds ---

const audio = new Audio();
let playing;
const quiet = () => {
  playing?.classList.remove("playing");
  playing = undefined;
};
audio.addEventListener("ended", quiet);
document.addEventListener("click", async (e) => {
  const button = e.target.closest(".sound");
  if (!button) return;
  const again = button === playing;
  audio.pause();
  quiet();
  if (again) return;
  playing = button;
  button.classList.add("playing");
  audio.src = button.dataset.sound;
  try {
    await audio.play();
  } catch (error) {
    // Pressing another sound aborts this one, which is fine.
    if (error.name !== "AbortError") quiet();
  }
});

// --- Room for the menu ---

// Anchors and the manual's contents keep clear of it. Large text on a phone
// can give it a second row.
const menu = document.querySelector(".top");
new ResizeObserver(() => {
  const { position, top } = getComputedStyle(menu);
  const covers = position === "sticky" ? menu.offsetHeight + parseFloat(top) : 0;
  document.documentElement.style.setProperty("--menu", `${covers}px`);
}).observe(menu);

// --- A game's controls, for the gamepad that is in use ---

addEventListener("gamepadconnected", () => document.documentElement.classList.add("has-gamepad"));
addEventListener("gamepaddisconnected", () => {
  if (!navigator.getGamepads().some(Boolean)) document.documentElement.classList.remove("has-gamepad");
});

// --- The community shelf's search and kinds ---

const itemSearch = document.getElementById("item-search");
if (itemSearch) {
  const chips = [...document.querySelectorAll("[data-filter]")];
  const update = () => {
    const kind = chips.find((c) => c.getAttribute("aria-pressed") === "true").dataset.filter;
    const words = itemSearch.value.toLowerCase().split(/\s+/).filter(Boolean);
    let any = false;
    for (const section of document.querySelectorAll(".kind")) {
      let shown = 0;
      for (const item of section.querySelectorAll("[data-kind]")) {
        const match = (!kind || item.dataset.kind === kind) && words.every((w) => item.dataset.text.includes(w));
        item.hidden = !match;
        shown += match;
      }
      section.hidden = !shown;
      any ||= shown > 0;
    }
    document.getElementById("item-none").hidden = any;
  };
  const pick = (chip) => {
    for (const c of chips) c.setAttribute("aria-pressed", c === chip);
    update();
  };
  for (const chip of chips) chip.addEventListener("click", () => pick(chip));
  // The menu's Games link has nowhere to go while a search hides the games.
  document.querySelector('.top a[href$="#games"]').addEventListener("click", () => {
    itemSearch.value = "";
    pick(chips[0]);
  });
  itemSearch.addEventListener("input", update);
  update(); // the browser may have kept the last search
}

// --- The cheatsheet's search ---

const sheetSearch = document.getElementById("sheet-search");
if (sheetSearch) {
  const update = () => {
    const query = sheetSearch.value.toLowerCase().trim();
    let any = false;
    for (const section of document.querySelectorAll(".sheet section")) {
      const whole = section.querySelector("h2").textContent.toLowerCase().includes(query);
      let shown = 0;
      for (const entry of section.querySelectorAll("dl > div")) {
        const match = whole || entry.textContent.toLowerCase().includes(query);
        entry.hidden = !match;
        shown += match;
      }
      section.hidden = !shown;
      any ||= shown > 0;
    }
    document.getElementById("sheet-none").hidden = any;
  };
  sheetSearch.addEventListener("input", update);
  update();
}

// The contents start closed on a phone, where they'd push the chapter down.
const contents = document.querySelector(".contents");
if (contents && matchMedia("(max-width: 900px)").matches) contents.open = false;

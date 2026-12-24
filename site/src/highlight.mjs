// A small syntax highlighter for the languages the site shows. Runs at build
// time for the manual and in the browser for the playground's editor, so both
// look the same. Returns HTML; everything it's given is escaped.

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

const LUA_KEYWORDS =
  "and|break|do|else|elseif|end|false|for|function|global|goto|if|in|local|nil|not|or|repeat|return|then|true|until|while";
const ENGINE = "gfx|input|sfx|synth|song|music|neko|effect|util|anim";

// Each rule is [class, pattern]; the first that matches at a position wins.
const RULES = {
  lua: [
    ["c", /--\[\[[\s\S]*?\]\]|--[^\n]*/],
    ["s", /"(?:\\[\s\S]|[^"\\\n])*"|'(?:\\[\s\S]|[^'\\\n])*'|\[\[[\s\S]*?\]\]/],
    ["n", /\b(?:0x[\da-fA-F]+|\d+(?:\.\d+)?(?:[eE][-+]?\d+)?)\b/],
    ["e", new RegExp(`\\b(?:${ENGINE})(?=\\.)`)],
    ["k", new RegExp(`\\b(?:${LUA_KEYWORDS})\\b`)],
    ["f", /\b_(?:init|update|draw|config)\b/],
    ["", /[A-Za-z_]\w*/],
  ],
  sh: [
    ["c", /(?<=^|\s)#[^\n]*/],
    ["s", /"[^"\n]*"|'[^'\n]*'/],
    ["e", /\bnekomata\b/],
    ["", /[\w./-]+/],
  ],
  json: [
    ["s", /"(?:\\.|[^"\\\n])*"/],
    ["n", /-?\b\d+(?:\.\d+)?\b/],
    ["k", /\b(?:true|false|null)\b/],
  ],
  glsl: [
    ["c", /\/\/[^\n]*|\/\*[\s\S]*?\*\//],
    ["n", /\b\d+(?:\.\d*)?\b/],
    ["k", /\b(?:void|float|int|bool|vec[234]|mat[234]|sampler2D|uniform|in|out|varying|precision|mediump|if|else|for|return|const)\b/],
    ["", /[A-Za-z_]\w*/],
  ],
};
const ALIASES = { bash: "sh", powershell: "sh", console: "sh", fs: "glsl" };

const COMPILED = Object.fromEntries(
  Object.entries(RULES).map(([lang, rules]) => [
    lang,
    { names: rules.map(([name]) => name), re: new RegExp(rules.map(([, re]) => `(${re.source})`).join("|"), "gm") },
  ]),
);

export function highlight(code, lang) {
  const rule = COMPILED[ALIASES[lang] ?? lang];
  if (!rule) return esc(code);
  let out = "";
  let at = 0;
  for (const m of code.matchAll(rule.re)) {
    const name = rule.names[m.slice(1).findIndex((g) => g !== undefined)];
    out += esc(code.slice(at, m.index));
    out += name ? `<span class="t-${name}">${esc(m[0])}</span>` : esc(m[0]);
    at = m.index + m[0].length;
  }
  return out + esc(code.slice(at));
}

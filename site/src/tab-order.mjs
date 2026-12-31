// The order of the files in the playground's editor.

// What the tools window writes: sounds and art edits, not code to read.
const TOOL_FILE = /^(instruments|songs|sends|sprites|palette)\/|^sends\.lua$/;

const rank = (name) => {
  if (name === "main.lua") return 0;
  if (TOOL_FILE.test(name)) return 3;
  return name.includes("/") ? 2 : 1;
};

/** Sorts file names: main.lua, the code beside it, the code in folders, then
    what the tools window writes. */
export const byTabOrder = (a, b) => rank(a) - rank(b) || a.localeCompare(b);

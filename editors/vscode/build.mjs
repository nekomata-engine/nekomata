// Fills dist/ with what the plug-in is packaged from: its code in one file,
// the completion snippets, and the licenses of all of it.

import { copyFileSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { build } from "esbuild";

process.chdir(import.meta.dirname);
rmSync("dist", { recursive: true, force: true });

const { metafile } = await build({
  entryPoints: ["src/extension.ts"],
  outfile: "dist/extension.js",
  bundle: true,
  platform: "node",
  format: "cjs",
  target: "node20",
  external: ["vscode"],
  minify: true,
  metafile: true,
});

copyFileSync("../snippets/lua.json", "dist/snippets.json");

const packages = new Set(
  Object.keys(metafile.inputs).flatMap((file) => file.match(/^.*node_modules\/(?:@[^/]+\/)?[^/]+/)?.[0] ?? []),
);
const licenses = [
  "Nekomata for VS Code is licensed under MIT or Apache-2.0, at your option.",
  readFileSync("../../LICENSE-MIT", "utf8"),
  readFileSync("../../LICENSE-APACHE", "utf8"),
];
for (const folder of [...packages].sort()) {
  const { name, version } = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
  const file = readdirSync(folder).find((file) => /^licen[cs]e/i.test(file));
  if (!file) throw new Error(`${name} has no license file`);
  licenses.push(`It includes ${name} ${version}:`, readFileSync(join(folder, file), "utf8"));
}
writeFileSync("dist/LICENSE.txt", licenses.map((text) => text.trim()).join(`\n\n${"-".repeat(80)}\n\n`) + "\n");

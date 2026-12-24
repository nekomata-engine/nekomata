// Writes forward/: one small page for each page of dist/, that sends old
// nekomata-engine.github.io/nekomata/ links on to the site's address.
// site.yml publishes it from this repository. Run after `npm run build`.

import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { SITE } from "./lib/engine.mjs";

const HOME = "https://nekomata-engine.github.io/";
const OUT = join(SITE, "forward");

const page = (to, script) => `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Nekomata has moved</title>
<link rel="canonical" href="${to}">
<script>${script}</script>
<meta http-equiv="refresh" content="1; url=${to}">
</head>
<body><p>This page is now at <a href="${to}">${to}</a>.</p></body>
</html>
`;

rmSync(OUT, { recursive: true, force: true });
const pages = readdirSync(join(SITE, "dist"), { recursive: true }).filter((f) => f.endsWith(".html") && f !== "404.html" && !f.startsWith("engine"));
for (const path of pages) {
  const file = join(OUT, path);
  mkdirSync(dirname(file), { recursive: true });
  const to = HOME + path.replace(/(^|\/)index\.html$/, "$1");
  // The script keeps the part after #, which holds shared code.
  writeFileSync(file, page(to, `location.replace(${JSON.stringify(to)} + location.hash)`));
}
// Everything else: pictures, downloads, and pages added since.
writeFileSync(join(OUT, "404.html"), page(HOME, `location.replace(location.pathname.replace(/^\\/nekomata\\//, "/") + location.hash)`));
console.log(`${pages.length} pages forward to ${HOME}`);

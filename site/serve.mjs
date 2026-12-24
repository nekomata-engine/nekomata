// Serves dist/ for local viewing: `npm run serve`, or a port of your choice
// with `PORT=4000 npm run serve`.

import { createReadStream, existsSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("dist", import.meta.url));
const TYPES = {
  ".html": "text/html; charset=utf-8", ".css": "text/css", ".js": "text/javascript", ".mjs": "text/javascript",
  ".wasm": "application/wasm", ".png": "image/png", ".gif": "image/gif", ".wav": "audio/wav", ".woff2": "font/woff2", ".ttf": "font/ttf",
};

export function serve(port) {
  const server = createServer((req, res) => {
    let file = join(ROOT, normalize(decodeURIComponent(new URL(req.url, "http://localhost").pathname)));
    if (existsSync(file) && statSync(file).isDirectory()) file = join(file, "index.html");
    const found = existsSync(file);
    res.writeHead(found ? 200 : 404, { "content-type": TYPES[extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
    if (found) createReadStream(file).pipe(res);
    else res.end("not found");
  });
  return new Promise((done) => server.listen(port, "127.0.0.1", () => done(server)));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const port = Number(process.env.PORT ?? 3536);
  await serve(port);
  console.log(`http://localhost:${port}`);
}

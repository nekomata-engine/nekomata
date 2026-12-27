// The WebSocket server the net smoke game talks to: it sends every message
// back as it came, text as text and binary as binary.
// Usage: node echo.mjs <port>
import { WebSocketServer } from "ws";

const port = Number(process.argv[2]);

new WebSocketServer({ host: "127.0.0.1", port }, () =>
  console.log(`echoing on ws://127.0.0.1:${port}`),
).on("connection", (client) => {
  client.on("message", (data, binary) => client.send(data, { binary }));
  client.on("error", (err) => console.error(`echo: ${err}`));
});

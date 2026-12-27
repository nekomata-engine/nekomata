// Web smoke test for connections: net-game talks to the echo server through
// the browser's WebSocket, floods it with empty messages, then fails to reach a
// server that isn't there. Run it with `just web-smoke`; see DEVELOPING.md.
import { expect, test } from "@playwright/test";

/** Runs net-game and expects it to print `lines`, and nothing to go wrong. */
async function expectLines(page, lines) {
  const game_lines = [];
  const problems = [];
  page.on("console", (msg) => {
    const text = msg.text();
    if (text.startsWith("net: ")) game_lines.push(text.slice("net: ".length));
    if (/abort|unreachable executed|\[nekomata\].*error/i.test(text)) problems.push(text);
  });
  page.on("pageerror", (err) => problems.push(String(err)));

  await page.addInitScript(() => {
    window.NEKOMATA_BUNDLE_URL = "net.neko";
  });
  await page.goto("/");
  const start = page.locator("#start");
  await expect(start).toBeEnabled({ timeout: 30_000 });
  await start.click();

  await expect
    .poll(() => [...game_lines, ...problems], { timeout: 20_000 })
    .toEqual(lines);
}

test("a game talks to a server, and outlives one it can't reach", async ({ page }) => {
  await expectLines(page, [
    "echo: open",
    "echo: text came back",
    "echo: binary came back",
    "echo: close 3000 'séen' clean",
    "flood: open",
    "flood: error more than 16 MiB of sent messages were waiting for the network, " +
      "counting 64 bytes more for each; send less, or less often",
    "flood: close nil '' unclean",
    expect.stringMatching(/^unreachable: error can't connect to ws:\/\/127\.0\.0\.1:3538\/?: \S/),
    "unreachable: close nil '' unclean",
    "still running",
  ]);
});

// What a page's Content Security Policy blocks fails at once, too. Chromium
// then fires `error` and no `close`.
test("a game hears that the page doesn't let it connect", async ({ page }) => {
  await page.route("/", async (route) => {
    const response = await route.fetch();
    const headers = { ...response.headers(), "content-security-policy": "connect-src 'self'" };
    await route.fulfill({ response, headers });
  });
  await expectLines(page, [
    expect.stringMatching(/^echo: error can't connect to ws:\/\/127\.0\.0\.1:3537\/?: \S/),
    "echo: close nil '' unclean",
    expect.stringMatching(/^unreachable: error can't connect to ws:\/\/127\.0\.0\.1:3538\/?: \S/),
    "unreachable: close nil '' unclean",
    "still running",
  ]);
});

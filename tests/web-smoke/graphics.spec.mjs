// Web smoke test for the picture: the engine draws through WebGL 2, and a
// player whose browser doesn't have it is told so. Run it with
// `just web-smoke`; see DEVELOPING.md.
import { expect, test } from "@playwright/test";

/** Loads the page and clicks the shell's click-to-play overlay. */
async function startGame(page) {
  await page.goto("/");
  const start = page.locator("#start");
  await expect(start).toBeEnabled({ timeout: 30_000 });
  await start.click();
}

test("the game draws through WebGL 2", async ({ page }) => {
  await startGame(page);
  // A canvas gives the context it has, and null for any other kind.
  const version = () =>
    page.evaluate(() => {
      const gl = document.getElementById("canvas").getContext("webgl2");
      return gl && gl.getParameter(gl.VERSION);
    });
  await expect.poll(version).toMatch(/^WebGL 2\.0/);
});

test("a browser without WebGL 2 says that it is missing", async ({ page }) => {
  await page.addInitScript(() => {
    const getContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (kind, ...rest) {
      return kind === "webgl2" ? null : getContext.call(this, kind, ...rest);
    };
  });
  await startGame(page);
  await expect(page.getByRole("alert")).toContainText("WebGL 2");
  await expect(page.getByRole("alert")).toBeInViewport();
});

test("a game's own #version 100 shader runs, and finds the edge's color past the edge", async ({ page }) => {
  await startGame(page);
  // The right edge is black and the left one white, and the shader turns the
  // colors around. Read in the frame that drew it: the browser empties the
  // canvas after.
  const corner = () =>
    page.evaluate(
      () =>
        new Promise((done) =>
          requestAnimationFrame(() => {
            const gl = document.getElementById("canvas").getContext("webgl2");
            const pixel = new Uint8Array(4);
            gl.readPixels(gl.drawingBufferWidth - 4, 4, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
            done([...pixel.slice(0, 3)]);
          }),
        ),
    );
  await expect.poll(corner).toEqual([255, 255, 255]);
});

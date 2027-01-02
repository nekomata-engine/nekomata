import base from "/home/user/wt/738/tests/web-smoke/playwright.config.mjs";
const c = base.projects.find((p) => p.name === "chromium");
c.use.launchOptions.executablePath = process.env.CHROME;
export default { ...base, testDir: "/home/user/wt/738/tests/web-smoke", outputDir: "/tmp/w/results",
  webServer: base.webServer.map((w) => ({ ...w, cwd: "/home/user/wt/738/tests/web-smoke" })), projects: [c] };

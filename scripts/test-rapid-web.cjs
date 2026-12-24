// Run from the generated web/ directory with the API running and a production build.
// NODE_PATH must include playwright-core and axe-core. CHROMIUM selects the browser.
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const { resolve } = require("node:path");
const { chromium } = require("playwright-core");

async function check(page, width, label) {
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  assert.ok(overflow <= 0, label + " overflow at " + width + ": " + overflow);
}

async function scan(page) {
  await page.addScriptTag({ path: require.resolve("axe-core/axe.min.js") });
  const issues = await page.evaluate(async () => {
    const result = await axe.run(document, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21aa"] } });
    return result.violations.map(rule => [rule.id, rule.nodes.slice(0, 3).map(node => [node.target, node.failureSummary])]);
  });
  assert.deepEqual(issues, []);
}

async function exercise(browser, url, scheme) {
  const page = await browser.newPage({ locale: "zh-CN", colorScheme: scheme, reducedMotion: "reduce" });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.goto(url);
  const search = page.getByRole("searchbox");
  await search.waitFor({ timeout: 15000 });
  await page.keyboard.press("Tab");
  assert.equal(await page.locator(":focus").getAttribute("href"), "#main");
  await page.keyboard.press("Enter");
  assert.equal(await page.locator(":focus").getAttribute("id"), "main");
  await search.fill("unfinished");
  const locale = page.getByRole("combobox");
  await locale.selectOption("en");
  await page.getByRole("button", { name: "New record" }).waitFor();
  assert.equal(await search.inputValue(), "unfinished");
  assert.equal(await page.locator("html").getAttribute("lang"), "en");
  await locale.selectOption("system");
  await page.getByRole("button", { name: "新建记录" }).waitFor();
  assert.equal(await search.inputValue(), "unfinished");
  await search.fill("");
  await locale.selectOption("en");
  const add = page.getByRole("button", { name: "New record" });
  for (const width of [320, 390, 768, 1440]) {
    await page.setViewportSize({ width, height: 850 });
    await check(page, width, "workspace");
    await add.click();
    const popup = page.getByRole("dialog");
    await popup.getByRole("textbox", { name: "Title" }).fill("draft");
    await check(page, width, "dialog");
    await page.keyboard.press("Escape");
    await popup.waitFor({ state: "hidden" });
    assert.ok(await add.evaluate(node => document.activeElement === node), "focus must return to New record");
    await page.locator("nav a[href='#api']").click();
    const details = page.locator("details").first();
    await details.locator("summary").click();
    await check(page, width, "API");
    await page.locator("nav a[href='#workspace']").click();
    await search.waitFor();
    if (width === 320) await scan(page);
  }
  await add.click();
  const title = "Rapid test " + Date.now();
  await page.getByRole("dialog").getByRole("textbox", { name: "Title" }).fill(title);
  await page.getByRole("button", { name: "Save record" }).click();
  const row = page.locator("article").filter({ hasText: title });
  await row.getByRole("button", { name: /Delete/ }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete" }).click();
  await row.waitFor({ state: "detached" });
  assert.deepEqual(errors, []);
  await page.close();
  console.log(scheme + " passed keyboard, language, CRUD, axe and four widths");
}

(async () => {
  const { preview } = await import(pathToFileURL(resolve("node_modules/vite/dist/node/index.js")));
  const app = await preview({ preview: { host: "127.0.0.1", port: 0 } });
  const url = "http://127.0.0.1:" + app.httpServer.address().port;
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || "chromium" });
  try {
    for (const scheme of ["light", "dark"]) await exercise(browser, url, scheme);
  } finally {
    await browser.close();
    await app.close();
  }
})().catch(error => { console.error(error); process.exit(1); });

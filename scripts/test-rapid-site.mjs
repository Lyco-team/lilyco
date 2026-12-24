// Invoke in a built Rapid web/ directory. Mutations only affect a temporary copy.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";

const root = process.cwd();
const temp = mkdtempSync(join(tmpdir(), "rapid-site-"));
const read = file => readFileSync(join(temp, file), "utf8");
const write = (file, value) => writeFileSync(join(temp, file), value);
function run(args, expected) {
  const result = spawnSync(process.execPath, args, { cwd: temp, encoding: "utf8" });
  const output = result.stdout + result.stderr;
  if (!expected) assert.equal(result.status, 0, output);
  else {
    assert.notEqual(result.status, 0, output);
    assert.match(output, expected);
  }
}
try {
  assert.equal(readFileSync("dist/robots.txt", "utf8"), "User-agent: *\nDisallow: /\n");
  assert.match(readFileSync("dist/index.html", "utf8"), /noindex,nofollow/);
  cpSync(root, temp, { recursive: true, filter: path => ![resolve("node_modules"), resolve("dist")].includes(path) });
  symlinkSync(resolve("node_modules"), join(temp, "node_modules"), "junction");
  const file = "src/strings.zh-CN.toml";
  const source = read(file);
  for (const bad of [source.replace(/^search = .*$/m, ""), source.replace(/^search = .*$/m, 'search = "  "'),
    source + '\nextra = "额外"\n', source.replace(/^search = .*$/m, 'search = "{extra}"')]) {
    write(file, bad);
    run(["check.mjs"], /translation|placeholders/i);
  }
  write(file, source);
  write("src/Bad.tsx", "export const Bad = () => <button>Missing translation</button>;");
  run(["check.mjs"], /Move UI copy/);
  rmSync(join(temp, "src/Bad.tsx"));
  run(["check.mjs"]);
  const site = read("site.toml");
  const build = ["node_modules/vite/bin/vite.js", "build"];
  write("site.toml", site.replace('origin = ""', 'origin = "https://example.org/private"'));
  run(build, /HTTPS origin/);
  write("site.toml", site.replace('origin = ""', 'origin = "https://example.org"')
    .replace('title = "Lilyco Rapid"', 'title = "</script><b>Rapid & search</b>"'));
  run(build);
  assert.match(read("dist/robots.txt"), /Sitemap: https:\/\/example.org\/sitemap.xml/);
  const xml = read("dist/sitemap.xml");
  const guide = read("dist/llms.txt");
  assert.equal(xml.match(/<loc>/g)?.length, 2);
  assert.doesNotMatch(xml + guide, /\/api\/|\/auth\/|openapi\.json|\/docs\b/);
  for (const lang of ["en", "zh-CN"]) {
    const url = "https://example.org/about/" + lang + ".html";
    const html = read("dist/about/" + lang + ".html");
    assert.ok(xml.includes("<loc>" + url + "</loc>") && guide.includes(url));
    assert.ok(html.includes('rel="canonical" href="' + url + '"'));
    assert.equal(html.match(/hreflang="/g).length, 4);
    assert.ok(html.includes('lang="' + lang + '"'));
    const json = JSON.parse(html.match(/<script type="application\/ld\+json">(.*?)<\/script>/)[1]);
    assert.equal(json.url, url);
    assert.equal(json.inLanguage, lang);
    assert.doesNotMatch(html, /<b>Rapid/);
  }
  const require = createRequire(import.meta.url);
  const { chromium } = require("playwright-core");
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || "chromium" });
  try {
    const tab = await browser.newPage();
    for (const colorScheme of ["light", "dark"]) {
      await tab.emulateMedia({ colorScheme });
      for (const lang of ["en", "zh-CN"]) {
        await tab.goto(pathToFileURL(join(temp, "dist/about/" + lang + ".html")).href);
        await tab.addScriptTag({ path: require.resolve("axe-core/axe.min.js") });
        const violations = await tab.evaluate(async () => (await axe.run()).violations.map(rule => rule.id));
        assert.deepEqual(violations, [], lang + " / " + colorScheme);
        for (const width of [320, 390, 768, 1440]) {
          await tab.setViewportSize({ width, height: 860 });
          assert.ok(await tab.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        }
      }
    }
  } finally {
    await browser.close();
  }
  console.log("Private defaults, translation failures, public metadata and escaping passed.");
} finally {
  rmSync(temp, { recursive: true, force: true });
}

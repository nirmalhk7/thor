// Run with THOR_TEST_CHROMIUM set and pass the checkout or source snapshot to measure.
const { chromium } = require("playwright");
const { readFileSync } = require("node:fs");
const assert = require("node:assert/strict");
const http = require("node:http");
const path = require("node:path");
const root = process.argv[2] ?? path.join(__dirname, "..");
const source = readFileSync(path.join(root, "src/features/catalog.rs"), "utf8");
const fixture = [...source.matchAll(/slug: "([^"]+)",\s*name: "([^"]+)",\s*category: FeatureCategory::(\w+),\s*status: FeatureStatus::(\w+)/g)]
  .map(([, slug, name, category, status]) => ({ slug, name, category, status, enabled: true }));
assert.equal(fixture.length, 144);
const server = http.createServer((req, res) => {
  const asset = {"/tools": "tools.html", "/tools.js": "tools.js", "/workspace.css": "workspace.css"}[req.url];
  if (!asset) return res.writeHead(404).end();
  res.setHeader("Content-Type", {"html":"text/html","js":"text/javascript","css":"text/css"}[asset.split(".").at(-1)]);
  res.end(readFileSync(path.join(root, "src/workbench", asset)));
});
(async () => {
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  let browser;
  try {
    browser = await chromium.launch({executablePath: process.env.THOR_TEST_CHROMIUM});
    const page = await browser.newPage({viewport: {width: 1000, height: 720}});
    await page.addInitScript(records => {
      window.fixture = records;
      window.cefQuery = ({request, onSuccess}) => {
        if (JSON.parse(request).command === "feature_list") onSuccess(JSON.stringify(records));
      };
    }, fixture);
    await page.goto("http://127.0.0.1:" + server.address().port + "/tools");
    await page.locator("#feature-count").getByText("144 of 144 registered features").waitFor();
    const samples = await page.evaluate(() => {
      const input = document.getElementById("feature-search");
      const list = document.getElementById("features");
      const queries = ["p", "pe", "per", "perf", "perf b", "perf bu", "perf", "", "q", "qa", "qa c", "qa co", "qa", "", "c", "cs", "css", "css css", "css", "", "no matching feature", ""];
      const results = [];
      for (let sample = 0; sample < 130; sample++) {
        let handler = 0, layout = 0, childEdits = 0;
        const observer = new MutationObserver(() => {});
        observer.observe(list, {childList:true});
        for (const query of queries) {
          input.value = query;
          const start = performance.now();
          input.dispatchEvent(new Event("input", {bubbles: true}));
          const rendered = performance.now();
          void list.scrollHeight;
          const complete = performance.now();
          handler += rendered - start;
          layout += complete - rendered;
          const expected = window.fixture.filter(feature => query.toLowerCase().trim().split(/\s+/).every(term => [feature.name, feature.slug, feature.category].join(" ").toLowerCase().includes(term)));
          const visible = [...list.querySelectorAll("button")].filter(button => !button.hidden).map(button => button.firstChild.textContent);
          if (JSON.stringify(visible) !== JSON.stringify(expected.map(x => x.name))) throw Error("Incorrect results for " + query);
          for (const record of observer.takeRecords()) childEdits += record.addedNodes.length + record.removedNodes.length;
        }
        observer.disconnect();
        if (sample >= 30) results.push({handler, layout, total: handler + layout, childEdits});
      }
      return results;
    });
    for (const key of ["handler","layout","total","childEdits"]) {
      const sorted = samples.map(sample => sample[key]).sort((a,b) => a-b);
      console.log(key, "n=" + sorted.length, "p50=" + ((sorted[49]+sorted[50])/2).toFixed(3), "p95=" + sorted[94].toFixed(3));
    }
  } finally {
    if (browser) await browser.close();
    await new Promise(resolve => server.close(resolve));
  }
})().catch(error => {console.error(error); process.exitCode = 1;});

// Independent web-surface check; does not substitute for native CEF verification.
// Requires Playwright on NODE_PATH and Chromium (or Playwright's installed browser).
// Run: node scripts/check_workbench_layout.cjs
// Optional: THOR_CHROMIUM_EXECUTABLE, THOR_SCREENSHOT_DIR.
const assert = require('node:assert/strict');
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright');

const root = path.join(__dirname, '../src/workbench');
// Use the same path allowlist and content types as the embedded scheme handler.
const registry = fs.readFileSync(path.join(root, 'mod.rs'), 'utf8');
const assets = new Map(Array.from(
  registry.matchAll(/"([^"]+)" => \("([^"]+)", include_bytes!\("([^"]+)"\)\)/g),
  ([, route, mime, file]) => [route, { mime, file }],
));
const csp = registry.match(/pub const CSP: &str = "([^"]+)"/)[1];
const headings = new Map([
  ['/api', 'API workspace'],
  ['/security', 'Security analyzers'],
  ['/tools', 'Developer Control Center'],
  ['/ai', 'AI request inspector'],
  ['/web3', 'Ethereum call inspector'],
]);
const server = http.createServer((req, res) => {
  const route = new URL(req.url, 'http://localhost').pathname;
  const asset = assets.get(route);
  if (!asset) { res.writeHead(404).end(); return; }
  res.writeHead(200, { 'Content-Type': asset.mime, 'Content-Security-Policy': csp });
  res.end(fs.readFileSync(path.join(root, asset.file)));
});

async function main() {
  const output = process.env.THOR_SCREENSHOT_DIR;
  if (output) fs.mkdirSync(output, { recursive: true });
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  let browser;
  try {
    browser = await chromium.launch({
      executablePath: process.env.THOR_CHROMIUM_EXECUTABLE || undefined,
      headless: true,
    });
    const origin = `http://127.0.0.1:${server.address().port}`;
    const toolRoutes = ['/', ...headings.keys()];
    for (const [width, height] of [[1280, 800], [712, 415], [281, 380]]) {
      const page = await browser.newPage({ viewport: { width, height }, reducedMotion: 'reduce' });
      const errors = [];
      await page.route('**/*', route => {
        if (new URL(route.request().url()).origin === origin) return route.continue();
        errors.push(`Unexpected remote request: ${route.request().url()}`);
        return route.abort();
      });
      page.on('pageerror', error => errors.push(error.message));
      page.on('response', response => {
        if (!response.ok()) errors.push(`${response.status()} ${response.url()}`);
      });
      for (const route of toolRoutes) {
        assert(assets.has(route), `${route}: missing embedded route`);
        await page.goto(origin + route);
        await page.evaluate(() => document.fonts.ready);
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width, `${route}: horizontal overflow at ${width}px`);
        if (output) await page.screenshot({ path: path.join(output, `${route === '/' ? 'home' : route.slice(1)}-${width}.png`) });
        assert.equal(await page.getByRole('main').count(), 1, `${route}: expected one main landmark`);
        assert.equal(await page.getByRole('heading', { level: 1 }).count(), 1, `${route}: expected one main heading`);
        if (route !== '/') {
          const banner = page.getByRole('banner');
          assert.equal(await banner.locator('.tool-identity span').textContent(), headings.get(route));
          assert.equal(await banner.getByText('Switch pages in Sites').isVisible(), true);
          const home = banner.getByRole('link', { name: 'Thor workspace' });
          await page.keyboard.press('Tab');
          assert.equal(await home.evaluate(element => element === document.activeElement), true);
          assert.equal(await home.evaluate(element => getComputedStyle(element).outlineStyle), 'solid');
          for (const link of await banner.getByRole('link').all()) {
            assert(assets.has(await link.getAttribute('href')), `${route}: link leaves embedded routes`);
          }
          await Promise.all([page.waitForURL(origin + '/'), page.keyboard.press('Enter')]);
          assert.equal(await page.getByLabel('Website address').isVisible(), true);
          if (route === '/api' || route === '/security') {
            const entry = page.getByRole('link', {
              name: route === '/api' ? /API workspace/ : /Security workspace/,
            });
            await Promise.all([page.waitForURL(origin + route), entry.click()]);
          }
        }
        if (route === '/api') {
          const projects = page.locator('#api-projects');
          assert.equal(await projects.evaluate(element => element.open), width > 600);
          if (width <= 600) {
            const draft = 'https://example.invalid/fixture';
            await page.getByLabel('Request URL').fill(draft);
            await projects.locator('summary').focus();
            await page.keyboard.press('Enter');
            assert.equal(await page.getByLabel('Project', { exact: true }).isVisible(), true);
            await page.keyboard.press('Enter');
            assert.equal(await page.getByLabel('Project', { exact: true }).isVisible(), false);
            assert.equal(await page.getByLabel('Request URL').inputValue(), draft);
          }
          await page.locator('#tab-headers').click();
          assert.equal(await page.locator('#tab-headers').getAttribute('aria-selected'), 'true');
          assert.equal(await page.locator('#panel-headers').isVisible(), true);
          await page.locator('#tab-auth').click();
          await page.locator('#auth-type').selectOption('bearer');
          assert.equal(await page.locator('#token').isEnabled(), true);
          await page.locator('#auth-type').selectOption('none');
          assert.equal(await page.locator('#token').isDisabled(), true);
        }
        assert.deepEqual(errors, [], `${route}: unhandled browser errors`);
        console.log(`PASS ${route} at ${width}px`);
      }
      await page.close();
    }
  } finally {
    if (browser) await browser.close();
    await new Promise(resolve => server.close(resolve));
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });

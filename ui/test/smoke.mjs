// Opens the built window (ui/dist) in Chromium with the bridge mocked, walks every page, fails on
// any page error, and saves a screenshot of each to the directory given (default ./shots).

import { readFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { extname, join } from 'node:path'
import { chromium } from 'playwright'

const dist = new URL('../dist/', import.meta.url).pathname
const out = process.argv[2] ?? 'shots'
const types = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.woff2': 'font/woff2',
  '.svg': 'image/svg+xml',
}
const server = createServer(async (req, res) => {
  const path = join(
    dist,
    decodeURIComponent(new URL(req.url, 'http://x').pathname).replace(
      /^\/$/,
      '/index.html',
    ),
  )
  try {
    res
      .writeHead(200, {
        'content-type': types[extname(path)] ?? 'application/octet-stream',
      })
      .end(await readFile(path))
  } catch {
    res.writeHead(404).end()
  }
}).listen(0)
const port = server.address().port
const browser = await chromium.launch()
const page = await browser.newPage({ viewport: { width: 1360, height: 880 } })
const errors = []
page.on('pageerror', (e) => errors.push(e.message))
// The mock has no sandbox agent to open a terminal on; every other console error fails the run.
page.on(
  'console',
  (m) =>
    m.type() === 'error' &&
    !m.text().includes('_hermitbox/terminal') &&
    errors.push(m.text()),
)
await page.addInitScript({
  path: new URL('mock-tauri.js', import.meta.url).pathname,
})
await page.goto(`http://127.0.0.1:${port}/`)
const expect = async (text) => {
  try {
    await page
      .getByText(text, { exact: false })
      .first()
      .waitFor({ timeout: 5000 })
  } catch {
    errors.push(`never showed ${JSON.stringify(text)}`)
  }
}
await expect('review-bot')
await expect('Sandboxes')
await page.screenshot({ path: `${out}/sandboxes.png` })
// Calm: once nothing changes, every beach holds still (Scene.svelte plays for 2.2 s after a change).
const frames = () =>
  page.$$eval('.scene canvas', (cs) => cs.map((c) => c.toDataURL()))
await page.waitForTimeout(3000)
const before = await frames()
await page.waitForTimeout(1500)
const after = await frames()
if (!before.length) errors.push('no beach drew on the sandboxes page')
if (before.some((f, i) => f !== after[i]))
  errors.push('a beach kept moving with nothing changing')
// A sandbox deleted elsewhere: its crab leaves and washes away before the beach holds still.
await page.evaluate(() => window.__sandboxes.splice(1, 1))
await page.waitForTimeout(2500 + 8000)
const held = await page.$$eval('.scene[data-crabs]', (s) =>
  s.map((e) => e.dataset.crabs),
)
if (!held.includes('1'))
  errors.push(`a deleted crab stayed on the beach: ${JSON.stringify(held)}`)
// A sandbox made elsewhere, asleep: its crab arrives and goes to sleep before the beach holds.
await page.evaluate(() =>
  window.__sandboxes.push({
    id: 'sbx_late',
    name: 'late',
    state: 'sleeping',
    isolation: 'process',
    guarantees: {},
    endpoints: [],
    createdAt: '2026-11-28T08:00:00Z',
  }),
)
await page.waitForTimeout(2500 + 8000)
const waiting = await page.$$eval('.scene[data-waiting]', (s) =>
  s.map((e) => e.dataset.waiting),
)
if (waiting.some((w) => w !== '0'))
  errors.push(`a new crab held still before taking its state: ${waiting}`)
// Six sandboxes replaced by six others at once: the six leaving crabs hold six of the engine's
// nine places, and the three that found no room arrive once they have gone.
const replace = (word) =>
  page.evaluate((word) => {
    window.__kept ??= [...window.__sandboxes]
    window.__sandboxes.splice(
      0,
      window.__sandboxes.length,
      ...Array.from({ length: 6 }, (_, i) => ({
        id: `sbx_${word}${i}`,
        name: `${word}-${i}`,
        state: 'running',
        isolation: 'process',
        guarantees: {},
        endpoints: [],
        createdAt: '2026-11-28T08:00:00Z',
      })),
    )
  }, word)
await replace('tide')
await page.waitForTimeout(2500 + 8000)
await replace('ebb')
await page.waitForTimeout(2500 + 2 * 8000)
const full = await page.$$eval('.scene[data-crabs]', (s) =>
  s.map((e) => e.dataset.crabs),
)
if (!full.includes('6'))
  errors.push(
    `sandboxes found no room after crabs left: ${JSON.stringify(full)}`,
  )
// Frames stop for longer than the beach plays (a minimised window) while crabs come and go:
// they finish out of sight when frames come back.
await page.evaluate(() => {
  window.__raf = window.requestAnimationFrame
  window.requestAnimationFrame = (f) =>
    setTimeout(() => f(performance.now()), 9000)
  window.__sandboxes.splice(0, window.__sandboxes.length, ...window.__kept)
})
await page.waitForTimeout(9000 + 2500 + 2000)
await page.evaluate(() => {
  window.requestAnimationFrame = window.__raf
})
const back = await page.$$eval('.scene[data-crabs]', (s) =>
  s.map((e) => [e.dataset.crabs, e.dataset.waiting]),
)
const kept = await page.evaluate(() => String(window.__kept.length))
if (!back.some(([c, w]) => c === kept && w === '0'))
  errors.push(
    `crabs stopped on their way when frames paused: ${JSON.stringify(back)}`,
  )
await page.getByRole('tab', { name: 'Live' }).click()
await expect('cores')
await page.screenshot({ path: `${out}/live.png` })
await page.getByRole('button', { name: 'New' }).click()
await page.getByRole('button', { name: 'Create' }).click()
await expect('box-')
await page.getByRole('tab', { name: 'Agents' }).click()
await expect('Connect your agent')
await expect('Install Hermitbox and set it up for me')
await expect('or add to your agent')
if (await page.getByText('ChatGPT').count())
  errors.push('the agents page shows ChatGPT')
const copy = await page
  .locator('.hb-agent__copy--primary')
  .getAttribute('data-copy-text')
if (
  !copy?.startsWith(
    'Install Hermitbox on this machine and connect yourself to it.',
  )
)
  errors.push(`the prompt copies ${JSON.stringify(copy)}`)
await page.screenshot({ path: `${out}/agents.png` })
await page.getByRole('tab', { name: 'This machine' }).click()
await expect('no /dev/kvm')
await expect('Up to date with dl.hbx.sh.')
await expect('Check for updates')
await page.getByRole('button', { name: 'Try nightly' }).click()
await expect('Up to date with dl.hbx.sh (nightly).')
await page.getByRole('button', { name: 'Switch to stable' }).click()
await expect('Up to date with dl.hbx.sh.')
await expect("'/home/u/Hermitbox.AppImage' --uninstall")
await page.screenshot({ path: `${out}/machine.png` })
await page.getByRole('button', { name: 'Remove Hermitbox…' }).click()
await expect('Remove Hermitbox and every sandbox?')
await page.getByRole('button', { name: 'Remove', exact: true }).click()
await expect('Hermitbox is removed')
await expect('Removed once Hermitbox closes')
await page.screenshot({ path: `${out}/removed.png` })
// A setup that stopped: plain words and the next step, with the system's own words folded away.
await page.goto(`http://127.0.0.1:${port}/?blocked`)
await expect('Windows needs a restart to finish turning on Linux.')
await expect('Restart now')
await page.getByRole('button', { name: 'Later' }).click()
await expect('Restart whenever suits you')
await expect('Remove Hermitbox…')
if (await page.getByText('HCS_E_SERVICE_NOT_AVAILABLE').isVisible())
  errors.push("the system's own words show before they are asked for")
await page.screenshot({ path: `${out}/blocked.png` })
await browser.close()
server.close()
if (errors.length) {
  console.error(errors.join('\n'))
  process.exit(1)
}
console.log('window smoke: every page drew with no errors')

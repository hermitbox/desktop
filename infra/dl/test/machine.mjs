// Opens the built download page (public/) in Chromium as different visitors and checks which card
// comes first: the visitor's own machine, marked, or today's order when the machine is unknown.
//   node test/machine.mjs <downloads.json>
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join } from 'node:path'
import { chromium } from '../../../ui/node_modules/playwright/index.mjs'

const root = new URL('../public/', import.meta.url).pathname
let list = readFileSync(process.argv[2], 'utf8')
const types = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.svg': 'image/svg+xml',
}
const server = createServer((q, r) => {
  const path = new URL(q.url, 'http://x').pathname
  if (path === '/desktop/downloads.json')
    return r.writeHead(200, { 'content-type': 'application/json' }).end(list)
  let body
  try {
    body = readFileSync(join(root, path.replace(/\/$/, '/index.html')))
  } catch {
    return r.writeHead(404).end()
  }
  r.writeHead(200, {
    'content-type': types[extname(path || '.html')] ?? 'text/html',
  }).end(body)
}).listen(0)
const url = `http://127.0.0.1:${server.address().port}/`
const visitors = [
  {
    name: 'Linux, client hints',
    hints: { platform: 'Linux', architecture: 'x86' },
    first: ['Linux'],
  },
  {
    name: 'Mac, client hints, Apple silicon',
    hints: { platform: 'macOS', architecture: 'arm' },
    first: ['macOS, Apple silicon'],
  },
  {
    name: 'Mac, no client hints',
    platform: 'MacIntel',
    ua: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_1) Safari/605.1.15',
    first: ['macOS, Apple silicon', 'macOS, Intel'],
    pick: true,
  },
  {
    name: 'Windows, no client hints',
    platform: 'Win32',
    ua: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) Firefox/140.0',
    first: ['Windows'],
  },
  {
    name: 'Windows on Arm, client hints',
    hints: { platform: 'Windows', architecture: 'arm' },
    first: [],
  },
  {
    name: 'Android phone',
    platform: 'Linux armv8l',
    ua: 'Mozilla/5.0 (Linux; Android 15) Mobile',
    first: [],
  },
  { name: 'Detection throws', hints: 'throw', platform: '', ua: '', first: [] },
]
const usual = ['Linux', 'macOS, Apple silicon', 'macOS, Intel', 'Windows']
const browser = await chromium.launch()
let failed = 0
for (const v of visitors) {
  const page = await browser.newPage()
  await page.addInitScript((v) => {
    const define = (o, k, value) =>
      Object.defineProperty(o, k, { get: () => value, configurable: true })
    if (v.hints === 'throw')
      define(navigator, 'userAgentData', {
        getHighEntropyValues: () => Promise.reject(new Error('no')),
      })
    else if (v.hints)
      define(navigator, 'userAgentData', {
        getHighEntropyValues: async () => v.hints,
      })
    else define(navigator, 'userAgentData', undefined)
    if (v.platform !== undefined) define(navigator, 'platform', v.platform)
    if (v.ua !== undefined) define(navigator, 'userAgent', v.ua)
  }, v)
  await page.goto(url)
  await page.locator('.hb-card').first().waitFor()
  const titles = await page
    .locator('.hb-card .hb-card__bar span:first-child')
    .allTextContents()
  const marked = await page
    .locator('.hb-card.mine .hb-card__bar span:first-child')
    .allTextContents()
  const pick = (await page.locator('.cards .pick').count()) > 0
  // One main button per page when the machine is known; the Linux card's main one is the AppImage.
  const primaries = await page
    .locator('.hb-card .hb-btn--primary')
    .allTextContents()
  const linuxMain = await page
    .locator('.hb-card:has-text("Linux") .hb-btn')
    .first()
    .textContent()
  // "Check what you downloaded" opens on the visitor's platform (Linux when unknown), with that
  // platform's own tools and the file its card offers first.
  const tab = v.first[0] ?? 'Linux'
  const selected = await page
    .locator('#check-tabs [aria-selected="true"]')
    .textContent()
  const offered = await page
    .locator(`.hb-card:has(.hb-card__bar span:text-is("${tab}")) .hb-btn`)
    .first()
    .getAttribute('href')
  const commands = await page.locator('#check-panel').textContent()
  const tool = tab.startsWith('macOS')
    ? 'shasum -a 512'
    : tab === 'Windows'
      ? 'Get-FileHash -Algorithm SHA512'
      : 'sha512sum'
  const want = [...v.first, ...usual.filter((t) => !v.first.includes(t))]
  const ok =
    JSON.stringify(titles) === JSON.stringify(want) &&
    JSON.stringify(marked) === JSON.stringify(v.first) &&
    pick === Boolean(v.pick) &&
    primaries.length === (v.first.length ? v.first.length : usual.length) &&
    linuxMain.includes('AppImage') &&
    selected === tab &&
    commands.includes(
      `${tool} ${tab === 'Windows' ? '.\\' : ''}${offered.split('/').pop()}`,
    )
  if (!ok) failed++
  console.log(
    `${ok ? 'ok  ' : 'FAIL'} ${v.name}: ${titles.join(' | ')}${marked.length ? ` (marked: ${marked.join(', ')})` : ''}; checks: ${selected}`,
  )
  await page.close()
}
// A release published without the signing key: its digests only, so the check shows the
// checksum step alone and no statement.
{
  const signed = JSON.parse(list)
  list = JSON.stringify({
    ...signed,
    files: signed.files.map(({ statement, signature, ...f }) => f),
  })
  const page = await browser.newPage()
  await page.goto(url)
  await page.locator('#check-panel pre').first().waitFor()
  const steps = await page.locator('#check-panel pre').count()
  const statement = await page.locator('#signed').isVisible()
  const ok = steps === 1 && !statement
  if (!ok) failed++
  console.log(
    `${ok ? 'ok  ' : 'FAIL'} Unsigned release: ${steps} step(s), statement ${statement ? 'shown' : 'not shown'}`,
  )
  await page.close()
}
await browser.close()
server.close()
process.exit(failed ? 1 : 0)

// Drives the built window against a real hermitbox (the client.json given), in Chromium: the
// bridge's api_fetch goes through a local proxy that adds the key, as the Rust side does. Creates a
// sandbox from the New dialog, types in its shell, and deletes it. Screenshots to the directory given.
//   node test/real.mjs <client.json> <out-dir>
import { readFileSync } from 'node:fs'
import { createServer, request } from 'node:http'
import { constants } from 'node:http2'
import { extname, join } from 'node:path'
import { chromium } from 'playwright'

const { url, key } = JSON.parse(readFileSync(process.argv[2], 'utf8'))
const out = process.argv[3] ?? 'shots'
const dist = new URL('../dist/', import.meta.url).pathname
const types = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.woff2': 'font/woff2',
  '.svg': 'image/svg+xml',
}
const api = new URL(url)
const server = createServer(async (req, res) => {
  if (req.url.startsWith('/__api/')) {
    // Only the hermitbox in client.json is reachable through the proxy: the request goes to its
    // own protocol, host and port, and a target on any other origin is refused.
    const target = new URL(decodeURIComponent(req.url.slice('/__api/'.length)))
    if (target.origin !== api.origin) {
      res.writeHead(constants.HTTP_STATUS_FORBIDDEN).end()
      return
    }
    const headers = { ...req.headers, host: api.host }
    delete headers.origin
    if (
      target.pathname.startsWith(`${api.pathname.replace(/\/$/, '')}/v1/`) &&
      headers['x-auth'] === 'placeholder'
    )
      headers.authorization = `Bearer ${key}`
    delete headers['x-auth']
    const options = {
      protocol: api.protocol,
      // URL keeps an IPv6 literal's brackets; http.request wants the bare address.
      hostname: api.hostname.replace(/^\[(.*)\]$/, '$1'),
      port: api.port,
      path: target.pathname + target.search,
      method: req.method,
      headers,
    }
    const upstream = request(options, (r) => {
      res.writeHead(r.statusCode, r.headers)
      r.pipe(res)
    })
    req.pipe(upstream)
    return
  }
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
      .end(readFileSync(path))
  } catch {
    res.writeHead(404).end()
  }
}).listen(0)
const port = server.address().port
console.log('[real] launching browser')
const browser = await chromium.launch()
const page = await browser.newPage({ viewport: { width: 1360, height: 880 } })
const errors = []
page.on('pageerror', (e) => errors.push(e.message))
await page.addInitScript(`(() => {
  const callbacks = new Map(); let next = 1
  const b64 = (u8) => { let s = ''; for (const c of u8) s += String.fromCharCode(c); return btoa(s) }
  window.__TAURI_INTERNALS__ = {
    transformCallback(cb) { const id = next++; callbacks.set(id, cb); return id },
    unregisterCallback(id) { callbacks.delete(id) },
    async invoke(cmd, args) {
      if (cmd === 'host_info') return { os: 'linux', arch: 'x86_64', layer: 'native', hermitbox: '0.2.10', app: '0.1.7' }
      if (cmd === 'host_start') return { url: ${JSON.stringify(url)} }
      if (cmd === 'api_abort' ) return null
      if (cmd === 'api_fetch') {
        const r = args.request, cb = callbacks.get(args.onEvent.id); let i = 0
        const send = (message) => cb({ index: i++, message })
        const headers = Object.fromEntries(r.headers.filter(([n, v]) => !(n === 'authorization' && v === 'Bearer held-by-hermitbox-desktop')))
        if (r.headers.some(([n, v]) => n === 'authorization' && v === 'Bearer held-by-hermitbox-desktop')) headers['x-auth'] = 'placeholder'
        const body = r.body ? Uint8Array.from(atob(r.body), (c) => c.charCodeAt(0)) : undefined
        fetch('/__api/' + encodeURIComponent(r.url), { method: r.method, headers, body }).then(async (res) => {
          send({ kind: 'head', status: res.status, headers: [...res.headers.entries()] })
          const reader = res.body.getReader()
          for (;;) { const { done, value } = await reader.read(); if (done) break; send({ kind: 'chunk', data: b64(value) }) }
          send({ kind: 'end' })
        }).catch((e) => send({ kind: 'error', message: String(e) }))
        return null
      }
      if (cmd === 'agents_list') return []
      if (cmd === 'mcp_server') return { command: 'hermitbox', args: ['mcp'], env: [] }
      throw new Error('unmocked ' + cmd)
    },
  }
})()`)
const say = (m) => console.log(`[real] ${m}`)
page.on(
  'console',
  (m) => m.type() === 'error' && console.log('[console]', m.text()),
)
console.log('[real] launching page')
await page.goto(`http://127.0.0.1:${port}/`, {
  waitUntil: 'domcontentloaded',
  timeout: 30000,
})
say('loaded')
await page.getByRole('button', { name: 'New' }).first().click()
await page.locator('input.hb-input--mono').first().fill('desktop-window-test')
await page.getByRole('button', { name: 'Create' }).click()
say('create clicked')
await page.getByText('desktop-window-test').first().waitFor({ timeout: 60000 })
say('listed')
await page.locator('.xterm').waitFor({ timeout: 60000 })
say('terminal drawn')
await page.waitForFunction(
  () => document.querySelector('.hb-term__end')?.textContent === 'pty',
  null,
  {
    timeout: 60000,
  },
)
say('pty open')
await page.locator('.xterm').click()
await page.keyboard.type('echo window-$((6*7))\n')
await page.waitForFunction(
  () => document.querySelector('.xterm')?.textContent.includes('window-42'),
  null,
  {
    timeout: 30000,
  },
)
await page.waitForTimeout(500)
await page.screenshot({ path: `${out}/real-terminal.png` })
say('answer seen')
await page.getByRole('tab', { name: 'Live' }).click()
await page.waitForTimeout(12000)
await page.screenshot({ path: `${out}/real-live.png` })
await page.getByRole('button', { name: 'Delete' }).first().click()
await page.locator('.hb-dialog .hb-btn--danger').click()
await page.waitForFunction(
  () => !document.body.textContent.includes('desktop-window-test'),
  null,
  {
    timeout: 60000,
  },
)
await browser.close()
server.close()
if (errors.length) {
  console.error(errors.join('\n'))
  process.exit(1)
}
console.log('real window: created, typed in the shell, saw the answer, deleted')
process.exit(0) // the API's follow streams keep the proxy's sockets open

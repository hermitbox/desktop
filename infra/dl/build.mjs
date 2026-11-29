// Builds ./public for the Worker's static assets: the page, the favicon, the logo, and the design
// system exactly as the app vendors it (ui/public/brand, pinned by brand.json).
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'

const root = new URL('../../', import.meta.url)
const out = new URL('./public/', import.meta.url)
rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })
cpSync(new URL('page/', import.meta.url), out, { recursive: true })
cpSync(new URL('ui/public/brand/', root), new URL('brand/', out), {
  recursive: true,
})
cpSync(
  new URL('brand-src/icons/favicon.svg', root),
  new URL('favicon.svg', out),
)
// The logo the app draws, from the same module, set into the page's header.
const icons = readFileSync(new URL('ui/src/lib/icons.ts', root), 'utf8')
const logo = icons.match(/export const LOGO = `([^`]+)`/)[1]
const page = new URL('index.html', out)
const constant = (name) => {
  // A quoted or template literal, whose escaped quotes (\\`) are part of it.
  const m = icons.match(
    new RegExp(
      `export const ${name} =\\s*(['\`])((?:\\\\.|(?!\\1)[^\\\\])*)\\1`,
    ),
  )
  if (!m) throw new Error(`ui/src/lib/icons.ts has no ${name}`)
  return m[2].replace(/\\`/g, '`')
}
const attr = (text) =>
  text.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')
writeFileSync(
  page,
  readFileSync(page, 'utf8')
    .replace('id="logo"></a>', `id="logo">${logo}</a>`)
    .replace('__AGENT_PROMPT__', attr(constant('AGENT_PROMPT'))),
)
const docs = constant('AGENT_DOCS')
const links = [
  ['Claude', `${docs}#claude`],
  ['Cursor', constant('CURSOR_LINK')],
  ['VS Code', `${docs}#vs-code`],
  ['Codex', `${docs}#codex`],
]
const script = new URL('page.js', out)
writeFileSync(
  script,
  readFileSync(script, 'utf8').replace(
    '__AGENT_LINKS__',
    JSON.stringify(links),
  ),
)
console.log('public/ built')

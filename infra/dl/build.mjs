// Builds ./public for the Worker's static assets: the page, the favicon, the logo, and the design
// system exactly as the app vendors it (ui/public/brand, pinned by brand.json).
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'

const root = new URL('../../', import.meta.url)
const out = new URL('./public/', import.meta.url)
rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })
cpSync(new URL('page/', import.meta.url), out, { recursive: true })
cpSync(new URL('ui/public/brand/', root), new URL('brand/', out), { recursive: true })
cpSync(new URL('brand-src/icons/favicon.svg', root), new URL('favicon.svg', out))
// The logo the app draws, from the same module, set into the page's header.
const icons = readFileSync(new URL('ui/src/lib/icons.ts', root), 'utf8')
const logo = icons.match(/export const LOGO = `([^`]+)`/)[1]
const page = new URL('index.html', out)
writeFileSync(page, readFileSync(page, 'utf8').replace('id="logo"></a>', `id="logo">${logo}</a>`))
console.log('public/ built')

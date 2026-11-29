// Fails if a vendored design-system or app-icon file differs from the digest brand.json records:
// the design system is used as it is, never edited here (AGENTS.md). A refresh re-reads the
// artifacts and changes brand.json in the same pull request.
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative } from 'node:path'

const brand = JSON.parse(readFileSync('brand.json', 'utf8'))
const sets = [
  ['ui/public/brand', brand.designSystem.files],
  ['brand-src/icons', brand.appIcons.files],
]
const walk = (dir) =>
  readdirSync(dir).flatMap((f) =>
    statSync(join(dir, f)).isDirectory() ? walk(join(dir, f)) : [join(dir, f)],
  )
let bad = 0
for (const [dir, files] of sets) {
  const present = new Set(
    walk(dir).map((p) => relative(dir, p).split('\\').join('/')),
  )
  for (const [name, want] of Object.entries(files)) {
    present.delete(name)
    let got = 'missing'
    try {
      got = createHash('sha256')
        .update(readFileSync(join(dir, name)))
        .digest('hex')
    } catch {}
    if (got !== want) {
      console.error(`${dir}/${name}: ${got}, brand.json pins ${want}`)
      bad++
    }
  }
  for (const extra of present) {
    console.error(`${dir}/${extra} is not in brand.json`)
    bad++
  }
}
if (bad) process.exit(1)
console.log('brand: every vendored file matches brand.json')

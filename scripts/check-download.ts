// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Checks what dl.hbx.sh serves, as someone downloading it would: for every file downloads.json
 * lists (or only the ids given), downloads it, compares its SHA-512, and, where it has a statement,
 * verifies the ML-DSA-65 signature with keys/desktop-release.pem and that the statement names this
 * product, version, target and digest. Exits non-zero on the first difference.
 *   bun scripts/check-download.ts <downloads.json URL> [id…]
 */
import { createHash, createPublicKey, verify } from 'node:crypto'
import { readFileSync } from 'node:fs'

type File = {
  id: string
  url: string
  bytes: number
  sha512: string
  statement?: string
  signature?: string
}
const [list, ...ids] = process.argv.slice(2)
if (!list)
  throw new Error('usage: check-download.ts <downloads.json URL> [id…]')
// DESKTOP_RELEASE_PEM and DL_BASE stand in for the committed key and dl.hbx.sh in a local test.
const key = createPublicKey(
  readFileSync(
    process.env.DESKTOP_RELEASE_PEM ??
      new URL('../keys/desktop-release.pem', import.meta.url),
    'utf8',
  ),
)
const base = `${process.env.DL_BASE ?? 'https://dl.hbx.sh'}/`
const get = async (url: string) => {
  const r = await fetch(url, { cache: 'no-store' })
  if (!r.ok) throw new Error(`${url} answered ${r.status}`)
  return new Uint8Array(await r.arrayBuffer())
}
const manifest = JSON.parse(new TextDecoder().decode(await get(list))) as {
  version: string
  files: File[]
}
const files = manifest.files.filter(
  (f) => ids.length === 0 || ids.includes(f.id),
)
if (!files.length)
  throw new Error(`${list} lists none of ${ids.join(', ') || 'any file'}`)
for (const f of files) {
  if (!f.url.startsWith(base))
    throw new Error(`${f.id} points off ${base}: ${f.url}`)
  const bytes = await get(f.url)
  const sha512 = createHash('sha512').update(bytes).digest('hex')
  if (bytes.length !== f.bytes || sha512 !== f.sha512)
    throw new Error(
      `${f.id}: ${bytes.length} bytes, sha512 ${sha512}; the list says ${f.bytes}, ${f.sha512}`,
    )
  let signed = 'no statement'
  if (f.statement && f.signature) {
    const statement = await get(f.statement)
    if (!verify(null, statement, key, await get(f.signature)))
      throw new Error(
        `${f.id}: the statement's ML-DSA-65 signature does not verify`,
      )
    const want = `hermitbox-desktop release\n${manifest.version}\n${f.id}\n${sha512}\n`
    if (new TextDecoder().decode(statement) !== want)
      throw new Error(`${f.id}: the statement is not ${JSON.stringify(want)}`)
    signed = 'ML-DSA-65 statement verified'
  }
  console.log(`${f.id}: ${bytes.length} bytes, sha512 matches, ${signed}`)
}

// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Checks a directory holding one version's files as dl.hbx.sh serves them: every file in
 * SHA512SUMS has that digest, and every statement beside a file is signed by
 * keys/desktop-release.pem and names this version and the file's digest. Exits non-zero on the
 * first difference. For scripts/github-release.sh, before anything is attached to a release.
 *   bun scripts/check-release-dir.ts <dir> <version>
 */
import { createHash, createPublicKey, verify } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const [dir, version] = process.argv.slice(2)
if (!dir || !version)
  throw new Error('usage: check-release-dir.ts <dir> <version>')
const key = createPublicKey(
  readFileSync(
    process.env.DESKTOP_RELEASE_PEM ??
      new URL('../keys/desktop-release.pem', import.meta.url),
    'utf8',
  ),
)
const sums = readFileSync(join(dir, 'SHA512SUMS'), 'utf8').trim().split('\n')
for (const line of sums) {
  const [want, name] = line.split(/\s+/)
  const bytes = readFileSync(join(dir, name))
  const got = createHash('sha512').update(bytes).digest('hex')
  if (got !== want)
    throw new Error(`${name}: sha512 ${got}, SHA512SUMS says ${want}`)
  const statement = join(dir, `${name}.statement`)
  if (existsSync(statement)) {
    const text = readFileSync(statement)
    if (!verify(null, text, key, readFileSync(`${statement}.sig`)))
      throw new Error(
        `${name}: the statement's ML-DSA-65 signature does not verify`,
      )
    const lines = text.toString().split('\n')
    if (
      lines[0] !== 'hermitbox-desktop release' ||
      lines[1] !== version ||
      lines[3] !== got
    )
      throw new Error(
        `${name}: the statement does not name version ${version} and this digest`,
      )
  }
  console.log(
    `${name}: sha512 matches${existsSync(statement) ? ', ML-DSA-65 statement verified' : ''}`,
  )
}

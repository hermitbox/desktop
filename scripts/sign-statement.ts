// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Signs a download's statement with the desktop's ML-DSA-65 key (pure, empty context), for
 * scripts/publish.sh. The private key comes only from DESKTOP_SIGNING_KEY (PKCS#8 PEM), never the
 * command line. A key in OpenSSL's default `both` form is read by its 32-byte seed, since Bun
 * loads ML-DSA keys only in the `seed` form. Before writing, the signature is checked with the
 * key's public half and, once keys/desktop-release.pem exists, that public half must be it.
 *   bun scripts/sign-statement.ts <statement> <signature-out>
 *   bun scripts/sign-statement.ts public            (prints the key's public half, PEM)
 */
import {
  createPrivateKey,
  createPublicKey,
  type KeyObject,
  sign,
  verify,
} from 'node:crypto'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'

const ML_DSA_65 = Buffer.from('0609608648016503040312', 'hex') // OID 2.16.840.1.101.3.4.3.18
const SIGNATURE_BYTES = 3309 // FIPS 204, Table 2: an ML-DSA-65 signature's size

/** The seed-only PKCS#8 of an ML-DSA-65 key (RFC 9881): the form Bun loads. */
function seedOnly(seed: Buffer) {
  return Buffer.concat([
    Buffer.from('3034020100300b', 'hex'),
    ML_DSA_65,
    Buffer.from('04228020', 'hex'),
    seed,
  ])
}

export function privateKey(pem: string): KeyObject {
  try {
    return createPrivateKey(pem)
  } catch {
    const der = Buffer.from(
      pem.replace(/-----[^-]+-----/g, '').replace(/\s+/g, ''),
      'base64',
    )
    if (!der.includes(ML_DSA_65))
      throw new Error('DESKTOP_SIGNING_KEY is not an ML-DSA-65 PKCS#8 key')
    // `both`: SEQUENCE { OCTET STRING (32) seed, OCTET STRING expandedKey }; `seed`: [0] (32).
    const at = der.indexOf(
      Buffer.from('0420', 'hex'),
      der.indexOf(ML_DSA_65) + ML_DSA_65.length + 2,
    )
    const seed = at >= 0 ? der.subarray(at + 2, at + 34) : Buffer.alloc(0)
    if (seed.length !== 32)
      throw new Error('DESKTOP_SIGNING_KEY holds no ML-DSA seed')
    return createPrivateKey({
      key: seedOnly(seed),
      format: 'der',
      type: 'pkcs8',
    })
  }
}

const pem = process.env.DESKTOP_SIGNING_KEY
if (!pem) throw new Error('DESKTOP_SIGNING_KEY holds no key')
const key = privateKey(pem)
const pub = createPublicKey(key)
// DESKTOP_RELEASE_PEM stands in for the committed key in a local test.
const pinned =
  process.env.DESKTOP_RELEASE_PEM ??
  new URL('../keys/desktop-release.pem', import.meta.url)
if (existsSync(pinned)) {
  const want = createPublicKey(readFileSync(pinned, 'utf8')).export({
    type: 'spki',
    format: 'der',
  })
  if (!want.equals(pub.export({ type: 'spki', format: 'der' })))
    throw new Error("The key's public half is not keys/desktop-release.pem")
}
const [statementFile, signatureFile] = process.argv.slice(2)
if (statementFile === 'public') {
  process.stdout.write(pub.export({ type: 'spki', format: 'pem' }) as string)
} else if (statementFile && signatureFile) {
  const statement = readFileSync(statementFile)
  const signature = sign(null, statement, key)
  if (
    signature.length !== SIGNATURE_BYTES ||
    !verify(null, statement, pub, signature)
  )
    throw new Error(
      `The ML-DSA-65 signature of ${statementFile} does not verify`,
    )
  writeFileSync(signatureFile, signature)
} else {
  throw new Error(
    'usage: sign-statement.ts <statement> <signature-out> | public',
  )
}

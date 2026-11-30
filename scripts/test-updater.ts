// SPDX-License-Identifier: AGPL-3.0-only
/**
 * End-to-end updater proof for CI on Linux AppImage, macOS (.dmg / .app), and Windows (NSIS).
 * Generates an ephemeral ML-DSA-65 keypair in the same RFC 9881 seed-only format as
 * scripts/sign-statement.ts, serves the real built package from a local HTTP server, proves that
 * every refused check (bad SHA-512, bad signature, wrong key, tampered statement, unsigned,
 * older version) refuses with a reason and leaves the installed app untouched, and then proves
 * that a verified update installs and restarts into the new process.
 *   bun scripts/test-updater.ts <linux-x64|macos-arm64|macos-x64|windows-x64> <dist-dir>
 */
import { spawn } from 'node:child_process'
import {
  createHash,
  createPrivateKey,
  createPublicKey,
  randomBytes,
  sign,
  verify,
} from 'node:crypto'
import {
  chmodSync,
  copyFileSync,
  createReadStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  utimesSync,
  writeFileSync,
} from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const ML_DSA_65 = Buffer.from('0609608648016503040312', 'hex') // OID 2.16.840.1.101.3.4.3.18

function makeKeypair() {
  const seed = randomBytes(32)
  const der = Buffer.concat([
    Buffer.from('3034020100300b', 'hex'),
    ML_DSA_65,
    Buffer.from('04228020', 'hex'),
    seed,
  ])
  const priv = createPrivateKey({ key: der, format: 'der', type: 'pkcs8' })
  const pub = createPublicKey(priv)
  const pubPem = pub.export({ type: 'spki', format: 'pem' }) as string
  return { priv, pub, pubPem }
}

function sha512File(path: string): Promise<{ hex: string; bytes: number }> {
  return new Promise((res, rej) => {
    const hash = createHash('sha512')
    let bytes = 0
    const s = createReadStream(path)
    s.on('data', (chunk: Buffer) => {
      hash.update(chunk)
      bytes += chunk.length
    })
    s.on('end', () => res({ hex: hash.digest('hex'), bytes }))
    s.on('error', rej)
  })
}

function findPackage(
  distDir: string,
  matrix: string,
): { target: string; file: string } {
  const names = readdirSync(distDir)
  const match = (pred: (n: string) => boolean, target: string) => {
    const found = names.find(pred)
    if (!found)
      throw new Error(
        `no package for ${matrix} in ${distDir}: ${names.join(', ')}`,
      )
    return { target, file: join(distDir, found) }
  }
  switch (matrix) {
    case 'linux-x64':
      return match((n) => n.endsWith('.AppImage'), 'linux-x86_64-appimage')
    case 'macos-arm64':
      return match((n) => n.endsWith('aarch64.dmg'), 'macos-aarch64-dmg')
    case 'macos-x64':
      return match((n) => n.endsWith('x64.dmg'), 'macos-x86_64-dmg')
    case 'windows-x64':
      return match((n) => n.endsWith('setup.exe'), 'windows-x86_64-exe')
    default:
      throw new Error(`unknown matrix ${matrix}`)
  }
}

function findWindowsExe(): string {
  const local = process.env.LOCALAPPDATA
  if (!local) throw new Error('LOCALAPPDATA is unset')
  const roots = [join(local, 'Programs'), local]
  const walk = (dir: string, depth: number): string | null => {
    if (depth > 3 || !existsSync(dir)) return null
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (
        entry.isFile() &&
        entry.name.toLowerCase() === 'hermitbox-desktop.exe'
      )
        return full
      if (entry.isDirectory()) {
        const hit = walk(full, depth + 1)
        if (hit) return hit
      }
    }
    return null
  }
  for (const r of roots) {
    const hit = walk(r, 0)
    if (hit) return hit
  }
  throw new Error(`hermitbox-desktop.exe not found under ${local}`)
}

function runCmd(
  cmd: string,
  args: string[],
  env?: Record<string, string | undefined>,
): Promise<{ status: number | null; stdout: string; stderr: string }> {
  return new Promise((res, rej) => {
    const child = spawn(cmd, args, {
      env: env ?? process.env,
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    let stdout = ''
    let stderr = ''
    child.stdout.on('data', (d) => {
      stdout += String(d)
    })
    child.stderr.on('data', (d) => {
      stderr += String(d)
    })
    const timer = setTimeout(() => {
      child.kill()
      rej(new Error(`${cmd} timed out after 180 s`))
    }, 180_000)
    child.on('error', (err) => {
      clearTimeout(timer)
      rej(err)
    })
    child.on('close', (status) => {
      clearTimeout(timer)
      res({ status, stdout, stderr })
    })
  })
}

async function waitForJson(
  path: string,
  timeoutMs: number,
): Promise<Record<string, unknown>> {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    if (existsSync(path)) {
      try {
        return JSON.parse(readFileSync(path, 'utf8')) as Record<string, unknown>
      } catch {
        // Still being written.
      }
    }
    await new Promise((r) => setTimeout(r, 200))
  }
  throw new Error(`timed out after ${timeoutMs} ms waiting for ${path}`)
}

const [matrix, rawDist] = process.argv.slice(2)
if (!matrix || !rawDist) {
  throw new Error(
    'usage: test-updater.ts <linux-x64|macos-arm64|macos-x64|windows-x64> <dist-dir>',
  )
}
const distDir = resolve(rawDist)
const { target, file: pkgPath } = findPackage(distDir, matrix)
const { hex: realSha512, bytes: realBytes } = await sha512File(pkgPath)
const trusted = makeKeypair()
const untrusted = makeKeypair()

const work = mkdtempSync(join(tmpdir(), 'hb-updater-test-'))
const pubPemPath = join(work, 'test-release.pem')
writeFileSync(pubPemPath, trusted.pubPem)

const nextVersion = '99.0.0'
const goodStmt = Buffer.from(
  `hermitbox-desktop release\n${nextVersion}\n${target}\n${realSha512}\n`,
)
const goodSig = sign(null, goodStmt, trusted.priv)
if (!verify(null, goodStmt, trusted.pub, goodSig)) {
  throw new Error('ephemeral ML-DSA-65 signature did not self-verify')
}
const badSig = Buffer.from(goodSig)
badSig[0] ^= 0x01
const wrongKeySig = sign(null, goodStmt, untrusted.priv)
const wrongVerStmt = Buffer.from(
  `hermitbox-desktop release\n99.0.1\n${target}\n${realSha512}\n`,
)
const wrongVerSig = sign(null, wrongVerStmt, trusted.priv)

let base = ''
const server = createServer((req, res) => {
  const urlPath = new URL(req.url ?? '/', 'http://127.0.0.1').pathname
  const sendJson = (obj: unknown) => {
    const body = Buffer.from(JSON.stringify(obj))
    res.writeHead(200, {
      'content-type': 'application/json',
      'content-length': body.length,
    })
    res.end(body)
  }
  const sendBuf = (buf: Buffer) => {
    res.writeHead(200, { 'content-length': buf.length })
    res.end(buf)
  }
  const entry = (
    pkgUrl: string,
    opts?: { statement?: string; signature?: string; version?: string },
  ) => ({
    version: opts?.version ?? nextVersion,
    files: [
      {
        id: target,
        url: pkgUrl,
        bytes: realBytes,
        sha512: realSha512,
        ...(opts?.statement ? { statement: opts.statement } : {}),
        ...(opts?.signature ? { signature: opts.signature } : {}),
      },
    ],
  })

  if (urlPath === '/valid/downloads.json') {
    return sendJson(
      entry(`${base}/pkg/good`, {
        statement: `${base}/stmt/good`,
        signature: `${base}/sig/good`,
      }),
    )
  }
  if (urlPath === '/refuse-sha512/downloads.json') {
    return sendJson(
      entry(`${base}/pkg/tampered`, {
        statement: `${base}/stmt/good`,
        signature: `${base}/sig/good`,
      }),
    )
  }
  if (urlPath === '/refuse-sig/downloads.json') {
    return sendJson(
      entry(`${base}/pkg/good`, {
        statement: `${base}/stmt/good`,
        signature: `${base}/sig/bad`,
      }),
    )
  }
  if (urlPath === '/refuse-wrong-key/downloads.json') {
    return sendJson(
      entry(`${base}/pkg/good`, {
        statement: `${base}/stmt/good`,
        signature: `${base}/sig/wrong-key`,
      }),
    )
  }
  if (urlPath === '/refuse-statement/downloads.json') {
    return sendJson(
      entry(`${base}/pkg/good`, {
        statement: `${base}/stmt/wrong-ver`,
        signature: `${base}/sig/wrong-ver`,
      }),
    )
  }
  if (urlPath === '/refuse-unsigned/downloads.json') {
    return sendJson(entry(`${base}/pkg/good`))
  }
  if (urlPath === '/refuse-older/downloads.json') {
    return sendJson(entry(`${base}/pkg/good`, { version: '0.0.1' }))
  }
  if (urlPath === '/stmt/good') return sendBuf(goodStmt)
  if (urlPath === '/stmt/wrong-ver') return sendBuf(wrongVerStmt)
  if (urlPath === '/sig/good') return sendBuf(goodSig)
  if (urlPath === '/sig/bad') return sendBuf(badSig)
  if (urlPath === '/sig/wrong-key') return sendBuf(wrongKeySig)
  if (urlPath === '/sig/wrong-ver') return sendBuf(wrongVerSig)
  if (urlPath === '/pkg/good' || urlPath === '/pkg/tampered') {
    res.writeHead(200, { 'content-length': realBytes })
    const stream = createReadStream(pkgPath)
    let first = true
    stream.on('data', (chunk: Buffer) => {
      if (urlPath === '/pkg/tampered' && first && chunk.length > 0) {
        first = false
        const copy = Buffer.from(chunk)
        copy[0] ^= 0xff
        res.write(copy)
      } else {
        res.write(chunk)
      }
    })
    stream.on('end', () => res.end())
    stream.on('error', () => res.destroy())
    return
  }
  res.writeHead(404).end('not found')
})

await new Promise<void>((res) => server.listen(0, '127.0.0.1', res))
const addr = server.address()
if (!addr || typeof addr === 'string')
  throw new Error('server address unavailable')
base = `http://127.0.0.1:${addr.port}`

let installedBin = ''
let installedAppPath = ''
let linuxBeforeIno = 0
let macOldMarker = ''
const windowsOldTime = new Date('2020-01-01T00:00:00Z')
const runEnv: Record<string, string | undefined> = { ...process.env }

try {
  if (matrix === 'linux-x64') {
    installedAppPath = join(work, 'Hermitbox.AppImage')
    copyFileSync(pkgPath, installedAppPath)
    chmodSync(installedAppPath, 0o755)
    linuxBeforeIno = statSync(installedAppPath).ino
    installedBin = installedAppPath
    runEnv.APPIMAGE_EXTRACT_AND_RUN = '1'
  } else if (matrix.startsWith('macos-')) {
    const mnt = join(work, 'init-mnt')
    mkdirSync(mnt, { recursive: true })
    const attach = await runCmd('/usr/bin/hdiutil', [
      'attach',
      '-nobrowse',
      '-readonly',
      '-noautoopen',
      '-mountpoint',
      mnt,
      pkgPath,
    ])
    if (attach.status !== 0) {
      throw new Error(`hdiutil attach failed: ${attach.stderr}`)
    }
    try {
      installedAppPath = join(work, 'Hermitbox.app')
      const cp = await runCmd('/usr/bin/ditto', [
        join(mnt, 'Hermitbox.app'),
        installedAppPath,
      ])
      if (cp.status !== 0) throw new Error(`ditto failed: ${cp.stderr}`)
    } finally {
      await runCmd('/usr/bin/hdiutil', ['detach', '-force', mnt])
    }
    macOldMarker = join(
      installedAppPath,
      'Contents',
      'Resources',
      'updater-old-marker',
    )
    writeFileSync(macOldMarker, 'old')
    installedBin = join(
      installedAppPath,
      'Contents',
      'MacOS',
      'hermitbox-desktop',
    )
  } else {
    const inst = await runCmd(pkgPath, ['/S'])
    if (inst.status !== 0) {
      throw new Error(
        `initial NSIS /S install exited ${inst.status}: ${inst.stderr}`,
      )
    }
    installedBin = findWindowsExe()
    installedAppPath = installedBin
    utimesSync(installedBin, windowsOldTime, windowsOldTime)
  }

  const assertUntouched = (label: string) => {
    if (matrix === 'linux-x64') {
      const nowIno = statSync(installedAppPath).ino
      if (nowIno !== linuxBeforeIno) {
        throw new Error(
          `${label}: AppImage inode changed (${linuxBeforeIno} -> ${nowIno})`,
        )
      }
    } else if (matrix.startsWith('macos-')) {
      if (!existsSync(macOldMarker)) {
        throw new Error(`${label}: macOS old-bundle marker disappeared`)
      }
    } else {
      const nowMs = statSync(installedBin).mtimeMs
      if (Math.abs(nowMs - windowsOldTime.getTime()) > 2000) {
        throw new Error(
          `${label}: Windows exe mtime changed (${new Date(nowMs).toISOString()})`,
        )
      }
    }
  }

  const refusals: [string, string][] = [
    ['refuse-sha512', 'SHA-512'],
    ['refuse-sig', 'ML-DSA-65 signature'],
    ['refuse-wrong-key', 'ML-DSA-65 signature'],
    ['refuse-statement', 'signed statement'],
    ['refuse-unsigned', 'no ML-DSA-65 statement'],
    ['refuse-older', 'already on'],
  ]

  for (const [name, expectedReason] of refusals) {
    const reportPath = join(work, `${name}.json`)
    const markerPath = join(work, `${name}.restarted.json`)
    const res = await runCmd(
      installedBin,
      [
        '--self-test-update',
        '--feed',
        `${base}/${name}/downloads.json`,
        '--key',
        pubPemPath,
        '--report',
        reportPath,
        '--relaunch-marker',
        markerPath,
      ],
      runEnv,
    )
    if (res.status === 0) {
      throw new Error(`${name}: expected refusal exit code, got 0`)
    }
    if (!existsSync(reportPath)) {
      throw new Error(`${name}: no report written (${res.stderr})`)
    }
    const report = JSON.parse(readFileSync(reportPath, 'utf8')) as {
      ok: boolean
      error?: string
    }
    if (report.ok !== false || !report.error?.includes(expectedReason)) {
      throw new Error(
        `${name}: expected error containing ${JSON.stringify(expectedReason)}, got ${JSON.stringify(report)}`,
      )
    }
    if (existsSync(markerPath)) {
      throw new Error(`${name}: refused update still triggered a restart`)
    }
    assertUntouched(name)
    console.log(`[updater-test] ${name}: refused as expected (${report.error})`)
  }

  const validReportPath = join(work, 'valid.json')
  const relaunchMarker = join(work, 'restarted.json')
  const valid = await runCmd(
    installedBin,
    [
      '--self-test-update',
      '--feed',
      `${base}/valid/downloads.json`,
      '--key',
      pubPemPath,
      '--report',
      validReportPath,
      '--relaunch-marker',
      relaunchMarker,
    ],
    runEnv,
  )
  if (valid.status !== 0) {
    const detail = existsSync(validReportPath)
      ? readFileSync(validReportPath, 'utf8')
      : valid.stderr
    throw new Error(`valid update exited ${valid.status}: ${detail}`)
  }
  const report = JSON.parse(readFileSync(validReportPath, 'utf8')) as {
    ok: boolean
    pid: number
    version: string
    target: string
    sha512: string
  }
  if (
    !report.ok ||
    report.version !== nextVersion ||
    report.sha512 !== realSha512
  ) {
    throw new Error(`unexpected valid update report: ${JSON.stringify(report)}`)
  }

  let restarted: Record<string, unknown>
  try {
    restarted = await waitForJson(relaunchMarker, 90_000)
  } catch (err) {
    if (matrix === 'windows-x64' && process.env.LOCALAPPDATA) {
      const log = join(
        process.env.LOCALAPPDATA,
        'dev.hermitbox.desktop',
        'updates',
        'install.log',
      )
      if (existsSync(log)) {
        console.error(
          `[updater-test] Windows install.log:\n${readFileSync(log, 'utf8')}`,
        )
      }
    }
    throw err
  }
  if (restarted.pid === report.pid) {
    throw new Error(`restarted process kept the same pid ${report.pid}`)
  }

  if (matrix === 'linux-x64') {
    const afterIno = statSync(installedAppPath).ino
    if (afterIno === linuxBeforeIno) {
      throw new Error('AppImage inode did not change after valid update')
    }
  } else if (matrix.startsWith('macos-')) {
    if (existsSync(macOldMarker)) {
      throw new Error(
        'macOS old-bundle marker still present after valid update',
      )
    }
    const leftovers = readdirSync(work).filter((n) =>
      n.startsWith('.Hermitbox.app.'),
    )
    if (leftovers.length > 0) {
      throw new Error(`macOS update left behind: ${leftovers.join(', ')}`)
    }
  } else {
    const afterMs = statSync(installedBin).mtimeMs
    if (afterMs <= new Date('2021-01-01T00:00:00Z').getTime()) {
      throw new Error(
        `Windows exe was not replaced by NSIS (mtime still ${new Date(afterMs).toISOString()})`,
      )
    }
  }

  console.log(
    `[updater-test] ${matrix}: verified, installed, and restarted (old pid ${report.pid} -> new pid ${restarted.pid})`,
  )
} finally {
  server.close()
  try {
    rmSync(work, { recursive: true, force: true })
  } catch {
    // Best-effort cleanup on Windows if a file handle is still closing.
  }
}

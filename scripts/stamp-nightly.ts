// SPDX-FileCopyrightText: 2026 The Hermitbox Authors
// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Computes and stamps nightly pre-release versions (`<next_patch>-nightly.<YYYYMMDD>.<run>`)
 * for Hermitbox Desktop inside ephemeral CI builds. `compute` checks existing tags, dl.hbx.sh
 * stable releases, and dl.hbx.sh/desktop/nightly.json to avoid rebuilding an unchanged commit;
 * `stamp` updates src-tauri/Cargo.toml, src-tauri/Cargo.lock, and src-tauri/tauri.conf.json.
 *
 * Not for production stable releases or updating ui/package.json.
 */
import { execFileSync } from 'node:child_process'
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const SEMVER_CORE = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/
export const NIGHTLY_VERSION =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)-nightly\.(\d{8})\.([1-9]\d*)$/

export function readBaseVersion(cargoTomlPath: string): string {
  const text = readFileSync(cargoTomlPath, 'utf8')
  const match = /^version = "([^"\n]+)"$/m.exec(text)
  if (!match || !SEMVER_CORE.test(match[1] ?? ''))
    throw new Error(
      `Expected stable X.Y.Z version in ${cargoTomlPath}, got ${match?.[1] ?? 'missing'}`,
    )
  return match[1] as string
}

export function stampVersion(root: string, nightlyVersion: string) {
  if (!NIGHTLY_VERSION.test(nightlyVersion))
    throw new Error(`Invalid nightly desktop version: ${nightlyVersion}`)

  const cargoPath = join(root, 'src-tauri/Cargo.toml')
  const cargo = readFileSync(cargoPath, 'utf8')
  const nextCargo = cargo.replace(
    /^(\[package\]\nname = "hermitbox-desktop"\nversion = ")[^"\n]*(")/m,
    `$1${nightlyVersion}$2`,
  )
  if (nextCargo === cargo && !cargo.includes(`version = "${nightlyVersion}"`))
    throw new Error(`Failed to stamp version in ${cargoPath}`)
  writeFileSync(cargoPath, nextCargo)

  const lockPath = join(root, 'src-tauri/Cargo.lock')
  const lock = readFileSync(lockPath, 'utf8')
  const nextLock = lock.replace(
    /^(name = "hermitbox-desktop"\nversion = ")[^"\n]*(")/m,
    `$1${nightlyVersion}$2`,
  )
  if (
    nextLock === lock &&
    !lock.includes(`name = "hermitbox-desktop"\nversion = "${nightlyVersion}"`)
  )
    throw new Error(`Failed to stamp hermitbox-desktop in ${lockPath}`)
  writeFileSync(lockPath, nextLock)

  const confPath = join(root, 'src-tauri/tauri.conf.json')
  const conf = JSON.parse(readFileSync(confPath, 'utf8')) as {
    version?: string
  }
  conf.version = nightlyVersion
  writeFileSync(confPath, `${JSON.stringify(conf, null, 2)}\n`)
}

export type ComputeOptions = {
  baseVersion: string
  sha: string
  date: string
  runNumber: number
  knownTags: Set<string>
  nightlyFeed?: { version?: string; commit?: string } | null
  remoteExists?: (version: string) => Promise<boolean>
}

export async function computeNightlyPlan(opts: ComputeOptions) {
  if (!SEMVER_CORE.test(opts.baseVersion))
    throw new Error(`Invalid base version: ${opts.baseVersion}`)
  if (!/^[0-9a-f]{40}$/.test(opts.sha))
    throw new Error(`Invalid commit SHA: ${opts.sha}`)
  if (!/^\d{8}$/.test(opts.date)) throw new Error(`Invalid date: ${opts.date}`)
  if (!Number.isInteger(opts.runNumber) || opts.runNumber < 1)
    throw new Error(`Invalid runNumber: ${opts.runNumber}`)

  if (opts.nightlyFeed?.commit === opts.sha) {
    return {
      skip: true,
      nightly: false,
      version: opts.nightlyFeed.version ?? '',
    }
  }

  let [major, minor, patch] = opts.baseVersion.split('.').map(Number) as [
    number,
    number,
    number,
  ]
  for (;;) {
    const candidate = `${major}.${minor}.${patch}`
    const existsLocally = opts.knownTags.has(`v${candidate}`)
    const existsRemotely = opts.remoteExists
      ? await opts.remoteExists(candidate)
      : false
    if (!existsLocally && !existsRemotely) break
    patch += 1
  }
  const targetBase = `${major}.${minor}.${patch}`
  const seqPrefix = `${targetBase}-nightly.${opts.date}.`
  const knownSeqs = [opts.runNumber - 1]
  const allVersions = [
    ...[...opts.knownTags].map((t) => (t.startsWith('v') ? t.slice(1) : t)),
    ...(opts.nightlyFeed?.version ? [opts.nightlyFeed.version] : []),
  ]
  for (const version of allVersions) {
    if (!version.startsWith(seqPrefix)) continue
    const suffix = version.slice(seqPrefix.length)
    if (/^[1-9]\d*$/.test(suffix)) knownSeqs.push(Number(suffix))
  }
  const seq = Math.max(...knownSeqs) + 1
  return {
    skip: false,
    nightly: true,
    version: `${targetBase}-nightly.${opts.date}.${seq}`,
  }
}

async function main() {
  const [cmd, arg] = process.argv.slice(2)
  const root = process.cwd()
  if (cmd === 'stamp') {
    if (!arg) throw new Error('usage: stamp-nightly.ts stamp <version>')
    stampVersion(root, arg)
    return
  }
  if (cmd !== 'compute')
    throw new Error('usage: stamp-nightly.ts <compute|stamp>')

  const sha =
    process.env.GITHUB_SHA ||
    execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()
  const date = new Date().toISOString().slice(0, 10).replaceAll('-', '')
  const runNumber = Number(process.env.GITHUB_RUN_NUMBER ?? '1')
  const dlBase = (process.env.DL_BASE ?? 'https://dl.hbx.sh').replace(
    /\/+$/,
    '',
  )
  const rawTags = execFileSync('git', ['tag', '-l', 'v*'], {
    encoding: 'utf8',
  })
  const knownTags = new Set(
    rawTags
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean),
  )

  let nightlyFeed: { version?: string; commit?: string } | null = null
  const feedRes = await fetch(`${dlBase}/desktop/nightly.json`, {
    cache: 'no-store',
  })
  if (feedRes.status === 200)
    nightlyFeed = (await feedRes.json()) as {
      version?: string
      commit?: string
    }
  else if (feedRes.status !== 404)
    throw new Error(
      `Failed to read ${dlBase}/desktop/nightly.json (${feedRes.status})`,
    )

  const plan = await computeNightlyPlan({
    baseVersion: readBaseVersion(join(root, 'src-tauri/Cargo.toml')),
    sha,
    date,
    runNumber,
    knownTags,
    nightlyFeed,
    remoteExists: async (candidate) => {
      const res = await fetch(`${dlBase}/desktop/${candidate}/SHA512SUMS`, {
        method: 'HEAD',
      })
      if (res.status === 200) return true
      if (res.status === 404) return false
      throw new Error(
        `Unexpected status ${res.status} checking ${dlBase}/desktop/${candidate}/SHA512SUMS`,
      )
    },
  })

  const lines = [
    `skip=${plan.skip}`,
    `nightly=${plan.nightly}`,
    `version=${plan.version}`,
  ]
  if (process.env.GITHUB_OUTPUT)
    appendFileSync(process.env.GITHUB_OUTPUT, `${lines.join('\n')}\n`)
  console.log(lines.join('\n'))
}

if (import.meta.main) await main()

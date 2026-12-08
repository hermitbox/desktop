// SPDX-FileCopyrightText: 2026 The Hermitbox Authors
// SPDX-License-Identifier: AGPL-3.0-only
/** Tests for scripts/stamp-nightly.ts: nightly version computation and locked Cargo stamping. */
import { expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import {
  cpSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  computeNightlyPlan,
  readBaseVersion,
  stampVersion,
} from './stamp-nightly.ts'

test('computeNightlyPlan bumps released versions, advances sequence, and skips unchanged commits', async () => {
  const shaA = 'a'.repeat(40)
  const shaB = 'b'.repeat(40)
  const fresh = await computeNightlyPlan({
    baseVersion: '0.1.7',
    sha: shaA,
    date: '20261208',
    runNumber: 1,
    knownTags: new Set(['v0.1.7']),
    nightlyFeed: null,
  })
  expect(fresh).toEqual({
    skip: false,
    nightly: true,
    version: '0.1.8-nightly.20261208.1',
  })

  const monotonic = await computeNightlyPlan({
    baseVersion: '0.1.7',
    sha: shaB,
    date: '20261208',
    runNumber: 1,
    knownTags: new Set(['v0.1.7', 'v0.1.8-nightly.20261208.3']),
    nightlyFeed: { version: '0.1.8-nightly.20261208.3', commit: shaA },
  })
  expect(monotonic).toEqual({
    skip: false,
    nightly: true,
    version: '0.1.8-nightly.20261208.4',
  })

  const unchanged = await computeNightlyPlan({
    baseVersion: '0.1.7',
    sha: shaA,
    date: '20261208',
    runNumber: 2,
    knownTags: new Set(['v0.1.7']),
    nightlyFeed: { version: '0.1.8-nightly.20261208.1', commit: shaA },
  })
  expect(unchanged).toEqual({
    skip: true,
    nightly: false,
    version: '0.1.8-nightly.20261208.1',
  })
})

test('stampVersion updates Cargo.toml, Cargo.lock, and tauri.conf.json while keeping --locked valid', () => {
  const root = new URL('..', import.meta.url).pathname
  const stage = mkdtempSync(join(tmpdir(), 'hermitbox-desktop-stamp-'))
  try {
    mkdirSync(join(stage, 'src-tauri/src'), { recursive: true })
    for (const file of [
      'src-tauri/Cargo.toml',
      'src-tauri/Cargo.lock',
      'src-tauri/tauri.conf.json',
      'src-tauri/build.rs',
    ])
      cpSync(join(root, file), join(stage, file))
    cpSync(join(root, 'src-tauri/src'), join(stage, 'src-tauri/src'), {
      recursive: true,
    })
    cpSync(join(root, 'src-tauri/icons'), join(stage, 'src-tauri/icons'), {
      recursive: true,
    })
    cpSync(join(root, 'keys'), join(stage, 'keys'), { recursive: true })
    cpSync(join(root, 'brand-src'), join(stage, 'brand-src'), {
      recursive: true,
    })
    cpSync(join(root, 'pins.json'), join(stage, 'pins.json'))
    mkdirSync(join(stage, 'ui/dist'), { recursive: true })
    writeFileSync(join(stage, 'ui/dist/index.html'), '<!doctype html>')

    const nightly = '0.1.8-nightly.20261208.1'
    stampVersion(stage, nightly)

    expect(readFileSync(join(stage, 'src-tauri/Cargo.toml'), 'utf8')).toContain(
      `version = "${nightly}"`,
    )
    expect(readFileSync(join(stage, 'src-tauri/Cargo.lock'), 'utf8')).toContain(
      `name = "hermitbox-desktop"\nversion = "${nightly}"`,
    )
    expect(
      (
        JSON.parse(
          readFileSync(join(stage, 'src-tauri/tauri.conf.json'), 'utf8'),
        ) as { version: string }
      ).version,
    ).toBe(nightly)

    const meta = spawnSync(
      'cargo',
      [
        'metadata',
        '--locked',
        '--no-deps',
        '--manifest-path',
        join(stage, 'src-tauri/Cargo.toml'),
        '--format-version',
        '1',
      ],
      { encoding: 'utf8' },
    )
    expect(meta.status, meta.stderr).toBe(0)
  } finally {
    rmSync(stage, { recursive: true, force: true })
  }
}, 30_000)

test('readBaseVersion and stampVersion handle CRLF line endings', () => {
  const stage = mkdtempSync(join(tmpdir(), 'hermitbox-desktop-crlf-'))
  try {
    mkdirSync(join(stage, 'src-tauri'), { recursive: true })
    writeFileSync(
      join(stage, 'src-tauri/Cargo.toml'),
      '[package]\r\nname = "hermitbox-desktop"\r\nversion = "0.1.7"\r\n',
    )
    writeFileSync(
      join(stage, 'src-tauri/Cargo.lock'),
      '[[package]]\r\nname = "hermitbox-desktop"\r\nversion = "0.1.7"\r\n',
    )
    writeFileSync(
      join(stage, 'src-tauri/tauri.conf.json'),
      JSON.stringify({ version: '0.1.7' }) + '\r\n',
    )
    expect(readBaseVersion(join(stage, 'src-tauri/Cargo.toml'))).toBe('0.1.7')
    const nightly = '0.1.8-nightly.20261208.1'
    stampVersion(stage, nightly)
    expect(readFileSync(join(stage, 'src-tauri/Cargo.toml'), 'utf8')).toBe(
      `[package]\r\nname = "hermitbox-desktop"\r\nversion = "${nightly}"\r\n`,
    )
    expect(readFileSync(join(stage, 'src-tauri/Cargo.lock'), 'utf8')).toBe(
      `[[package]]\r\nname = "hermitbox-desktop"\r\nversion = "${nightly}"\r\n`,
    )
  } finally {
    rmSync(stage, { recursive: true, force: true })
  }
})

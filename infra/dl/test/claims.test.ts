import { expect, test } from 'bun:test'
import worker, { mayWrite, WRITER } from '../src/index.ts'

const good = {
  repository: WRITER.repository,
  ref: WRITER.ref,
  event_name: 'push',
  job_workflow_ref: WRITER.workflow,
}

test('only the main Build workflow of hermitbox/desktop may publish stable or nightly', () => {
  expect(mayWrite(good, 'stable')).toBe(true)
  expect(mayWrite(good, 'nightly')).toBe(false)
  expect(mayWrite({ ...good, event_name: 'schedule' }, 'nightly')).toBe(true)
  expect(
    mayWrite({ ...good, event_name: 'workflow_dispatch' }, 'nightly'),
  ).toBe(true)
  expect(mayWrite({ ...good, event_name: 'schedule' }, 'stable')).toBe(false)
  expect(mayWrite({ ...good, event_name: 'workflow_dispatch' }, 'stable')).toBe(
    false,
  )
  expect(mayWrite({ ...good, ref: 'refs/heads/claude/x' }, 'stable')).toBe(
    false,
  )
  expect(mayWrite({ ...good, ref: 'refs/heads/claude/x' }, 'nightly')).toBe(
    false,
  )
  expect(mayWrite({ ...good, repository: 'someone/desktop' }, 'nightly')).toBe(
    false,
  )
  expect(mayWrite({ ...good, event_name: 'pull_request' }, 'nightly')).toBe(
    false,
  )
  expect(
    mayWrite(
      {
        ...good,
        event_name: 'schedule',
        job_workflow_ref:
          'hermitbox/desktop/.github/workflows/other.yml@refs/heads/main',
      },
      'nightly',
    ),
  ).toBe(false)
})

test('worker serves /desktop/downloads.json and /desktop/nightly.json independently and protects stable writes', async () => {
  const objects = new Map<string, { body: string; httpEtag: string }>()
  objects.set('desktop/downloads.json', {
    body: '{"version":"0.1.7"}',
    httpEtag: '"stable"',
  })
  objects.set('desktop/nightly.json', {
    body: '{"version":"0.1.8-nightly.20261208.1"}',
    httpEtag: '"nightly"',
  })
  objects.set('desktop/0.1.8-nightly.20261208.1/Hermitbox.AppImage', {
    body: 'appimage',
    httpEtag: '"nbin"',
  })
  const env = {
    FILES: {
      head: async (key: string) => {
        const entry = objects.get(key)
        return entry
          ? { httpEtag: entry.httpEtag, size: entry.body.length }
          : null
      },
      get: async (key: string) => {
        const entry = objects.get(key)
        return entry
          ? {
              httpEtag: entry.httpEtag,
              size: entry.body.length,
              body: entry.body,
            }
          : null
      },
    } as unknown as R2Bucket,
    ASSETS: {
      fetch: async () => new Response('asset'),
    } as unknown as Fetcher,
  }
  const stableRes = await worker.fetch(
    new Request('https://dl.hbx.sh/desktop/downloads.json'),
    env,
  )
  expect(stableRes.status).toBe(200)
  expect(await stableRes.text()).toBe('{"version":"0.1.7"}')
  expect(stableRes.headers.get('cache-control')).toBe('public, max-age=60')

  const nightlyRes = await worker.fetch(
    new Request('https://dl.hbx.sh/desktop/nightly.json'),
    env,
  )
  expect(nightlyRes.status).toBe(200)
  expect(await nightlyRes.text()).toBe('{"version":"0.1.8-nightly.20261208.1"}')
  expect(nightlyRes.headers.get('cache-control')).toBe('public, max-age=60')

  const nightlyArt = await worker.fetch(
    new Request(
      'https://dl.hbx.sh/desktop/0.1.8-nightly.20261208.1/Hermitbox.AppImage',
    ),
    env,
  )
  expect(nightlyArt.status).toBe(200)
  expect(nightlyArt.headers.get('cache-control')).toBe(
    'public, max-age=31536000, immutable',
  )
  expect(nightlyArt.headers.get('content-disposition')).toBe(
    'attachment; filename="Hermitbox.AppImage"',
  )

  const unauthPut = await worker.fetch(
    new Request('https://dl.hbx.sh/desktop/nightly.json', {
      method: 'PUT',
      body: '{}',
    }),
    env,
  )
  expect(unauthPut.status).toBe(403)
})

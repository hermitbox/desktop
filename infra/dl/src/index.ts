// SPDX-License-Identifier: AGPL-3.0-only
/**
 * dl.hbx.sh: Hermitbox Desktop's downloads. Reads are public: `/desktop/downloads.json` lists the
 * newest version's files (the shape hermitbox.dev's download page reads) and `/desktop/<version>/<file>`
 * serves them from R2. Writes come only from hermitbox/desktop's Build workflow on a push to main,
 * proved by GitHub's OIDC token for this audience; a version's files are written once and never
 * replaced, and only downloads.json moves.
 * Everything else is the download page, from static assets. Not for anything but the app's files.
 */
import { createRemoteJWKSet, jwtVerify } from 'jose'

export interface Env {
  FILES: R2Bucket
  ASSETS: Fetcher
}

export const AUDIENCE = 'https://dl.hbx.sh'
const ISSUER = 'https://token.actions.githubusercontent.com'
const JWKS = createRemoteJWKSet(new URL(`${ISSUER}/.well-known/jwks`))
export const WRITER = {
  repository: 'hermitbox/desktop',
  ref: 'refs/heads/main',
  workflow: 'hermitbox/desktop/.github/workflows/build.yml@refs/heads/main',
}
const STABLE_BUILD = /^\/desktop\/(\d+\.\d+\.\d+)\/([A-Za-z0-9._+-]{1,200})$/
const NIGHTLY_BUILD =
  /^\/desktop\/(\d+\.\d+\.\d+-nightly\.\d{8}\.[1-9]\d*)\/([A-Za-z0-9._+-]{1,200})$/
const LATEST = '/desktop/downloads.json'
const NIGHTLY = '/desktop/nightly.json'

export type PublishChannel = 'stable' | 'nightly'

/** Whether a token's claims are those of the one workflow that may publish on `channel`. */
export function mayWrite(
  claims: Record<string, unknown>,
  channel: PublishChannel = 'stable',
) {
  const validEvent =
    channel === 'nightly'
      ? claims.event_name === 'schedule' ||
        claims.event_name === 'workflow_dispatch'
      : claims.event_name === 'push'
  return (
    claims.repository === WRITER.repository &&
    claims.ref === WRITER.ref &&
    validEvent &&
    claims.job_workflow_ref === WRITER.workflow
  )
}

const TYPES: Record<string, string> = {
  json: 'application/json',
  AppImage: 'application/vnd.appimage',
  deb: 'application/vnd.debian.binary-package',
  rpm: 'application/x-rpm',
  dmg: 'application/x-apple-diskimage',
  exe: 'application/vnd.microsoft.portable-executable',
  txt: 'text/plain; charset=utf-8',
  statement: 'text/plain; charset=utf-8',
  sig: 'application/octet-stream',
}
const type = (name: string) =>
  TYPES[name.split('.').pop() ?? ''] ?? 'application/octet-stream'

async function writer(request: Request, channel: PublishChannel) {
  const token = request.headers.get('authorization')?.replace(/^Bearer /, '')
  if (!token) return false
  try {
    const { payload } = await jwtVerify(token, JWKS, {
      issuer: ISSUER,
      audience: AUDIENCE,
    })
    return mayWrite(payload, channel)
  } catch {
    return false
  }
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url)
    const path = url.pathname
    const stableBuild = path.match(STABLE_BUILD)
    const nightlyBuild = path.match(NIGHTLY_BUILD)
    const build = stableBuild ?? nightlyBuild
    const isNightly = path === NIGHTLY || nightlyBuild !== null
    if (path !== LATEST && path !== NIGHTLY && !build)
      return env.ASSETS.fetch(request)
    if (request.method === 'GET' || request.method === 'HEAD') {
      const key = path.slice(1)
      const object: R2Object | R2ObjectBody | null =
        request.method === 'HEAD'
          ? await env.FILES.head(key)
          : await env.FILES.get(key)
      if (!object) return new Response('Not found\n', { status: 404 })
      const headers = new Headers({
        'content-type': type(key),
        etag: object.httpEtag,
        'cache-control':
          path === LATEST || path === NIGHTLY
            ? 'public, max-age=60'
            : 'public, max-age=31536000, immutable',
      })
      if (build)
        headers.set('content-disposition', `attachment; filename="${build[2]}"`)
      if (object.size !== undefined)
        headers.set('content-length', String(object.size))
      return new Response(
        'body' in object ? (object as R2ObjectBody).body : null,
        { headers },
      )
    }
    if (request.method !== 'PUT')
      return new Response('Method not allowed\n', {
        status: 405,
        headers: { allow: 'GET, HEAD, PUT' },
      })
    const channel: PublishChannel = isNightly ? 'nightly' : 'stable'
    if (!(await writer(request, channel)))
      return new Response('Only hermitbox/desktop main builds publish here\n', {
        status: 403,
      })
    const key = path.slice(1)
    if (build && (await env.FILES.head(key)))
      return new Response('Already published; a version never changes\n', {
        status: 409,
      })
    // Large files go in parts (a request body has a size limit): ?uploads starts, ?upload=&part=
    // sends one part, ?upload=&complete with the parts' list finishes.
    const upload = url.searchParams.get('upload')
    if (url.searchParams.has('uploads')) {
      const started = await env.FILES.createMultipartUpload(key, {
        httpMetadata: { contentType: type(key) },
      })
      return Response.json({ upload: started.uploadId })
    }
    if (upload && url.searchParams.has('part')) {
      const part = await env.FILES.resumeMultipartUpload(
        key,
        upload,
      ).uploadPart(
        Number(url.searchParams.get('part')),
        request.body ?? new Uint8Array(),
      )
      return Response.json(part)
    }
    if (upload && url.searchParams.has('complete')) {
      await env.FILES.resumeMultipartUpload(key, upload).complete(
        (await request.json()) as R2UploadedPart[],
      )
      return new Response(null, { status: 201 })
    }
    await env.FILES.put(key, request.body, {
      httpMetadata: { contentType: type(key) },
    })
    return new Response(null, { status: 201 })
  },
}

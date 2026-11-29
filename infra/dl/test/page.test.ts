import { expect, test } from 'bun:test'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { AGENT_PROMPT, CURSOR_LINK } from '../../../ui/src/lib/icons.ts'

test('the page copies the canonical prompt verbatim and offers no ChatGPT button', () => {
  execFileSync('node', ['build.mjs'], {
    cwd: new URL('..', import.meta.url).pathname,
  })
  const html = readFileSync(
    new URL('../public/index.html', import.meta.url),
    'utf8',
  )
  const js = readFileSync(new URL('../public/page.js', import.meta.url), 'utf8')
  const copied = html.match(
    /hb-agent__copy--primary" data-copy-text="([^"]*)"/,
  )?.[1]
  const decode = (s: string) =>
    s
      .replace(/&quot;/g, '"')
      .replace(/&lt;/g, '<')
      .replace(/&amp;/g, '&')
  expect(decode(copied ?? '')).toBe(AGENT_PROMPT)
  expect(js).toContain(CURSOR_LINK)
  expect(`${html}${js}`).not.toContain('ChatGPT')
  expect(html).toContain('No build is published yet')
})

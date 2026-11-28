// The download page: reads /desktop/latest.json and lists each platform's files with their SHA-256.
;(async () => {
  const PLATFORMS = [
    ['linux', 'x86_64', 'Linux', 'AppImage for any distribution; .deb and .rpm for your package manager'],
    ['macos', 'aarch64', 'macOS, Apple silicon', 'macOS 13 or later'],
    ['macos', 'x86_64', 'macOS, Intel', 'macOS 13 or later'],
    ['windows', 'x86_64', 'Windows', 'Windows 10 or 11 with WSL2'],
  ]
  const AGENTS = [
    ['Claude', 'https://docs.hermitbox.dev/connect/mcp/claude'],
    ['Cursor', 'cursor://anysphere.cursor-deeplink/mcp/install?name=hermitbox&config=' + encodeURIComponent(btoa(JSON.stringify({ command: 'hermitbox', args: ['mcp'] })))],
    ['VS Code', 'https://docs.hermitbox.dev/connect/mcp/copilot'],
    ['Codex', 'https://docs.hermitbox.dev/connect/mcp/codex'],
    ['ChatGPT', 'https://docs.hermitbox.dev/connect/mcp'],
  ]
  const el = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag)
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v)
    e.append(...kids)
    return e
  }
  const targets = document.getElementById('targets')
  for (const [name, href] of AGENTS) targets.append(el('a', { class: 'hb-agent__target', href }, el('small', {}, 'add to'), name))
  const mb = (n) => `${(n / 1048576).toFixed(0)} MB`
  try {
    const latest = await (await fetch('/desktop/latest.json', { cache: 'no-cache' })).json()
    document.getElementById('build').textContent = `Version ${latest.version}, built ${new Date(latest.publishedAt).toUTCString()} from ${latest.commit.slice(0, 7)}.`
    document.getElementById('sums').href = `/desktop/builds/${latest.commit}/SHA256SUMS`
    const cards = document.getElementById('cards')
    for (const [os, arch, title, note] of PLATFORMS) {
      const files = latest.files.filter((f) => f.os === os && f.arch === arch)
      const body = el('div', { class: 'hb-card__body' }, el('p', { class: 'muted', style: 'margin:0' }, note))
      for (const f of files) {
        body.append(el('div', { class: 'file' },
          el('a', { class: `hb-btn ${f === files[0] ? 'hb-btn--primary' : 'hb-btn--secondary'}`, href: `/desktop/builds/${latest.commit}/${f.name}` }, `Download ${f.kind} · ${mb(f.size)}`),
          el('span', { class: 'sum' }, `sha256 ${f.sha256}`)))
      }
      if (!files.length) body.append(el('p', { class: 'muted' }, 'No build for this machine yet.'))
      cards.append(el('div', { class: 'hb-card' }, el('div', { class: 'hb-card__bar' }, el('span', {}, title), el('b', {}, files.length ? 'ready' : 'none')), body))
    }
  } catch {
    document.getElementById('build').textContent = 'No build is published yet.'
  }
  window.Hermitbox?.mount()
})()

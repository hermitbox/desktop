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
  // The design system's plug icon (12px grid), as the app draws it.
  const plug = () => {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
    for (const [k, v] of Object.entries({ class: 'hb-icon', width: 12, height: 12, viewBox: '0 0 12 12', 'shape-rendering': 'crispEdges', 'aria-hidden': 'true' })) svg.setAttribute(k, v)
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path')
    path.setAttribute('fill', 'currentColor')
    path.setAttribute('d', 'M3 1h1v1h-1zM8 1h1v1h-1zM3 2h1v1h-1zM8 2h1v1h-1zM2 3h8v1h-8zM2 4h8v1h-8zM2 5h8v1h-8zM3 6h6v1h-6zM4 7h4v1h-4zM5 8h2v1h-2zM5 9h2v1h-2zM5 10h2v1h-2z')
    svg.append(path)
    return svg
  }
  for (const [name, href] of AGENTS) targets.append(el('a', { class: 'hb-agent__target', href }, plug(), el('small', {}, 'add to'), name))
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

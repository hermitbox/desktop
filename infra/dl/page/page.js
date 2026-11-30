// The download page: reads /desktop/downloads.json and lists each platform's files with their SHA-512.
;(async () => {
  // [id prefix, title, note, { id: label }]: ids as hermitbox.dev's download page names them.
  const PLATFORMS = [
    [
      'linux-x86_64',
      'Linux',
      'AppImage for any distribution; .deb and .rpm for your package manager',
      { appimage: 'AppImage', deb: '.deb', rpm: '.rpm' },
    ],
    [
      'macos-aarch64',
      'macOS, Apple silicon',
      'macOS 13 or later',
      { dmg: '.dmg' },
    ],
    ['macos-x86_64', 'macOS, Intel', 'macOS 13 or later', { dmg: '.dmg' }],
    [
      'windows-x86_64',
      'Windows',
      'Windows 10 or 11 with WSL2',
      { exe: 'installer' },
    ],
  ]
  // build.mjs puts the app's own links here (ui/src/lib/icons.ts): Cursor's install link, which
  // is one click; the others go to their steps on docs.hermitbox.dev.
  const AGENTS = __AGENT_LINKS__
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
    for (const [k, v] of Object.entries({
      class: 'hb-icon',
      width: 12,
      height: 12,
      viewBox: '0 0 12 12',
      'shape-rendering': 'crispEdges',
      'aria-hidden': 'true',
    }))
      svg.setAttribute(k, v)
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path')
    path.setAttribute('fill', 'currentColor')
    path.setAttribute(
      'd',
      'M3 1h1v1h-1zM8 1h1v1h-1zM3 2h1v1h-1zM8 2h1v1h-1zM2 3h8v1h-8zM2 4h8v1h-8zM2 5h8v1h-8zM3 6h6v1h-6zM4 7h4v1h-4zM5 8h2v1h-2zM5 9h2v1h-2zM5 10h2v1h-2z',
    )
    svg.append(path)
    return svg
  }
  for (const [name, href] of AGENTS)
    targets.append(
      el(
        'a',
        { class: 'hb-agent__target', href },
        plug(),
        el('small', {}, 'add to'),
        name,
      ),
    )
  const mb = (n) => `${(n / 1048576).toFixed(0)} MB`
  // The visitor's machine, as the download ids name it. Client hints answer where the browser has
  // them (platform and architecture); otherwise navigator.platform and the user agent. A Mac's
  // browser without client hints reports Intel on Apple silicon too, so its architecture stays
  // unknown and both Mac builds are offered. No answer, or no build for it, keeps the usual order.
  async function detectMachine() {
    const ua = navigator.userAgent || ''
    if (/Android|iPhone|iPad|iPod|CrOS/.test(ua)) return { prefixes: [] }
    let os = null
    let arch = null
    try {
      const hints = await navigator.userAgentData?.getHighEntropyValues([
        'platform',
        'architecture',
        'bitness',
      ])
      if (hints) {
        os =
          { macOS: 'macos', Windows: 'windows', Linux: 'linux' }[
            hints.platform
          ] ?? null
        if (hints.architecture === 'arm') arch = 'aarch64'
        if (hints.architecture === 'x86') arch = 'x86_64'
      }
    } catch {
      // No client hints: fall through to the older answers.
    }
    const platform = navigator.platform || ''
    if (!os) {
      if (/^Mac/.test(platform) || /Macintosh/.test(ua)) os = 'macos'
      else if (/^Win/.test(platform) || /Windows/.test(ua)) os = 'windows'
      else if (/Linux/.test(platform) || /Linux|X11/.test(ua)) os = 'linux'
    }
    if (!arch && os !== 'macos') {
      if (/aarch64|arm64|armv8/i.test(`${platform} ${ua}`)) arch = 'aarch64'
      else if (/x86_64|x64|amd64|Win64|WOW64|Win32/i.test(`${platform} ${ua}`))
        arch = 'x86_64'
    }
    if (os === 'macos')
      return {
        prefixes: arch ? [`macos-${arch}`] : ['macos-aarch64', 'macos-x86_64'],
      }
    // Windows on Arm would emulate the app, but WSL runs an Arm Linux there, and the app carries only
    // the x86_64 WSL image: such a machine is not matched until an Arm image exists.
    if (os === 'windows' && arch !== 'aarch64')
      return { prefixes: ['windows-x86_64'] }
    if (os === 'linux' && arch) return { prefixes: [`linux-${arch}`] }
    return { prefixes: [] }
  }
  // "Check what you downloaded": each platform's own commands for its main download, as run on
  // that platform (desktop run 46411232947). The visitor's platform is selected; the others are
  // one tab away.
  const COMMANDS = {
    linux: (f, base) => [
      [
        'Its SHA-512, which is the one beside the download:',
        [`sha512sum ${f}`],
      ],
      [
        'The signature over its statement, with the desktop release key. It prints “Signature Verified Successfully”.',
        [
          `for n in ${f}.statement ${f}.statement.sig desktop-release.pem; do curl -fsSLO "${base}/$n"; done`,
          `openssl pkeyutl -verify -pubin -inkey desktop-release.pem -rawin -in ${f}.statement -sigfile ${f}.statement.sig`,
        ],
        'This needs OpenSSL 3.5 or later: Debian 13 has it; Ubuntu 24.04, Ubuntu 25.04 and Fedora 42 have older ones without ML-DSA. Without it, the same check runs in a container:',
        [
          `docker run --rm -v "$PWD:/w" -w /w alpine:3.22 sh -c 'apk add -q openssl && openssl pkeyutl -verify -pubin -inkey desktop-release.pem -rawin -in ${f}.statement -sigfile ${f}.statement.sig'`,
        ],
      ],
      [
        'That the statement names this file:',
        [
          `[ "$(tail -n 1 ${f}.statement)" = "$(sha512sum ${f} | cut -d' ' -f1)" ] && echo "the statement names this file"`,
        ],
      ],
    ],
    macos: (f, base) => [
      [
        'Its SHA-512, which is the one beside the download:',
        [`shasum -a 512 ${f}`],
      ],
      [
        "The signature over its statement, with the desktop release key. macOS's own openssl is LibreSSL, which has no ML-DSA; Homebrew's OpenSSL has it. It prints “Signature Verified Successfully”.",
        [
          `for n in ${f}.statement ${f}.statement.sig desktop-release.pem; do curl -fsSLO "${base}/$n"; done`,
          'brew install openssl@3',
          `"$(brew --prefix openssl@3)/bin/openssl" pkeyutl -verify -pubin -inkey desktop-release.pem -rawin -in ${f}.statement -sigfile ${f}.statement.sig`,
        ],
      ],
      [
        'That the statement names this file:',
        [
          `[ "$(tail -n 1 ${f}.statement)" = "$(shasum -a 512 ${f} | cut -d' ' -f1)" ] && echo "the statement names this file"`,
        ],
      ],
    ],
    windows: (f, base) => [
      [
        'In PowerShell, its SHA-512, which is the one beside the download, in capitals:',
        [`Get-FileHash -Algorithm SHA512 .\\${f}`],
      ],
      [
        'The signature over its statement, with the desktop release key. Windows has no OpenSSL of its own; Git for Windows brings one with ML-DSA (3.5 or later). It prints “Signature Verified Successfully”.',
        [
          `foreach ($n in '${f}.statement', '${f}.statement.sig', 'desktop-release.pem') { curl.exe -fsSLO "${base}/$n" }`,
          `& 'C:\\Program Files\\Git\\usr\\bin\\openssl.exe' pkeyutl -verify -pubin -inkey desktop-release.pem -rawin -in ${f}.statement -sigfile ${f}.statement.sig`,
        ],
      ],
      [
        'That the statement names this file (it prints True):',
        [
          `(Get-FileHash -Algorithm SHA512 .\\${f}).Hash.ToLower() -eq (Get-Content .\\${f}.statement)[-1]`,
        ],
      ],
    ],
  }
  function checks(platforms, mine, filesOf, version) {
    const base = `https://dl.hbx.sh/desktop/${version}`
    const tabs = document.getElementById('check-tabs')
    const panel = document.getElementById('check-panel')
    const shown = platforms
      .map((p) => [p, filesOf(p[0], p[3])[0]])
      .filter(([, f]) => f)
    if (!shown.length) return
    const show = ([[prefix], f]) => {
      for (const t of tabs.children) {
        const on = t.dataset.prefix === prefix
        t.setAttribute('aria-selected', String(on))
        // Within the tab row only, so a narrow screen shows the selected tab without the page moving.
        if (on)
          tabs.scrollLeft +=
            t.getBoundingClientRect().left - tabs.getBoundingClientRect().left
      }
      panel.setAttribute('aria-labelledby', `tab-${prefix}`)
      const name = f.url.split('/').pop()
      // A release published without the signing key has digests alone: its checksum step only.
      const steps = COMMANDS[prefix.split('-')[0]](name, base).slice(
        0,
        f.statement && f.signature ? undefined : 1,
      )
      panel.replaceChildren(
        ...steps.flatMap(([title, lines, note, more]) => [
          el('h3', { class: 'h3' }, title),
          el('pre', { class: 'hb-code' }, el('code', {}, lines.join('\n'))),
          ...(note
            ? [
                el('p', {}, note),
                el(
                  'pre',
                  { class: 'hb-code' },
                  el('code', {}, more.join('\n')),
                ),
              ]
            : []),
        ]),
      )
    }
    for (const entry of shown) {
      const [[prefix, title]] = entry
      const tab = el(
        'button',
        {
          type: 'button',
          class: 'hb-tab',
          role: 'tab',
          id: `tab-${prefix}`,
          'aria-controls': 'check-panel',
          'data-prefix': prefix,
        },
        title,
      )
      tab.addEventListener('click', () => show(entry))
      tabs.append(tab)
    }
    // Left and right move between tabs, as a tab list does.
    tabs.addEventListener('keydown', (e) => {
      const all = [...tabs.children]
      const at = all.indexOf(document.activeElement)
      if (at < 0 || !['ArrowLeft', 'ArrowRight'].includes(e.key)) return
      const next =
        all[(at + (e.key === 'ArrowRight' ? 1 : all.length - 1)) % all.length]
      next.focus()
      next.click()
    })
    document.getElementById('signed').hidden = !shown.some(
      ([, f]) => f.statement && f.signature,
    )
    document.getElementById('check').hidden = false
    show(shown.find(([p]) => p === mine) ?? shown[0])
  }
  try {
    const list = await (
      await fetch('/desktop/downloads.json', { cache: 'no-cache' })
    ).json()
    if (!list.files?.length) throw new Error('no files')
    document
      .getElementById('build')
      .replaceChildren(
        el(
          'p',
          { class: 'muted' },
          `Version ${list.version}${list.publishedAt ? `, published ${new Date(list.publishedAt).toUTCString()}` : ''}.`,
        ),
      )
    document.getElementById('signing').hidden = false
    document.getElementById('sums').href = `/desktop/${list.version}/SHA512SUMS`
    document.getElementById('key').href =
      `/desktop/${list.version}/desktop-release.pem`
    const cards = document.getElementById('cards')
    // When the visitor's machine is known, its card holds the page's one main button.
    // A platform's files in its card's order (its first kind is its main download), whatever the
    // list's order.
    const filesOf = (prefix, kinds) => {
      const order = Object.keys(kinds)
      return list.files
        .filter(
          (f) =>
            f.id.startsWith(`${prefix}-`) &&
            f.url.startsWith('https://dl.hbx.sh/'),
        )
        .sort(
          (a, b) =>
            order.indexOf(a.id.slice(prefix.length + 1)) -
            order.indexOf(b.id.slice(prefix.length + 1)),
        )
    }
    const card = ([prefix, title, note, kinds], mine, quiet) => {
      const files = filesOf(prefix, kinds)
      const body = el(
        'div',
        { class: 'hb-card__body' },
        el('p', { class: 'muted', style: 'margin:0' }, note),
      )
      for (const f of files) {
        body.append(
          el(
            'div',
            { class: 'file' },
            el(
              'a',
              {
                class: `hb-btn ${f === files[0] && !quiet ? 'hb-btn--primary' : 'hb-btn--secondary'}`,
                href: f.url,
              },
              `Download ${kinds[f.id.slice(prefix.length + 1)] ?? ''} · ${mb(f.bytes)}`,
            ),
            el('span', { class: 'sum' }, `sha512 ${f.sha512}`),
            ...(f.statement && f.signature
              ? [
                  el(
                    'span',
                    { class: 'sum' },
                    el(
                      'a',
                      { class: 'hb-link', href: f.statement },
                      'ML-DSA-65 statement',
                    ),
                    ' · ',
                    el(
                      'a',
                      { class: 'hb-link', href: f.signature },
                      'signature',
                    ),
                  ),
                ]
              : []),
          ),
        )
      }
      if (!files.length)
        body.append(
          el('p', { class: 'muted' }, 'No build for this machine yet.'),
        )
      return el(
        'div',
        { class: mine ? 'hb-card mine' : 'hb-card' },
        el(
          'div',
          { class: 'hb-card__bar' },
          el('span', {}, title),
          mine
            ? el('span', { class: 'hb-badge hb-badge--info' }, 'your machine')
            : el('b', {}, files.length ? 'ready' : 'none'),
        ),
        body,
      )
    }
    const machine = await detectMachine()
    const mine = PLATFORMS.filter(([prefix]) =>
      machine.prefixes.includes(prefix),
    )
    if (mine.length > 1)
      cards.append(
        el(
          'p',
          { class: 'muted pick' },
          'Your browser does not say which Mac this is. Open Apple menu › About This Mac: a Chip line (Apple M1 or later) means Apple silicon; a Processor line (Intel) means Intel.',
        ),
      )
    for (const p of mine) cards.append(card(p, true, false))
    for (const p of PLATFORMS)
      if (!mine.includes(p)) cards.append(card(p, false, mine.length > 0))
    checks(PLATFORMS, mine[0], filesOf, list.version)
  } catch {
    // The page's own HTML already says no build is published yet, with the Linux install line.
  }
  // Copy buttons: "copied" only once the clipboard took the text (the design system's bindCopy
  // says so either way); otherwise the text is selected and the button says "copy by hand".
  for (const button of document.querySelectorAll('[data-copy-text]')) {
    button.addEventListener('click', async () => {
      const label = button.querySelector('span') ?? button
      const old = label.textContent
      try {
        await navigator.clipboard.writeText(button.dataset.copyText)
        label.textContent = 'copied'
      } catch {
        const near = button.parentElement?.querySelector('code, q')
        if (near) window.getSelection()?.selectAllChildren(near)
        label.textContent = 'copy by hand'
      }
      setTimeout(() => {
        label.textContent = old
      }, 2000)
    })
  }
  window.Hermitbox?.mount()
})()

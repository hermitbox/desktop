// A stand-in for the Tauri bridge, for testing the built window in a browser: the app's commands
// answer as the Rust side would, and api_fetch answers as a small hermitbox would.
;(() => {
  const callbacks = new Map()
  let nextId = 1
  const sandboxes = [
    {
      id: 'sbx_one',
      name: 'review-bot',
      state: 'running',
      isolation: 'process',
      guarantees: { 'memory-limit': true },
      endpoints: [],
      createdAt: '2026-11-28T10:00:00Z',
    },
    {
      id: 'sbx_two',
      name: 'scratch',
      state: 'sleeping',
      isolation: 'process',
      guarantees: {},
      endpoints: [],
      createdAt: '2026-11-28T09:00:00Z',
    },
  ]
  // The smoke test changes the list under the window, as another client would.
  window.__sandboxes = sandboxes
  const enc = (s) => btoa(unescape(encodeURIComponent(s)))
  function send(channel, messages) {
    const cb = callbacks.get(channel.id)
    messages.forEach((message, index) => {
      setTimeout(() => cb({ index, message }), 5 * index)
    })
  }
  function answer(method, url, body) {
    const path = new URL(url).pathname
    const json = (status, value) => [
      { kind: 'head', status, headers: [['content-type', 'application/json']] },
      { kind: 'chunk', data: enc(JSON.stringify(value)) },
      { kind: 'end' },
    ]
    if (path === '/v1/sandboxes' && method === 'GET')
      return json(200, { sandboxes, data: sandboxes })
    if (path === '/v1/sandboxes' && method === 'POST') {
      const made = {
        id: `sbx_${nextId++}`,
        name: JSON.parse(body).name,
        state: 'running',
        isolation: 'process',
        guarantees: {},
        endpoints: [],
        createdAt: new Date().toISOString(),
      }
      sandboxes.unshift(made)
      return json(201, made)
    }
    if (path === '/v1/templates') return json(200, { templates: [] })
    const one = path.match(/^\/v1\/sandboxes\/([^/]+)$/)
    if (one)
      return json(
        200,
        sandboxes.find((s) => s.id === one[1]),
      )
    if (path.endsWith('/metrics/stream')) {
      const line = (cpu) =>
        `${JSON.stringify({
          at: new Date().toISOString(),
          metrics: { cpuCores: cpu, memoryBytes: 2.5e8, dataUsedBytes: 4e7 },
        })}\n`
      return [
        { kind: 'head', status: 200, headers: [] },
        { kind: 'chunk', data: enc(line(0.2)) },
        { kind: 'chunk', data: enc(line(0.4)) },
      ]
    }
    if (path.endsWith('/events'))
      return [
        { kind: 'head', status: 200, headers: [] },
        {
          kind: 'chunk',
          data: enc(
            `${JSON.stringify({ id: 1, kind: 'sandbox.created', at: '2026-11-28T10:00:00Z', data: null })}\n`,
          ),
        },
      ]
    if (path.endsWith('/endpoints')) return json(200, [])
    if (path.endsWith('/token'))
      return json(200, {
        token: 't',
        url: 'http://127.0.0.1:1/sandboxes/x',
        expiresAt: 9e9,
        epoch: 1,
        publicKey: 'k',
      })
    return json(404, { error: { code: 'not_found', message: path } })
  }
  window.__TAURI_INTERNALS__ = {
    transformCallback(cb) {
      const id = nextId++
      callbacks.set(id, cb)
      return id
    },
    unregisterCallback(id) {
      callbacks.delete(id)
    },
    async invoke(cmd, args) {
      window.__calls = [...(window.__calls ?? []), cmd]
      switch (cmd) {
        case 'host_info':
          return {
            os: 'linux',
            arch: 'x86_64',
            layer: 'native',
            hermitbox: '0.2.10',
            app: '0.1.0',
            uninstall: "'/home/u/Hermitbox.AppImage' --uninstall",
            update_channel: window.__updateChannel ?? 'stable',
          }
        case 'uninstall':
          send(args.onProgress, [
            {
              step: 'agents',
              detail: 'Disconnecting your agents from hermitbox',
            },
            {
              step: 'files',
              detail: "Removing the app's data, logs and caches",
            },
          ])
          await new Promise((r) => setTimeout(r, 30))
          return {
            removed: [
              "Claude Code's hermitbox connection",
              'hermitbox, with its sandboxes, data, service and command',
            ],
            after: [
              '/home/u/.local/share/dev.hermitbox.desktop',
              '/home/u/Hermitbox.AppImage',
            ],
            left: [],
            failed: [],
          }
        case 'quit':
          return null
        case 'host_start':
          if (location.search.includes('blocked')) {
            send(args.onProgress, [
              { step: 'wsl', detail: 'Checking that Windows can run WSL2' },
            ])
            throw {
              action: 'restart',
              title: 'Windows needs a restart to finish turning on Linux.',
              detail:
                'Windows turned on what WSL2 needs, and it takes effect after a restart.',
              off: 'Until then no sandboxes run on this PC.',
              said: 'HCS_E_SERVICE_NOT_AVAILABLE',
            }
          }
          send(args.onProgress, [
            { step: 'prepare', detail: 'Getting Linux ready (native)' },
            { step: 'ready', detail: 'hermitbox is running' },
          ])
          await new Promise((r) => setTimeout(r, 30))
          return { url: 'http://127.0.0.1:7331' }
        case 'api_fetch':
          send(
            args.onEvent,
            answer(
              args.request.method,
              args.request.url,
              args.request.body && atob(args.request.body),
            ),
          )
          return null
        case 'api_abort':
          return null
        case 'agents_list':
          return [
            {
              agent: 'claude-code',
              name: 'Claude Code',
              state: 'connected',
              how: 'claude mcp add',
            },
            {
              agent: 'claude-desktop',
              name: 'Claude Desktop',
              state: 'not-found',
              how: 'claude_desktop_config.json',
            },
            {
              agent: 'cursor',
              name: 'Cursor',
              state: 'found',
              how: "Cursor's install link",
            },
            {
              agent: 'vs-code',
              name: 'VS Code',
              state: 'not-found',
              how: 'code --add-mcp',
            },
            {
              agent: 'codex',
              name: 'Codex',
              state: 'found',
              how: 'codex mcp add',
            },
            {
              agent: 'chatgpt',
              name: 'ChatGPT',
              state: 'needs-remote',
              how: 'needs a public MCP endpoint',
            },
          ]
        case 'mcp_server':
          return {
            command: '/home/you/.local/bin/hermitbox',
            args: ['mcp'],
            env: [],
          }
        case 'agent_connect':
          return { state: 'connected', restart: false }
        case 'host_doctor':
          return {
            tiers: {
              process: { on: true, reason: 'Landlock ABI 3' },
              vm: { on: false, reason: 'no /dev/kvm', action: 'enable KVM' },
            },
          }
        case 'update_check':
          return { kind: 'up-to-date', current: '0.1.0' }
        case 'update_set_channel':
          window.__updateChannel = args.channel
          return window.__updateChannel
        case 'update_install':
          return {
            version: '0.1.1',
            target: 'linux-x86_64-appimage',
            sha512: '0'.repeat(128),
            bytes: 1024,
          }
        default:
          throw new Error(`unmocked ${cmd}`)
      }
    },
  }
})()

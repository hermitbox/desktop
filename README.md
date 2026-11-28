# Hermitbox Desktop

Run [Hermitbox](https://github.com/hermitbox/hermitbox) locally on Linux, macOS (in a small Linux
VM) or Windows (in WSL2), see your sandboxes and connect your agent.

Open it and answer nothing. It installs Hermitbox as your own user: natively on Linux, in a
[Lima](https://lima-vm.io) VM it makes on macOS, and in a WSL2 distribution of its own on Windows
(if WSL is off, Windows asks an administrator to turn it on, once). Then it shows every sandbox
live, creates them, opens their shell and previews, and adds Hermitbox to Claude Code, Cursor,
VS Code, Codex or Claude Desktop, each in that agent's own way (its command, its install link, or
its config file), with no key written.

Builds appear on [dl.hbx.sh](https://dl.hbx.sh) once one is published, with each file's SHA-512
and, beside it, its ML-DSA-65 statement. The macOS and Windows builds are not signed by Apple or
Microsoft: open them once with **Open Anyway** (macOS, System Settings › Privacy & Security) or
**More info › Run anyway** (Windows SmartScreen).

Today, on Linux (x86_64 or aarch64), with no root and no Docker, Hermitbox itself installs with:

```bash
curl -fsSL https://hbx.sh | sh
```

or give your agent the prompt in [Use Hermitbox with your agent](https://docs.hermitbox.dev/agents/).

## Build it

```bash
bun install --frozen-lockfile --cwd ui
```

```bash
cd src-tauri && cargo test --locked && ../ui/node_modules/.bin/tauri build
```

`hermitbox-desktop --self-test report.json --agent claude-code` runs the whole path without the
window, as CI does on every platform.

AGPL-3.0-only. See [AGENTS.md](AGENTS.md) to contribute and [docs/decisions.md](docs/decisions.md)
for what it is made of.

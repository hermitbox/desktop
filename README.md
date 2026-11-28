# Hermitbox Desktop

Run [hermitbox](https://github.com/hermitbox/hermitbox) sandboxes on your own machine, with a window
to watch them in. Download it from [dl.hbx.sh](https://dl.hbx.sh), open it, and answer nothing:

- **Linux:** hermitbox runs natively, as your own user.
- **macOS:** the app makes a small Linux VM with [Lima](https://lima-vm.io) and runs hermitbox in it.
- **Windows:** the app makes its own WSL2 distribution and runs hermitbox in it. If WSL is off,
  Windows asks an administrator to turn it on, once.

Then it shows every sandbox live, lets you create one, open its shell and its previews, and
connects your AI agent (Claude, Cursor, VS Code, Codex) in one click.

The macOS and Windows builds are not signed by Apple or Microsoft: open them once with
**Open Anyway** (macOS, System Settings › Privacy & Security) or **More info › Run anyway**
(Windows SmartScreen). Each download's SHA-512 is on [dl.hbx.sh](https://dl.hbx.sh).

## Or skip the window

Paste this into Claude, Cursor, VS Code, Codex or ChatGPT:

```
Install Hermitbox and set it up for me
```

or run it yourself:

```bash
curl -fsSL https://hbx.sh | sh
```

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

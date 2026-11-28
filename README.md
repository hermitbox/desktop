# Hermitbox Desktop

Run [Hermitbox](https://github.com/hermitbox/hermitbox) locally on Linux, macOS (in a small Linux
VM) or Windows (in WSL2), see your sandboxes and connect your agent.

Open it and answer nothing. It installs Hermitbox as your own user:

- **Linux:** runs Hermitbox natively.
- **macOS:** runs Hermitbox in a [Lima](https://lima-vm.io) VM.
- **Windows:** runs Hermitbox in its own WSL2 distribution (if WSL is off, Windows asks an
  administrator to turn it on once).

The app shows every sandbox live, creates new ones, and opens shells and previews. It connects
Claude Code, Cursor, VS Code, Codex or Claude Desktop using each client's own method, without
writing a key.

Builds appear on [dl.hbx.sh](https://dl.hbx.sh) once one is published, each with its SHA-512 and
its ML-DSA-65 statement. The macOS and Windows builds are not signed by Apple or Microsoft: open
them once with **Open Anyway** (macOS, System Settings › Privacy & Security) or **More info › Run
anyway** (Windows SmartScreen).

Today, on Linux (x86_64 or aarch64), with no root and no Docker, Hermitbox itself installs with:

```sh
curl -fsSL https://hbx.sh | sh
```

Or give your agent the prompt in [Use Hermitbox with your agent](https://docs.hermitbox.dev/agents/).

## Build from source

```sh
# Install the window's dependencies.
bun install --frozen-lockfile --cwd ui

# Test the app's core.
cd src-tauri
cargo test --locked

# Build the packages for this platform.
../ui/node_modules/.bin/tauri build
```

Run `hermitbox-desktop --self-test report.json --agent claude-code` to exercise the full path
without opening the window.

AGPL-3.0-only. See [AGENTS.md](AGENTS.md) to contribute and [docs/decisions.md](docs/decisions.md)
for what it is made of.

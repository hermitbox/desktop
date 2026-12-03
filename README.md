# Hermitbox Desktop

Run [Hermitbox](https://github.com/hermitbox/hermitbox) locally on Linux, macOS (in a small Linux
VM) or Windows (in WSL2), see your sandboxes and connect your agent.

Open it and answer nothing. It installs Hermitbox as your own user:

- **Linux:** runs Hermitbox natively.
- **macOS:** runs Hermitbox in a [Lima](https://lima-vm.io) VM.
- **Windows:** runs Hermitbox in its own WSL2 distribution. If WSL2 is off, Windows asks an
  administrator once to turn it on, and then for one restart; the app opens again after it and
  carries on. Where only you can change something (virtualization off in the PC's firmware, or a
  virtual machine without nested virtualization), it says what to do.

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

## Remove it

**This machine › Remove Hermitbox** removes every sandbox and its data, hermitbox and the Linux
layer the app made for it (the WSL2 distribution or the Lima VM), your agents' hermitbox
connections, the app's data, logs and caches, and the app itself. The same from a terminal (the
page shows the exact command for your copy):

```sh
# Linux
~/Downloads/Hermitbox.AppImage --uninstall
# macOS
/Applications/Hermitbox.app/Contents/MacOS/hermitbox-desktop --uninstall
```

```powershell
# Windows
& "$env:LOCALAPPDATA\Hermitbox\hermitbox-desktop.exe" --uninstall
```

It leaves two things, and says so: on Windows, the Windows Subsystem for Linux and Virtual
Machine Platform features (Windows and other programs use them; untick both in **Turn Windows
features on or off** and restart to turn them off), and on Linux a deb or rpm package, which
root removes (`sudo apt remove hermitbox` or `sudo dnf remove hermitbox`).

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

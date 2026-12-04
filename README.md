<div align="center">
  <img src="src-tauri/icons/128x128@2x.png" alt="PortDock Logo" width="96" height="96" />
  <h1>PortDock</h1>
  <p><strong>Fast, lightweight Windows localhost &amp; dev server manager built with Tauri v2 and Rust.</strong></p>
  <p>Inspect active TCP listeners in real time, launch and monitor local web servers with one click, stream live console logs, and switch seamlessly between <strong>English</strong> and <strong>Vietnamese</strong>.</p>
</div>

---

## Features

- **Real-Time Port Radar**
  - Uses native Win32 IP Helper & process APIs (`windows-sys`) with zero external CLI subprocess polling (`netstat` / `powershell` not required).
  - Resolves process name, executable path, full command line, working directory, parent spawner chain (e.g., VS Code, Cursor, Windows Terminal, Node, Docker), memory footprint, and LAN exposure (`0.0.0.0`, `::`, non-loopback).
  - Separates **Dev Servers** from system/background ports, highlights LAN-exposed sockets, safely stops entire Win32 process trees (while protecting core Windows processes and PortDock itself), and saves discovered listeners directly into your project list.

- **Saved Projects & Workspace Scanner**
  - Configure projects with working directory, startup command, optional expected port, framework/stack tag, custom `KEY=VALUE` environment variable overrides, notes, auto-open browser toggle, and pinning.
  - Pre-start **port conflict detection** alerts you if a target port is already occupied and lets you **Kill & Start** or **Force Start**.
  - **Bulk Workspace Scanner** inspects folders up to 2 levels deep for Node.js, Python, Rust, Go, and PHP projects to import multiple servers at once.

- **Docked Console Log Drawer**
  - Streams live `stdout` and `stderr` per managed server inside a resizable multi-tab console drawer.
  - Supports text search filtering, **Errors only** (`stderr`) filtering, log copy/clear, smart tail scroll-lock, and automatic crash notifications.

- **Native Windows Desktop UX & Bilingual Support**
  - Fluent-inspired desktop UI syncing with Windows Light / Dark mode and DWM accent colors.
  - **System Tray integration**: open PortDock, toggle managed projects directly from the tray menu, choose **Minimize to Tray** or **Stop All & Quit** on window close, and toggle **Launch at Windows startup**.
  - **Bilingual (`Tiếng Việt` / `English`)**: switch UI and System Tray language live in **Settings** (`Ngôn ngữ / Language`).

---

## Tech Stack

- **Backend**: Rust, Tauri v2 (`tauri`, `tauri-plugin-single-instance`), `serde` / `serde_json`, `rfd`, `windows-sys`
- **Frontend**: Zero-bundler vanilla HTML5, CSS3 design tokens (`src/css/`), and ES modules (`src/js/`)

---

## Project Structure

```text
portdock/
├── src/
│   ├── index.html              # Application shell, views, modals, and console drawer
│   ├── app-icon.png            # Header application icon
│   ├── css/                    # Modular stylesheets (tokens, shell, controls, ledger, dialogs, console)
│   └── js/
│       ├── i18n.js             # Vietnamese & English translations + DOM/ARIA localization helpers
│       ├── theme-init.js       # Pre-paint theme and language restoration
│       ├── state.js            # Shared state, project/port matching, env & accent validation
│       ├── ui.js               # Custom Fluent selects, menus, dialogs, toasts, theme/language application
│       ├── radar.js            # Port Radar table, row inspector, overflow menu
│       ├── projects.js         # Saved projects ledger, project modal presets, workspace scanner
│       ├── logs.js             # Console Log drawer, multi-tab switching, filtering, virtualized streaming
│       ├── actions.js          # Start/stop/restart, conflict resolution, kill tree, external tools
│       ├── modals.js           # Form validation and modal event wiring
│       ├── hotkeys.js          # Keyboard shortcuts & focus management
│       └── main.js             # Polling loop, event listeners, initialization
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── icons/                  # Windows .ico and PNG icon assets
│   └── src/
│       ├── lib.rs              # Tauri commands, state management, Tray menu & window lifecycle
│       ├── config.rs           # Atomic JSON config persistence, validation & env parsing
│       ├── job_runner.rs       # Windows Job Object process-tree runner & stdout/stderr log buffers
│       ├── win_net.rs          # Native Win32 TCP table enumeration & LAN binding detection
│       └── win_proc.rs         # Process tree lookup, PEB inspection, spawner & workspace scanning
└── tests/
    └── frontend.test.mjs       # Node built-in unit tests for frontend state & i18n parity
```

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Switch between Radar / Projects / Settings |
| `Ctrl+N` | Add new project |
| `Ctrl+F` / `Ctrl+K` | Focus search or console log filter |
| `Ctrl+R` / `F5` | Scan local ports immediately |
| ``Ctrl+` `` | Toggle Console Log drawer |
| `Esc` | Close active menu, modal, or Console drawer |

---

## Getting Started (Windows)

### Prerequisites

- Windows 10 or Windows 11 with **Microsoft Edge WebView2 Runtime**
- [Rust toolchain](https://rustup.rs/) (`cargo`, MSVC build tools)
- [Tauri CLI](https://v2.tauri.app/) (`cargo install tauri-cli --version "^2"`)
- Node.js 18+ *(optional, only needed to run `tests/frontend.test.mjs`)*

### Run in Development

```powershell
cargo tauri dev
```

### Build Installer / Release Binary

```powershell
cargo tauri build
```

Built installers and executables will be generated under `src-tauri/target/release/bundle/`.

---

## Running Tests

```powershell
# Rust compiler check & backend unit tests
cargo check --manifest-path src-tauri/Cargo.toml --all-targets
cargo test --manifest-path src-tauri/Cargo.toml

# Frontend unit & localization parity tests (requires Node.js 18+)
node --test tests/frontend.test.mjs
```

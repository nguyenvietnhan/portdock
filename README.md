<div align="center">
  <img src="src-tauri/icons/128x128@2x.png" alt="PortDock Logo" width="88" height="88" />
  <h1>PortDock</h1>
  <p>
    <strong>Ultra-fast Windows localhost &amp; dev server manager built with Tauri v2 and Rust</strong><br />
    Windows 10 · Windows 11 · English &amp; Tiếng Việt
  </p>
  <p>
    <code>Tauri v2 + Rust</code> · <code>Native Win32 APIs</code> · <code>Zero Telemetry</code> · <code>Light &amp; Dark Mode</code>
  </p>
</div>

---

Built with Rust, Tauri v2, direct `windows-sys` Win32 bindings, and zero-bundler vanilla ES modules — designed for instant local TCP port inspection, conflict-aware dev server launches, real-time console log tailing, and clean process-tree shutdown without telemetry or external CLI polling.

## Features

- **Real-Time Native Port Radar**
  - **Direct Win32 TCP & Process Inspection**: Queries live IPv4 and IPv6 listeners via Win32 IP Helper APIs and inspects process metadata (`cwd`, `cmdline`, executable path, memory) without spawning `netstat` or `powershell`.
  - **Spawner Attribution & LAN Exposure Alerts**: Traces parent process chains to identify launchers (VS Code, Cursor, Windsurf, Antigravity, Windows Terminal, Docker, Node, etc.), flags orphan listeners, and highlights sockets bound to LAN (`0.0.0.0`, `::`, or non-loopback).
  - **Safe Process-Tree Termination**: Separates **Dev Servers** from system/background ports, terminates entire Win32 process trees cleanly, and shields core Windows processes and PortDock itself from accidental termination.
- **Saved Projects & Bulk Workspace Scanner**
  - **One-Click Launch & Conflict Guard**: Configure projects with working directory, startup command, expected port, framework tag, notes, auto-open browser toggle, and pinning. Detects occupied ports before launch with **Kill & Start** / **Force Start** conflict resolution.
  - **Auto-Discovery Workspace Scanner**: Scans folders up to 2 levels deep for Node.js, Python, Rust, Go, and PHP projects to import multiple servers at once.
  - **Per-Project Environment Overrides**: Injects custom `KEY=VALUE` variables (with `#` comments, `export ` prefix, quoted Windows paths, and `NO_COLOR` respect) while masking values everywhere in logs and row inspectors.
- **Docked Console Log Drawer**
  - **Multi-Tab Streaming**: Tails live `stdout` and `stderr` with ANSI SGR colors, error-only filtering, text search, clickable localhost URLs, copy/clear controls, and smart tail scroll-lock.
  - **Crash Awareness**: Automatically surfaces non-zero exit alerts and reveals the log drawer when a managed server stops unexpectedly.
- **Native Windows Desktop & Bilingual Experience**
  - **System Tray Quick Actions**: Launch pinned servers, open active localhost URLs, or stop running servers directly from the tray menu, with configurable **Minimize to Tray** vs. **Stop All & Quit** close behavior and **Launch at Windows startup**.
  - **Adaptive Fluent UI**: Syncs with Windows Light/Dark themes and DWM accent colors with accessible contrast, and switches live between **English** and **Tiếng Việt** across both the UI and System Tray.
- **100% Local Configuration & Atomic Persistence**: Stores projects and settings locally (`%AppData%\com.portdock.app\config.json`) using copy-on-write atomic saves with automatic backup recovery on malformed config files.

## Build Targets

| Target | Output | Installer Type | Best For |
| --- | --- | --- | --- |
| **NSIS Setup** | `src-tauri/target/release/bundle/nsis/PortDock_0.2.2_x64-setup.exe` | Per-user NSIS `.exe` | Standard Windows desktop installation and fast in-place updates |
| **MSI Package** | `src-tauri/target/release/bundle/msi/PortDock_0.2.2_x64_en-US.msi` | Windows Installer `.msi` | Managed Windows environments and `.msi` deployment |

## Keyboard Shortcuts

| Context | Shortcut | Action |
| --- | --- | --- |
| App | `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Switch between Radar / Projects / Settings |
| App | `Ctrl+N` | Add new project |
| App | `Ctrl+R` / `F5` | Scan local ports immediately |
| App | ``Ctrl+` `` | Toggle Console Log drawer |
| Active View | `Ctrl+F` / `Ctrl+K` | Focus search input or console log filter |
| Dialog / Drawer | `Esc` | Close active menu, modal, or Console Log drawer |

## Development

```powershell
cargo check --manifest-path src-tauri/Cargo.toml --all-targets
cargo test --manifest-path src-tauri/Cargo.toml
node --test tests/frontend.test.mjs
npx --yes @tauri-apps/cli@2 dev     # Launch live desktop app in development
npx --yes @tauri-apps/cli@2 build   # Build release binary + NSIS / MSI installers
```

## Build & Install on Windows

1. Ensure Windows 10/11, Microsoft Edge WebView2 Runtime, the [Rust toolchain](https://rustup.rs/), and Node.js 18+ (for `@tauri-apps/cli` and `tests/frontend.test.mjs`) are installed.
2. Run `npx --yes @tauri-apps/cli@2 build` to compile the release executable and bundle installers under `src-tauri/target/release/bundle/`.
3. Run `src-tauri/target/release/bundle/nsis/PortDock_0.2.2_x64-setup.exe` (or the `.msi` package) to install or upgrade PortDock.
4. Open **Settings** inside PortDock to switch between **Tiếng Việt** and **English**, choose Light/Dark/System theme, and configure tray/startup behavior.

## Notes on Protected & Elevated Processes

- Core Windows processes (such as PID `0` / `4`, system services) and PortDock itself are intentionally protected from termination; attempting to start a project on a protected port opens a warning dialog where you can choose **Force Start** or assign a different port.
- Processes started elevated as Administrator may limit standard-user command-line/working-directory inspection (`PEB` read) or termination; PortDock labels these processes clearly so non-admin workflows stay safe and predictable.

<div align="center">

# Omini ORION

**Omini Omni-domain Runtime & Intelligent Orchestration Nexus**

[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)](https://react.dev)
[![Fluent UI](https://img.shields.io/badge/Fluent%20UI-v9-0F6CBD?logo=microsoft&logoColor=white)](https://fluentui.microsoft.com)
[![Rust](https://img.shields.io/badge/Rust-2021%20Edition-000000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)

A cross-platform desktop app that gathers everyday tools into one **App Matrix**
workspace — file utilities, LAN transfer, downloads, formatting, QR studio — backed by a
Rust core engine and a local **MCP server** through which AI clients drive the same
capabilities.

</div>

## Highlights

| Category | Capability | What it does |
| --- | --- | --- |
| **File Tools** | **Quick Pack** | Pack files & folders into `.tar` / `.tar.gz` with a selectable compression level (0–9) and live percentage progress |
| | **Batch Unzip** | Unlock every `.zip` in a folder with smart pattern scanning (`智能扫描`) and interactive `{filename}` / `{num}` password templates |
| | **File Checksum** | Drag-and-drop MD5 & SHA-256 computation with live comparison against an expected hash (streaming, 64 KiB chunks) |
| **Editing & Utilities** | **JSON / YAML** | View, edit, format, validate, and convert JSON ↔ YAML |
| | **QR Code Studio** | Text / URL / WiFi payloads; solid, gradient, or image-mask foregrounds; custom dot & eye styles; SVG and PNG export |
| **Networking** | **Omini Net** | LocalSend v2-compatible LAN discovery + HTTPS file transfer, plus a Fluent 2 LAN Web Share page with QR link |
| | **Download Assistant** | Motrix-style downloads (HTTP/HTTPS, Magnet, `.torrent`) driven by an external `aria2c` sidecar over localhost JSON-RPC 2.0 |
| **Intelligence** | **Local MCP Server** | Streamable HTTP on `127.0.0.1:19317/mcp` exposing **23 tools** so AI clients can drive every ORION capability |
| | **Omini Chat Net** | SQLCipher (AES-256) storage & sync hub with dual-port local servers — web console on `:9501` and integrated **Omini Chat** on `:9500` — a 7-section **Agent Studio**, multi-provider & multi-model management, roleplay memory, multimodal attachments, and message variants |

## Architecture

| Layer | Choice | Notes |
| --- | --- | --- |
| Desktop shell | **Tauri 2** | Uses the OS webview (WebView2 / WKWebView / WebKitGTK) |
| UI | **React 19 + TypeScript** (Vite) | Fluent UI v9 components on the Microsoft Blue theme |
| Core engine | **`orion-core`** (Rust) | UI-agnostic library crate — all domain logic, unit-tested, hosts the MCP server |

Every app is a capability module in `orion-core`, exposed twice: as a **Tauri command**
for the UI and as an **MCP tool** for AI clients — one engine serves both.

```
.
├── brand.json               # Single-source brand registry
├── scripts/                 # generate-licenses.mjs → src/assets/licenses.json
├── src/                     # React + TypeScript UI (App Matrix workspace)
│   ├── components/          # TopNavBar, MegaMenu, WelcomeScreen, SettingsPage, …
│   ├── apps/<id>/           # One panel component per app
│   └── lib/                 # IPC wrappers, brand, hash, downloader helpers
├── src-tauri/               # Thin Tauri shell: commands, capabilities, tray, icons
├── crates/orion-core/       # Core engine — pure Rust, no Tauri dependency
└── docs/                    # All project documentation
```

## Installation & Platform Notes

Pre-release builds are **unsigned** (no Apple Developer ID notarization, no code
signing certificate). Platform notes:

**macOS (`.dmg`)** — Drag `Omini Orion.app` into `Applications`. Because pre-release
builds are not notarized with an Apple Developer ID, macOS Gatekeeper may show a
warning ("damaged" or "unidentified developer"). Clear the quarantine attribute once
in Terminal:

```bash
xattr -cr "/Applications/Omini Orion.app"
```

**Windows (`.msi` / `_setup.exe`)** — If Windows Defender SmartScreen shows
"Windows protected your PC", click **More info** → **Run anyway**.

**Linux (`.deb`)** — Install directly with no third-party signing certificate
required:

```bash
sudo apt install ./Omini_Orion_*_linux_amd64.deb
```

## Quick Start

**Prerequisites:** [Node.js](https://nodejs.org) + [pnpm](https://pnpm.io),
[Rust](https://www.rust-lang.org/tools/install), and the
[Tauri 2 system dependencies](https://tauri.app/start/prerequisites/) for your platform.

```bash
pnpm install        # frontend dependencies
pnpm tauri dev      # run the app in development mode
```

```bash
pnpm tauri build                # build installable bundles (not yet configured)
cargo test -p orion-core        # run the Rust core test suite
```

## Documentation

Full documentation lives in [`docs/`](docs/README.md):

- [Overview](docs/overview.md) — project identity, names, current status
- [MVP](docs/mvp.md) — what ships today and what comes next
- [Architecture](docs/architecture.md) — stack, layout, component boundaries
- [App Matrix](docs/features/app-matrix.md) — home screen and app catalog
- [Omini Chat Net](docs/features/chat-network.md) — hub storage, pairing, MCP governance
- [Development](docs/development.md) — prerequisites, commands, how to add an app
- [Conventions](docs/conventions.md) — writing, repo, and commit conventions

## Third-Party & Open Source

- **[aria2](https://github.com/aria2/aria2)** — the Download Assistant spawns `aria2c`
  as an external sidecar over localhost JSON-RPC 2.0; it is never linked into the binary.
  aria2 is licensed **GPL-2.0-or-later**; release bundles ship the corresponding notice
  and source link (see [docs/third-party.md](docs/third-party.md)).
- **[Fluent UI](https://fluentui.microsoft.com)** (MIT), **[Tauri](https://tauri.app)**
  (MIT / Apache-2.0), and **[SQLCipher](https://www.zetetic.net/sqlcipher/)** (BSD-3-Clause)
  power the UI, the shell, and Omini Chat Net's encrypted storage.
- A full list of npm and cargo dependencies with their licenses is auto-generated into
  `src/assets/licenses.json` and shown on the app's **About** tab.

## License

Licensed under the [Apache License 2.0](LICENSE).

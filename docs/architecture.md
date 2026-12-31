# Architecture

Status: **agreed and implemented** — stack and scope decided 2026-12-31; first MVP
scaffolded and working (see [mvp.md](mvp.md)); the MCP server is implemented as
Streamable HTTP on `127.0.0.1:19317/mcp`; the Download Assistant drives an external
`aria2c` sidecar over localhost JSON-RPC 2.0; Omini Chat Net is implemented as the
SQLCipher-backed `chatnet` core module with a built-in web console on
`127.0.0.1:19420`.

## Scope

- Omini ORION is the user's "run everything I may need" runtime: a general-purpose
  omni-domain orchestration hub for the things the user needs to run day to day.
- It **runs an MCP (Model Context Protocol) server for AI**: AI clients connect to ORION
  over MCP and use it as an entry point to the runtime. The MCP server lives in the Rust
  side (`crates/orion-core/src/mcp.rs`), independent of the UI, and exposes **23 tools**
  covering all ORION capabilities.
- MCP transports: **Streamable HTTP implemented** — the server listens on
  `127.0.0.1:19317/mcp` (loopback only), toggled by the MCP Server panel and the
  auto-start-MCP setting. A stdio transport is not needed for now.
- The UI opens to a modern **OA-style Welcome Home** workspace topped by a **Microsoft
  Azure-style menu bar** where each menu item (`Omini`, `File`, `Edit`, `Tools`, `Network`,
  `Intelligence`) expands into an animated **Mega Menu** containing the **App Matrix**.
  Every app is a capability module in `orion-core`, exposed both to the UI (Tauri command)
  and to AI (MCP tool). See [features/app-matrix.md](features/app-matrix.md).
- First launch or a version update shows a **Welcome screen**
  (`src/components/WelcomeScreen.tsx`); a left-right split **Settings & About** page
  (`src/components/SettingsPage.tsx`) persists preferences through
  `src-tauri/src/settings.rs`.
- Desktop app only for now. A separate CLI / headless mode is **not required** — the MCP
  server is the programmatic surface.

## Goals

- Run on **Windows, macOS, and Linux** from a single codebase.
- Keep the orchestration engine independent from the UI so it can be tested, driven from a
  CLI, or embedded in another host later.

## Stack

| Layer | Choice | Notes |
| --- | --- | --- |
| Desktop shell | **Tauri 2** | Uses the OS webview: WebView2 (Windows), WKWebView (macOS), WebKitGTK (Linux) |
| UI | **React + TypeScript** (Vite) | Lives at the repo root, standard Tauri frontend; package manager **pnpm**; components from **Fluent 2** (`@fluentui/react-components` v9 + `@fluentui/react-icons`), wrapped in `FluentProvider` + `webLightTheme` |
| Core engine | **Rust** library crate | No dependency on Tauri; UI-agnostic and unit-testable; hosts the MCP server |

## Repository layout

```
.
├── brand.json               # Single-source brand registry (proper nouns, repoUrl, poweredByUrl)
├── package.json              # Frontend deps and scripts (Vite + React + Tauri CLI), pnpm-managed
├── pnpm-lock.yaml
├── index.html                # Vite entry
├── vite.config.ts / tsconfig.json
├── scripts/
│   └── generate-licenses.mjs # Regenerates src/assets/licenses.json (npm + cargo packages)
├── src/                      # React + TypeScript UI (responsive desktop shell)
│   ├── assets/logo.svg       # Custom Omini SVG wordmark (brand lockup)
│   ├── assets/app-icon.png   # App icon source (macOS HIG padded Dock icon)
│   ├── assets/licenses.json  # Auto-maintained third-party license data (About tab)
│   ├── components/           # TopNavBar, MegaMenu, HomePage, WelcomeScreen, SettingsPage, DownloadPreferences, DropZone, PathPickerField, Motion, IncomingTransferBanner, DeleteAuthBanner
│   ├── apps/catalog.ts       # App Matrix catalog
│   ├── apps/AppIcon.tsx      # App -> Fluent icon mapping
│   ├── apps/<id>/            # One panel component per app
│   ├── apps/mcp/McpPanel.tsx # MCP Server panel (Intelligence)
│   ├── apps/download-assistant/DownloadAssistantPanel.tsx  # Download Assistant (aria2c) panel
│   ├── apps/file-transfer/OminiNetPanel.tsx  # Omini Net (LocalSend v2) tab of File Transport
│   ├── apps/chat-network/    # Omini Chat Net panel, Setup, History, diff child window
│   ├── apps/batch-unzip/FilenameWorkbench.tsx  # Interactive {filename} rule builder
│   ├── lib/brand.ts          # Frontend consumer of brand.json
│   ├── lib/hash.ts           # Client-side MD5/SHA-256 for browser preview
│   ├── lib/downloader.ts     # Download Assistant types + IPC helpers
│   ├── lib/chatNet.ts        # Omini Chat Net types + IPC helpers
│   ├── lib/settings.ts       # useSettings() hook over settings_get/settings_update
│   └── lib/ipc.ts            # invoke() wrapper + error helper
├── src-tauri/                # Thin Tauri shell: commands, capabilities, config, icons
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── capabilities/
│   ├── icons/                # Cross-platform icons regenerated from the macOS HIG padded Dock icon
│   └── src/ (lib.rs, settings.rs)
├── crates/orion-core/        # Core engine — pure Rust, no Tauri dependency
│   ├── Cargo.toml
│   └── src/ (brand, chatnet, checksum, downloader, error, localsend, mcp, pack, qrcode, textconf, transfer, unzip)
├── docs/
└── Cargo.toml                # Root Cargo workspace: members = ["src-tauri", "crates/orion-core"]
```

## Boundaries

- **`orion-core`** owns all domain logic and state. It knows nothing about Tauri, React, or
  windows. The MCP server (`mcp.rs`) is a module inside the Rust side that exposes ORION's
  capabilities to AI clients as MCP tools over Streamable HTTP on `127.0.0.1:19317/mcp`;
  it calls the same engine API the UI does. The `downloader` module is the exception to
  pure in-process work: it spawns the external `aria2c` binary and controls it over
  localhost JSON-RPC 2.0 — aria2 is never linked, keeping the crate MIT-licensed. The
  `chatnet` module keeps its SQLCipher-encrypted database under the OS Documents folder
  and serves the hub REST API plus the built-in web console from an in-process HTTP
  server on `127.0.0.1:19420`.
- **`src-tauri`** is a thin adapter: exposes `#[tauri::command]` handlers that call into
  `orion-core`, forwards progress via Tauri events, and holds permissions/capabilities.
  It also owns desktop integration: the system tray keeps the app alive after the window
  closes, macOS `RunEvent::Reopen` re-shows the main window from the Dock,
  `tauri-plugin-notification` raises native OS notifications (capability
  `notification:default`), `tauri-plugin-autostart` drives silent login autostart, and
  `settings.rs` persists preferences as JSON in the app config directory. Native menus:
  macOS App menu (`关于`, `设置…` `⌘,`), Linux File menu (KDE Global Menu compatible), and
  the tray menu (`Omini ORION`, `设置`, `关于`, `退出`).
- **`src/` (React)** is presentation only: invokes commands and subscribes to events through
  `@tauri-apps/api`; no business logic. The shell pins the header/titlebar and scrolls
  content independently; UI chrome is non-selectable and browser-only shortcuts
  (reload/zoom/print/non-editable context menu) are disabled in Tauri desktop mode.

## Cross-platform notes

- Tauri does not bundle a browser engine — it relies on the system webview. Linux builds
  need WebKitGTK and related system libraries; note these in the build docs.
- Bundles: MSI/NSIS (Windows), `.app`/`.dmg` (macOS), `.deb`/`.rpm`/AppImage (Linux).
- Paths and process handling in `orion-core` must be platform-aware (use `std::path`,
  avoid hard-coded separators or shell assumptions).
- CI should build/test on all three OSes once the scaffold exists.

## Open questions (after MVP)

- What domains ORION orchestrates next beyond the current nine apps (processes, services,
  AI agents, remote hosts).
- Frontend state management as the app grows (currently plain React state).
- Rust toolchain pinning and MSRV.

## Resolved

- UI component library: **Fluent 2** — `@fluentui/react-components` (v9) and
  `@fluentui/react-icons`.

- Package manager: **pnpm**.
- CLI / headless mode: **not needed** — desktop app + MCP server are enough.
- MCP transport: **Streamable HTTP on `127.0.0.1:19317/mcp`** (implemented); stdio not
  needed for now.
- MCP server implementation: **in-process module** `orion-core::mcp` with 23 tools, not an
  `rmcp` sidecar.
- First UI deliverable: **App Matrix** home screen — see
  [features/app-matrix.md](features/app-matrix.md).

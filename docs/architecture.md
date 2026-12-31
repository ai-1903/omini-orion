# Architecture

Status: **agreed and implemented** — stack and scope decided 2026-12-31; first MVP
scaffolded and working (see [mvp.md](mvp.md)). The MCP server is designed here but not
built yet.

## Scope

- Omini ORION is the user's "run everything I may need" runtime: a general-purpose
  omni-domain orchestration hub for the things the user needs to run day to day.
- It **runs an MCP (Model Context Protocol) server for AI**: AI clients connect to ORION
  over MCP and use it as an entry point to the runtime. The MCP server lives in the Rust
  side (candidate SDK: the official Rust `rmcp` crate), independent of the UI.
- MCP transports: **both** — `stdio` first (an AI client launches/attaches to ORION over
  stdio), Streamable HTTP later (ORION listens on a local port).
- The UI opens to a modern **OA-style Welcome Home** workspace topped by a **Microsoft
  Azure-style menu bar** where each menu item (`Omini`, `File`, `Edit`, `Tools`, `Network`,
  `Intelligence`) expands into an animated **Mega Menu** containing the **App Matrix**.
  Every app is a capability module in `orion-core`, exposed both to the UI (Tauri command)
  and to AI (MCP tool). See [features/app-matrix.md](features/app-matrix.md).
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
├── src/                      # React + TypeScript UI (responsive desktop shell)
│   ├── assets/logo.svg       # Custom Omini SVG wordmark (brand lockup)
│   ├── components/           # TopNavBar, MegaMenu, HomePage, DropZone, PathPickerField, Motion, IncomingTransferBanner
│   ├── apps/catalog.ts       # App Matrix catalog
│   ├── apps/AppIcon.tsx      # App -> Fluent icon mapping
│   ├── apps/<id>/            # One panel component per app
│   ├── apps/file-transfer/OminiNetPanel.tsx  # Omini Net (LocalSend v2) tab of File Transport
│   ├── apps/batch-unzip/FilenameWorkbench.tsx  # Interactive {filename} rule builder
│   ├── lib/brand.ts          # Frontend consumer of brand.json
│   ├── lib/hash.ts           # Client-side MD5/SHA-256 for browser preview
│   └── lib/ipc.ts            # invoke() wrapper + error helper
├── src-tauri/                # Thin Tauri shell: commands, capabilities, config, icons
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── capabilities/
│   └── src/
├── crates/orion-core/        # Core engine — pure Rust, no Tauri dependency
│   ├── Cargo.toml
│   └── src/ (brand, checksum, error, localsend, pack, qrcode, textconf, transfer, unzip)
├── docs/
└── Cargo.toml                # Root Cargo workspace: members = ["src-tauri", "crates/orion-core"]
```

## Boundaries

- **`orion-core`** owns all domain logic and state. It knows nothing about Tauri, React, or
  windows. The MCP server is a module inside the Rust side that exposes ORION's capabilities
  to AI clients as MCP tools; it calls the same engine API the UI does.
- **`src-tauri`** is a thin adapter: exposes `#[tauri::command]` handlers that call into
  `orion-core`, forwards progress via Tauri events, and holds permissions/capabilities.
  It also owns desktop integration: the system tray keeps the app alive after the window
  closes, macOS `RunEvent::Reopen` re-shows the main window from the Dock, and
  `tauri-plugin-notification` raises native OS notifications (capability
  `notification:default`).
- **`src/` (React)** is presentation only: invokes commands and subscribes to events through
  `@tauri-apps/api`; no business logic.

## Cross-platform notes

- Tauri does not bundle a browser engine — it relies on the system webview. Linux builds
  need WebKitGTK and related system libraries; note these in the build docs.
- Bundles: MSI/NSIS (Windows), `.app`/`.dmg` (macOS), `.deb`/`.rpm`/AppImage (Linux).
- Paths and process handling in `orion-core` must be platform-aware (use `std::path`,
  avoid hard-coded separators or shell assumptions).
- CI should build/test on all three OSes once the scaffold exists.

## Open questions (after MVP)

- Which MCP tools to expose first and their transport wiring (stdio server inside the
  desktop process vs. a spawned sidecar).
- What domains ORION orchestrates next beyond the first five apps (processes, services,
  AI agents, remote hosts).
- Frontend state management as the app grows (currently plain React state).
- Rust toolchain pinning and MSRV.

## Resolved

- UI component library: **Fluent 2** — `@fluentui/react-components` (v9) and
  `@fluentui/react-icons`.

- Package manager: **pnpm**.
- CLI / headless mode: **not needed** — desktop app + MCP server are enough.
- MCP transport: **stdio first, Streamable HTTP later**.
- First UI deliverable: **App Matrix** home screen — see
  [features/app-matrix.md](features/app-matrix.md).

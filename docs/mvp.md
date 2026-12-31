# MVP

Status: **first MVP complete + OA Workspace UI refresh + Omini Net + MCP server +
Download Assistant + Omini Chat Net** (2026-12-31).

## What is in the MVP

A cross-platform desktop application (Tauri 2 + React + Rust) that opens with a
first-launch / version-update **Welcome screen** (`src/components/WelcomeScreen.tsx`),
then a modern **OA-style Welcome Home** screen, a **Microsoft Azure-style top menu bar**
with animated Fluent 2 **Mega Menus** (`Omini`, `File`, `Edit`, `Tools`, `Network`,
`Intelligence`), unified drag-and-drop `DropZone` inputs for sources plus
`PathPickerField` browse fields for output/destination paths, a left-right split
**Settings & About** page (`src/components/SettingsPage.tsx`) with General,
**启动项 (Startup)**, **下载助理 (Downloader)**, and About sections, and nine app
panels — all implemented:

| Category | App | What works today |
| --- | --- | --- |
| Network | File Transport | Two modes in one panel: **Omini Net** — LocalSend v2-compatible peer discovery and HTTPS send/receive, broadcasting the `Omini Net | <name>` alias (defaults to the detected local IPv4), with live transfer progress and speed (`omininet-progress` event, `TransferProgress`, `active_transfer` in `OminiNetStatus`) and incoming receives confirmed through a pending-transfer prompt (`IncomingTransferBanner`); and **HTTP Web Share + QR code** — share a folder over the local network with a URL and QR code, backed by a Fluent 2-style offline page (9-dot + Omini SVG lockup, `文件` menu with `文件目录` / `保存全部` via `GET /download-all` `.zip`, `帮助` view with a `Powered by Omini Net` link). Start/stop, peer scan, file send, and a receive log |
| File | Quick Pack | Pack one or more files/folders into a `.tar` (uncompressed) or `.tar.gz` archive with a selectable gzip compression level (core accepts 0–9; the panel slider offers 1–9 with quick/standard/extreme presets) and a percentage-only `pack-progress` bar |
| File | Batch Unzip | Unzip every `.zip` in a folder from a password template — `XXX{num}` over a `from`–`to` range, and/or `{filename}` slices extracted from each archive's file name. **智能扫描** (`unzip_scan_dir`) tokenizes the archive names and the interactive `FilenameWorkbench` lets you pick which tokens/characters feed `{filename}` |
| File | File Checksum | Drag/select a file to compute MD5 & SHA-256 and live-compare against an expected hash (streaming Rust `checksum` module via `file_checksum`; `src/lib/hash.ts` browser preview) |
| Edit | JSON / YAML | Open/save a file, edit in a text area, format, validate, convert JSON ↔ YAML |
| Tools | QR Code | **QR Studio** (`qrcode_generate`): text, URL, and WiFi (`WIFI:...`) payloads; solid, vertical-gradient, or image-mask foreground; background color or transparent; dot shapes (square/rounded/dot/diamond) and eye shapes (square/rounded/circle) with an independent eye color; quiet-zone margin; L/M/Q/H error correction; export as SVG or PNG |
| Network | Download Assistant | Motrix-style download manager driven by an external `aria2c` sidecar subprocess controlled over localhost JSON-RPC 2.0 (aria2 never linked, MIT preserved): HTTP/HTTPS + Magnet + `.torrent` tasks with pause/resume/remove, live speed/progress, and preferences (default dir, ask-dir-each-time, concurrency, split, speed limits, proxy, RPC port, custom `aria2c` path) in `设置 → 下载助理`. Binary lookup (`downloader::find_aria2c`) probes a bundled sidecar next to the executable before `PATH`. MCP: `download_status`, `download_add_uri` |
| Intelligence | MCP Server | Manage the local MCP Streamable HTTP server (`127.0.0.1:19317/mcp`): start/stop, copy the connection config, and view the 18 exposed tools (`src/apps/mcp/McpPanel.tsx`) |
| Intelligence | 聊天网络 (Chat Network) | **Omini Chat Net** — the centralized structured storage & sync hub for Omini Chat clients: SQLCipher-encrypted local database (devices, agents, append-only sync version history), invite-code/QR pairing, per-agent TCP write locks with heartbeat TTL, LAN multi-hub replication with a designated Primary Hub, a built-in Fluent 2 web console on `127.0.0.1:19420`, a dedicated diff child window for conflict resolution, the global danger-highlighted `DeleteAuthBanner` for authorized deletes, and 5 MCP tools (`chatnet_*`). See [features/chat-network.md](features/chat-network.md) |

Under the hood:

- **Core engine** — `crates/orion-core`, pure Rust, 12 modules (`brand`, `chatnet`,
  `checksum`, `downloader`, `error`, `localsend`, `mcp`, `pack`, `qrcode`, `textconf`,
  `transfer`, `unzip`), unit-tested: **57 passed** (`cargo test -p orion-core`). The `checksum` module streams
  files in 64 KiB chunks so large files never load into memory; the `localsend` module
  implements Omini Net (LocalSend v2-compatible discovery, HTTPS transfer, live
  `TransferProgress` reporting, and pending-transfer confirmation); the `pack` module packs
  to `.tar` or `.tar.gz` with a compression level and byte-accurate progress callback; the
  `unzip` module scans archive file names into tokens (`unzip_scan_dir`) and builds
  passwords from `{num}` and `{filename}` slice rules; the `downloader` module spawns the
  external `aria2c` binary and drives it over localhost JSON-RPC 2.0 (`aria2.addUri`,
  `aria2.addTorrent`, pause/resume/remove, global stats) while keeping aria2 out of the
  binary so the crate stays MIT; the `chatnet` module implements the Omini Chat Net hub —
  a SQLCipher-encrypted database, invite/pairing flow, per-agent TCP write locks, the
  append-only version history with conflict detection, multi-hub replication, the REST
  API, and the built-in Fluent 2 web console on `127.0.0.1:19420`; the `brand` module embeds the
  single-source `brand.json` registry (proper nouns, `repoUrl`, `poweredByUrl`) plus the
  Omini SVG wordmark for the offline share page; the `mcp` module serves the MCP
  Streamable HTTP endpoint on `127.0.0.1:19317/mcp` with 23 tools covering all ORION
  capabilities.
- **Tauri shell** — `src-tauri`, **54** `#[tauri::command]` adapters (including
  `file_checksum`, `unzip_scan_dir`, `qrcode_generate`, the `mcp_*` trio, the eleven
  `download_*` commands, the fifteen `chatnet_*` commands (ending with
  `chatnet_open_diff_window`), `settings_get` / `settings_update`, the seven `omininet_*`
  commands (ending with `omininet_respond_incoming`), and `open_external_url` for
  safe external-link opening) calling into `orion-core`; blocking core work is dispatched
  with `tauri::async_runtime::spawn_blocking`. Progress reaches the UI as events
  (`pack-progress`, `omininet-progress`). `tauri-plugin-dialog` is wired in so
  `DropZone` and `PathPickerField` click actions open native OS file/folder pickers
  (browser fallback still works), `tauri-plugin-notification` (capability
  `notification:default`) raises native OS notifications, the system tray keeps the app
  running after the window closes, and on macOS `RunEvent::Reopen` brings the main window
  back from the Dock — restoring the Dock icon after every `Accessory` -> `Regular`
  activation-policy transition (`restore_macos_dock_icon`). Settings persist as JSON (`src-tauri/src/settings.rs`): silent
  autostart (`tauri-plugin-autostart`, launched with `--silent`), macOS background
  hide-Dock (`ActivationPolicy::Accessory`), the 启动项 (Startup) tab switches
  (`autoStartOmininet`, `autoStartMcp`, `autoStartChatnet`), and the
  `downloader` preferences block. Native menu entry points: macOS App menu (`关于`,
  `设置…` `⌘,`), Linux File menu (KDE Global Menu compatible), and the tray menu
  (`Omini ORION`, `设置`, `关于`, `退出`).
- **Licenses** — `src/assets/licenses.json` is auto-maintained by
  `scripts/generate-licenses.mjs` (npm + cargo packages, including `base64` and
  `rusqlite` / SQLCipher) and shown on the About tab.
- **UI** — React + TypeScript + Vite, Fluent 2 components (`@fluentui/react-components` v9,
  `@fluentui/react-icons`, Fluent 2 motion primitives), Microsoft Blue `webLightTheme`,
  Simplified Chinese (简体中文) copy in a responsive native desktop layout with the custom
  Omini SVG wordmark (`src/assets/logo.svg`) and cross-platform app icons regenerated from
  the macOS HIG padded Dock icon (824×824 squircle on a 1024×1024 transparent canvas) into
  `src-tauri/icons/` and `src/assets/app-icon.png`. The shell is a strictly pinned
  header/titlebar with an independently scrolling content area; UI chrome is
  non-selectable (`user-select: none` outside inputs) and browser-only shortcuts
  (reload, zoom, print, non-editable context menu) are disabled in Tauri desktop mode.

## Not in the MVP (next steps)

1. **Installable bundles** — `pnpm tauri build` bundles for Windows / macOS / Linux and CI
   on all three OSes.
   - **Packaging `aria2c`:** when building release installers (`pnpm tauri build`),
     bundle platform-specific `aria2c` binaries via the Tauri `externalBin` option (plus
     a GPLv2 notice and source link for `aria2c`), so the Download Assistant works out of
     the box without a manual `aria2c` installation.
2. **More apps** in the matrix (especially under `Intelligence`).
3. **Language tooling** — Rust toolchain pinning / MSRV, frontend lint/format.

## How to run

See [development.md](development.md): `pnpm install`, then `pnpm tauri dev`.

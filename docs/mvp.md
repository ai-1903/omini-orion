# MVP

Status: **first MVP complete + OA Workspace UI refresh + Omini Net + MCP server**
(2026-12-31).

## What is in the MVP

A cross-platform desktop application (Tauri 2 + React + Rust) that opens with a
first-launch / version-update **Welcome screen** (`src/components/WelcomeScreen.tsx`),
then a modern **OA-style Welcome Home** screen, a **Microsoft Azure-style top menu bar**
with animated Fluent 2 **Mega Menus** (`Omini`, `File`, `Edit`, `Tools`, `Network`,
`Intelligence`), unified drag-and-drop `DropZone` inputs for sources plus
`PathPickerField` browse fields for output/destination paths, a left-right split
**Settings & About** page (`src/components/SettingsPage.tsx`), and seven app panels:

| Category | App | What works today |
| --- | --- | --- |
| Network | File Transport | Two modes in one panel: **Omini Net** — LocalSend v2-compatible peer discovery and HTTPS send/receive, broadcasting the `Omini Net | <name>` alias (defaults to the detected local IPv4), with live transfer progress and speed (`omininet-progress` event, `TransferProgress`, `active_transfer` in `OminiNetStatus`) and incoming receives confirmed through a pending-transfer prompt (`IncomingTransferBanner`); and **HTTP Web Share + QR code** — share a folder over the local network with a URL and QR code, backed by a Fluent 2-style offline page (9-dot + Omini SVG lockup, `文件` menu with `文件目录` / `保存全部` via `GET /download-all` `.zip`, `帮助` view with a `Powered by Omini Net` link). Start/stop, peer scan, file send, and a receive log |
| File | Quick Pack | Pack one or more files/folders into a `.tar` (uncompressed) or `.tar.gz` archive with a selectable gzip compression level (core accepts 0–9; the panel slider offers 1–9 with quick/standard/extreme presets) and a percentage-only `pack-progress` bar |
| File | Batch Unzip | Unzip every `.zip` in a folder from a password template — `XXX{num}` over a `from`–`to` range, and/or `{filename}` slices extracted from each archive's file name. **智能扫描** (`unzip_scan_dir`) tokenizes the archive names and the interactive `FilenameWorkbench` lets you pick which tokens/characters feed `{filename}` |
| File | File Checksum | Drag/select a file to compute MD5 & SHA-256 and live-compare against an expected hash (streaming Rust `checksum` module via `file_checksum`; `src/lib/hash.ts` browser preview) |
| Edit | JSON / YAML | Open/save a file, edit in a text area, format, validate, convert JSON ↔ YAML |
| Tools | QR Code | **QR Studio** (`qrcode_generate`): text, URL, and WiFi (`WIFI:...`) payloads; solid, vertical-gradient, or image-mask foreground; background color or transparent; dot shapes (square/rounded/dot/diamond) and eye shapes (square/rounded/circle) with an independent eye color; quiet-zone margin; L/M/Q/H error correction; export as SVG or PNG |
| Intelligence | MCP Server | Manage the local MCP Streamable HTTP server (`127.0.0.1:19317/mcp`): start/stop, copy the connection config, and view the 16 exposed tools (`src/apps/mcp/McpPanel.tsx`) |

Under the hood:

- **Core engine** — `crates/orion-core`, pure Rust, 10 modules (`brand`, `checksum`,
  `error`, `localsend`, `mcp`, `pack`, `qrcode`, `textconf`, `transfer`, `unzip`),
  unit-tested: **44 passed** (`cargo test -p orion-core`). The `checksum` module streams
  files in 64 KiB chunks so large files never load into memory; the `localsend` module
  implements Omini Net (LocalSend v2-compatible discovery, HTTPS transfer, live
  `TransferProgress` reporting, and pending-transfer confirmation); the `pack` module packs
  to `.tar` or `.tar.gz` with a compression level and byte-accurate progress callback; the
  `unzip` module scans archive file names into tokens (`unzip_scan_dir`) and builds
  passwords from `{num}` and `{filename}` slice rules; the `brand` module embeds the
  single-source `brand.json` registry (proper nouns, `repoUrl`, `poweredByUrl`) plus the
  Omini SVG wordmark for the offline share page; the `mcp` module serves the MCP
  Streamable HTTP endpoint on `127.0.0.1:19317/mcp` with 16 tools covering all ORION
  capabilities.
- **Tauri shell** — `src-tauri`, **27** `#[tauri::command]` adapters (including
  `file_checksum`, `unzip_scan_dir`, `qrcode_generate`, the `mcp_*` trio, `settings_get` /
  `settings_update`, and the seven `omininet_*` commands, ending with
  `omininet_respond_incoming`) calling into `orion-core`; blocking core work is dispatched
  with `tauri::async_runtime::spawn_blocking`. Progress reaches the UI as events
  (`pack-progress`, `omininet-progress`). `tauri-plugin-dialog` is wired in so
  `DropZone` and `PathPickerField` click actions open native OS file/folder pickers
  (browser fallback still works), `tauri-plugin-notification` (capability
  `notification:default`) raises native OS notifications, the system tray keeps the app
  running after the window closes, and on macOS `RunEvent::Reopen` brings the main window
  back from the Dock. Settings persist as JSON (`src-tauri/src/settings.rs`): silent
  autostart (`tauri-plugin-autostart`, launched with `--silent`), macOS background
  hide-Dock (`ActivationPolicy::Accessory`), auto-start Omini Net, and auto-start MCP.
  Native menu entry points: macOS App menu (`关于`, `设置…` `⌘,`), Linux File menu (KDE
  Global Menu compatible), and the tray menu (`Omini ORION`, `设置`, `关于`, `退出`).
- **Licenses** — `src/assets/licenses.json` is auto-maintained by
  `scripts/generate-licenses.mjs` (npm + cargo packages) and shown on the About tab.
- **UI** — React + TypeScript + Vite, Fluent 2 components (`@fluentui/react-components` v9,
  `@fluentui/react-icons`, Fluent 2 motion primitives), Microsoft Blue `webLightTheme`,
  Simplified Chinese (简体中文) copy in a responsive native desktop layout with the custom
  Omini SVG wordmark (`src/assets/logo.svg`) and cross-platform app icons regenerated from
  the official icon set (`src-tauri/icons/`, `src/assets/app-icon.png`).

## Not in the MVP (next steps)

1. **Installable bundles** — `pnpm tauri build` bundles for Windows / macOS / Linux and CI
   on all three OSes.
2. **More apps** in the matrix (especially under `Intelligence`).
3. **Language tooling** — Rust toolchain pinning / MSRV, frontend lint/format.

## How to run

See [development.md](development.md): `pnpm install`, then `pnpm tauri dev`.

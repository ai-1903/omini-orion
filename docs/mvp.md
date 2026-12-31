# MVP

Status: **first MVP complete + OA Workspace UI refresh** (2026-12-31).

## What is in the MVP

A cross-platform desktop application (Tauri 2 + React + Rust) with a modern **OA-style
Welcome Home** screen, a **Microsoft Azure-style top menu bar** with animated Fluent 2
**Mega Menus** (`Omini`, `File`, `Edit`, `Tools`, `Network`, `Intelligence`), unified
drag-and-drop `DropZone` path pickers, and six app panels:

| Category | App | What works today |
| --- | --- | --- |
| Network | File Transport | Share a folder over the local network via HTTP; shows the URL and a QR code; start/stop |
| File | Quick Pack | Pack one or more files/folders into a `.tar.gz` archive |
| File | Batch Unzip | Unzip every `.zip` in a folder, trying `XXX{num}` passwords over a `from`–`to` range |
| File | File Checksum | Drag/select a file to compute MD5 & SHA-256 and live-compare against an expected hash (streaming Rust `checksum` module via `file_checksum`; `src/lib/hash.ts` browser preview) |
| Edit | JSON / YAML | Open/save a file, edit in a text area, format, validate, convert JSON ↔ YAML |
| Tools | QR Code | Generate an SVG QR code from text or URL at a chosen size |

Under the hood:

- **Core engine** — `crates/orion-core`, pure Rust, 6 modules (`transfer`, `pack`, `unzip`,
  `textconf`, `qrcode`, `checksum`), unit-tested: **13 passed** (`cargo test -p orion-core`).
  The `checksum` module streams files in 64 KiB chunks so large files never load into memory.
- **Tauri shell** — `src-tauri`, **12** `#[tauri::command]` adapters (including
  `file_checksum`) calling into `orion-core`; blocking core work is dispatched with
  `tauri::async_runtime::spawn_blocking`. `tauri-plugin-dialog` is wired in so `DropZone`
  click actions open native OS file/folder pickers (browser fallback still works).
- **UI** — React + TypeScript + Vite, Fluent 2 components (`@fluentui/react-components` v9,
  `@fluentui/react-icons`, Fluent 2 motion primitives), Microsoft Blue `webLightTheme`,
  Simplified Chinese (简体中文) copy in a responsive native desktop layout with the custom
  Omini SVG wordmark (`src/assets/logo.svg`).

## Not in the MVP (next steps)

1. **MCP server (stdio)** — expose every app as an MCP tool so AI clients can drive ORION;
   the planned SDK is the official Rust `rmcp` crate. Then Streamable HTTP transport.
2. **More apps** in the matrix (especially under `Intelligence`).
3. **Packaging** — `pnpm tauri build` bundles for Windows / macOS / Linux and CI on all
   three OSes.
4. **Language tooling** — Rust toolchain pinning / MSRV, frontend lint/format.

## How to run

See [development.md](development.md): `pnpm install`, then `pnpm tauri dev`.

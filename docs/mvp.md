# MVP

Status: **first MVP complete** (2026-12-31).

## What is in the MVP

A cross-platform desktop application (Tauri 2 + React + Rust) whose first screen is the
**App Matrix** — a grid of app tiles, iOS home-screen style — with five working apps:

| App | What works today |
| --- | --- |
| File Transport | Share a folder over the local network via HTTP; shows the URL and a QR code; start/stop |
| Quick Pack | Pack one or more files/folders into a `.tar.gz` archive |
| Batch Unzip | Unzip every `.zip` in a folder, trying `XXX{num}` passwords over a `from`–`to` range |
| JSON / YAML | Open/save a file, edit in a text area, format, validate, convert JSON ↔ YAML |
| QR Code | Generate an SVG QR code from text or URL at a chosen size |

Under the hood:

- **Core engine** — `crates/orion-core`, pure Rust, 5 modules (`transfer`, `pack`, `unzip`,
  `textconf`, `qrcode`), unit-tested (`cargo test -p orion-core`).
- **Tauri shell** — `src-tauri`, 11 `#[tauri::command]` adapters calling into `orion-core`.
- **UI** — React + TypeScript + Vite, Fluent 2 components (`@fluentui/react-components` v9
  and `@fluentui/react-icons`), no custom stylesheet. App-like chrome: no web-style header,
  brand name or clock — just the matrix, and a Home button inside an app.

## Not in the MVP (next steps)

1. **MCP server (stdio)** — expose every app as an MCP tool so AI clients can drive ORION;
   the planned SDK is the official Rust `rmcp` crate. Then Streamable HTTP transport.
2. **Native file/folder pickers** — panels currently take typed paths; Tauri dialog plugin
   would make them click-to-choose.
3. **More apps** in the matrix (the catalog is additive).
4. **Packaging** — `pnpm tauri build` bundles for Windows / macOS / Linux and CI on all
   three OSes.
5. **Language tooling** — Rust toolchain pinning / MSRV, frontend lint/format.

## How to run

See [development.md](development.md): `pnpm install`, then `pnpm tauri dev`.

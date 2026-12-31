# Overview

## Names

- **Full name:** Omini Omni-domain Runtime & Intelligent Orchestration Nexus
- **Short name:** Omini ORION
- Use **Omini ORION** in user-facing prose; use the full expansion once on first mention
  per document.

## What it is

Omini ORION is an omni-domain runtime and intelligent orchestration nexus — a
cross-platform desktop app that opens to a modern OA-style welcome workspace with a
Microsoft Azure-style top menu bar and animated mega-menu **App Matrix**, backed by a Rust
core engine, and (planned) an MCP server through which AI clients can drive the same
capabilities.

## Status

**MVP + OA Workspace UI Refresh + Omini Net (2026-12-31).** Working desktop app shell
(Tauri 2 + React + Fluent 2) with an OA-style welcome home page, Azure-style top navigation
bar with animated mega menus (`Omini`, `File`, `Edit`, `Tools`, `Network`, `Intelligence`),
drag-and-drop / click-to-select `DropZone` inputs for archive sources plus `PathPickerField`
(input + native-browse button) for output/destination paths, a Simplified Chinese (简体中文)
responsive desktop UI with the custom Omini SVG wordmark, and six app panels — File
Transport, Quick Pack, Batch Unzip, File Checksum, JSON / YAML, and QR Code. File Transport
offers **Omini Net** — LocalSend v2 protocol-compatible LAN discovery plus HTTPS
send/receive, broadcasting the alias `Omini Net | <name>`, with live transfer progress and
speed — alongside the original HTTP Web Share with QR code. Quick Pack packs to `.tar` or
`.tar.gz` with a chosen compression level and a live percentage bar; Batch Unzip smart-scans
a folder of archives and builds `{filename}` + `{num}` password templates interactively. Incoming Omini Net receives are confirmed through a pending-transfer
prompt (`PendingTransfer`, the `omininet_respond_incoming` command, and the global
`IncomingTransferBanner`), the app stays alive in the system tray after the window is
closed, macOS Dock re-opens the main window (`RunEvent::Reopen`), and native OS
notifications are delivered via `tauri-plugin-notification`. The offline Web Share page
served by `transfer` is a Fluent 2-style page with a 9-dot + Omini SVG brand lockup, a
`文件` menu (`文件目录`, `保存全部` as a `GET /download-all` `.zip`), a `帮助` view, and a
`Powered by Omini Net` link. All nine core modules are implemented and unit-tested in
`orion-core` (34 unit tests), including the streaming Rust `checksum` module (MD5 +
SHA-256), the `localsend` module, and the `brand` module, exposed through 20 Tauri
commands. Brand strings and URLs come from the single-source `brand.json` registry at the
repo root. Blocking core work runs off the UI thread via `spawn_blocking`, and `DropZone`
opens native file pickers through `tauri-plugin-dialog`. The MCP server and installable
bundles are next. See [mvp.md](mvp.md).

## Decisions log

Record notable decisions (language, package manager, test runner, directory layout, CI) here
with a short rationale so agents and contributors can see why things are the way they are.

| Date | Decision | Rationale |
| --- | --- | --- |
| 2026-12-31 | Cross-platform desktop app: Tauri 2 shell + React/TS UI + Rust core engine in its own crate | Runs on Windows, macOS, Linux; engine kept UI-agnostic — see [architecture.md](architecture.md) |
| 2026-12-31 | ORION is a general "run everything I need" runtime and hosts an MCP server for AI clients | AI connects to ORION via MCP; the MCP server is the programmatic surface |
| 2026-12-31 | pnpm for the frontend; no separate CLI or headless mode | Desktop app + MCP server cover the need |
| 2026-12-31 | UI built with Fluent 2: `@fluentui/react-components` v9 + `@fluentui/react-icons` only; no v8; Microsoft Blue (`webLightTheme`) brand palette | Consistent Microsoft-style visual language and built-in motion tokens; rule recorded in AGENTS.md |
| 2026-12-31 | OA-style welcome home screen + Azure-style top menu bar with animated mega menus (supersedes earlier "no header" rule) | Gives a scalable, discoverable workspace as the app catalog grows across domains |
| 2026-12-31 | Repository documentation, code comments, and agent task prompts in English; user-facing app UI copy in Simplified Chinese (简体中文) | Keeps codebase and multi-agent handoffs consistent while the product UI serves Chinese users |
| 2026-12-31 | Streaming MD5 + SHA-256 `checksum` module in `orion-core`, exposed as the async `file_checksum` Tauri command | Large files hash in fixed-size chunks without loading into memory; core stays UI-agnostic |
| 2026-12-31 | Blocking `orion-core` calls run through `tauri::async_runtime::spawn_blocking` | Keeps the webview UI thread responsive during pack, unzip, and checksum work |
| 2026-12-31 | Native file pickers via `tauri-plugin-dialog` (browser fallback kept in `DropZone`) | Native desktop UX in the shell; one component still works in browser preview |
| 2026-12-31 | Responsive native desktop layout + custom Omini SVG wordmark at `src/assets/logo.svg` | Consistent brand lockup and a top bar/window that adapts to narrow widths |
| 2026-12-31 | Omini Net implements LocalSend v2 protocol compatibility in `orion-core::localsend` (LAN discovery + HTTPS send/receive) | Interoperates with LocalSend clients already on the network instead of inventing a private protocol |
| 2026-12-31 | Broadcast alias format `Omini Net | <name>`, defaulting to the detected local IPv4 when no custom device name is set | Recognizable identity in LocalSend device lists without requiring configuration |
| 2026-12-31 | Single-source brand registry `brand.json` at the repo root, consumed by `crates/orion-core/src/brand.rs` (compile-time embed) and `src/lib/brand.ts` | Proper nouns, `repoUrl`, and `poweredByUrl` are defined once and shared by the Rust core, the Web Share page, and the React UI |

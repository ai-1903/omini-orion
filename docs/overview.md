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
core engine and a local **MCP Streamable HTTP server** through which AI clients drive the
same capabilities.

## Status

**MVP + OA Workspace UI Refresh + Omini Net + MCP server + Download Assistant +
Omini Chat Net (2026-12-31).** Working desktop app shell (Tauri 2 + React + Fluent 2) with a
first-launch / version-update **Welcome screen** (`src/components/WelcomeScreen.tsx`),
an OA-style welcome home page, Azure-style top navigation bar with animated mega menus
(`Omini`, `File`, `Edit`, `Tools`, `Network`, `Intelligence`), drag-and-drop /
click-to-select `DropZone` inputs for archive sources plus `PathPickerField` (input +
native-browse button) for output/destination paths, a Simplified Chinese (简体中文)
responsive desktop UI with the custom Omini SVG wordmark, and nine app panels — File
Transport, Quick Pack, Batch Unzip, File Checksum, JSON / YAML, QR Code, Download
Assistant, MCP Server, and Chat Network. File Transport offers **Omini Net** — LocalSend v2
protocol-compatible LAN discovery plus HTTPS send/receive, broadcasting the alias
`Omini Net | <name>`, with live transfer progress and speed — alongside the original
HTTP Web Share with QR code. Quick Pack packs to `.tar` or `.tar.gz` with a chosen
compression level and a live percentage bar; Batch Unzip smart-scans a folder of archives
and builds `{filename}` + `{num}` password templates interactively. **QR Studio**
(`qrcode_generate`) covers text, URL, and `WIFI:...` payloads with solid / vertical-gradient
/ image-mask foregrounds, background color or transparent, dot and eye shapes, an
independent eye color, quiet-zone margin, L/M/Q/H error correction, and SVG/PNG export.
Incoming Omini Net receives are confirmed through a pending-transfer prompt
(`PendingTransfer`, the `omininet_respond_incoming` command, and the global
`IncomingTransferBanner`), the app stays alive in the system tray after the window is
closed, macOS Dock re-opens the main window (`RunEvent::Reopen`), and native OS
notifications are delivered via `tauri-plugin-notification`. The offline Web Share page
served by `transfer` is a Fluent 2-style page with a 9-dot + Omini SVG brand lockup, a
`文件` menu (`文件目录`, `保存全部` as a `GET /download-all` `.zip`), a `帮助` view, and a
`Powered by Omini Net` link.

The **Download Assistant** (`crates/orion-core/src/downloader.rs`,
`src/apps/download-assistant/DownloadAssistantPanel.tsx`) is a Motrix-style download
manager: it spawns the external `aria2c` binary as a sidecar subprocess and controls it
over localhost JSON-RPC 2.0 (aria2 is never linked in, so `orion-core` stays Apache-2.0).
Tasks cover HTTP/HTTPS URLs, Magnet links, and `.torrent` files, with pause/resume/remove
and global limits. Preferences live in the **`设置 → 下载助理`** settings tab
(`src/components/DownloadPreferences.tsx`): default download directory, ask-directory-
each-time, concurrency, per-task split, download/upload speed limits, proxy, RPC port,
and a custom `aria2c` path (auto-detected when empty). The engine is exposed to AI
clients through the `download_status` and `download_add_uri` MCP tools.

The **Omini Chat Net** (`crates/orion-core/src/chatnet.rs`,
`src/apps/chat-network/`) is the centralized structured storage & sync hub for
**Omini Chat** clients: a SQLCipher-encrypted local database of devices, agents, and an
append-only sync version history under `~/Documents/Omini Chat/`, invite-code / QR
pairing, per-agent TCP write locks with heartbeat TTL, LAN multi-hub replication with a
designated Primary Hub, and MCP governance (`chatnet_request_delete` +
`chatnet_respond_delete` with the global danger-highlighted `DeleteAuthBanner`). The hub
serves a built-in Fluent 2 desktop **web console** on `127.0.0.1:9501`, conflicts open
in a **dedicated diff child window**, and 5 MCP tools (`chatnet_status`,
`chatnet_list_agents`, `chatnet_list_versions`, `chatnet_resolve_conflict`,
`chatnet_request_delete`) expose the hub to AI clients. See
[features/chat-network.md](features/chat-network.md).

The **MCP server** (`crates/orion-core/src/mcp.rs`) listens on
`127.0.0.1:19317/mcp` (Streamable HTTP) and exposes **23 tools** covering all ORION
capabilities, managed from the MCP Server panel (`src/apps/mcp/McpPanel.tsx`,
Intelligence category). A left-right split **Settings & About** page
(`src/components/SettingsPage.tsx`, `src-tauri/src/settings.rs`) offers silent autostart
(`tauri-plugin-autostart`), macOS background hide-Dock (`ActivationPolicy::Accessory`),
auto-start Omini Net, auto-start MCP, the **`下载助理`** preferences section, and the
About tab reads the auto-maintained `src/assets/licenses.json` (regenerated by
`scripts/generate-licenses.mjs`). Native platform entry points: macOS App menu (`关于`,
`设置…` `⌘,`), Linux File menu (KDE Global Menu compatible), and a system tray
(`Omini ORION`, `设置`, `关于`, `退出`). Cross-platform app icons are regenerated from the
macOS HIG padded Dock icon (an 824×824 squircle centered on a 1024×1024 transparent
canvas) into `src-tauri/icons/` and `src/assets/app-icon.png`.

The desktop shell is polished for native feel: a strictly pinned header/titlebar with
independent content scroll (the shell is `100vh` with `overflow: hidden` and a scrolling
content region), non-selectable UI chrome (`user-select: none` on non-input elements in
`index.html`, with `input`/`textarea`/`code`/`pre`/editable regions re-enabled), and
browser-only shortcuts disabled in Tauri desktop mode (`src/main.tsx`: reload, zoom,
print, and the non-editable context menu are suppressed while Find and text selection
keep working).

All twelve core modules are implemented and unit-tested in `orion-core` (57 unit tests),
including the streaming Rust `checksum` module (MD5 + SHA-256), the `localsend` module,
the `downloader` module, the `chatnet` module, the `mcp` module, and the `brand` module,
exposed through 53 Tauri commands. Brand strings and URLs come from the single-source `brand.json` registry
at the repo root. Blocking core work runs off the UI thread via `spawn_blocking`, and
`DropZone` opens native file pickers through `tauri-plugin-dialog`. Installable bundles
are next. See [mvp.md](mvp.md).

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
| 2026-12-31 | MCP server implemented as Streamable HTTP on `127.0.0.1:19317/mcp` in `orion-core::mcp`, 23 tools, no sidecar process | Loopback-only HTTP keeps AI clients local and avoids a separate SDK/process; one engine serves UI and MCP |
| 2026-12-31 | Settings persisted as `settings.json` in the app config dir (`src-tauri/src/settings.rs`), surfaced by a split Settings & About page | Simple JSON store with `settings_get`/`settings_update` commands; About tab embeds `scripts/generate-licenses.mjs` output |
| 2026-12-31 | Download Assistant drives an external `aria2c` subprocess over localhost JSON-RPC 2.0 (`orion-core::downloader`), never linking aria2 | Motrix-style download engine while keeping `orion-core` Apache-2.0; system `aria2c` (or a user-set path) does the actual work |
| 2026-12-31 | macOS HIG padded Dock icon: 824×824 squircle on a 1024×1024 transparent canvas, regenerated across `src-tauri/icons/` and `src/assets/app-icon.png` | Complies with macOS icon padding guidance and gives one source for all platform sizes |
| 2026-12-31 | Native shell polish: pinned header/titlebar with independent content scroll, `user-select: none` chrome, and browser-only shortcuts disabled in Tauri mode | Desktop app should not behave like a web page (no accidental reload/zoom/print, no text selection on chrome) |
| 2026-12-31 | Omini Chat Net hub in `orion-core::chatnet`: SQLCipher-encrypted SQLite under `~/Documents/Omini Chat/`, built-in Fluent 2 web console on `127.0.0.1:9501`, per-agent TCP write locks, append-only version history, 5 `chatnet_*` MCP tools | Centralized storage & sync hub for Omini Chat clients with AI governed to append-only writes and user-authorized deletes; web console gives clients a zero-install REST surface |

# App Matrix & Workspace Shell

Status: **UI shell refreshed + Omini Net + MCP server + Download Assistant + Omini Chat
Net added (2026-12-31)** — first-launch / version-update Welcome screen, Azure-style top
menu bar with animated mega menus, split Settings & About page (General / 下载助理 /
About), `DropZone` + `PathPickerField` inputs, live Omini Net transfer progress, Quick
Pack tar options, Batch Unzip filename workbench, QR Studio styling, the Motrix-style
Download Assistant over an external `aria2c` sidecar, the local MCP Streamable HTTP
server, and the Omini Chat Net hub (SQLCipher core, built-in web console on
`127.0.0.1:9501`, diff child window, `DeleteAuthBanner`). All twelve core modules are
implemented in `orion-core` (57 unit tests, 54 Tauri commands, 9 implemented apps,
23 MCP tools). See [../mvp.md](../mvp.md).

## Workspace Layout

1. **Welcome screen (`src/components/WelcomeScreen.tsx`):** shown on first launch or after
   a version update (app version ≠ `lastSeenVersion` in settings); records the seen
   version and leads into the workspace.
2. **Azure-style Top Menu Bar (`src/components/TopNavBar.tsx`):**
   A persistent Microsoft Blue branded top bar. Left to right, exactly:
   - **9-dot Omini Menu** (`GridDots24Filled`): opens the full-catalog overview mega menu.
   - **Brand lockup:** the custom Omini SVG wordmark (`src/assets/logo.svg`) followed by
     the **ORION** title; clicking it returns to the Welcome Home.
   - A divider, then five mega-menu triggers — **File**, **Edit**, **Tools**, **Network**,
     **Intelligence** (the last prefixed with a sparkle icon) — each expanding into its
     animated mega-menu panel.
   On the right: a live File Transport pill while a transfer is running and a Home
   (工作台) button while an app is open. The bar is responsive — nav icons, the divider,
   and the brand title hide at narrower window widths.
3. **Animated Mega Menu (`src/components/MegaMenu.tsx`):**
   Clicking any top menu item smoothly reveals a full-width Fluent 2 mega-menu panel with
   backdrop scrim, keyboard (`Esc`) dismissal, and staggered entrance animations for each
   capability tile. While the panel is exiting, the last-opened menu stays rendered
   (internal `renderedMenu` state) so the content does not flicker away mid-animation —
   switching menus never flashes an empty panel either.
4. **OA-style Welcome Home (`src/components/HomePage.tsx`):**
   The first screen welcomes the user with a time-aware greeting, workspace status cards
   (live File Transport service indicator, ready module count, domain overview), and a
   categorized quick-launch app matrix.
5. **Unified DropZone (`src/components/DropZone.tsx`):**
   Path inputs for archive **sources** support drag-and-drop, click-to-select (native
   dialog when running in Tauri, HTML file input fallback in browser preview), and manual
   path entry.
6. **PathPickerField (`src/components/PathPickerField.tsx`):**
   Composite input + browse button for **output / destination** paths — Quick Pack's
   output archive (`save` mode), Batch Unzip's extraction directory (`folder` mode), and
   Omini Net's receive directory. Opens native pickers via `tauri-plugin-dialog` in Tauri
   and falls back to manual entry in browser preview; `DropZone` remains the choice for
   drag-and-drop inputs.
7. **Settings & About (`src/components/SettingsPage.tsx`):**
   Left-right split page opened from the native menus/tray (`设置` / `设置…` `⌘,`) with
   four vertical tabs: 通用 (General), **启动项 (Startup)**, 下载助理 (Downloader), and
   关于 (About). General side: silent autostart (`tauri-plugin-autostart`), macOS
   background hide-Dock (`ActivationPolicy::Accessory`). The **启动项 (Startup)** tab
   holds the three per-service auto-start switches — `autoStartOmininet` (auto-start
   Omini Net), `autoStartMcp` (auto-start the MCP server), and `autoStartChatnet`
   (auto-start the Omini Chat Net hub). External links (repo URL, chat-net console URL)
   open through the `open_external_url` Tauri command instead of a raw shell open.
   **下载助理
   (Downloader)** side (`src/components/DownloadPreferences.tsx`): default download
   directory, ask-directory-each-time, max concurrent downloads, per-task split,
   download/upload speed limits, proxy, user agent, RPC port, and a custom `aria2c`
   executable path (auto-detected when empty). About side:
   version info and the third-party license list from `src/assets/licenses.json`
   (auto-maintained by `scripts/generate-licenses.mjs`). Preferences persist through
   `settings_get` / `settings_update` into `src-tauri/src/settings.rs`
   (`settings.json` in the app config directory).
8. **Native desktop shell:** the header/titlebar is strictly pinned while the content
   region scrolls independently (`100vh` shell with `overflow: hidden` in
   `src/App.tsx`); UI chrome is non-selectable (`user-select: none` on non-input
   elements in `index.html`, re-enabled for `input` / `textarea` / `code` / `pre` /
   editable regions); and in Tauri desktop mode `src/main.tsx` disables browser-only
   shortcuts — reload (F5 / Ctrl+R), zoom (Ctrl +/−/0), print (Ctrl+P), Find (Ctrl/Cmd+F
   outside textareas), Ctrl+wheel zoom, and the context menu outside editable content —
   while text selection inside editable areas keeps working.

Every app in the matrix follows the same four-layer pattern:

| Layer | Role |
| --- | --- |
| `crates/orion-core` module | Real implementation, no UI dependencies |
| `src-tauri` command | Thin adapter so React can call the core: `#[tauri::command]` |
| MCP tool | Exposes the same core function to AI clients over MCP |
| React tile + panel | Presentation only (in `src/apps/<id>/`) |

## App catalog

| Category | App | id | What it does | Core module | Status |
| --- | --- | --- | --- | --- | --- |
| File | Quick Pack | `quick-pack` | Pack files/folders into a `.tar` (no compression) or `.tar.gz` archive with a gzip compression level (core 0–9, panel slider 1–9 with quick/standard/extreme presets) and a percentage-only `pack-progress` bar | `pack` | UI + core + MCP |
| File | Batch Unzip | `batch-unzip` | Unzip archives in batch from a password template: numeric `XXX{num}` over a range and/or `{filename}` slices built interactively in `src/apps/batch-unzip/FilenameWorkbench.tsx` from a smart scan (`unzip_scan_dir`) of the archive file names | `unzip` | UI + core + MCP |
| File | File Checksum | `file-checksum` | Drag/select a file to compute MD5 & SHA-256 and live-compare against an expected hash | `checksum` | UI + core + MCP |
| Edit | JSON / YAML | `json-yaml` | View, edit, format, validate, and convert JSON and YAML | `textconf` | UI + core + MCP |
| Tools | QR Code | `qrcode` | **QR Studio** — text, URL, and WiFi (`WIFI:...`) payloads; solid / vertical-gradient / image-mask foreground; background color or transparent; dot shapes (square/rounded/dot/diamond) and eye shapes (square/rounded/circle) with independent eye color; quiet-zone margin; L/M/Q/H error correction; SVG and PNG export | `qrcode` | UI + core + MCP (`qrcode_generate`) |
| Network | File Transport | `file-transfer` | Two tabs: **Omini Net** peer-to-peer transfer (LocalSend v2 discovery + HTTPS send/receive, live progress/speed card, incoming receives confirmed by the global `IncomingTransferBanner`, panel in `src/apps/file-transfer/OminiNetPanel.tsx`) and **HTTP Web Share** folder sharing with a QR link | `transfer`, `localsend` | UI + core + MCP |
| Network | Download Assistant | `download-assistant` | Motrix-style download manager: spawns the external `aria2c` binary and controls it over localhost JSON-RPC 2.0; HTTP/HTTPS, Magnet, and `.torrent` tasks with pause/resume/remove, live speed/progress, and the `设置 → 下载助理` preferences tab (`src/apps/download-assistant/DownloadAssistantPanel.tsx`, `src/components/DownloadPreferences.tsx`) | `downloader` | UI + core + MCP (`download_status`, `download_add_uri`) |
| Intelligence | MCP Server | `mcp-server` | Manage the local MCP Streamable HTTP server on `127.0.0.1:19317/mcp`: start/stop, copy the connection config, and browse the 23 exposed tools (`src/apps/mcp/McpPanel.tsx`) | `mcp` | UI + core implemented (self-managed via `mcp_*` Tauri commands) |
| Intelligence | 聊天网络 (Chat Network) | `chat-network` | **Omini Chat Net** — centralized storage & sync hub for Omini Chat: SQLCipher-encrypted database of devices/agents/version history, invite-code pairing, per-agent TCP write locks, multi-hub replication with a Primary Hub, the built-in Fluent 2 web console on `127.0.0.1:9501`, a dedicated diff child window, the global danger-highlighted `DeleteAuthBanner`, and 5 `chatnet_*` MCP tools (`src/apps/chat-network/`) | `chatnet` | UI + core + MCP |

### Omini Net broadcast convention

Omini Net (the LocalSend v2-compatible mode inside `file-transfer`) advertises itself on
the LAN with the alias **`Omini Net | <name>`**, where `<name>` is the user's custom device
name and falls back to the detected local IPv4 address when no name is set. The same alias
is shown in the top-bar / home-page live status pill while the service is running.

### Omini Net incoming receive confirmation

When a peer pushes files to this device, `orion-core::localsend` parks the request as a
`PendingTransfer` and emits the `omininet-incoming` event instead of writing anything to
disk. The React side (`src/lib/ominiNet.ts`) queues it and the global
`src/components/IncomingTransferBanner.tsx` (mounted once in `src/App.tsx`) prompts the
user to accept or decline; the choice is sent back through the `omininet_respond_incoming`
Tauri command.

### Omini Net live transfer progress

While a send or receive is in flight, `orion-core::localsend` tracks a `TransferProgress`
snapshot (direction, peer alias, current file, file counts, transferred/total bytes, speed,
percent) and both exposes it as `active_transfer` on `OminiNetStatus` and pushes updates
through the `omininet-progress` event (wired in `setup_progress_handler`). The React side
(`src/lib/ominiNet.ts`) merges event payloads with status refreshes into a single
`activeTransfer`, which `OminiNetPanel` renders as a card with a Fluent `ProgressBar`,
percentage, byte counts, and live speed (`formatSpeed`).

### Batch Unzip filename rules

`unzip_scan_dir` scans a folder of `.zip` files and tokenizes each archive stem into
contiguous `letters` / `digits` / `separator` / `other` runs (`UnzipScanResult`). The
`FilenameWorkbench` renders those tokens so the user can build `FilenameSliceRule`s
(whole token or a single character, indexed from the start or end) that fill the
`{filename}` placeholder in the password template — combinable with `{num}` in the same
template. Rules travel through the `batch_unzip` command as `filenameRules`.

### Offline Web Share page

The HTTP Web Share mode (`orion-core::transfer`) serves a fully offline Simplified
Chinese page styled after the Fluent 2 shell: a 9-dot waffle + Omini SVG brand lockup
(embedded from `brand.json` / `src/assets/logo.svg`), a `文件` dropdown with `文件目录` and
`保存全部` (a `GET /download-all` endpoint that zips the shared folder), a `帮助` view with
FAQ entries, and a `Powered by Omini Net` footer link whose text and URL come from the
single-source `brand.json` registry.

### MCP server

`orion-core::mcp` (`crates/orion-core/src/mcp.rs`) serves the **Model Context Protocol**
over **Streamable HTTP** on `127.0.0.1:19317/mcp` (loopback only; `DEFAULT_PORT = 19317`).
It exposes **23 tools** covering all ORION capabilities: `quick_pack`, `batch_unzip`,
`unzip_scan_dir`, `file_checksum`, `textconf_format`, `textconf_validate`,
`textconf_convert`, `qrcode_generate`, `transfer_start`, `transfer_status`,
`transfer_stop`, `omininet_status`, `omininet_start`, `omininet_stop`, `omininet_scan`,
`omininet_send`, `download_status`, `download_add_uri`, `chatnet_status`,
`chatnet_list_agents`, `chatnet_list_versions`, `chatnet_resolve_conflict`, and
`chatnet_request_delete`. Start/stop and status are
driven by the `mcp_status` / `mcp_start` /
`mcp_stop` Tauri commands from the MCP Server panel (`src/apps/mcp/McpPanel.tsx`,
Intelligence category) or by the auto-start-MCP setting. An end-to-end loopback test
(`mcp::tests::serves_mcp_over_loopback`) keeps the transport honest.

### Download Assistant

The Download Assistant (`crates/orion-core/src/downloader.rs`, panel in
`src/apps/download-assistant/DownloadAssistantPanel.tsx`) follows Motrix: it spawns the
external **`aria2c`** binary as a subprocess and drives it over **localhost JSON-RPC 2.0**
(port from settings, default `16800`, authenticated with an `aria2.rpc-secret` token).
aria2 is never linked into the binary, so `orion-core` keeps its Apache-2.0 license. The engine
resolves the binary through `downloader::find_aria2c`: a non-empty custom path from
settings wins, then a bundled sidecar next to the executable (and its `binaries/`
subdirectory) is probed **before** `PATH`, followed by the common install locations —
so release builds work with zero install. It waits up to 3 seconds for `aria2.getVersion` to answer, and shuts
down with `aria2.shutdown` then a kill. Tasks cover HTTP/HTTPS URIs, Magnet links, and
`.torrent` files (`aria2.addUri` / `aria2.addTorrent`), with pause/resume/remove,
pause-all/resume-all, and purge-stopped controls plus live `aria2.getGlobalStat` /
`tellActive` / `tellWaiting` / `tellStopped` snapshots. Preferences are persisted in the
`downloader` block of `settings.json` and edited in the **`设置 → 下载助理`** tab
(`src/components/DownloadPreferences.tsx`): default directory, ask-directory-each-time,
max concurrent downloads, connections per server, per-task split, overall download /
upload limits, continue, auto-rename, proxy, user agent, RPC port, and the `aria2c`
path. The eleven `download_*` Tauri commands expose the engine to the UI, and the MCP
tools `download_status` and `download_add_uri` expose it to AI clients.

### QR Studio

The QR Code app goes beyond plain text/URL codes: content types are text, URL, and WiFi
(`WIFI:T:<enc>;S:<ssid>;P:<pass>;H:<true|false>;;` payload built by `build_wifi_payload`
with field escaping); the
foreground fill is solid, a vertical top-to-bottom gradient, or an image mask (SVG
`<mask>` + `<image>` data URL); the background can be any hex color or `transparent`;
data-module shapes are square / rounded / dot / diamond; finder-eye shapes are square /
rounded / circle with an optional independent eye color; the quiet-zone margin is 0–10
modules (default 4); error correction is L / M / Q / H. Export is SVG (download of the
generated markup) or PNG (canvas rasterization) from `src/apps/qrcode/QrCodePanel.tsx`.

### Omini Chat Net

The Chat Network app (`crates/orion-core/src/chatnet.rs`, panel in
`src/apps/chat-network/ChatNetworkPanel.tsx`) implements the Omini Chat Net hub: a
**SQLCipher-encrypted** SQLite database (devices, agents, append-only sync version
history) under `~/Documents/Omini Chat/`, invite-code / QR pairing, per-agent TCP write
locks with heartbeat TTL, and LAN multi-hub replication where one instance is the
**Primary Hub** / Trusted Source. While running, the hub serves a built-in **Fluent 2
desktop web console** (offline, Simplified Chinese) at `127.0.0.1:9501` plus the REST
surface `/api/chatnet/v1/*`. Conflicts open in a **dedicated diff child window**
(`chatnet_open_diff_window` → `index.html?window=chatnet-diff`, rendered by
`src/apps/chat-network/DiffWindowView.tsx`) with keep-local / keep-remote / AI-merge
strategies. Destructive deletes requested via MCP are parked for user approval and shown
by the global danger-highlighted `src/components/DeleteAuthBanner.tsx` (mounted in
`src/App.tsx`), recorded as `delete-authorized` after approval. AI-facing MCP tools:
`chatnet_status`, `chatnet_list_agents`, `chatnet_list_versions`,
`chatnet_resolve_conflict`, `chatnet_request_delete`. See
[chat-network.md](chat-network.md).

### Native platform entry points

- **macOS App menu:** `关于 Omini ORION`, `设置…` (`⌘,`), plus Hide/Quit predefined items
  (`setup_app_menu`).
- **Linux File menu:** `文件` submenu with `设置…` and `关于 Omini ORION` — compatible with
  the KDE Global Menu.
- **Windows / cross-platform system tray:** `Omini ORION` (show window), `设置`, `关于`,
  `退出` (`setup_tray`); left-click re-opens the main window. Windows attaches no menu bar
  — the tray menu is the native entry point there.
- macOS background mode uses `ActivationPolicy::Accessory` (hide Dock) per the
  hide-Dock-in-background setting; whenever the policy transitions back to
  `Regular` (showing the window again), `src-tauri` restores the macOS Dock icon
  via `restore_macos_dock_icon`, since AppKit otherwise resets an unbundled
  binary's icon to the generic `exec` glyph. Autostart uses
  `tauri-plugin-autostart` and launches with `--silent` to start hidden in the
  tray.

### App icons

Cross-platform app icons are regenerated from the macOS HIG padded Dock icon — an
**824×824 squircle** centered on a **1024×1024 transparent canvas** — into
`src-tauri/icons/` (`.ico`, `.icns`, Windows/macOS/Android/iOS sizes) with
`src/assets/app-icon.png` as the in-app source image.

## Catalog & Extension

- New apps are registered in `src/apps/catalog.ts` with a `category` (`file`, `edit`,
  `tools`, `network`, or `intelligence`).
- Both the top-bar Mega Menu and the OA Welcome Home render dynamically from `APPS` and
  `MENU_CATEGORIES`.

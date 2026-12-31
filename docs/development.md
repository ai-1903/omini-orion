# Development

## Prerequisites

- **Node.js** 20+ and **pnpm**
- **Rust** stable (edition 2024; developed on 1.101)
- Platform build deps for Tauri 2 — on Linux: `webkit2gtk-4.1`, `libayatana-appindicator3`, a
  C compiler; on macOS: Xcode command line tools; on Windows: MSVC build tools + WebView2

## Commands

| Command | What it does |
| --- | --- |
| `pnpm install` | Install frontend dependencies |
| `pnpm tauri dev` | Run the desktop app in dev mode (starts Vite on :1420 + Tauri) |
| `pnpm dev` | Vite only (browser preview; Tauri commands are unavailable) |
| `pnpm build` | Type-check + build the frontend into `dist/` |
| `pnpm tauri build` | Build installable bundles (MSI/NSIS, dmg, deb/rpm/AppImage) |
| `cargo test -p orion-core` | Run core engine unit tests |
| `cargo check -p omini-orion` | Type-check the Tauri shell |
| `node scripts/generate-licenses.mjs` | Regenerate `src/assets/licenses.json` (npm + cargo packages) |

## Where things live

```
brand.json           Single-source brand registry (consumed by orion-core and src/lib/brand.ts)
src/                  React + TypeScript UI (App Matrix home screen in src/App.tsx)
src/apps/AppIcon.tsx  Maps each app to a Fluent icon (@fluentui/react-icons)
src/apps/catalog.ts   App Matrix catalog — add new apps here
src/apps/<id>/        Each app's panel component
src/apps/mcp/McpPanel.tsx        MCP Server panel (Intelligence category)
src/apps/download-assistant/DownloadAssistantPanel.tsx  Download Assistant (aria2c) panel
src/apps/file-transfer/OminiNetPanel.tsx  Omini Net (LocalSend v2) tab of File Transport
src/apps/chat-network/           Omini Chat Net panel + Setup, History, diff child window
src/apps/batch-unzip/FilenameWorkbench.tsx  Interactive {filename} rule builder (scan tokens)
src/components/WelcomeScreen.tsx  First-launch / version-update welcome screen
src/components/SettingsPage.tsx   Split Settings & About page (general | downloader | about)
src/components/DownloadPreferences.tsx  设置 → 下载助理 preferences (aria2c engine)
src/components/IncomingTransferBanner.tsx  Global Omini Net receive confirmation banner
src/components/DeleteAuthBanner.tsx  Global Omini Chat Net delete authorization banner
src/components/PathPickerField.tsx  Input + browse button for output/destination paths
src/components/DropZone.tsx         Drag-and-drop source file/folder picker
src/lib/settings.ts               useSettings() hook over settings_get/settings_update
src/lib/downloader.ts             Download Assistant types + IPC helpers
src/lib/chatNet.ts                Omini Chat Net types + IPC helpers
src/assets/licenses.json          Third-party licenses (About tab), regenerated below
scripts/generate-licenses.mjs     Regenerates src/assets/licenses.json from npm + cargo
src-tauri/            Tauri shell: commands in src/lib.rs, settings in src/settings.rs,
                      config in tauri.conf.json, icons regenerated from the macOS HIG
                      padded Dock icon (824×824 squircle on 1024×1024 transparent canvas)
crates/orion-core/    Core engine modules (brand, chatnet, checksum, downloader, error,
                      localsend, mcp, pack, qrcode, textconf, transfer, unzip)
docs/                 Project documentation
```

## Adding a new app to the matrix

1. Add a module in `crates/orion-core/src/` and export it from `lib.rs`; add unit tests.
2. Add a `#[tauri::command]` in `src-tauri/src/lib.rs` and register it in
   `generate_handler!`.
3. Add an entry to `src/apps/catalog.ts` (and the `AppId` union in `src/apps/types.ts`).
4. Add a panel component under `src/apps/<id>/` and wire it in `src/App.tsx`.
5. (Later) expose it as an MCP tool.
6. Update [features/app-matrix.md](features/app-matrix.md).

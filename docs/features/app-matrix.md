# App Matrix & Workspace Shell

Status: **UI shell refreshed (2026-12-31)** — OA welcome home page, Azure-style top menu
bar with animated mega menus, `DropZone` file/folder inputs, and six app panels. All six
core modules are implemented in `orion-core`; only the MCP tools are pending. See
[../mvp.md](../mvp.md).

## Workspace Layout

1. **Azure-style Top Menu Bar (`src/components/TopNavBar.tsx`):**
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
2. **Animated Mega Menu (`src/components/MegaMenu.tsx`):**
   Clicking any top menu item smoothly reveals a full-width Fluent 2 mega-menu panel with
   backdrop scrim, keyboard (`Esc`) dismissal, and staggered entrance animations for each
   capability tile.
3. **OA-style Welcome Home (`src/components/HomePage.tsx`):**
   The first screen welcomes the user with a time-aware greeting, workspace status cards
   (live File Transport service indicator, ready module count, domain overview), and a
   categorized quick-launch app matrix.
4. **Unified DropZone (`src/components/DropZone.tsx`):**
   Path inputs across file-oriented apps support drag-and-drop, click-to-select (native
   dialog when running in Tauri, HTML file input fallback in browser preview), and manual
   path entry.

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
| File | Quick Pack | `quick-pack` | Pack files/folders into a `.tar.gz` archive | `pack` | UI + core implemented; MCP pending |
| File | Batch Unzip | `batch-unzip` | Unzip archives in batch using a regular passcode pattern, e.g. `XXX{num}` for `num` in `0..100` | `unzip` | UI + core implemented; MCP pending |
| File | File Checksum | `file-checksum` | Drag/select a file to compute MD5 & SHA-256 and live-compare against an expected hash | `checksum` | UI + core implemented; MCP pending |
| Edit | JSON / YAML | `json-yaml` | View, edit, format, validate, and convert JSON and YAML | `textconf` | UI + core implemented; MCP pending |
| Tools | QR Code | `qrcode` | Generate SVG QR codes from text or URLs | `qrcode` | UI + core implemented; MCP pending |
| Network | File Transport | `file-transfer` | Share local folders over the local network (HTTP) with a QR link | `transfer` | UI + core implemented; MCP pending |
| Intelligence | *(Coming soon)* | — | MCP server status, AI tool orchestration, and automated workflows | — | Planned |

## Catalog & Extension

- New apps are registered in `src/apps/catalog.ts` with a `category` (`file`, `edit`,
  `tools`, `network`, or `intelligence`).
- Both the top-bar Mega Menu and the OA Welcome Home render dynamically from `APPS` and
  `MENU_CATEGORIES`.

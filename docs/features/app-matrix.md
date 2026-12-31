# App Matrix

Status: **first feature — implemented in the MVP** (UI + core + Tauri commands). MCP tools
are pending. See [../mvp.md](../mvp.md).

## Concept

The first screen of the UI is an **App Matrix**: a grid of app tiles in the style of an
iOS home screen. Each tile is one capability ("app") that ORION provides. Clicking a tile
opens that app's panel; the matrix is the launcher and the overview both.

Every app in the matrix follows the same three-layer pattern:

| Layer | Role |
| --- | --- |
| `crates/orion-core` module | Real implementation, no UI dependencies |
| `src-tauri` command | Thin adapter so React can call the core: `#[tauri::command]` |
| MCP tool | Exposes the same core function to AI clients over MCP |
| React tile + panel | Presentation only (in `src/apps/<id>/`) |

So adding a new capability to ORION = adding one core module + one command + one MCP tool
+ one tile and panel.

## App catalog

| App | id | What it does | Core module | Status |
| --- | --- | --- | --- | --- |
| File Transport | `file-transfer` | Share local files/folders over the local network (HTTP) with a QR link | `transfer` | implemented (UI + core); MCP tool pending |
| Quick Pack | `quick-pack` | Pack files/folders into a `.tar.gz` archive | `pack` | implemented (UI + core); MCP tool pending |
| Batch Unzip | `batch-unzip` | Unzip archives in batch using a regular passcode pattern, e.g. `XXX{num}` for `num` in `0..100` | `unzip` | implemented (UI + core); MCP tool pending |
| JSON / YAML Studio | `json-yaml` | View, edit, format and validate JSON and YAML in the GUI | `textconf` | implemented (UI + core); MCP tool pending |
| QR Code | `qrcode` | Generate QR codes from text or URLs | `qrcode` | implemented (UI + core); MCP tool pending |
| … | | more apps will be added to the matrix | | |

## Tile behaviour

- Tiles are uniform squares arranged in a responsive grid (reflows with window width).
- A tile shows an icon, the app name, and a one-line subtitle.
- New apps are added to the matrix catalog (`src/apps/catalog.ts`); the matrix renders
  whatever is in the catalog.
- Apps that need no full-screen workspace (e.g. QR Code) can open a panel/drawer instead of
  a new view.

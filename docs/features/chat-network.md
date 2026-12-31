# Omini Chat Net (聊天网络)

Status: **implemented (2026-12-31)** — Omini Chat Net ships with the React workspace UI
(`src/apps/chat-network/`), the SQLCipher-encrypted `chatnet` core module
(`crates/orion-core/src/chatnet.rs`), the built-in Fluent 2 desktop **web console** on
`127.0.0.1:19420`, a **dedicated diff child window** for conflict resolution, the global
danger-highlighted **`DeleteAuthBanner`**, and **5 MCP tools** (`chatnet_status`,
`chatnet_list_agents`, `chatnet_list_versions`, `chatnet_resolve_conflict`,
`chatnet_request_delete`). The app is fully implemented in the
[App Matrix catalog](app-matrix.md). See [../mvp.md](../mvp.md).

## Role

**Omini Chat Net** is the centralized structured storage & sync hub for **Omini Chat**
clients. It is not a chat UI itself — it stores, versions, and synchronizes chat
data that Omini Chat clients render. The hub can be toggled on/off; while running it
advertises the name **`Omini Chat Net`** on the LAN so clients can discover it.

## Storage layout

All hub data lives in the OS Documents folder:

| Platform | Path |
| --- | --- |
| macOS / Linux | `~/Documents/Omini Chat/` |
| Windows | `%USERPROFILE%\Documents\Omini Chat\` |

Inside that folder:

- a local **SQLite** database holding devices, agents, and the sync version history,
  encrypted at rest with **SQLCipher** (AES-256 page-level encryption). The database
  uses a shared workspace key, exchanged over the encrypted pairing channel, so
  authorized clients and secondary hubs can also decrypt and read it;
- media directories `File/Pictures/` and `File/Audio/` for attachments, optionally
  encrypted with **AES-256-GCM**.

## Pairing & encryption

Devices pair through a manual **Add Device** flow using an invite code or QR code.
Pairing establishes an encrypted channel; after the handshake the client stores its
`device_id` plus the shared key so it can reconnect without re-pairing.

## Workspace views

The hub UI has four workspace views:

### Devices (`设备`)

The paired-device list, one row per client: `device_id`, IP, MAC address, device
name, a device-type icon, and the live lock status (whether the client currently
holds a per-agent write lock).

### Agents (`智能体`)

The agents stored on this hub, each rendered with a circular avatar, its name, and a
centrally minted unique **UUID** (minted by the hub, never by a client). Data is
strictly isolated per agent — one agent's records are never mixed with another's.

### Data (`数据`)

An append-only **sync version history**. Every mutation appends a new version row
carrying a distinct operation marker:

| Marker | Meaning |
| --- | --- |
| `create` | first version of a record |
| `modify` | subsequent user/AI edit, appended as a new version |
| `ai-revision` | an AI-authored revision |
| `delete-authorized` | deletion explicitly authorized by the user |

Concurrent edits are detected as **conflicts**; clicking a conflict opens a
dedicated diff child window for side-by-side comparison and resolution.

### Setup & onboarding (`Setup.tsx`)

First-run setup creates or unlocks the SQLCipher database and walks through hub naming
and pairing. The panel header shows live hub status (port, console URL, paired-device
and agent counts) with buttons to open the web console and copy its URL.

### Multi-Hub (`多中心`)

LAN discovery and hub-to-hub replication across multiple Omini ORION instances. One
instance is designated the **Primary Hub** and serves as the sole **Trusted Source**
for Omini Chat clients; secondary hubs replicate from it. Hub-to-hub connections also
require explicit pairing (invite code / QR code exchange) before any data is
replicated.

## Concurrency (Per-Agent TCP Mutex)

Clients acquire a **per-agent write lock over TCP** before mutating an agent, so two
concurrent clients can never mutate the same agent simultaneously. The lock is a
lease with a **heartbeat / TTL**: if a client disconnects unexpectedly, the lease
expires and the lock is released, preventing deadlocks from crashed clients.

## MCP & AI governance

AI clients reach the hub through MCP:

- **read/resolve:** AI tools can inspect the version history and resolve conflicts;
- **write:** AI writes are strictly **append-only** new versions carrying a distinct
  `modify` marker — historical rows are never mutated in place;
- **delete:** destructive deletes require explicit user authorization and are
  recorded as `delete-authorized`. Destructive delete badges and confirmation buttons
  use the Fluent 2 danger semantic highlight (`colorStatusDangerBackground3`).

## Surfaces

### Built-in web console

The hub serves an offline **Fluent 2 desktop web console** (Simplified Chinese) at
`http://127.0.0.1:19420/` from `crates/orion-core/src/chatnet.rs` (`console_html()`),
branded from `brand.json`. It exposes the REST surface `/api/chatnet/v1/*` (status,
agents, devices, versions, hubs, invites, pair, lock/unlock, pending deletes) used by
the desktop UI and by Omini Chat clients. The panel's **打开网页控制台** button opens it
in the default browser.

### Diff child window

Clicking a conflict opens a **dedicated child window**
(`chatnet_open_diff_window` → `index.html?window=chatnet-diff&versionId=…`, rendered by
`src/apps/chat-network/DiffWindowView.tsx`) showing a side-by-side local/remote diff
with three resolution strategies: keep local, keep remote, or hand the merge to AI
(MCP).

### Delete authorization banner

Destructive deletes requested through MCP (`chatnet_request_delete`) park a
`PendingDeleteAuth` on the hub and emit `chatnet-delete-request`. The global
`src/components/DeleteAuthBanner.tsx` (mounted once in `src/App.tsx`) shows a
danger-highlighted alert with 拒绝 / 批准 controls; approval goes through
`chatnet_respond_delete` and the delete is recorded as `delete-authorized`.

## Omini Chat Client Interoperability Contract

The exact cross-language guarantees a future **Omini Chat** client (Flutter, Swift,
Kotlin, Electron, Rust) must honor to connect to this hub seamlessly. The reference
implementation is `crates/orion-core/src/chatnet.rs`.

### SQLCipher v4 parameters

The database at `<storage>/chatnet.db` is opened with these pragmas, in this order,
before any query:

```sql
PRAGMA key = "x'<64-char-hex-workspace-key>'";   -- 32-byte key, lowercase hex
PRAGMA cipher_compatibility = 4;                 -- SQLCipher v4 format
PRAGMA journal_mode = WAL;
```

The workspace key lives in `.workspace.key` (Unix mode `0600`) next to the database,
is exchanged over the encrypted pairing channel, and is returned by the pairing
response as `workspaceKey` / `dbKey`. Clients must use SQLCipher v4 (or a build
pinned to `cipher_compatibility = 4`); page size and KDF defaults follow the v4
profile.

### Core tables vs client-owned extension space

The hub owns these core tables; clients must never mutate their schema:

| Table | Owner | Contents |
| --- | --- | --- |
| `meta` | hub | schema/key-value metadata |
| `devices` | hub | paired device records (`device_id`, name, IP, MAC, …) |
| `agents` | hub | agent registry; UUIDs are minted by the hub only |
| `versions` | hub | append-only sync version history with operation markers |
| `hubs` | hub | multi-hub replication registry |

Client-owned data goes into **versioned JSON payloads carried by `versions` rows**
(append-only, one row per mutation) or into **client extension tables prefixed
`chat_*`** that the client creates itself. Clients must not alter the five core
tables, mutate historical `versions` rows in place, or mint agent UUIDs.

### Versioned REST/TCP endpoints

All HTTP endpoints are versioned under `/api/chatnet/v1/` on the hub console port
(`127.0.0.1:19420`):

- **Read:** `GET` `status`, `agents`, `devices`, `versions`, `hubs`,
  `pending-deletes`.
- **Write:** `POST`/`PUT` `agents`, `POST` `versions` (append a new version),
  `POST` `versions/resolve`, `DELETE` `devices/{device_id}`,
  `POST` `invites` / `pair`, `POST` `lock` / `unlock`, `POST` `hubs/*`,
  `POST` `pending-deletes/respond`.
- **Concurrency:** clients acquire a per-agent write lock over **TCP** (`lock` /
  `unlock`, lease with heartbeat TTL) before mutating an agent.
- New breaking changes bump the path segment (`/api/chatnet/v2/...`); additive
  response fields are non-breaking and clients must ignore unknown fields.

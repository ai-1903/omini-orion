# Omini Chat Net (聊天网络)

Status: **implemented (2026-12-31)** — Omini Chat Net ships with the React workspace UI
(`src/apps/chat-network/`), the SQLCipher-encrypted `chatnet` core module
(`crates/orion-core/src/chatnet.rs`), **dual local HTTP servers** — the Fluent 2 desktop
**web console + REST API** on `127.0.0.1:9501` and the **integrated Omini Chat** web
client on `127.0.0.1:9500` — unified real Fluent 2 React views (`?window=omini-chat`,
`?window=chatnet-console`) sharing the Microsoft Blue top bar and `AgentStudioView`, a
**7-section Agent Studio**, multi-provider / multi-model configuration, the full Omini
Chat conversation feature set (multimodal attachments, Markdown, message variants,
history management), a **dedicated diff child window** for conflict resolution, the
global danger-highlighted **`DeleteAuthBanner`**, and **5 MCP tools**
(`chatnet_status`, `chatnet_list_agents`, `chatnet_list_versions`,
`chatnet_resolve_conflict`, `chatnet_request_delete`). The app is fully implemented in
the [App Matrix catalog](app-matrix.md). See [../mvp.md](../mvp.md).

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

### Dual-port local HTTP servers

`chatnet::start()` binds two loopback HTTP servers side by side:

| Port | Served by | What it hosts |
| --- | --- | --- |
| `127.0.0.1:9501` | `build_router` (`chatnet.rs`) | The **web console** (`chatnet_console::console_html()`) plus the shared REST API `/api/chatnet/v1/*` |
| `127.0.0.1:9500` | `build_chat_router` (`chatnet.rs`) | The **integrated Omini Chat** web client (`chat_web::chat_web_html()`) plus the same REST API, also aliased under `/api/chat/...` |

Both ports fall back to an OS-assigned port when the default is already occupied, and
both serve permissive **localhost CORS** headers (an `OPTIONS` preflight answers
`204`) so the desktop UI and either page can call the REST API from any local origin.
The console and chat pages cross-link each other (打开 AI 聊天 `(:9500)` / 管理控制台
`(:9501)`), and `ChatNetStatus` reports both `consoleUrl` and `chatUrl`.

### Built-in web console

The hub serves an offline **Fluent 2 desktop web console** (Simplified Chinese) at
`http://127.0.0.1:9501/`, rendered by `crates/orion-core/src/chatnet_console.rs`
(`console_html()`), branded from `brand.json` with the Microsoft Blue (`#0F6CBD`) app
bar. It exposes the REST surface `/api/chatnet/v1/*` (status, agents, devices,
versions, hubs, invites, pair, lock/unlock, pending deletes, conversations, providers,
models, messages, attachments, assets, memories) used by the desktop UI and by Omini
Chat clients. The panel's **打开网页控制台** button opens it in the default browser.

### Unified React views (`?window=…`)

The real React workspace also renders outside the App Matrix shell through query-param
routers in `src/main.tsx`:

- `?window=omini-chat` — `OminiChatApp` opening on the 对话 (chat) tab;
- `?window=chatnet-console` — the same `OminiChatApp` opening on the 控制台 (console)
  tab.

Both views are full Fluent 2 (v9) React screens sharing the **Microsoft Blue top bar**
(`.oc-bar`, `colorBrandBackground`) and the same `AgentStudioView`, `ChatWorkspace`,
and `ProvidersView` components used everywhere else. In dev (`pnpm tauri dev`) the
panel's **打开 AI 聊天** / **打开网页控制台** buttons point at these routes; in a
packaged build they open the `:9500` / `:9501` URLs instead.

### Multi-provider & multi-model configuration

The 模型供应商 view (`src/apps/chat-network/ProvidersView.tsx`) manages LLM providers
and their models through two separate drawers:

- **Provider drawer** — name, protocol (`OpenAI 兼容` / `Anthropic` / `Gemini`; the
  core also accepts `ollama`), base URL, API key (masked preview, blank = keep), and a
  **同步至其他设备** toggle: providers flagged for sync are exported with their raw
  keys through `GET /providers/export-sync` for portable device/hub sync, with an
  explicit warning to only pair trusted devices.
- **Model drawer** — **自动扫描模型** (`POST /providers/{id}/scan-models`, which
  probes the provider's model-list endpoint), manual model-id entry, a per-model
  **enable toggle**, **测试连通性** (`POST /providers/{id}/test-model`, a minimal
  `max_tokens: 8` probe that reports `连通 · <latency>ms` or a failure), and delete.

Cards on the main list summarize protocol, enabled-model counts, and whether the
provider is device-synced or local-only; deleting a provider asks for confirmation in
a secondary dialog.

### Agent Studio (7 sections)

`src/apps/chat-network/AgentStudioView.tsx` edits the per-agent `AgentFullConfig`
(`/agents/{uuid}/config`) through a vertical `TabList` of seven sections:

| # | Section | Contents |
| --- | --- | --- |
| 0 | 基础设置 (Basic) | Sampling parameters (temperature, top-p, top-e, context count), thinking/reasoning effort, max tokens, streaming, chat model picker, landscape/portrait chat backgrounds |
| 1 | 角色设计 (Character Design) | Basic setting, appearance text + uploaded appearance images, personality, speech style, **visual example dialogue pairs** (user/assistant card list), **relationship cards** with an add/edit **drawer** (target, affix, description), and the **user profile** (称呼/性别/代词/职业/所在地) plus **custom prefix/value fields** |
| 2 | 提示词 (Prompts) | System prompt, **end-of-messages datetime injection** (`inject_datetime` appends `[当前时间: …]` to the last outgoing user message only, leaving the system prompt byte-stable for prefix caching), and a click-to-insert palette of **12 template variables** (`cur_date`, `cur_time`, `cur_datetime`, `model_id`, `model_name`, `locale`, `timezone`, `system_version`, `device_info`, `battery_level`, `nickname`, `assistant_name`) |
| 3 | 记忆 (Memory) | Enable + **auto-extract** toggles, extract model, max-memory count, minimum importance (1–5), extract prompt, and the memory list with **roleplay-oriented categories** (人物与关系, 重要剧情与事件, 世界观与设定, 用户偏好与习惯, 角色状态与秘密, 其他记忆), per-memory **importance**, **pinning**, and injection mode (`system` / `user_message` / `off`) |
| 4 | 本地工具 (Local Tools) | Toggles for the built-in tools: 计算器, 询问用户, 查询位置, 查询时间, 查询剪贴板 |
| 5 | 自定义请求 (Custom Request) | Extra request-body JSON and extra request-header JSON, validated live as JSON objects |
| 6 | 正则替换 (Regex Replacement) | Enable toggle plus rules (pattern, replacement, scope 用户/角色/双方, mode 仅显示/仅替换/全部) edited in a drawer with live regex validation |

### Omini Chat conversation features

`ChatWorkspace.tsx` + `OminiChatApp.tsx` implement the chat client itself:

- **Multimodal attachments** — image & file uploads (OpenAI/Ollama `image_url` data
  URIs, Anthropic base64 image blocks, Gemini `inline_data`; text attachments folded
  into the message text) with **inline thumbnail preview** and a **lightbox** dialog
  (8 MB per-image cap enforced in the core).
- **Markdown rendering** — `MarkdownContent.tsx` emits only known React elements
  (never raw HTML): inline code, bold/italic/strike, links, and fenced code blocks with
  a language badge and a **copy button**.
- **Message variants** — every user/AI message keeps a `variants` array with a
  persisted `activeIndex`; the row shows `n / m` with prev/next steppers. **编辑**
  saves a new variant, **重新发送** (`edit-resend`) on a user message resends without
  disturbing subsequent messages, and **重新回复** (`regenerate`) keeps the old reply
  as a history variant (`PUT/POST /messages/{id}/select|edit|edit-resend|regenerate`).
- **Secondary confirmation dialogs** — edit / resend / regenerate, conversation
  delete, provider delete, and the destructive-delete banner all confirm in a Fluent 2
  `Dialog` before the request is sent.
- **Conversation history management** — the sidebar menu offers 重命名, 置顶/取消置顶,
  重新生成标题, 复制 (`duplicate`), 移动到… (another agent), and 删除, each with its own
  confirm dialog where destructive (`PUT /conversations/{id}`, `/duplicate`,
  `/move`, `/regenerate-title`, `DELETE /conversations/{id}`).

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

All HTTP endpoints are versioned under `/api/chatnet/v1/` and served on **both** hub
ports (`127.0.0.1:9501` console and `127.0.0.1:9500` chat; the chat port additionally
aliases every route under `/api/chat/...`). Responses carry localhost CORS headers:

- **Read:** `GET` `status`, `agents`, `devices`, `versions`, `hubs`,
  `pending-deletes`, `conversations`, `providers`, `providers/export-sync`,
  `providers/{id}/…`, `agents/{uuid}/config`, `agents/{uuid}/memories`.
- **Write:** `POST`/`PUT` `agents`, `POST` `versions` (append a new version),
  `POST` `versions/resolve`, `DELETE` `devices/{device_id}`,
  `POST` `invites` / `pair`, `POST` `lock` / `unlock`, `POST` `hubs/*`,
  `POST` `pending-deletes/respond`, plus the chat surface — `conversations`
  (create/`PUT` rename-pin/`DELETE`), `POST` `conversations/{id}/regenerate-title` /
  `duplicate` / `move`, `GET`/`POST` `conversations/{id}/messages`,
  `PUT`/`POST` `messages/{id}/select` / `edit` / `edit-resend` / `regenerate`,
  `providers` CRUD + `scan-models` / `test-model`, `models/{id}` `PUT`/`DELETE`,
  `memories/{id}` `PUT`/`DELETE`, and `POST` `avatars` / `attachments` / `assets/{kind}`
  uploads with `GET` download routes.
- **Concurrency:** clients acquire a per-agent write lock over **TCP** (`lock` /
  `unlock`, lease with heartbeat TTL) before mutating an agent.
- New breaking changes bump the path segment (`/api/chatnet/v2/...`); additive
  response fields are non-breaking and clients must ignore unknown fields.

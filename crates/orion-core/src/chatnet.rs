//! Omini Chat Net: encrypted SQLCipher storage, LAN sync hub, pairing protocol,
//! per-agent write mutex, append-only version history, and the built-in desktop
//! web console.
//!
//! All hub data lives under the OS Documents folder (`Omini Chat/`):
//!
//! - `.workspace.key` — 32-byte workspace key (64 hex chars, Unix mode `0600`)
//! - `omini-chat.db` — SQLCipher (AES-256) SQLite database
//! - `File/Pictures/`, `File/Audio/` — attachment directories
//!
//! The module is UI-agnostic: it knows nothing about Tauri, so tests can drive the
//! store and HTTP router directly against a temporary directory.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::{ConnectInfo, Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::{OrionError, Result, brand, qrcode};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Default HTTP port of the Omini Chat Net hub and web console.
pub const DEFAULT_PORT: u16 = 19420;

/// Default per-agent write-lock lease duration (heartbeat TTL).
pub const DEFAULT_LOCK_TTL_MS: u64 = 30_000;

/// Lifetime of a pairing invite code.
pub const INVITE_TTL_MS: u64 = 5 * 60 * 1000;

/// Maximum time an AI-initiated delete request waits for user authorization.
pub const DELETE_AUTH_TIMEOUT: Duration = Duration::from_secs(120);

const BEACON_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 167);
const BEACON_PORT: u16 = 53319;
const BEACON_KIND: &str = "omini-chatnet";
const BEACON_INTERVAL: Duration = Duration::from_secs(2);
const DB_FILE_NAME: &str = "omini-chat.db";
const KEY_FILE_NAME: &str = ".workspace.key";
const DEFAULT_AVATAR_COLOR: &str = "#0F6CBD";

const DEVICE_COLUMNS: &str =
    "device_id, name, device_type, ip, mac, online, NULL, paired_at_ms";
const AGENT_COLUMNS: &str = "uuid, name, avatar_text, avatar_color, system_prompt, model_name, \
     locked_by_device_id, locked_by_device_name, lock_expires_at_ms, created_at_ms";
const VERSION_COLUMNS: &str = "version_id, parent_id, agent_uuid, agent_name, op_type, actor, \
     summary, local_content, remote_content, resolved, created_at_ms";
const HUB_COLUMNS: &str =
    "hub_id, name, ip, port, is_self, is_primary, connected, sync_status, latency_ms";

// ---------------------------------------------------------------------------
// Shared data types (IPC contract)
// ---------------------------------------------------------------------------

/// A device paired with the hub.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatDevice {
    pub device_id: String,
    pub name: String,
    pub device_type: String, // "phone" | "tablet" | "laptop" | "desktop"
    pub ip: String,
    pub mac: String,
    pub online: bool,
    pub locked_agent_name: Option<String>,
    pub paired_at_ms: u64,
}

/// A chat agent stored on the hub. Its UUID is minted centrally by the hub.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAgent {
    pub uuid: String,
    pub name: String,
    pub avatar_text: String,
    pub avatar_color: String,
    pub system_prompt: String,
    pub model_name: String,
    pub locked_by_device_id: Option<String>,
    pub locked_by_device_name: Option<String>,
    pub lock_expires_at_ms: Option<u64>,
    pub created_at_ms: u64,
}

/// One append-only row of the sync version history.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatVersion {
    pub version_id: String,
    pub parent_id: Option<String>,
    pub agent_uuid: String,
    pub agent_name: String,
    pub op_type: String, // "create" | "modify" | "ai_revision" | "delete_authorized" | "conflict"
    pub actor: String,   // e.g. "client:iPhone 16 Pro" | "ai:mcp" | "hub:local"
    pub summary: String,
    pub local_content: Option<String>,
    pub remote_content: Option<String>,
    pub resolved: bool,
    pub created_at_ms: u64,
}

/// A hub known to this instance (the local hub itself or a LAN peer).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatHubPeer {
    pub hub_id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub is_self: bool,
    pub is_primary: bool,
    pub connected: bool,
    pub sync_status: String, // "synced" | "syncing" | "offline"
    pub latency_ms: u32,
}

/// A one-time pairing invite (6-digit code plus QR code).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatInvite {
    pub code: String,   // 6 digits formatted "XXX-XXX"
    pub qr_svg: String, // generated via crate::qrcode::generate_svg
    pub expires_at_ms: u64,
    pub kind: String, // "device" | "hub"
}

/// A destructive delete awaiting explicit user authorization.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingDeleteAuth {
    pub request_id: String,
    pub agent_uuid: String,
    pub agent_name: String,
    pub target_summary: String,
    pub requested_by: String, // e.g. "ai:mcp"
    pub created_at_ms: u64,
}

/// Complete snapshot of the hub state (IPC contract for `chatnet_status`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatNetStatus {
    pub running: bool,
    pub broadcast_name: String, // "Omini Chat Net"
    pub storage_dir: String,    // e.g. "~/Documents/Omini Chat"
    pub db_encrypted: bool,     // true (SQLCipher AES-256)
    pub console_url: Option<String>, // e.g. "http://127.0.0.1:19420/" when running
    pub port: u16,
    pub primary_hub_name: String,
    pub devices: Vec<ChatDevice>,
    pub agents: Vec<ChatAgent>,
    pub versions: Vec<ChatVersion>,
    pub hubs: Vec<ChatHubPeer>,
    pub pending_deletes: Vec<PendingDeleteAuth>,
}

/// Request body for appending a version to the sync history.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionCommit {
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub agent_uuid: String,
    #[serde(default)]
    pub agent_name: Option<String>,
    pub op_type: String,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub local_content: Option<String>,
    #[serde(default)]
    pub remote_content: Option<String>,
}

/// Result of an acquire-lock request.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentLock {
    pub agent_uuid: String,
    pub device_id: String,
    pub device_name: String,
    pub expires_at_ms: u64,
}

/// Outcome of acquiring the per-agent write mutex.
#[derive(Debug, Clone)]
pub enum LockOutcome {
    Granted(AgentLock),
    Busy(AgentLock),
}

/// Result of an AI-initiated delete request that waited for user authorization.
#[derive(Debug, Clone)]
pub struct DeleteDecision {
    pub request: PendingDeleteAuth,
    /// `Some(true)` approved, `Some(false)` declined, `None` timed out.
    pub approved: Option<bool>,
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn db_err(err: rusqlite::Error) -> OrionError {
    OrionError::Other(format!("database error: {err}"))
}

/// 64 lowercase hex chars = 32 random bytes.
fn random_key_hex() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Six random decimal digits formatted as `XXX-XXX`.
fn random_invite_code() -> String {
    let uuid = Uuid::new_v4();
    let bytes = uuid.as_bytes();
    let mixed = ((bytes[0] as u32) << 24)
        ^ ((bytes[1] as u32) << 16)
        ^ ((bytes[2] as u32) << 8)
        ^ (bytes[3] as u32)
        ^ ((bytes[4] as u32) << 4);
    let value = mixed % 1_000_000;
    let text = format!("{value:06}");
    format!("{}-{}", &text[..3], &text[3..])
}

/// Normalizes user-typed invite codes: strips spaces/dashes, uppercases, and
/// re-inserts the canonical `XXX-XXX` dash.
fn normalize_invite_code(raw: &str) -> String {
    let digits: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_digit())
        .take(6)
        .collect();
    if digits.len() == 6 {
        format!("{}-{}", &digits[..3], &digits[3..])
    } else {
        raw.trim().to_ascii_uppercase()
    }
}

fn normalize_device_type(raw: Option<&str>) -> String {
    match raw.map(|value| value.trim().to_ascii_lowercase()).as_deref() {
        Some("phone") => "phone",
        Some("tablet") => "tablet",
        Some("desktop") => "desktop",
        _ => "laptop",
    }
    .to_string()
}

/// Canonicalizes operation markers; accepts both `ai_revision` and `ai-revision`.
fn normalize_op_type(raw: &str) -> Result<String> {
    let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
    match normalized.as_str() {
        "create" | "modify" | "ai_revision" | "delete_authorized" => Ok(normalized),
        other => Err(OrionError::InvalidInput(format!(
            "unknown version operation type: {other}"
        ))),
    }
}

fn host_label() -> Option<String> {
    for var in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(value) = std::env::var(var) {
            let trimmed = value.trim().trim_end_matches(".local");
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn display_dir(path: &Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rest) = path.strip_prefix(&home) {
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

fn status_for_error(err: &OrionError) -> StatusCode {
    match err {
        OrionError::NotFound(_) => StatusCode::NOT_FOUND,
        OrionError::InvalidInput(_) | OrionError::Parse(_) => StatusCode::BAD_REQUEST,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// Default storage directory: `<Documents>/Omini Chat`.
pub fn default_base_dir() -> PathBuf {
    dirs::document_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(&brand::get().omini_chat_net.chat_product_name)
}

// ---------------------------------------------------------------------------
// Encrypted store (SQLCipher + SQLite)
// ---------------------------------------------------------------------------

struct LockRecord {
    device_id: String,
    device_name: String,
    expires_at_ms: u64,
}

struct StoreInner {
    conn: Connection,
    locks: HashMap<String, LockRecord>,
}

/// SQLCipher-encrypted store for devices, agents, versions, hubs, and runtime locks.
pub struct ChatStore {
    base_dir: PathBuf,
    key_hex: String,
    hub_id: String,
    hub_name: String,
    inner: Mutex<StoreInner>,
}

fn meta_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM meta WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(db_err)?;
    Ok(())
}

fn load_or_create_workspace_key(path: &Path) -> Result<String> {
    if let Ok(existing) = std::fs::read_to_string(path) {
        let trimmed = existing.trim();
        if trimmed.len() == 64 && trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Ok(trimmed.to_ascii_lowercase());
        }
    }
    let key = random_key_hex();
    std::fs::write(path, &key)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(key)
}

fn open_encrypted(path: &Path, key_hex: &str) -> Result<Connection> {
    let conn = Connection::open(path).map_err(db_err)?;
    // `key_hex` is always 64 hex characters generated by `random_key_hex`, so it is
    // safe to inline into the PRAGMA statement.
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{key_hex}'\";\nPRAGMA cipher_compatibility = 4;"
    ))
    .map_err(db_err)?;
    // `PRAGMA journal_mode` returns a row, so run it through `query_row`.
    conn.query_row("PRAGMA journal_mode = WAL;", [], |row| {
        row.get::<_, String>(0)
    })
    .map_err(db_err)?;
    // Touch the schema to force key validation on a fresh connection.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(|err| {
        OrionError::Other(format!(
            "cannot open encrypted Omini Chat database (wrong key or corrupt file): {err}"
        ))
    })?;
    Ok(conn)
}

fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS devices (
            device_id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            device_type TEXT NOT NULL,
            ip TEXT NOT NULL,
            mac TEXT NOT NULL,
            online INTEGER NOT NULL DEFAULT 1,
            locked_agent_name TEXT,
            paired_at_ms INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS agents (
            uuid TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            avatar_text TEXT NOT NULL,
            avatar_color TEXT NOT NULL,
            system_prompt TEXT NOT NULL,
            model_name TEXT NOT NULL,
            locked_by_device_id TEXT,
            locked_by_device_name TEXT,
            lock_expires_at_ms INTEGER,
            created_at_ms INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS versions (
            version_id TEXT PRIMARY KEY,
            parent_id TEXT,
            agent_uuid TEXT NOT NULL,
            agent_name TEXT NOT NULL,
            op_type TEXT NOT NULL,
            actor TEXT NOT NULL,
            summary TEXT NOT NULL,
            local_content TEXT,
            remote_content TEXT,
            resolved INTEGER NOT NULL DEFAULT 0,
            created_at_ms INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_versions_agent ON versions (agent_uuid, created_at_ms);
        CREATE TABLE IF NOT EXISTS hubs (
            hub_id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            ip TEXT NOT NULL,
            port INTEGER NOT NULL,
            is_self INTEGER NOT NULL DEFAULT 0,
            is_primary INTEGER NOT NULL DEFAULT 0,
            connected INTEGER NOT NULL DEFAULT 0,
            sync_status TEXT NOT NULL DEFAULT 'offline',
            latency_ms INTEGER NOT NULL DEFAULT 0
        );",
    )
    .map_err(db_err)?;
    Ok(())
}

fn device_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatDevice> {
    Ok(ChatDevice {
        device_id: row.get(0)?,
        name: row.get(1)?,
        device_type: row.get(2)?,
        ip: row.get(3)?,
        mac: row.get(4)?,
        online: row.get::<_, i64>(5)? != 0,
        locked_agent_name: row.get(6)?,
        paired_at_ms: row.get::<_, i64>(7)? as u64,
    })
}

fn agent_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatAgent> {
    Ok(ChatAgent {
        uuid: row.get(0)?,
        name: row.get(1)?,
        avatar_text: row.get(2)?,
        avatar_color: row.get(3)?,
        system_prompt: row.get(4)?,
        model_name: row.get(5)?,
        locked_by_device_id: row.get(6)?,
        locked_by_device_name: row.get(7)?,
        lock_expires_at_ms: row.get::<_, Option<i64>>(8)?.map(|value| value as u64),
        created_at_ms: row.get::<_, i64>(9)? as u64,
    })
}

fn version_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatVersion> {
    Ok(ChatVersion {
        version_id: row.get(0)?,
        parent_id: row.get(1)?,
        agent_uuid: row.get(2)?,
        agent_name: row.get(3)?,
        op_type: row.get(4)?,
        actor: row.get(5)?,
        summary: row.get(6)?,
        local_content: row.get(7)?,
        remote_content: row.get(8)?,
        resolved: row.get::<_, i64>(9)? != 0,
        created_at_ms: row.get::<_, i64>(10)? as u64,
    })
}

fn hub_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatHubPeer> {
    Ok(ChatHubPeer {
        hub_id: row.get(0)?,
        name: row.get(1)?,
        ip: row.get(2)?,
        port: row.get::<_, i64>(3)? as u16,
        is_self: row.get::<_, i64>(4)? != 0,
        is_primary: row.get::<_, i64>(5)? != 0,
        connected: row.get::<_, i64>(6)? != 0,
        sync_status: row.get(7)?,
        latency_ms: row.get::<_, i64>(8)? as u32,
    })
}

fn insert_version_locked(conn: &Connection, version: &ChatVersion) -> Result<()> {
    conn.execute(
        "INSERT INTO versions (version_id, parent_id, agent_uuid, agent_name, op_type, actor, \
         summary, local_content, remote_content, resolved, created_at_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            version.version_id,
            version.parent_id,
            version.agent_uuid,
            version.agent_name,
            version.op_type,
            version.actor,
            version.summary,
            version.local_content,
            version.remote_content,
            version.resolved as i64,
            version.created_at_ms as i64,
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

fn latest_version_locked(conn: &Connection, agent_uuid: &str) -> Result<Option<ChatVersion>> {
    conn.query_row(
        &format!(
            "SELECT {VERSION_COLUMNS} FROM versions WHERE agent_uuid = ?1 \
             ORDER BY created_at_ms DESC, rowid DESC LIMIT 1"
        ),
        params![agent_uuid],
        version_from_row,
    )
    .optional()
    .map_err(db_err)
}

fn get_version_locked(conn: &Connection, version_id: &str) -> Result<Option<ChatVersion>> {
    conn.query_row(
        &format!("SELECT {VERSION_COLUMNS} FROM versions WHERE version_id = ?1"),
        params![version_id],
        version_from_row,
    )
    .optional()
    .map_err(db_err)
}

impl ChatStore {
    /// Opens (or creates) the encrypted store rooted at `base_dir`.
    pub fn open(base_dir: &Path) -> Result<ChatStore> {
        std::fs::create_dir_all(base_dir)?;
        std::fs::create_dir_all(base_dir.join("File").join("Pictures"))?;
        std::fs::create_dir_all(base_dir.join("File").join("Audio"))?;

        let key_hex = load_or_create_workspace_key(&base_dir.join(KEY_FILE_NAME))?;
        let conn = open_encrypted(&base_dir.join(DB_FILE_NAME), &key_hex)?;
        init_schema(&conn)?;

        let hub_id = match meta_get(&conn, "hub_id") {
            Some(id) if !id.is_empty() => id,
            _ => {
                let id = Uuid::new_v4().to_string();
                meta_set(&conn, "hub_id", &id)?;
                id
            }
        };
        let hub_name = match meta_get(&conn, "hub_name") {
            Some(name) if !name.trim().is_empty() => name,
            _ => {
                let brand_name = brand::get().omini_chat_net.name.clone();
                let name = match host_label() {
                    Some(host) => format!("{brand_name} @ {host}"),
                    None => brand_name,
                };
                meta_set(&conn, "hub_name", &name)?;
                name
            }
        };

        Ok(ChatStore {
            base_dir: base_dir.to_path_buf(),
            key_hex,
            hub_id,
            hub_name,
            inner: Mutex::new(StoreInner {
                conn,
                locks: HashMap::new(),
            }),
        })
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, StoreInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Storage directory on disk.
    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    /// Shared workspace key (64 hex chars) used to decrypt the SQLCipher database.
    pub fn workspace_key(&self) -> &str {
        &self.key_hex
    }

    /// Stable identifier of this hub.
    pub fn hub_id(&self) -> &str {
        &self.hub_id
    }

    /// Display name of this hub.
    pub fn hub_name(&self) -> &str {
        &self.hub_name
    }

    // -- devices -----------------------------------------------------------

    pub fn upsert_device(&self, device: &ChatDevice) -> Result<()> {
        let inner = self.lock_inner();
        inner
            .conn
            .execute(
                "INSERT INTO devices (device_id, name, device_type, ip, mac, online, locked_agent_name, paired_at_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7) \
                 ON CONFLICT(device_id) DO UPDATE SET name = excluded.name, \
                 device_type = excluded.device_type, ip = excluded.ip, mac = excluded.mac, \
                 online = excluded.online",
                params![
                    device.device_id,
                    device.name,
                    device.device_type,
                    device.ip,
                    device.mac,
                    device.online as i64,
                    device.paired_at_ms as i64,
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn device_name(&self, device_id: &str) -> Result<Option<String>> {
        let inner = self.lock_inner();
        inner
            .conn
            .query_row(
                "SELECT name FROM devices WHERE device_id = ?1",
                params![device_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_err)
    }

    pub fn list_devices(&self) -> Result<Vec<ChatDevice>> {
        let mut inner = self.lock_inner();
        Self::prune_locked(&mut inner);
        let mut devices = {
            let mut stmt = inner
                .conn
                .prepare(&format!(
                    "SELECT {DEVICE_COLUMNS} FROM devices ORDER BY paired_at_ms ASC, device_id ASC"
                ))
                .map_err(db_err)?;
            let rows = stmt.query_map([], device_from_row).map_err(db_err)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(db_err)?);
            }
            out
        };
        for device in &mut devices {
            device.locked_agent_name = inner
                .locks
                .iter()
                .find(|(_, lock)| lock.device_id == device.device_id)
                .and_then(|(agent_uuid, _)| {
                    inner
                        .conn
                        .query_row(
                            "SELECT name FROM agents WHERE uuid = ?1",
                            params![agent_uuid],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()
                        .ok()
                        .flatten()
                });
        }
        Ok(devices)
    }

    pub fn remove_device(&self, device_id: &str) -> Result<bool> {
        let mut inner = self.lock_inner();
        let changed = inner
            .conn
            .execute(
                "DELETE FROM devices WHERE device_id = ?1",
                params![device_id],
            )
            .map_err(db_err)?;
        if changed > 0 {
            Self::clear_locks_for_device_locked(&mut inner, device_id);
        }
        Ok(changed > 0)
    }

    // -- agents ------------------------------------------------------------

    pub fn get_agent(&self, uuid: &str) -> Result<Option<ChatAgent>> {
        let inner = self.lock_inner();
        inner
            .conn
            .query_row(
                &format!("SELECT {AGENT_COLUMNS} FROM agents WHERE uuid = ?1"),
                params![uuid],
                agent_from_row,
            )
            .optional()
            .map_err(db_err)
    }

    pub fn list_agents(&self) -> Result<Vec<ChatAgent>> {
        let inner = self.lock_inner();
        let mut stmt = inner
            .conn
            .prepare(&format!(
                "SELECT {AGENT_COLUMNS} FROM agents ORDER BY created_at_ms ASC, rowid ASC"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], agent_from_row).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Creates a new agent with a hub-minted UUID.
    pub fn insert_agent(
        &self,
        name: &str,
        avatar_text: &str,
        avatar_color: &str,
        system_prompt: Option<&str>,
        model_name: Option<&str>,
    ) -> Result<ChatAgent> {
        let name = name.trim();
        if name.is_empty() {
            return Err(OrionError::InvalidInput("agent name is empty".into()));
        }
        let avatar_text = avatar_text.trim();
        let avatar_text = if avatar_text.is_empty() {
            name.chars()
                .next()
                .map(|ch| ch.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".to_string())
        } else {
            avatar_text.chars().take(4).collect()
        };
        let avatar_color = avatar_color.trim();
        let avatar_color = if avatar_color.is_empty() {
            DEFAULT_AVATAR_COLOR.to_string()
        } else {
            avatar_color.to_string()
        };
        let model_name = model_name
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(brand::get().omini_chat_net.chat_product_name.as_str())
            .to_string();

        let agent = ChatAgent {
            uuid: Uuid::new_v4().to_string(),
            name: name.to_string(),
            avatar_text,
            avatar_color,
            system_prompt: system_prompt.unwrap_or_default().to_string(),
            model_name,
            locked_by_device_id: None,
            locked_by_device_name: None,
            lock_expires_at_ms: None,
            created_at_ms: now_ms(),
        };
        let inner = self.lock_inner();
        inner
            .conn
            .execute(
                "INSERT INTO agents (uuid, name, avatar_text, avatar_color, system_prompt, model_name, \
                 locked_by_device_id, locked_by_device_name, lock_expires_at_ms, created_at_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL, NULL, ?7)",
                params![
                    agent.uuid,
                    agent.name,
                    agent.avatar_text,
                    agent.avatar_color,
                    agent.system_prompt,
                    agent.model_name,
                    agent.created_at_ms as i64,
                ],
            )
            .map_err(db_err)?;
        Ok(agent)
    }

    /// Updates an agent's editable fields. Avatar fields are only overwritten when
    /// a non-empty value is supplied.
    pub fn update_agent(
        &self,
        uuid: &str,
        name: &str,
        avatar_text: Option<&str>,
        avatar_color: Option<&str>,
        system_prompt: &str,
        model_name: &str,
    ) -> Result<ChatAgent> {
        let name = name.trim();
        if name.is_empty() {
            return Err(OrionError::InvalidInput("agent name is empty".into()));
        }
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!("SELECT {AGENT_COLUMNS} FROM agents WHERE uuid = ?1"),
                params![uuid],
                agent_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("agent {uuid} not found")))?;
        let avatar_text = avatar_text
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.chars().take(4).collect::<String>())
            .unwrap_or_else(|| existing.avatar_text.clone());
        let avatar_color = avatar_color
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(existing.avatar_color.as_str())
            .to_string();
        inner
            .conn
            .execute(
                "UPDATE agents SET name = ?1, avatar_text = ?2, avatar_color = ?3, \
                 system_prompt = ?4, model_name = ?5 WHERE uuid = ?6",
                params![
                    name,
                    avatar_text,
                    avatar_color,
                    system_prompt,
                    model_name,
                    uuid
                ],
            )
            .map_err(db_err)?;
        Ok(ChatAgent {
            name: name.to_string(),
            avatar_text,
            avatar_color,
            system_prompt: system_prompt.to_string(),
            model_name: model_name.to_string(),
            ..existing
        })
    }

    pub fn delete_agent(&self, uuid: &str) -> Result<bool> {
        let mut inner = self.lock_inner();
        let changed = inner
            .conn
            .execute("DELETE FROM agents WHERE uuid = ?1", params![uuid])
            .map_err(db_err)?;
        inner.locks.remove(uuid);
        Ok(changed > 0)
    }

    // -- per-agent write mutex (lease with TTL) -----------------------------

    fn prune_locked(inner: &mut StoreInner) {
        let now = now_ms();
        let expired: Vec<String> = inner
            .locks
            .iter()
            .filter(|(_, lock)| lock.expires_at_ms <= now)
            .map(|(uuid, _)| uuid.clone())
            .collect();
        for uuid in expired {
            inner.locks.remove(&uuid);
            let _ = inner.conn.execute(
                "UPDATE agents SET locked_by_device_id = NULL, locked_by_device_name = NULL, \
                 lock_expires_at_ms = NULL WHERE uuid = ?1",
                params![uuid],
            );
        }
    }

    fn clear_locks_for_device_locked(inner: &mut StoreInner, device_id: &str) {
        let held: Vec<String> = inner
            .locks
            .iter()
            .filter(|(_, lock)| lock.device_id == device_id)
            .map(|(uuid, _)| uuid.clone())
            .collect();
        for uuid in held {
            inner.locks.remove(&uuid);
            let _ = inner.conn.execute(
                "UPDATE agents SET locked_by_device_id = NULL, locked_by_device_name = NULL, \
                 lock_expires_at_ms = NULL WHERE uuid = ?1",
                params![uuid],
            );
        }
    }

    /// Acquires (or renews) the write lock for `agent_uuid`. A lock held by another
    /// device rejects the request until the lease expires or is released.
    pub fn acquire_lock(
        &self,
        agent_uuid: &str,
        device_id: &str,
        device_name: &str,
        ttl_ms: Option<u64>,
    ) -> Result<LockOutcome> {
        let mut inner = self.lock_inner();
        Self::prune_locked(&mut inner);

        let exists = inner
            .conn
            .query_row(
                "SELECT 1 FROM agents WHERE uuid = ?1",
                params![agent_uuid],
                |_| Ok(()),
            )
            .optional()
            .map_err(db_err)?
            .is_some();
        if !exists {
            return Err(OrionError::NotFound(format!(
                "agent {agent_uuid} not found"
            )));
        }

        if let Some(lock) = inner.locks.get(agent_uuid) {
            if lock.device_id != device_id {
                return Ok(LockOutcome::Busy(AgentLock {
                    agent_uuid: agent_uuid.to_string(),
                    device_id: lock.device_id.clone(),
                    device_name: lock.device_name.clone(),
                    expires_at_ms: lock.expires_at_ms,
                }));
            }
        }

        let ttl = ttl_ms.unwrap_or(DEFAULT_LOCK_TTL_MS).clamp(1_000, 600_000);
        let expires_at_ms = now_ms() + ttl;
        inner
            .conn
            .execute(
                "UPDATE agents SET locked_by_device_id = ?1, locked_by_device_name = ?2, \
                 lock_expires_at_ms = ?3 WHERE uuid = ?4",
                params![device_id, device_name, expires_at_ms as i64, agent_uuid],
            )
            .map_err(db_err)?;
        inner.locks.insert(
            agent_uuid.to_string(),
            LockRecord {
                device_id: device_id.to_string(),
                device_name: device_name.to_string(),
                expires_at_ms,
            },
        );
        Ok(LockOutcome::Granted(AgentLock {
            agent_uuid: agent_uuid.to_string(),
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
            expires_at_ms,
        }))
    }

    /// Releases the write lock. When `device_id` is `Some`, the release only succeeds
    /// if that device holds the lock; `None` force-releases it.
    pub fn release_lock(&self, agent_uuid: &str, device_id: Option<&str>) -> Result<bool> {
        let mut inner = self.lock_inner();
        Self::prune_locked(&mut inner);
        let allowed = match inner.locks.get(agent_uuid) {
            None => return Ok(false),
            Some(lock) => device_id.is_none_or(|id| id == lock.device_id),
        };
        if !allowed {
            return Ok(false);
        }
        inner.locks.remove(agent_uuid);
        inner
            .conn
            .execute(
                "UPDATE agents SET locked_by_device_id = NULL, locked_by_device_name = NULL, \
                 lock_expires_at_ms = NULL WHERE uuid = ?1",
                params![agent_uuid],
            )
            .map_err(db_err)?;
        Ok(true)
    }

    /// Current (non-expired) lock on an agent, if any.
    pub fn current_lock(&self, agent_uuid: &str) -> Option<AgentLock> {
        let mut inner = self.lock_inner();
        Self::prune_locked(&mut inner);
        inner.locks.get(agent_uuid).map(|lock| AgentLock {
            agent_uuid: agent_uuid.to_string(),
            device_id: lock.device_id.clone(),
            device_name: lock.device_name.clone(),
            expires_at_ms: lock.expires_at_ms,
        })
    }

    // -- append-only versions ----------------------------------------------

    /// Appends a version row. If `parent_id` does not match the current head of the
    /// agent's history, a `conflict` row is recorded instead (history is never
    /// mutated in place).
    pub fn append_version(&self, commit: VersionCommit) -> Result<ChatVersion> {
        let op_type = normalize_op_type(&commit.op_type)?;
        let inner = self.lock_inner();
        let agent = inner
            .conn
            .query_row(
                &format!("SELECT {AGENT_COLUMNS} FROM agents WHERE uuid = ?1"),
                params![commit.agent_uuid],
                agent_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("agent {} not found", commit.agent_uuid)))?;

        let latest = latest_version_locked(&inner.conn, &commit.agent_uuid)?;
        let agent_name = commit
            .agent_name
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(agent.name);
        let actor = commit
            .actor
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "hub:local".to_string());
        let version_id = commit
            .version_id
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let now = now_ms();

        let is_conflict = match &latest {
            Some(head) => commit.parent_id.as_deref() != Some(head.version_id.as_str()),
            None => commit.parent_id.is_some(),
        };

        let version = if is_conflict {
            let head_content = latest.as_ref().and_then(|head| head.local_content.clone());
            ChatVersion {
                version_id,
                parent_id: latest.as_ref().map(|head| head.version_id.clone()),
                agent_uuid: commit.agent_uuid.clone(),
                agent_name,
                op_type: "conflict".to_string(),
                actor,
                summary: commit
                    .summary
                    .clone()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| "Concurrent edit conflict".to_string()),
                local_content: commit.local_content.clone(),
                remote_content: commit.remote_content.clone().or(head_content),
                resolved: false,
                created_at_ms: now,
            }
        } else {
            ChatVersion {
                version_id,
                parent_id: commit.parent_id.clone(),
                agent_uuid: commit.agent_uuid.clone(),
                agent_name,
                op_type,
                actor,
                summary: commit.summary.unwrap_or_default(),
                local_content: commit.local_content.clone(),
                remote_content: commit.remote_content.clone(),
                resolved: true,
                created_at_ms: now,
            }
        };
        insert_version_locked(&inner.conn, &version)?;
        Ok(version)
    }

    /// Lists versions in chronological order, optionally filtered by agent.
    pub fn list_versions(&self, agent_uuid: Option<&str>) -> Result<Vec<ChatVersion>> {
        let inner = self.lock_inner();
        let mut out = Vec::new();
        match agent_uuid {
            Some(uuid) => {
                let mut stmt = inner
                    .conn
                    .prepare(&format!(
                        "SELECT {VERSION_COLUMNS} FROM versions WHERE agent_uuid = ?1 \
                         ORDER BY created_at_ms ASC, rowid ASC"
                    ))
                    .map_err(db_err)?;
                let rows = stmt.query_map(params![uuid], version_from_row).map_err(db_err)?;
                for row in rows {
                    out.push(row.map_err(db_err)?);
                }
            }
            None => {
                let mut stmt = inner
                    .conn
                    .prepare(&format!(
                        "SELECT {VERSION_COLUMNS} FROM versions ORDER BY created_at_ms ASC, rowid ASC"
                    ))
                    .map_err(db_err)?;
                let rows = stmt.query_map([], version_from_row).map_err(db_err)?;
                for row in rows {
                    out.push(row.map_err(db_err)?);
                }
            }
        }
        Ok(out)
    }

    /// Resolves a `conflict` version by appending a new version (`modify` for
    /// `local`/`remote`, `ai_revision` for `ai`) and marking the conflict resolved.
    /// History rows are never mutated in place (only the conflict's `resolved` flag).
    pub fn resolve_conflict(
        &self,
        version_id: &str,
        strategy: &str,
        merged_content: Option<&str>,
        summary: Option<&str>,
    ) -> Result<ChatVersion> {
        let strategy = strategy.trim().to_ascii_lowercase();
        if !matches!(strategy.as_str(), "local" | "remote" | "ai") {
            return Err(OrionError::InvalidInput(format!(
                "unknown conflict resolution strategy: {strategy}"
            )));
        }
        let inner = self.lock_inner();
        let conflict = get_version_locked(&inner.conn, version_id)?
            .ok_or_else(|| OrionError::NotFound(format!("version {version_id} not found")))?;
        if conflict.op_type != "conflict" {
            return Err(OrionError::InvalidInput(format!(
                "version {version_id} is not a conflict"
            )));
        }
        if conflict.resolved {
            return Err(OrionError::InvalidInput(format!(
                "conflict {version_id} is already resolved"
            )));
        }

        let (op_type, content, default_summary) = match strategy.as_str() {
            "local" => (
                "modify",
                conflict.local_content.clone(),
                "Conflict resolved: kept local change",
            ),
            "remote" => (
                "modify",
                conflict.remote_content.clone(),
                "Conflict resolved: kept remote change",
            ),
            _ => (
                "ai_revision",
                merged_content
                    .map(str::to_string)
                    .or_else(|| conflict.local_content.clone())
                    .or_else(|| conflict.remote_content.clone()),
                "Conflict resolved: AI revision",
            ),
        };

        let head = latest_version_locked(&inner.conn, &conflict.agent_uuid)?;
        let parent_id = match head {
            Some(head) if head.version_id != conflict.version_id => Some(head.version_id),
            _ => Some(conflict.version_id.clone()),
        };
        let new_version = ChatVersion {
            version_id: Uuid::new_v4().to_string(),
            parent_id,
            agent_uuid: conflict.agent_uuid.clone(),
            agent_name: conflict.agent_name.clone(),
            op_type: op_type.to_string(),
            actor: if strategy == "ai" {
                "ai:mcp".to_string()
            } else {
                "hub:local".to_string()
            },
            summary: summary
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(default_summary)
                .to_string(),
            local_content: content,
            remote_content: None,
            resolved: true,
            created_at_ms: now_ms(),
        };
        insert_version_locked(&inner.conn, &new_version)?;
        inner
            .conn
            .execute(
                "UPDATE versions SET resolved = 1 WHERE version_id = ?1",
                params![version_id],
            )
            .map_err(db_err)?;
        Ok(new_version)
    }

    /// Appends a hub-generated version (e.g. an authorized delete) on top of the
    /// agent's current head.
    pub fn append_system_version(
        &self,
        agent_uuid: &str,
        op_type: &str,
        actor: &str,
        summary: &str,
    ) -> Result<ChatVersion> {
        let agent = self
            .get_agent(agent_uuid)?
            .ok_or_else(|| OrionError::NotFound(format!("agent {agent_uuid} not found")))?;
        let head = {
            let inner = self.lock_inner();
            latest_version_locked(&inner.conn, agent_uuid)?
        };
        self.append_version(VersionCommit {
            version_id: None,
            parent_id: head.map(|version| version.version_id),
            agent_uuid: agent_uuid.to_string(),
            agent_name: Some(agent.name),
            op_type: op_type.to_string(),
            actor: Some(actor.to_string()),
            summary: Some(summary.to_string()),
            local_content: None,
            remote_content: None,
        })
    }

    // -- hubs --------------------------------------------------------------

    /// Inserts or updates a hub peer row.
    pub fn upsert_hub(&self, peer: &ChatHubPeer) -> Result<()> {
        let inner = self.lock_inner();
        inner
            .conn
            .execute(
                "INSERT INTO hubs (hub_id, name, ip, port, is_self, is_primary, connected, sync_status, latency_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
                 ON CONFLICT(hub_id) DO UPDATE SET name = excluded.name, ip = excluded.ip, \
                 port = excluded.port, is_self = excluded.is_self, is_primary = excluded.is_primary, \
                 connected = excluded.connected, sync_status = excluded.sync_status, \
                 latency_ms = excluded.latency_ms",
                params![
                    peer.hub_id,
                    peer.name,
                    peer.ip,
                    peer.port as i64,
                    peer.is_self as i64,
                    peer.is_primary as i64,
                    peer.connected as i64,
                    peer.sync_status,
                    peer.latency_ms as i64,
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Registers a hub discovered through the UDP beacon (never overrides the self row).
    pub fn upsert_discovered_hub(
        &self,
        hub_id: &str,
        name: &str,
        ip: &str,
        port: u16,
    ) -> Result<()> {
        if hub_id == self.hub_id {
            return Ok(());
        }
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!("SELECT {HUB_COLUMNS} FROM hubs WHERE hub_id = ?1"),
                params![hub_id],
                hub_from_row,
            )
            .optional()
            .map_err(db_err)?;
        let peer = match existing {
            Some(mut peer) => {
                peer.name = name.to_string();
                peer.ip = ip.to_string();
                peer.port = port;
                peer.connected = true;
                if peer.sync_status == "offline" {
                    peer.sync_status = "syncing".to_string();
                }
                peer
            }
            None => ChatHubPeer {
                hub_id: hub_id.to_string(),
                name: name.to_string(),
                ip: ip.to_string(),
                port,
                is_self: false,
                is_primary: false,
                connected: true,
                sync_status: "syncing".to_string(),
                latency_ms: 0,
            },
        };
        drop(inner);
        self.upsert_hub(&peer)
    }

    /// Creates or refreshes the self hub row for the current listen address.
    pub fn ensure_self_hub(&self, port: u16, ip: &str) -> Result<()> {
        let primary_id = self.primary_hub_id();
        let is_primary = primary_id
            .as_deref()
            .map(|id| id == self.hub_id)
            .unwrap_or(true);
        if primary_id.is_none() {
            let inner = self.lock_inner();
            meta_set(&inner.conn, "primary_hub_id", &self.hub_id)?;
        }
        self.upsert_hub(&ChatHubPeer {
            hub_id: self.hub_id.clone(),
            name: self.hub_name.clone(),
            ip: ip.to_string(),
            port,
            is_self: true,
            is_primary,
            connected: true,
            sync_status: "synced".to_string(),
            latency_ms: 0,
        })
    }

    pub fn list_hubs(&self) -> Result<Vec<ChatHubPeer>> {
        let inner = self.lock_inner();
        let mut stmt = inner
            .conn
            .prepare(&format!(
                "SELECT {HUB_COLUMNS} FROM hubs ORDER BY is_self DESC, name ASC"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], hub_from_row).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn primary_hub_id(&self) -> Option<String> {
        let inner = self.lock_inner();
        meta_get(&inner.conn, "primary_hub_id")
    }

    pub fn primary_hub_name(&self) -> Option<String> {
        let inner = self.lock_inner();
        let primary_id = meta_get(&inner.conn, "primary_hub_id")?;
        inner
            .conn
            .query_row(
                "SELECT name FROM hubs WHERE hub_id = ?1",
                params![primary_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Designates `hub_id` as the sole primary hub (trusted source). Returns `false`
    /// when the hub is unknown.
    pub fn set_primary_hub(&self, hub_id: &str) -> Result<bool> {
        let inner = self.lock_inner();
        let exists = inner
            .conn
            .query_row(
                "SELECT 1 FROM hubs WHERE hub_id = ?1",
                params![hub_id],
                |_| Ok(()),
            )
            .optional()
            .map_err(db_err)?
            .is_some();
        if !exists {
            return Ok(false);
        }
        meta_set(&inner.conn, "primary_hub_id", hub_id)?;
        inner
            .conn
            .execute(
                "UPDATE hubs SET is_primary = CASE WHEN hub_id = ?1 THEN 1 ELSE 0 END",
                params![hub_id],
            )
            .map_err(db_err)?;
        Ok(true)
    }
}

// ---------------------------------------------------------------------------
// Runtime hub state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct InviteRecord {
    kind: String,
    expires_at_ms: u64,
}

struct HubState {
    store: ChatStore,
    invites: Mutex<HashMap<String, InviteRecord>>,
    pending_deletes: Mutex<HashMap<String, PendingDeleteAuth>>,
    delete_waiters: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    port: AtomicU16,
    local_ip: String,
    beacon_socket: Mutex<Option<Arc<UdpSocket>>>,
}

impl HubState {
    fn open(base_dir: PathBuf) -> Result<HubState> {
        let store = ChatStore::open(&base_dir)?;
        Ok(HubState {
            store,
            invites: Mutex::new(HashMap::new()),
            pending_deletes: Mutex::new(HashMap::new()),
            delete_waiters: Mutex::new(HashMap::new()),
            port: AtomicU16::new(DEFAULT_PORT),
            local_ip: crate::localsend::local_ipv4(),
            beacon_socket: Mutex::new(None),
        })
    }

    fn port(&self) -> u16 {
        self.port.load(Ordering::Relaxed)
    }

    fn console_url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port())
    }

    /// Snapshot of the running hub.
    pub fn status(&self) -> ChatNetStatus {
        let mut pending_deletes: Vec<PendingDeleteAuth> = self
            .pending_deletes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .cloned()
            .collect();
        pending_deletes.sort_by_key(|pending| pending.created_at_ms);
        ChatNetStatus {
            running: true,
            broadcast_name: brand::get().omini_chat_net.name.clone(),
            storage_dir: display_dir(self.store.base_dir()),
            db_encrypted: true,
            console_url: Some(self.console_url()),
            port: self.port(),
            primary_hub_name: self.store.primary_hub_name().unwrap_or_default(),
            devices: self.store.list_devices().unwrap_or_default(),
            agents: self.store.list_agents().unwrap_or_default(),
            versions: self.store.list_versions(None).unwrap_or_default(),
            hubs: self.store.list_hubs().unwrap_or_default(),
            pending_deletes,
        }
    }

    fn create_invite(&self, kind: &str) -> Result<ChatInvite> {
        let kind = kind.trim().to_ascii_lowercase();
        if !matches!(kind.as_str(), "device" | "hub") {
            return Err(OrionError::InvalidInput(format!(
                "unknown invite kind: {kind}"
            )));
        }
        let now = now_ms();
        let mut invites = self
            .invites
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        invites.retain(|_, record| record.expires_at_ms > now);
        let code = loop {
            let candidate = random_invite_code();
            if !invites.contains_key(&candidate) {
                break candidate;
            }
        };
        let expires_at_ms = now + INVITE_TTL_MS;
        invites.insert(
            code.clone(),
            InviteRecord {
                kind: kind.clone(),
                expires_at_ms,
            },
        );
        drop(invites);

        let payload = format!(
            "omini-chatnet://pair?code={}&kind={}&ip={}&port={}&hubId={}",
            code,
            kind,
            self.local_ip,
            self.port(),
            self.store.hub_id()
        );
        let qr_svg = qrcode::generate_svg(&payload, Some(256))?;
        Ok(ChatInvite {
            code,
            qr_svg,
            expires_at_ms,
            kind,
        })
    }

    fn verify_invite(&self, code: &str, expected_kind: Option<&str>) -> Result<InviteRecord> {
        let normalized = normalize_invite_code(code);
        let now = now_ms();
        let mut invites = self
            .invites
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        invites.retain(|_, record| record.expires_at_ms > now);
        match invites.get(&normalized) {
            Some(record) => {
                if let Some(expected) = expected_kind {
                    if !expected.trim().is_empty() && expected.trim() != record.kind {
                        return Err(OrionError::InvalidInput(
                            "invite code is for a different pairing kind".into(),
                        ));
                    }
                }
                Ok(record.clone())
            }
            None => Err(OrionError::InvalidInput(
                "invite code is invalid or expired".into(),
            )),
        }
    }
}

struct HubRuntime {
    state: Arc<HubState>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    server_task: tokio::task::JoinHandle<()>,
    beacon_task: Option<tokio::task::JoinHandle<()>>,
}

fn runtime_slot() -> &'static tokio::sync::Mutex<Option<HubRuntime>> {
    static RUNTIME: OnceLock<tokio::sync::Mutex<Option<HubRuntime>>> = OnceLock::new();
    RUNTIME.get_or_init(|| tokio::sync::Mutex::new(None))
}

async fn runtime_state() -> Option<Arc<HubState>> {
    runtime_slot()
        .lock()
        .await
        .as_ref()
        .map(|runtime| runtime.state.clone())
}

async fn running_state() -> Result<Arc<HubState>> {
    runtime_state()
        .await
        .ok_or_else(|| OrionError::Other("Omini Chat Net is not running".into()))
}

// ---------------------------------------------------------------------------
// Delete-request notification hook (set by the desktop shell)
// ---------------------------------------------------------------------------

type DeleteRequestHandler = Arc<dyn Fn(&PendingDeleteAuth) + Send + Sync>;

static DELETE_HANDLER: OnceLock<Mutex<Option<DeleteRequestHandler>>> = OnceLock::new();

fn delete_handler_slot() -> &'static Mutex<Option<DeleteRequestHandler>> {
    DELETE_HANDLER.get_or_init(|| Mutex::new(None))
}

/// Registers the callback invoked whenever an AI/API delete request needs user
/// authorization (the Tauri shell emits an event and raises a notification).
pub fn set_delete_request_handler(handler: DeleteRequestHandler) {
    *delete_handler_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handler);
}

fn notify_delete_request(pending: &PendingDeleteAuth) {
    let handler = delete_handler_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if let Some(handler) = handler {
        handler(pending);
    }
}

// ---------------------------------------------------------------------------
// UDP beacon (LAN discovery)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BeaconMessage {
    kind: String,
    hub_id: String,
    name: String,
    ip: String,
    port: u16,
}

fn bind_beacon_socket() -> std::io::Result<std::net::UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    {
        let _ = socket.set_reuse_port(true);
    }
    socket.bind(&SocketAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, BEACON_PORT)).into())?;
    if socket
        .join_multicast_v4(&BEACON_GROUP, &Ipv4Addr::UNSPECIFIED)
        .is_err()
    {
        let local: Ipv4Addr = crate::localsend::local_ipv4()
            .parse()
            .unwrap_or(Ipv4Addr::LOCALHOST);
        socket.join_multicast_v4(&BEACON_GROUP, &local)?;
    }
    socket.set_multicast_loop_v4(true)?;
    socket.set_multicast_ttl_v4(1)?;
    if let Ok(local) = crate::localsend::local_ipv4().parse::<Ipv4Addr>() {
        if !local.is_loopback() && !local.is_unspecified() {
            let _ = socket.set_multicast_if_v4(&local);
        }
    }
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

async fn send_beacon(state: &HubState, socket: &UdpSocket) -> Result<()> {
    let message = BeaconMessage {
        kind: BEACON_KIND.to_string(),
        hub_id: state.store.hub_id().to_string(),
        name: state.store.hub_name().to_string(),
        ip: state.local_ip.clone(),
        port: state.port(),
    };
    let payload = serde_json::to_vec(&message)
        .map_err(|err| OrionError::Other(format!("cannot serialize beacon: {err}")))?;
    socket
        .send_to(&payload, SocketAddr::from(SocketAddrV4::new(BEACON_GROUP, BEACON_PORT)))
        .await
        .map_err(|err| OrionError::Other(format!("beacon send failed: {err}")))?;
    Ok(())
}

async fn beacon_loop(state: Arc<HubState>, socket: Arc<UdpSocket>) {
    let mut interval = tokio::time::interval(BEACON_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut buffer = vec![0u8; 4096];
    loop {
        tokio::select! {
            _ = interval.tick() => {
                let _ = send_beacon(&state, &socket).await;
            }
            received = socket.recv_from(&mut buffer) => {
                if let Ok((len, source)) = received {
                    if let Ok(message) = serde_json::from_slice::<BeaconMessage>(&buffer[..len]) {
                        if message.kind == BEACON_KIND && message.hub_id != state.store.hub_id() {
                            let ip = if message.ip.trim().is_empty() {
                                source.ip().to_string()
                            } else {
                                message.ip.clone()
                            };
                            let _ = state.store.upsert_discovered_hub(
                                &message.hub_id,
                                &message.name,
                                &ip,
                                message.port,
                            );
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Public lifecycle + management API
// ---------------------------------------------------------------------------

fn empty_stopped_status() -> ChatNetStatus {
    ChatNetStatus {
        running: false,
        broadcast_name: brand::get().omini_chat_net.name.clone(),
        storage_dir: display_dir(&default_base_dir()),
        db_encrypted: true,
        console_url: None,
        port: DEFAULT_PORT,
        primary_hub_name: String::new(),
        devices: Vec::new(),
        agents: Vec::new(),
        versions: Vec::new(),
        hubs: Vec::new(),
        pending_deletes: Vec::new(),
    }
}

/// Current hub status. When stopped, stored data is still listed from the database.
pub async fn status() -> ChatNetStatus {
    if let Some(state) = runtime_state().await {
        return state.status();
    }
    let base_dir = default_base_dir();
    let loaded = tokio::task::spawn_blocking(move || -> Option<ChatNetStatus> {
        let store = ChatStore::open(&base_dir).ok()?;
        Some(ChatNetStatus {
            running: false,
            broadcast_name: brand::get().omini_chat_net.name.clone(),
            storage_dir: display_dir(store.base_dir()),
            db_encrypted: true,
            console_url: None,
            port: DEFAULT_PORT,
            primary_hub_name: store.primary_hub_name().unwrap_or_default(),
            devices: store.list_devices().unwrap_or_default(),
            agents: store.list_agents().unwrap_or_default(),
            versions: store.list_versions(None).unwrap_or_default(),
            hubs: store.list_hubs().unwrap_or_default(),
            pending_deletes: Vec::new(),
        })
    })
    .await
    .ok()
    .flatten();
    loaded.unwrap_or_else(empty_stopped_status)
}

/// Starts the Omini Chat Net hub (HTTP server + web console + UDP beacon).
///
/// When `port` is `None`, [`DEFAULT_PORT`] is tried first and an OS-assigned port
/// is used if it is already occupied.
pub async fn start(port: Option<u16>) -> Result<ChatNetStatus> {
    stop().await;

    let base_dir = default_base_dir();
    let state = Arc::new(
        tokio::task::spawn_blocking(move || HubState::open(base_dir))
            .await
            .map_err(|err| OrionError::Other(format!("background task failed: {err}")))??,
    );

    let listener = match port {
        Some(requested) => TcpListener::bind((Ipv4Addr::UNSPECIFIED, requested))
            .await
            .map_err(|err| OrionError::Other(format!("cannot bind Omini Chat Net port {requested}: {err}")))?,
        None => match TcpListener::bind((Ipv4Addr::UNSPECIFIED, DEFAULT_PORT)).await {
            Ok(listener) => listener,
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
                    .await
                    .map_err(|err| OrionError::Other(format!("cannot bind Omini Chat Net port: {err}")))?
            }
            Err(err) => {
                return Err(OrionError::Other(format!(
                    "cannot bind Omini Chat Net port: {err}"
                )));
            }
        },
    };
    let bound_port = listener
        .local_addr()
        .map_err(|err| OrionError::Other(format!("cannot read Omini Chat Net address: {err}")))?
        .port();
    state.port.store(bound_port, Ordering::Relaxed);
    state.store.ensure_self_hub(bound_port, &state.local_ip)?;

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let router = build_router(state.clone());
    let server_task = tokio::spawn(async move {
        let service = router.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    // UDP beacon is best-effort: the HTTP hub works without LAN discovery.
    let beacon_task = match bind_beacon_socket() {
        Ok(std_socket) => match UdpSocket::from_std(std_socket) {
            Ok(udp_socket) => {
                let socket = Arc::new(udp_socket);
                *state
                    .beacon_socket
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(socket.clone());
                let _ = send_beacon(&state, &socket).await;
                Some(tokio::spawn(beacon_loop(state.clone(), socket)))
            }
            Err(_) => None,
        },
        Err(_) => None,
    };

    *runtime_slot().lock().await = Some(HubRuntime {
        state: state.clone(),
        shutdown_tx: Some(shutdown_tx),
        server_task,
        beacon_task,
    });
    Ok(state.status())
}

/// Stops the hub, releasing the HTTP port and UDP beacon socket.
pub async fn stop() {
    let taken = runtime_slot().lock().await.take();
    if let Some(mut runtime) = taken {
        if let Some(tx) = runtime.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = runtime.beacon_task.take() {
            task.abort();
            let _ = task.await;
        }
        runtime.server_task.abort();
        let _ = runtime.server_task.await;
        *runtime
            .state
            .beacon_socket
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// Runs `task` against the live hub store, or a freshly opened default store when
/// the hub is stopped. Blocking SQLite work runs on the blocking pool.
async fn with_store<T, F>(task: F) -> Result<T>
where
    F: FnOnce(&ChatStore) -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    let state = runtime_state().await;
    let joined = match state {
        Some(state) => tokio::task::spawn_blocking(move || task(&state.store)).await,
        None => {
            tokio::task::spawn_blocking(move || {
                let store = ChatStore::open(&default_base_dir())?;
                task(&store)
            })
            .await
        }
    };
    joined.map_err(|err| OrionError::Other(format!("background task failed: {err}")))?
}

/// Creates a pairing invite code (`"device"` or `"hub"`).
pub async fn create_invite(kind: String) -> Result<ChatInvite> {
    let state = running_state().await?;
    state.create_invite(&kind)
}

/// Pairs with another Omini Chat Net hub over HTTP (`POST /api/chatnet/v1/pair`).
pub async fn pair_hub(ip: String, port: u16, code: String) -> Result<ChatHubPeer> {
    let ip = ip.trim().to_string();
    if ip.is_empty() {
        return Err(OrionError::InvalidInput("hub ip is empty".into()));
    }
    let state = running_state().await?;
    let body = json!({
        "code": code.trim(),
        "kind": "hub",
        "hubId": state.store.hub_id(),
        "name": state.store.hub_name(),
        "ip": state.local_ip,
        "port": state.port(),
    });
    let started = Instant::now();
    let (status, text) =
        http_json_request(&ip, port, "POST", "/api/chatnet/v1/pair", Some(&body)).await?;
    if status != 200 {
        let detail = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|value| value.get("error").and_then(Value::as_str).map(str::to_string))
            .unwrap_or(text);
        return Err(OrionError::Other(format!(
            "hub pairing failed (HTTP {status}): {detail}"
        )));
    }
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|err| OrionError::Parse(format!("invalid hub pairing response: {err}")))?;
    let remote_hub_id = parsed
        .get("hubId")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| OrionError::Parse("hub pairing response is missing hubId".into()))?
        .to_string();
    let remote_name = parsed
        .get("hubName")
        .and_then(Value::as_str)
        .unwrap_or("Omini Chat Net")
        .to_string();
    let latency_ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
    let peer = ChatHubPeer {
        hub_id: remote_hub_id,
        name: remote_name,
        ip,
        port,
        is_self: false,
        is_primary: false,
        connected: true,
        sync_status: "synced".to_string(),
        latency_ms,
    };
    state.store.upsert_hub(&peer)?;
    Ok(peer)
}

/// Removes a paired device and releases any write locks it held.
pub async fn remove_device(device_id: String) -> Result<ChatNetStatus> {
    let device_id_clone = device_id.clone();
    let removed = with_store(move |store| store.remove_device(&device_id_clone)).await?;
    if !removed {
        return Err(OrionError::NotFound(format!(
            "device {device_id} not found"
        )));
    }
    Ok(status().await)
}

/// Creates a new agent with a hub-minted UUID.
pub async fn create_agent(
    name: String,
    avatar_text: String,
    avatar_color: String,
    system_prompt: Option<String>,
    model_name: Option<String>,
) -> Result<ChatAgent> {
    with_store(move |store| {
        store.insert_agent(
            &name,
            &avatar_text,
            &avatar_color,
            system_prompt.as_deref(),
            model_name.as_deref(),
        )
    })
    .await
}

/// Updates an agent's name, system prompt, and model name.
pub async fn update_agent(
    uuid: String,
    name: String,
    system_prompt: String,
    model_name: String,
) -> Result<ChatAgent> {
    with_store(move |store| {
        store.update_agent(&uuid, &name, None, None, &system_prompt, &model_name)
    })
    .await
}

/// Force-releases the write lock on an agent.
pub async fn release_lock(agent_uuid: String) -> Result<ChatNetStatus> {
    let state = running_state().await?;
    let released = state.store.release_lock(&agent_uuid, None)?;
    if !released {
        return Err(OrionError::NotFound(format!(
            "agent {agent_uuid} has no active lock"
        )));
    }
    Ok(state.status())
}

/// Resolves a conflict version with the given strategy (`"local"`, `"remote"`, `"ai"`).
pub async fn resolve_conflict(version_id: String, strategy: String) -> Result<ChatVersion> {
    with_store(move |store| store.resolve_conflict(&version_id, &strategy, None, None)).await
}

/// Resolves a conflict version with an AI-authored merged revision (used by MCP).
pub async fn resolve_conflict_ai(
    version_id: String,
    merged_content: String,
    summary: String,
) -> Result<ChatVersion> {
    with_store(move |store| {
        store.resolve_conflict(
            &version_id,
            "ai",
            Some(&merged_content),
            Some(&summary),
        )
    })
    .await
}

/// Designates the primary (trusted source) hub.
pub async fn set_primary_hub(hub_id: String) -> Result<ChatNetStatus> {
    let target = hub_id.clone();
    let found = with_store(move |store| store.set_primary_hub(&target)).await?;
    if !found {
        return Err(OrionError::NotFound(format!("hub {hub_id} not found")));
    }
    Ok(status().await)
}

/// Sends a LAN beacon and returns the known hubs after a short discovery window.
pub async fn scan_hubs() -> Result<Vec<ChatHubPeer>> {
    let state = running_state().await?;
    let socket = state
        .beacon_socket
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if let Some(socket) = socket {
        let _ = send_beacon(&state, &socket).await;
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    state.store.list_hubs()
}

/// Lists agents (live hub store, or the stored database when stopped).
pub async fn list_agents() -> Result<Vec<ChatAgent>> {
    with_store(|store| store.list_agents()).await
}

/// Lists versions, optionally filtered by agent UUID.
pub async fn list_versions(agent_uuid: Option<String>) -> Result<Vec<ChatVersion>> {
    with_store(move |store| store.list_versions(agent_uuid.as_deref())).await
}

/// Lists paired devices.
pub async fn list_devices() -> Result<Vec<ChatDevice>> {
    with_store(|store| store.list_devices()).await
}

/// Lists known hubs.
pub async fn list_hubs() -> Result<Vec<ChatHubPeer>> {
    with_store(|store| store.list_hubs()).await
}

async fn request_delete_inner(
    agent_uuid: String,
    target_summary: String,
    requested_by: String,
    wait: bool,
) -> Result<(PendingDeleteAuth, Option<oneshot::Receiver<bool>>)> {
    let state = running_state().await?;
    let agent = state
        .store
        .get_agent(&agent_uuid)?
        .ok_or_else(|| OrionError::NotFound(format!("agent {agent_uuid} not found")))?;
    let request_id = Uuid::new_v4().to_string();
    let pending = PendingDeleteAuth {
        request_id: request_id.clone(),
        agent_uuid,
        agent_name: agent.name,
        target_summary,
        requested_by,
        created_at_ms: now_ms(),
    };
    state
        .pending_deletes
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(request_id.clone(), pending.clone());
    let receiver = if wait {
        let (tx, rx) = oneshot::channel();
        state
            .delete_waiters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(request_id.clone(), tx);
        Some(rx)
    } else {
        None
    };
    notify_delete_request(&pending);
    Ok((pending, receiver))
}

/// Creates a pending delete-authorization request and notifies the desktop shell.
pub async fn request_delete(
    agent_uuid: String,
    target_summary: String,
    requested_by: String,
) -> Result<PendingDeleteAuth> {
    let (pending, _receiver) =
        request_delete_inner(agent_uuid, target_summary, requested_by, false).await?;
    Ok(pending)
}

/// Creates a pending delete request and waits up to `timeout` for user approval.
pub async fn request_delete_and_wait(
    agent_uuid: String,
    target_summary: String,
    requested_by: String,
    timeout: Duration,
) -> Result<DeleteDecision> {
    let (pending, receiver) =
        request_delete_inner(agent_uuid, target_summary, requested_by, true).await?;
    let Some(receiver) = receiver else {
        return Ok(DeleteDecision {
            request: pending,
            approved: Some(false),
        });
    };
    let approved = match tokio::time::timeout(timeout, receiver).await {
        Ok(Ok(value)) => Some(value),
        Ok(Err(_)) => Some(false),
        Err(_) => None,
    };
    if approved.is_none() {
        if let Some(state) = runtime_state().await {
            state
                .pending_deletes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&pending.request_id);
            state
                .delete_waiters
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&pending.request_id);
        }
    }
    Ok(DeleteDecision {
        request: pending,
        approved,
    })
}

/// Answers a pending delete request. Approval appends a `delete_authorized`
/// version and removes the agent.
pub async fn respond_delete(request_id: String, approve: bool) -> Result<ChatNetStatus> {
    let state = running_state().await?;
    let pending = state
        .pending_deletes
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&request_id)
        .ok_or_else(|| OrionError::NotFound(format!("pending delete request {request_id} not found")))?;
    if approve {
        state.store.append_system_version(
            &pending.agent_uuid,
            "delete_authorized",
            "hub:local",
            &format!("Delete authorized: {}", pending.target_summary),
        )?;
        state.store.delete_agent(&pending.agent_uuid)?;
    }
    if let Some(tx) = state
        .delete_waiters
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&request_id)
    {
        let _ = tx.send(approve);
    }
    Ok(state.status())
}

// ---------------------------------------------------------------------------
// HTTP router + handlers
// ---------------------------------------------------------------------------

fn build_router(state: Arc<HubState>) -> Router {
    Router::new()
        .route("/", get(http_console))
        .route("/api/chatnet/v1/status", get(http_status))
        .route(
            "/api/chatnet/v1/agents",
            get(http_list_agents)
                .post(http_create_agent)
                .put(http_update_agent),
        )
        .route("/api/chatnet/v1/devices", get(http_list_devices))
        .route("/api/chatnet/v1/devices/{device_id}", delete(http_remove_device))
        .route("/api/chatnet/v1/versions", get(http_list_versions).post(http_commit_version))
        .route("/api/chatnet/v1/versions/resolve", post(http_resolve_conflict))
        .route("/api/chatnet/v1/hubs", get(http_list_hubs))
        .route("/api/chatnet/v1/hubs/primary", post(http_set_primary_hub))
        .route("/api/chatnet/v1/hubs/scan", post(http_scan_hubs))
        .route("/api/chatnet/v1/hubs/pair", post(http_pair_hub))
        .route("/api/chatnet/v1/invites", post(http_create_invite))
        .route("/api/chatnet/v1/pair", post(http_pair))
        .route("/api/chatnet/v1/lock", post(http_lock))
        .route("/api/chatnet/v1/unlock", post(http_unlock))
        .route("/api/chatnet/v1/pending-deletes", get(http_list_pending_deletes))
        .route("/api/chatnet/v1/pending-deletes/respond", post(http_respond_delete))
        .with_state(state)
}

fn api_error(status: StatusCode, err: impl ToString) -> Response {
    (
        status,
        Json(json!({ "ok": false, "error": err.to_string() })),
    )
        .into_response()
}

fn error_response(err: OrionError) -> Response {
    api_error(status_for_error(&err), err)
}

async fn http_console() -> Html<String> {
    Html(console_html())
}

async fn http_status(State(state): State<Arc<HubState>>) -> Response {
    Json(state.status()).into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateAgentRequest {
    name: String,
    #[serde(default)]
    avatar_text: String,
    #[serde(default)]
    avatar_color: String,
    #[serde(default)]
    system_prompt: Option<String>,
    #[serde(default)]
    model_name: Option<String>,
}

async fn http_list_agents(State(state): State<Arc<HubState>>) -> Response {
    match state.store.list_agents() {
        Ok(agents) => Json(agents).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_create_agent(
    State(state): State<Arc<HubState>>,
    Json(body): Json<CreateAgentRequest>,
) -> Response {
    match state.store.insert_agent(
        &body.name,
        &body.avatar_text,
        &body.avatar_color,
        body.system_prompt.as_deref(),
        body.model_name.as_deref(),
    ) {
        Ok(agent) => (StatusCode::CREATED, Json(agent)).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateAgentRequest {
    uuid: String,
    name: String,
    #[serde(default)]
    avatar_text: Option<String>,
    #[serde(default)]
    avatar_color: Option<String>,
    #[serde(default)]
    system_prompt: Option<String>,
    #[serde(default)]
    model_name: Option<String>,
}

async fn http_update_agent(
    State(state): State<Arc<HubState>>,
    Json(body): Json<UpdateAgentRequest>,
) -> Response {
    let existing = match state.store.get_agent(&body.uuid) {
        Ok(Some(agent)) => agent,
        Ok(None) => {
            return api_error(
                StatusCode::NOT_FOUND,
                format!("agent {} not found", body.uuid),
            );
        }
        Err(err) => return error_response(err),
    };
    let system_prompt = body.system_prompt.unwrap_or(existing.system_prompt);
    let model_name = body.model_name.unwrap_or(existing.model_name);
    match state.store.update_agent(
        &body.uuid,
        &body.name,
        body.avatar_text.as_deref(),
        body.avatar_color.as_deref(),
        &system_prompt,
        &model_name,
    ) {
        Ok(agent) => Json(agent).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_list_devices(State(state): State<Arc<HubState>>) -> Response {
    match state.store.list_devices() {
        Ok(devices) => Json(devices).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_remove_device(
    State(state): State<Arc<HubState>>,
    AxumPath(device_id): AxumPath<String>,
) -> Response {
    match state.store.remove_device(&device_id) {
        Ok(true) => Json(state.status()).into_response(),
        Ok(false) => api_error(
            StatusCode::NOT_FOUND,
            format!("device {device_id} not found"),
        ),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionQuery {
    #[serde(default)]
    agent_uuid: Option<String>,
}

async fn http_list_versions(
    State(state): State<Arc<HubState>>,
    Query(query): Query<VersionQuery>,
) -> Response {
    match state.store.list_versions(query.agent_uuid.as_deref()) {
        Ok(versions) => Json(versions).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_commit_version(
    State(state): State<Arc<HubState>>,
    Json(commit): Json<VersionCommit>,
) -> Response {
    match state.store.append_version(commit) {
        Ok(version) => (StatusCode::CREATED, Json(version)).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResolveConflictRequest {
    version_id: String,
    strategy: String,
    #[serde(default)]
    merged_content: Option<String>,
    #[serde(default)]
    summary: Option<String>,
}

async fn http_resolve_conflict(
    State(state): State<Arc<HubState>>,
    Json(body): Json<ResolveConflictRequest>,
) -> Response {
    match state.store.resolve_conflict(
        &body.version_id,
        &body.strategy,
        body.merged_content.as_deref(),
        body.summary.as_deref(),
    ) {
        Ok(version) => (StatusCode::CREATED, Json(version)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_list_hubs(State(state): State<Arc<HubState>>) -> Response {
    match state.store.list_hubs() {
        Ok(hubs) => Json(hubs).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrimaryHubRequest {
    hub_id: String,
}

async fn http_set_primary_hub(
    State(state): State<Arc<HubState>>,
    Json(body): Json<PrimaryHubRequest>,
) -> Response {
    match state.store.set_primary_hub(&body.hub_id) {
        Ok(true) => Json(state.status()).into_response(),
        Ok(false) => api_error(
            StatusCode::NOT_FOUND,
            format!("hub {} not found", body.hub_id),
        ),
        Err(err) => error_response(err),
    }
}

async fn http_scan_hubs(State(state): State<Arc<HubState>>) -> Response {
    let socket = state
        .beacon_socket
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if let Some(socket) = socket {
        let _ = send_beacon(&state, &socket).await;
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    match state.store.list_hubs() {
        Ok(hubs) => Json(hubs).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairHubRequest {
    ip: String,
    port: u16,
    code: String,
}

async fn http_pair_hub(State(state): State<Arc<HubState>>, Json(body): Json<PairHubRequest>) -> Response {
    let ip = body.ip.trim().to_string();
    if ip.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "hub ip is empty");
    }
    let request_body = json!({
        "code": body.code.trim(),
        "kind": "hub",
        "hubId": state.store.hub_id(),
        "name": state.store.hub_name(),
        "ip": state.local_ip,
        "port": state.port(),
    });
    let started = Instant::now();
    let (status, text) =
        match http_json_request(&ip, body.port, "POST", "/api/chatnet/v1/pair", Some(&request_body)).await {
            Ok(value) => value,
            Err(err) => return error_response(err),
        };
    if status != 200 {
        return api_error(
            StatusCode::BAD_GATEWAY,
            format!("hub pairing failed (HTTP {status}): {text}"),
        );
    }
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(err) => return api_error(StatusCode::BAD_GATEWAY, format!("invalid pairing response: {err}")),
    };
    let Some(remote_hub_id) = parsed
        .get("hubId")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    else {
        return api_error(StatusCode::BAD_GATEWAY, "pairing response is missing hubId");
    };
    let peer = ChatHubPeer {
        hub_id: remote_hub_id.to_string(),
        name: parsed
            .get("hubName")
            .and_then(Value::as_str)
            .unwrap_or("Omini Chat Net")
            .to_string(),
        ip,
        port: body.port,
        is_self: false,
        is_primary: false,
        connected: true,
        sync_status: "synced".to_string(),
        latency_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
    };
    match state.store.upsert_hub(&peer) {
        Ok(()) => Json(peer).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateInviteRequest {
    kind: String,
}

async fn http_create_invite(
    State(state): State<Arc<HubState>>,
    Json(body): Json<CreateInviteRequest>,
) -> Response {
    match state.create_invite(&body.kind) {
        Ok(invite) => Json(invite).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairRequest {
    code: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    device_type: Option<String>,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    ip: Option<String>,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    mac: Option<String>,
    #[serde(default)]
    hub_id: Option<String>,
}

async fn http_pair(
    State(state): State<Arc<HubState>>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    Json(body): Json<PairRequest>,
) -> Response {
    let invite = match state.verify_invite(&body.code, body.kind.as_deref()) {
        Ok(record) => record,
        Err(err) => return api_error(StatusCode::FORBIDDEN, err),
    };
    let source_ip = peer_addr.ip().to_string();
    let ip = body
        .ip
        .clone()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or(source_ip);
    let session_key = random_key_hex();

    if invite.kind == "device" {
        let device = ChatDevice {
            device_id: body
                .device_id
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            name: body
                .name
                .clone()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "Omini Chat Device".to_string()),
            device_type: normalize_device_type(body.device_type.as_deref()),
            ip,
            mac: body.mac.clone().unwrap_or_default(),
            online: true,
            locked_agent_name: None,
            paired_at_ms: now_ms(),
        };
        if let Err(err) = state.store.upsert_device(&device) {
            return error_response(err);
        }
        Json(json!({
            "ok": true,
            "kind": "device",
            "deviceId": device.device_id,
            "hubId": state.store.hub_id(),
            "hubName": state.store.hub_name(),
            "port": state.port(),
            "workspaceKey": state.store.workspace_key(),
            "dbKey": state.store.workspace_key(),
            "sessionKey": session_key,
        }))
        .into_response()
    } else {
        let hub_peer = ChatHubPeer {
            hub_id: body
                .hub_id
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            name: body
                .name
                .clone()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "Omini Chat Net".to_string()),
            ip,
            port: body.port.unwrap_or(DEFAULT_PORT),
            is_self: false,
            is_primary: false,
            connected: true,
            sync_status: "synced".to_string(),
            latency_ms: 0,
        };
        if let Err(err) = state.store.upsert_hub(&hub_peer) {
            return error_response(err);
        }
        Json(json!({
            "ok": true,
            "kind": "hub",
            "hubId": state.store.hub_id(),
            "hubName": state.store.hub_name(),
            "port": state.port(),
            "peerHubId": hub_peer.hub_id,
            "workspaceKey": state.store.workspace_key(),
            "dbKey": state.store.workspace_key(),
            "sessionKey": session_key,
        }))
        .into_response()
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LockRequest {
    agent_uuid: String,
    device_id: String,
    #[serde(default)]
    device_name: Option<String>,
    #[serde(default)]
    ttl_ms: Option<u64>,
}

async fn http_lock(
    State(state): State<Arc<HubState>>,
    Json(body): Json<LockRequest>,
) -> Response {
    let device_name = body
        .device_name
        .clone()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            state
                .store
                .device_name(&body.device_id)
                .ok()
                .flatten()
        })
        .unwrap_or_else(|| body.device_id.clone());
    match state
        .store
        .acquire_lock(&body.agent_uuid, &body.device_id, &device_name, body.ttl_ms)
    {
        Ok(LockOutcome::Granted(lock)) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "agentUuid": lock.agent_uuid,
                "deviceId": lock.device_id,
                "deviceName": lock.device_name,
                "expiresAtMs": lock.expires_at_ms,
            })),
        )
            .into_response(),
        Ok(LockOutcome::Busy(lock)) => (
            StatusCode::CONFLICT,
            Json(json!({
                "ok": false,
                "error": format!("agent is locked by {}", lock.device_name),
                "agentUuid": lock.agent_uuid,
                "deviceId": lock.device_id,
                "deviceName": lock.device_name,
                "expiresAtMs": lock.expires_at_ms,
            })),
        )
            .into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UnlockRequest {
    agent_uuid: String,
    #[serde(default)]
    device_id: Option<String>,
}

async fn http_unlock(
    State(state): State<Arc<HubState>>,
    Json(body): Json<UnlockRequest>,
) -> Response {
    match state
        .store
        .release_lock(&body.agent_uuid, body.device_id.as_deref())
    {
        Ok(released) => Json(json!({ "ok": true, "released": released })).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_list_pending_deletes(State(state): State<Arc<HubState>>) -> Response {
    let mut pending: Vec<PendingDeleteAuth> = state
        .pending_deletes
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .values()
        .cloned()
        .collect();
    pending.sort_by_key(|request| request.created_at_ms);
    Json(pending).into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RespondDeleteRequest {
    request_id: String,
    approve: bool,
}

async fn http_respond_delete(
    State(state): State<Arc<HubState>>,
    Json(body): Json<RespondDeleteRequest>,
) -> Response {
    let pending = state
        .pending_deletes
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&body.request_id);
    let Some(pending) = pending else {
        return api_error(
            StatusCode::NOT_FOUND,
            format!("pending delete request {} not found", body.request_id),
        );
    };
    if body.approve {
        if let Err(err) = state.store.append_system_version(
            &pending.agent_uuid,
            "delete_authorized",
            "hub:local",
            &format!("Delete authorized: {}", pending.target_summary),
        ) {
            return error_response(err);
        }
        if let Err(err) = state.store.delete_agent(&pending.agent_uuid) {
            return error_response(err);
        }
    }
    if let Some(tx) = state
        .delete_waiters
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&body.request_id)
    {
        let _ = tx.send(body.approve);
    }
    Json(state.status()).into_response()
}

// ---------------------------------------------------------------------------
// Minimal plain-HTTP client for hub-to-hub pairing (LAN only)
// ---------------------------------------------------------------------------

fn split_http_response(raw: &[u8]) -> (u16, String) {
    let text = String::from_utf8_lossy(raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let chunked = head.to_ascii_lowercase().contains("transfer-encoding: chunked");
    let body = if chunked {
        decode_chunked(body)
    } else {
        body.to_string()
    };
    (status, body)
}

fn decode_chunked(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    loop {
        let Some((size_line, after)) = rest.split_once("\r\n") else {
            return out;
        };
        let Ok(size) = usize::from_str_radix(size_line.trim(), 16) else {
            return body.to_string();
        };
        if size == 0 {
            break;
        }
        if after.len() < size {
            return body.to_string();
        }
        out.push_str(&after[..size]);
        rest = after[size..].strip_prefix("\r\n").unwrap_or(&after[size..]);
    }
    out
}

async fn http_json_request(
    ip: &str,
    port: u16,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<(u16, String)> {
    let addr = format!("{ip}:{port}");
    let stream = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&addr))
        .await
        .map_err(|_| OrionError::Other(format!("connection to {addr} timed out")))?
        .map_err(|err| OrionError::Other(format!("cannot connect to {addr}: {err}")))?;
    let (mut reader, mut writer) = stream.into_split();
    let payload = body.map(Value::to_string).unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    writer
        .write_all(request.as_bytes())
        .await
        .map_err(|err| OrionError::Other(format!("cannot send request to {addr}: {err}")))?;
    let mut buffer = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), reader.read_to_end(&mut buffer))
        .await
        .map_err(|_| OrionError::Other(format!("request to {addr} timed out")))?
        .map_err(|err| OrionError::Other(format!("cannot read response from {addr}: {err}")))?;
    Ok(split_http_response(&buffer))
}

// ---------------------------------------------------------------------------
// Built-in Fluent 2 desktop web console (Simplified Chinese, offline)
// ---------------------------------------------------------------------------

fn console_html() -> String {
    let brand_cfg = brand::get();
    CONSOLE_HTML
        .replace("{{LOGO}}", brand::logo_svg())
        .replace("{{BRAND_NAME}}", &brand_cfg.omini_chat_net.name)
        .replace("{{POWERED_BY_TEXT}}", &brand_cfg.omini_net.powered_by_text)
        .replace("{{POWERED_BY_URL}}", &brand_cfg.omini_net.powered_by_url)
        .replace("{{REPO_URL}}", &brand_cfg.product.repo_url)
}

const CONSOLE_HTML: &str = r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{{BRAND_NAME}} · 网页控制台</title>
<style>
* { box-sizing: border-box; }
html, body { margin: 0; padding: 0; }
body { font-family: "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", "PingFang SC", "Hiragino Sans GB", "Helvetica Neue", Arial, sans-serif; font-size: 14px; line-height: 20px; color: #242424; background: #f5f5f5; min-height: 100vh; display: flex; flex-direction: column; }
a { color: #0F6CBD; text-decoration: none; }
a:hover { text-decoration: underline; }
.topbar { display: flex; align-items: center; justify-content: space-between; gap: 16px; height: 52px; padding: 0 20px; background: #ffffff; border-bottom: 1px solid #e0e0e0; position: sticky; top: 0; z-index: 10; }
.brand-lockup { display: flex; align-items: center; gap: 10px; min-width: 0; }
.logo svg { height: 24px; width: auto; display: block; }
.brand-name { font-weight: 600; font-size: 16px; color: #242424; white-space: nowrap; }
.brand-sub { color: #616161; white-space: nowrap; }
.topbar-meta { display: flex; align-items: center; gap: 12px; min-width: 0; }
.muted { color: #616161; }
.small { font-size: 12px; line-height: 16px; }
.pill { display: inline-flex; align-items: center; gap: 6px; padding: 2px 10px; border-radius: 999px; font-size: 12px; font-weight: 600; white-space: nowrap; }
.pill-on { background: #dff6dd; color: #107c10; }
.pill-off { background: #f0f0f0; color: #616161; }
.layout { display: flex; flex: 1; min-height: 0; }
.sidebar { width: 208px; flex: 0 0 208px; padding: 12px 8px; background: #fafafa; border-right: 1px solid #e0e0e0; display: flex; flex-direction: column; gap: 2px; }
.nav-item { appearance: none; border: 0; background: transparent; text-align: left; padding: 9px 12px; border-radius: 4px; font: inherit; color: #242424; cursor: pointer; position: relative; }
.nav-item:hover { background: #f0f0f0; }
.nav-item.active { background: #ebf3fc; color: #0F6CBD; font-weight: 600; }
.nav-item.active::before { content: ""; position: absolute; left: 0; top: 8px; bottom: 8px; width: 3px; border-radius: 2px; background: #0F6CBD; }
.sidebar-foot { margin-top: auto; padding: 12px; }
.content { flex: 1; min-width: 0; padding: 20px 24px 32px; display: flex; flex-direction: column; gap: 16px; }
.tab { display: none; flex-direction: column; gap: 16px; }
.tab.active { display: flex; }
.section-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
.section-head.slim { align-items: center; }
.section-head h2 { margin: 0 0 2px; font-size: 20px; line-height: 28px; font-weight: 600; }
.section-head p { margin: 0; }
.card { background: #ffffff; border: 1px solid #e0e0e0; border-radius: 6px; padding: 16px; box-shadow: 0 1px 2px rgba(0,0,0,0.04); }
.card h3 { margin: 0 0 12px; font-size: 15px; font-weight: 600; }
.grid-2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; align-items: start; }
@media (max-width: 900px) { .grid-2 { grid-template-columns: 1fr; } .sidebar { width: 148px; flex-basis: 148px; } }
.btn { appearance: none; font: inherit; font-weight: 600; padding: 6px 14px; border-radius: 4px; border: 1px solid #d1d1d1; background: #ffffff; color: #242424; cursor: pointer; white-space: nowrap; }
.btn:hover { background: #f5f5f5; }
.btn:focus-visible { outline: 2px solid #0F6CBD; outline-offset: 1px; }
.btn-primary { background: #0F6CBD; border-color: #0F6CBD; color: #ffffff; }
.btn-primary:hover { background: #115ea3; border-color: #115ea3; }
.btn-danger { color: #c50f1f; border-color: #f1bbbc; }
.btn-danger:hover { background: #fdf3f4; }
.btn-small { padding: 3px 10px; font-size: 12px; }
.list { display: flex; flex-direction: column; gap: 4px; }
.list-item { display: flex; align-items: center; gap: 12px; padding: 10px 4px; border-bottom: 1px solid #f0f0f0; }
.list-item:last-child { border-bottom: 0; }
.avatar { width: 36px; height: 36px; border-radius: 50%; color: #ffffff; display: flex; align-items: center; justify-content: center; font-weight: 600; flex: 0 0 36px; }
.list-main { flex: 1; min-width: 0; }
.list-title { font-weight: 600; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.list-actions { display: flex; gap: 6px; flex: 0 0 auto; }
.badge { display: inline-flex; align-items: center; padding: 1px 8px; border-radius: 999px; font-size: 12px; font-weight: 600; line-height: 18px; white-space: nowrap; }
.badge.ok { background: #dff6dd; color: #107c10; }
.badge.info { background: #ebf3fc; color: #0F6CBD; }
.badge.ai { background: #f3eefc; color: #8764b8; }
.badge.warn { background: #fff4ce; color: #8a5300; }
.badge.danger { background: #fde7e9; color: #c50f1f; }
.badge.muted-badge { background: #f0f0f0; color: #616161; }
.field { display: flex; flex-direction: column; gap: 4px; font-size: 13px; color: #424242; margin-bottom: 10px; }
.field > span { font-weight: 600; }
input, textarea { font: inherit; color: #242424; background: #ffffff; border: 1px solid #d1d1d1; border-radius: 4px; padding: 6px 10px; width: 100%; }
input[type="color"] { padding: 2px; height: 34px; }
input:focus, textarea:focus { outline: 2px solid #0F6CBD; outline-offset: -1px; border-color: #0F6CBD; }
textarea { resize: vertical; min-height: 120px; }
.row-2 { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.form-actions { display: flex; gap: 8px; margin-top: 6px; }
.form-inline { display: flex; align-items: flex-end; gap: 12px; flex-wrap: wrap; }
.form-inline .field { margin-bottom: 0; flex: 1 1 160px; }
table { width: 100%; border-collapse: collapse; font-size: 13px; }
th { text-align: left; font-weight: 600; color: #616161; padding: 8px 10px; border-bottom: 1px solid #e0e0e0; white-space: nowrap; }
td { padding: 8px 10px; border-bottom: 1px solid #f0f0f0; vertical-align: middle; }
tr:last-child td { border-bottom: 0; }
.row-conflict td { background: #fffafa; }
.cell-summary { max-width: 260px; }
.mono { font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12px; }
.empty { color: #616161; padding: 24px 8px; text-align: center; }
.toolbar { display: flex; gap: 8px; flex-wrap: wrap; }
.invite-panel { display: flex; gap: 16px; align-items: center; margin-top: 14px; padding: 14px; border: 1px solid #cfe1f5; background: #f5f9fe; border-radius: 6px; }
.invite-qr svg { width: 128px; height: 128px; display: block; background: #ffffff; border-radius: 4px; }
.invite-code { font-size: 30px; font-weight: 700; letter-spacing: 4px; color: #0F6CBD; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; }
.hidden { display: none !important; }
.diff-label { font-weight: 600; margin-bottom: 6px; color: #424242; }
.diff-pre { margin: 0 0 10px; padding: 12px; background: #fafafa; border: 1px solid #e0e0e0; border-radius: 4px; white-space: pre-wrap; word-break: break-word; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12px; min-height: 80px; }
.footer { display: flex; align-items: center; gap: 8px; padding: 10px 24px; border-top: 1px solid #e0e0e0; background: #ffffff; color: #616161; font-size: 12px; }
.sep { color: #c8c8c8; }
.toast { position: fixed; right: 20px; bottom: 20px; padding: 10px 16px; border-radius: 6px; font-weight: 600; box-shadow: 0 4px 12px rgba(0,0,0,0.18); z-index: 50; }
.toast-ok { background: #0F6CBD; color: #ffffff; }
.toast-error { background: #c50f1f; color: #ffffff; }
</style>
</head>
<body>
<header class="topbar">
  <div class="brand-lockup">
    <span class="logo">{{LOGO}}</span>
    <span class="brand-name">{{BRAND_NAME}}</span>
    <span class="brand-sub">· 网页控制台</span>
  </div>
  <div class="topbar-meta">
    <span id="run-pill" class="pill pill-off">已停止</span>
    <span id="storage-meta" class="muted small"></span>
  </div>
</header>
<div class="layout">
  <nav class="sidebar" id="sidebar">
    <button class="nav-item active" data-tab="agents">智能体配置</button>
    <button class="nav-item" data-tab="devices">设备管理</button>
    <button class="nav-item" data-tab="versions">版本与冲突</button>
    <button class="nav-item" data-tab="hubs">多中心状态</button>
    <div class="sidebar-foot">
      <div class="muted small">数据库：SQLCipher AES-256 加密</div>
    </div>
  </nav>
  <main class="content">
    <section class="tab active" id="tab-agents">
      <div class="section-head">
        <div><h2>智能体配置</h2><p class="muted">在此创建和编辑 Omini Chat Net 上存储的智能体。</p></div>
        <button class="btn btn-primary" id="agent-new">＋ 新建智能体</button>
      </div>
      <div class="grid-2">
        <div class="card">
          <h3>智能体列表</h3>
          <div id="agent-list" class="list"></div>
        </div>
        <div class="card">
          <h3 id="agent-form-title">新建智能体</h3>
          <form id="agent-form" autocomplete="off">
            <input type="hidden" id="agent-uuid">
            <label class="field"><span>名称</span><input id="agent-name" placeholder="例如：写作助手" required></label>
            <div class="row-2">
              <label class="field"><span>头像文字</span><input id="agent-avatar-text" maxlength="4" placeholder="W"></label>
              <label class="field"><span>头像颜色</span><input id="agent-avatar-color" type="color" value="#0F6CBD"></label>
            </div>
            <label class="field"><span>模型名称</span><input id="agent-model" placeholder="例如：gpt-4o"></label>
            <label class="field"><span>System Prompt</span><textarea id="agent-prompt" rows="8" placeholder="描述这个智能体的角色与行为…"></textarea></label>
            <div class="form-actions">
              <button type="submit" class="btn btn-primary">保存智能体</button>
              <button type="button" class="btn" id="agent-cancel">重置</button>
            </div>
          </form>
        </div>
      </div>
    </section>

    <section class="tab" id="tab-devices">
      <div class="section-head">
        <div><h2>设备管理</h2><p class="muted">已通过邀请码配对的 Omini Chat 客户端设备。</p></div>
      </div>
      <div class="card"><div id="device-table"></div></div>
    </section>

    <section class="tab" id="tab-versions">
      <div class="section-head">
        <div><h2>版本与冲突</h2><p class="muted">追加式同步历史：每次修改都会新增版本，冲突需手动解决。</p></div>
      </div>
      <div class="card"><div id="version-table"></div></div>
      <div class="card hidden" id="diff-card">
        <div class="section-head slim">
          <h3 id="diff-title">版本对比</h3>
          <button class="btn btn-small" id="diff-close">关闭</button>
        </div>
        <div class="grid-2">
          <div><div class="diff-label">本地内容</div><pre id="diff-local" class="diff-pre"></pre></div>
          <div><div class="diff-label">远端内容</div><pre id="diff-remote" class="diff-pre"></pre></div>
        </div>
        <div class="form-actions" id="diff-actions"></div>
      </div>
    </section>

    <section class="tab" id="tab-hubs">
      <div class="section-head">
        <div><h2>多中心状态</h2><p class="muted">局域网内的 Omini Chat Net 中心；主中心是唯一的可信来源。</p></div>
      </div>
      <div class="card">
        <div class="toolbar">
          <button class="btn btn-primary" id="invite-device">生成设备邀请码</button>
          <button class="btn" id="invite-hub">生成中心配对码</button>
          <button class="btn" id="scan-hubs">扫描局域网中心</button>
        </div>
        <div id="invite-panel" class="invite-panel hidden"></div>
      </div>
      <div class="card"><h3>已知中心</h3><div id="hub-table"></div></div>
      <div class="card">
        <h3>配对新的中心</h3>
        <form id="hub-pair-form" class="form-inline" autocomplete="off">
          <label class="field"><span>IP 地址</span><input id="hub-ip" placeholder="192.168.1.20" required></label>
          <label class="field"><span>端口</span><input id="hub-port" type="number" value="19420" min="1" max="65535" required></label>
          <label class="field"><span>配对码</span><input id="hub-code" placeholder="XXX-XXX" required></label>
          <button type="submit" class="btn btn-primary">配对中心</button>
        </form>
      </div>
    </section>
  </main>
</div>
<footer class="footer">
  <a href="{{POWERED_BY_URL}}" target="_blank" rel="noreferrer">{{POWERED_BY_TEXT}}</a>
  <span class="sep">·</span>
  <a href="{{REPO_URL}}" target="_blank" rel="noreferrer">{{BRAND_NAME}} · Omini ORION</a>
</footer>
<div id="toast" class="toast hidden"></div>
<script>
(function () {
  var state = { status: null, tab: 'agents', editingAgent: null, diffVersion: null, invite: null };

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }

  function toast(message, kind) {
    var el = document.getElementById('toast');
    el.textContent = message;
    el.className = 'toast ' + (kind === 'error' ? 'toast-error' : 'toast-ok');
    clearTimeout(toast._timer);
    toast._timer = setTimeout(function () { el.className = 'toast hidden'; }, 3200);
  }

  function api(path, method, body) {
    return fetch(path, {
      method: method || 'GET',
      headers: { 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body)
    }).then(function (res) {
      return res.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (e) { data = null; }
        if (!res.ok) {
          var message = data && data.error ? data.error : ('请求失败（HTTP ' + res.status + '）');
          throw new Error(message);
        }
        return data;
      });
    });
  }

  function formatTime(ms) {
    if (!ms) return '—';
    var d = new Date(Number(ms));
    function pad(n) { return n < 10 ? '0' + n : '' + n; }
    return d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate()) + ' ' + pad(d.getHours()) + ':' + pad(d.getMinutes());
  }

  var OP_LABELS = { create: '创建', modify: '修改', ai_revision: 'AI 修订', delete_authorized: '授权删除', conflict: '冲突' };
  var OP_CLASSES = { create: 'ok', modify: 'info', ai_revision: 'ai', delete_authorized: 'danger', conflict: 'warn' };

  function opBadge(op) {
    return '<span class="badge ' + (OP_CLASSES[op] || 'info') + '">' + esc(OP_LABELS[op] || op) + '</span>';
  }

  function renderTop() {
    var s = state.status;
    var pill = document.getElementById('run-pill');
    if (!s) { pill.textContent = '未连接'; return; }
    pill.textContent = s.running ? ('运行中 · 端口 ' + s.port) : '已停止';
    pill.className = 'pill ' + (s.running ? 'pill-on' : 'pill-off');
    document.getElementById('storage-meta').textContent = s.storageDir || '';
  }

  function renderAgents() {
    var agents = (state.status && state.status.agents) || [];
    var list = document.getElementById('agent-list');
    if (!agents.length) {
      list.innerHTML = '<div class="empty">暂无智能体，点击右上角「新建智能体」开始。</div>';
      return;
    }
    var html = '';
    agents.forEach(function (agent) {
      var locked = agent.lockedByDeviceId
        ? '<span class="badge warn">锁定中 · ' + esc(agent.lockedByDeviceName || agent.lockedByDeviceId) + '</span>'
        : '<span class="badge ok">可写入</span>';
      html += '<div class="list-item">' +
        '<div class="avatar" style="background:' + esc(agent.avatarColor || '#0F6CBD') + '">' + esc(agent.avatarText || '?') + '</div>' +
        '<div class="list-main"><div class="list-title">' + esc(agent.name) + ' ' + locked + '</div>' +
        '<div class="muted small">' + esc(agent.modelName || '未设置模型') + ' · UUID ' + esc(agent.uuid) + '</div></div>' +
        '<div class="list-actions"><button class="btn btn-small" data-edit-agent="' + esc(agent.uuid) + '">编辑</button>' +
        (agent.lockedByDeviceId ? '<button class="btn btn-small btn-danger" data-release-agent="' + esc(agent.uuid) + '">释放锁</button>' : '') +
        '</div></div>';
    });
    list.innerHTML = html;
  }

  function fillAgentForm(agent) {
    state.editingAgent = agent ? agent.uuid : null;
    document.getElementById('agent-form-title').textContent = agent ? '编辑智能体' : '新建智能体';
    document.getElementById('agent-uuid').value = agent ? agent.uuid : '';
    document.getElementById('agent-name').value = agent ? agent.name : '';
    document.getElementById('agent-avatar-text').value = agent ? agent.avatarText : '';
    document.getElementById('agent-avatar-color').value = agent && /^#[0-9a-fA-F]{6}$/.test(agent.avatarColor) ? agent.avatarColor : '#0F6CBD';
    document.getElementById('agent-model').value = agent ? (agent.modelName || '') : '';
    document.getElementById('agent-prompt').value = agent ? (agent.systemPrompt || '') : '';
  }

  var TYPE_LABELS = { phone: '手机', tablet: '平板', laptop: '笔记本电脑', desktop: '台式机' };

  function renderDevices() {
    var devices = (state.status && state.status.devices) || [];
    var host = document.getElementById('device-table');
    if (!devices.length) {
      host.innerHTML = '<div class="empty">暂无已配对设备。请在「多中心状态」中生成设备邀请码。</div>';
      return;
    }
    var html = '<table><thead><tr><th>设备名称</th><th>类型</th><th>IP 地址</th><th>MAC 地址</th><th>状态</th><th>写入锁</th><th>配对时间</th><th></th></tr></thead><tbody>';
    devices.forEach(function (d) {
      html += '<tr><td><strong>' + esc(d.name) + '</strong></td><td>' + esc(TYPE_LABELS[d.deviceType] || d.deviceType) + '</td><td>' + esc(d.ip) + '</td><td>' + esc(d.mac || '—') + '</td><td>' + (d.online ? '<span class="badge ok">在线</span>' : '<span class="badge muted-badge">离线</span>') + '</td><td>' + (d.lockedAgentName ? '<span class="badge warn">' + esc(d.lockedAgentName) + '</span>' : '<span class="muted">—</span>') + '</td><td>' + formatTime(d.pairedAtMs) + '</td><td><button class="btn btn-small btn-danger" data-remove-device="' + esc(d.deviceId) + '">移除</button></td></tr>';
    });
    host.innerHTML = html + '</tbody></table>';
  }

  function renderVersions() {
    var versions = ((state.status && state.status.versions) || []).slice().reverse();
    var host = document.getElementById('version-table');
    if (!versions.length) {
      host.innerHTML = '<div class="empty">暂无版本记录。</div>';
      return;
    }
    var html = '<table><thead><tr><th>时间</th><th>智能体</th><th>操作类型</th><th>操作者</th><th>摘要</th><th>状态</th><th></th></tr></thead><tbody>';
    versions.forEach(function (v) {
      var isConflict = v.opType === 'conflict';
      var statusHtml = isConflict
        ? (v.resolved ? '<span class="badge ok">已解决</span>' : '<span class="badge danger">待解决</span>')
        : '<span class="muted">—</span>';
      var actions = isConflict && !v.resolved
        ? '<button class="btn btn-small" data-diff-version="' + esc(v.versionId) + '">对比</button>'
        : '';
      html += '<tr' + (isConflict && !v.resolved ? ' class="row-conflict"' : '') + '><td>' + formatTime(v.createdAtMs) + '</td><td>' + esc(v.agentName) + '</td><td>' + opBadge(v.opType) + '</td><td>' + esc(v.actor) + '</td><td class="cell-summary">' + esc(v.summary || '—') + '</td><td>' + statusHtml + '</td><td>' + actions + '</td></tr>';
    });
    host.innerHTML = html + '</tbody></table>';
  }

  var SYNC_LABELS = { synced: '已同步', syncing: '同步中', offline: '离线' };

  function renderHubs() {
    var hubs = (state.status && state.status.hubs) || [];
    var host = document.getElementById('hub-table');
    if (!hubs.length) {
      host.innerHTML = '<div class="empty">暂无中心信息。</div>';
      return;
    }
    var html = '<table><thead><tr><th>中心名称</th><th>中心 ID</th><th>地址</th><th>角色</th><th>连接</th><th>同步状态</th><th>延迟</th><th></th></tr></thead><tbody>';
    hubs.forEach(function (h) {
      var role = h.isPrimary
        ? '<span class="badge info">主中心</span>'
        : (h.isSelf ? '<span class="badge">本机</span>' : '<span class="badge muted-badge">次中心</span>');
      var syncClass = h.syncStatus === 'synced' ? 'ok' : (h.syncStatus === 'syncing' ? 'warn' : 'muted-badge');
      html += '<tr><td><strong>' + esc(h.name) + '</strong>' + (h.isSelf ? ' <span class="badge">本机</span>' : '') + '</td><td class="mono">' + esc(h.hubId) + '</td><td>' + esc(h.ip) + ':' + esc(h.port) + '</td><td>' + role + '</td><td>' + (h.connected ? '<span class="badge ok">已连接</span>' : '<span class="badge muted-badge">未连接</span>') + '</td><td><span class="badge ' + syncClass + '">' + esc(SYNC_LABELS[h.syncStatus] || h.syncStatus) + '</span></td><td>' + (h.isSelf ? '<span class="muted">—</span>' : esc(h.latencyMs) + ' ms') + '</td><td>' + (!h.isPrimary ? '<button class="btn btn-small" data-primary-hub="' + esc(h.hubId) + '">设为主中心</button>' : '') + '</td></tr>';
    });
    host.innerHTML = html + '</tbody></table>';
  }

  function renderInvite() {
    var panel = document.getElementById('invite-panel');
    if (!state.invite) { panel.className = 'invite-panel hidden'; return; }
    var data = state.invite;
    var seconds = Math.max(0, Math.round((data.expiresAtMs - Date.now()) / 1000));
    panel.className = 'invite-panel';
    panel.innerHTML = '<div class="invite-qr">' + data.qrSvg + '</div>' +
      '<div class="invite-main"><div class="muted small">' + (data.kind === 'hub' ? '中心配对码' : '设备邀请码') + '（' + seconds + ' 秒内有效）</div>' +
      '<div class="invite-code">' + esc(data.code) + '</div>' +
      '<div class="muted small">在 Omini Chat 中扫描二维码，或输入此配对码完成配对。</div></div>';
  }

  function openDiff(versionId) {
    var version = (state.status.versions || []).filter(function (v) { return v.versionId === versionId; })[0];
    if (!version) return;
    state.diffVersion = versionId;
    var card = document.getElementById('diff-card');
    card.classList.remove('hidden');
    document.getElementById('diff-title').textContent = '版本冲突对比 · ' + version.agentName;
    document.getElementById('diff-local').textContent = version.localContent || '（空）';
    document.getElementById('diff-remote').textContent = version.remoteContent || '（空）';
    document.getElementById('diff-actions').innerHTML =
      '<button class="btn btn-primary" data-resolve="local">采用本地版本</button>' +
      '<button class="btn" data-resolve="remote">采用远端版本</button>';
    if (card.scrollIntoView) card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
  }

  function renderTab() {
    if (state.tab === 'agents') renderAgents();
    else if (state.tab === 'devices') renderDevices();
    else if (state.tab === 'versions') renderVersions();
    else if (state.tab === 'hubs') renderHubs();
  }

  function refresh() {
    return api('/api/chatnet/v1/status').then(function (data) {
      state.status = data;
      renderTop();
      renderTab();
      if (state.invite && state.invite.expiresAtMs <= Date.now()) { state.invite = null; renderInvite(); }
    }).catch(function () {
      var pill = document.getElementById('run-pill');
      pill.textContent = '连接中断';
      pill.className = 'pill pill-off';
    });
  }

  document.getElementById('sidebar').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-tab]');
    if (!btn) return;
    state.tab = btn.getAttribute('data-tab');
    Array.prototype.forEach.call(document.querySelectorAll('.nav-item'), function (item) {
      item.classList.toggle('active', item === btn);
    });
    Array.prototype.forEach.call(document.querySelectorAll('.tab'), function (sec) {
      sec.classList.toggle('active', sec.id === 'tab-' + state.tab);
    });
  });

  document.getElementById('agent-new').addEventListener('click', function () { fillAgentForm(null); });
  document.getElementById('agent-cancel').addEventListener('click', function () { fillAgentForm(null); });

  document.getElementById('agent-list').addEventListener('click', function (ev) {
    var editBtn = ev.target.closest('[data-edit-agent]');
    if (editBtn) {
      var uuid = editBtn.getAttribute('data-edit-agent');
      var agent = (state.status.agents || []).filter(function (a) { return a.uuid === uuid; })[0];
      if (agent) fillAgentForm(agent);
      return;
    }
    var releaseBtn = ev.target.closest('[data-release-agent]');
    if (releaseBtn) {
      api('/api/chatnet/v1/unlock', 'POST', { agentUuid: releaseBtn.getAttribute('data-release-agent') })
        .then(function () { toast('已释放写入锁'); return refresh(); })
        .catch(function (err) { toast(err.message, 'error'); });
    }
  });

  document.getElementById('agent-form').addEventListener('submit', function (ev) {
    ev.preventDefault();
    var uuid = document.getElementById('agent-uuid').value;
    var payload = {
      name: document.getElementById('agent-name').value.trim(),
      avatarText: document.getElementById('agent-avatar-text').value.trim(),
      avatarColor: document.getElementById('agent-avatar-color').value,
      modelName: document.getElementById('agent-model').value.trim(),
      systemPrompt: document.getElementById('agent-prompt').value
    };
    if (!payload.name) { toast('请输入智能体名称', 'error'); return; }
    var request = uuid
      ? api('/api/chatnet/v1/agents', 'PUT', Object.assign({ uuid: uuid }, payload))
      : api('/api/chatnet/v1/agents', 'POST', payload);
    request.then(function (agent) {
      toast(uuid ? '智能体已更新' : '智能体已创建');
      fillAgentForm(uuid ? agent : null);
      return refresh();
    }).catch(function (err) { toast(err.message, 'error'); });
  });

  document.getElementById('device-table').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-remove-device]');
    if (!btn) return;
    api('/api/chatnet/v1/devices/' + encodeURIComponent(btn.getAttribute('data-remove-device')), 'DELETE')
      .then(function () { toast('设备已移除'); return refresh(); })
      .catch(function (err) { toast(err.message, 'error'); });
  });

  document.getElementById('version-table').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-diff-version]');
    if (!btn) return;
    openDiff(btn.getAttribute('data-diff-version'));
  });

  document.getElementById('diff-actions').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-resolve]');
    if (!btn || !state.diffVersion) return;
    api('/api/chatnet/v1/versions/resolve', 'POST', { versionId: state.diffVersion, strategy: btn.getAttribute('data-resolve') })
      .then(function () {
        toast('冲突已解决，并已追加新版本');
        document.getElementById('diff-card').classList.add('hidden');
        state.diffVersion = null;
        return refresh();
      })
      .catch(function (err) { toast(err.message, 'error'); });
  });

  document.getElementById('diff-close').addEventListener('click', function () {
    document.getElementById('diff-card').classList.add('hidden');
    state.diffVersion = null;
  });

  document.getElementById('hub-table').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-primary-hub]');
    if (!btn) return;
    api('/api/chatnet/v1/hubs/primary', 'POST', { hubId: btn.getAttribute('data-primary-hub') })
      .then(function () { toast('已切换主中心'); return refresh(); })
      .catch(function (err) { toast(err.message, 'error'); });
  });

  function createInvite(kind) {
    api('/api/chatnet/v1/invites', 'POST', { kind: kind }).then(function (invite) {
      state.invite = invite;
      renderInvite();
      clearInterval(createInvite._timer);
      createInvite._timer = setInterval(function () {
        if (!state.invite) { clearInterval(createInvite._timer); return; }
        if (state.invite.expiresAtMs <= Date.now()) {
          state.invite = null;
          renderInvite();
          clearInterval(createInvite._timer);
          return;
        }
        renderInvite();
      }, 1000);
    }).catch(function (err) { toast(err.message, 'error'); });
  }

  document.getElementById('invite-device').addEventListener('click', function () { createInvite('device'); });
  document.getElementById('invite-hub').addEventListener('click', function () { createInvite('hub'); });
  document.getElementById('scan-hubs').addEventListener('click', function () {
    api('/api/chatnet/v1/hubs/scan', 'POST', {})
      .then(function () { toast('已扫描局域网中心'); return refresh(); })
      .catch(function (err) { toast(err.message, 'error'); });
  });

  document.getElementById('hub-pair-form').addEventListener('submit', function (ev) {
    ev.preventDefault();
    api('/api/chatnet/v1/hubs/pair', 'POST', {
      ip: document.getElementById('hub-ip').value.trim(),
      port: Number(document.getElementById('hub-port').value),
      code: document.getElementById('hub-code').value.trim()
    }).then(function (peer) {
      toast('已配对中心：' + peer.name);
      return refresh();
    }).catch(function (err) { toast(err.message, 'error'); });
  });

  fillAgentForm(null);
  refresh();
  setInterval(refresh, 3000);
})();
</script>
</body>
</html>
"##;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "omini-orion-chatnet-test-{label}-{}",
            Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    async fn http_get(port: u16, path: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/html, application/json\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut buffer = Vec::new();
        stream.read_to_end(&mut buffer).await.unwrap();
        split_http_response(&buffer)
    }

    #[test]
    fn sqlcipher_roundtrip_is_encrypted() {
        let dir = temp_test_dir("sqlcipher");
        let store = ChatStore::open(&dir).unwrap();

        // Storage layout: media directories and a 64-hex workspace key.
        assert!(dir.join("File").join("Pictures").is_dir());
        assert!(dir.join("File").join("Audio").is_dir());
        let key = store.workspace_key().to_string();
        assert_eq!(key.len(), 64);
        assert!(key.chars().all(|ch| ch.is_ascii_hexdigit()));
        let key_file = dir.join(KEY_FILE_NAME);
        assert_eq!(std::fs::read_to_string(&key_file).unwrap().trim(), key);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&key_file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let agent = store
            .insert_agent("Coder", "C", "#0F6CBD", Some("You are helpful"), Some("gpt-4o"))
            .unwrap();
        let version = store
            .append_version(VersionCommit {
                agent_uuid: agent.uuid.clone(),
                op_type: "create".into(),
                summary: Some("Initial prompt".into()),
                local_content: Some("hello secret".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(version.op_type, "create");

        // Flush the WAL so the main database file holds the encrypted pages.
        {
            let inner = store.lock_inner();
            inner
                .conn
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .unwrap();
        }
        drop(store);

        let db_path = dir.join(DB_FILE_NAME);
        let bytes = std::fs::read(&db_path).unwrap();
        assert!(bytes.len() >= 16);
        assert!(
            !bytes.starts_with(b"SQLite format 3"),
            "database file must not contain a plaintext SQLite header"
        );

        // Opening the encrypted file with a plain SQLite connection must fail.
        let plain = Connection::open(&db_path).unwrap();
        assert!(
            plain
                .query_row("SELECT count(*) FROM sqlite_master", [], |row| row
                    .get::<_, i64>(0))
                .is_err(),
            "plain SQLite must not be able to read the encrypted database"
        );

        // Re-opening with the workspace key reads the data back.
        let reopened = ChatStore::open(&dir).unwrap();
        let agents = reopened.list_agents().unwrap();
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].name, "Coder");
        assert_eq!(agents[0].uuid, agent.uuid);
        assert_eq!(agents[0].system_prompt, "You are helpful");
        let versions = reopened.list_versions(Some(&agent.uuid)).unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].local_content.as_deref(), Some("hello secret"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lock_mutex_rejects_second_device_and_expires() {
        let dir = temp_test_dir("locks");
        let store = ChatStore::open(&dir).unwrap();
        let agent = store.insert_agent("Planner", "", "", None, None).unwrap();
        assert_eq!(agent.avatar_text, "P");

        // First device acquires the lease.
        let first = store
            .acquire_lock(&agent.uuid, "dev-a", "iPhone 16 Pro", Some(30_000))
            .unwrap();
        match first {
            LockOutcome::Granted(lock) => assert_eq!(lock.device_id, "dev-a"),
            LockOutcome::Busy(_) => panic!("first device must acquire the lock"),
        }

        // A second device is rejected while the lease is active.
        let second = store
            .acquire_lock(&agent.uuid, "dev-b", "MacBook Pro", Some(30_000))
            .unwrap();
        match second {
            LockOutcome::Busy(lock) => {
                assert_eq!(lock.device_id, "dev-a");
                assert_eq!(lock.device_name, "iPhone 16 Pro");
            }
            LockOutcome::Granted(_) => panic!("second device must be rejected"),
        }

        // The same device may renew its lease.
        assert!(matches!(
            store
                .acquire_lock(&agent.uuid, "dev-a", "iPhone 16 Pro", Some(30_000))
                .unwrap(),
            LockOutcome::Granted(_)
        ));

        // The agent row reflects the lock holder for UI snapshots.
        let listed = store.list_agents().unwrap();
        assert_eq!(listed[0].locked_by_device_id.as_deref(), Some("dev-a"));
        assert_eq!(listed[0].locked_by_device_name.as_deref(), Some("iPhone 16 Pro"));
        assert!(listed[0].lock_expires_at_ms.is_some());

        // Device listing reports which agent a device currently locks.
        store
            .upsert_device(&ChatDevice {
                device_id: "dev-a".into(),
                name: "iPhone 16 Pro".into(),
                device_type: "phone".into(),
                ip: "192.168.1.10".into(),
                mac: "AA:BB:CC:DD:EE:FF".into(),
                online: true,
                locked_agent_name: None,
                paired_at_ms: now_ms(),
            })
            .unwrap();
        let devices = store.list_devices().unwrap();
        assert_eq!(devices[0].locked_agent_name.as_deref(), Some("Planner"));

        // Force the lease into the past: the stale lock auto-expires.
        {
            let mut inner = store.lock_inner();
            let lock = inner.locks.get_mut(&agent.uuid).unwrap();
            lock.expires_at_ms = now_ms() - 1;
        }
        let third = store
            .acquire_lock(&agent.uuid, "dev-b", "MacBook Pro", None)
            .unwrap();
        match third {
            LockOutcome::Granted(lock) => {
                assert_eq!(lock.device_id, "dev-b");
                assert!(lock.expires_at_ms > now_ms());
            }
            LockOutcome::Busy(_) => panic!("expired lease must be released automatically"),
        }

        // Only the holder (or a forced release) can unlock.
        assert!(!store.release_lock(&agent.uuid, Some("dev-a")).unwrap());
        assert!(store.release_lock(&agent.uuid, Some("dev-b")).unwrap());
        assert!(!store.release_lock(&agent.uuid, None).unwrap());

        let listed = store.list_agents().unwrap();
        assert!(listed[0].locked_by_device_id.is_none());
        assert!(listed[0].lock_expires_at_ms.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_only_versions_and_conflict_resolution() {
        let dir = temp_test_dir("versions");
        let store = ChatStore::open(&dir).unwrap();
        let agent = store.insert_agent("Writer", "W", "#0F6CBD", None, None).unwrap();

        // First version: create, no parent.
        let v1 = store
            .append_version(VersionCommit {
                agent_uuid: agent.uuid.clone(),
                op_type: "create".into(),
                actor: Some("client:iPhone 16 Pro".into()),
                summary: Some("Initial prompt".into()),
                local_content: Some("v1 content".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(v1.op_type, "create");
        assert!(v1.parent_id.is_none());

        // Matching parent: appends a modify version.
        let v2 = store
            .append_version(VersionCommit {
                agent_uuid: agent.uuid.clone(),
                parent_id: Some(v1.version_id.clone()),
                op_type: "modify".into(),
                actor: Some("client:MacBook Pro".into()),
                summary: Some("Edit from laptop".into()),
                local_content: Some("v2 content".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(v2.op_type, "modify");
        assert_eq!(v2.parent_id.as_deref(), Some(v1.version_id.as_str()));

        // Stale parent: records a conflict row instead of mutating history.
        let conflict = store
            .append_version(VersionCommit {
                agent_uuid: agent.uuid.clone(),
                parent_id: Some(v1.version_id.clone()),
                op_type: "modify".into(),
                actor: Some("client:iPhone 16 Pro".into()),
                summary: Some("Concurrent edit".into()),
                local_content: Some("iphone edit".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(conflict.op_type, "conflict");
        assert!(!conflict.resolved);
        assert_eq!(conflict.local_content.as_deref(), Some("iphone edit"));
        assert_eq!(conflict.remote_content.as_deref(), Some("v2 content"));

        // Earlier versions are untouched (append-only).
        let history = store.list_versions(Some(&agent.uuid)).unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].local_content.as_deref(), Some("v1 content"));
        assert_eq!(history[1].local_content.as_deref(), Some("v2 content"));

        // Strategy "local": appends a new modify version and flags the conflict resolved.
        let resolved = store
            .resolve_conflict(&conflict.version_id, "local", None, None)
            .unwrap();
        assert_eq!(resolved.op_type, "modify");
        assert_eq!(resolved.local_content.as_deref(), Some("iphone edit"));
        assert_eq!(resolved.parent_id.as_deref(), Some(conflict.version_id.as_str()));
        let history = store.list_versions(Some(&agent.uuid)).unwrap();
        assert_eq!(history.len(), 4);
        assert!(
            history
                .iter()
                .find(|v| v.version_id == conflict.version_id)
                .unwrap()
                .resolved
        );
        assert_eq!(history[2].local_content.as_deref(), Some("iphone edit"));

        // Strategy "ai" with merged content: appends an ai_revision version.
        let conflict2 = store
            .append_version(VersionCommit {
                agent_uuid: agent.uuid.clone(),
                parent_id: Some(v1.version_id.clone()),
                op_type: "modify".into(),
                local_content: Some("stale edit".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(conflict2.op_type, "conflict");
        let ai = store
            .resolve_conflict(
                &conflict2.version_id,
                "ai",
                Some("merged content"),
                Some("AI merge"),
            )
            .unwrap();
        assert_eq!(ai.op_type, "ai_revision");
        assert_eq!(ai.local_content.as_deref(), Some("merged content"));
        assert_eq!(ai.summary, "AI merge");
        assert_eq!(ai.actor, "ai:mcp");

        // Strategy "remote": appends a modify version with the remote content.
        let conflict3 = store
            .append_version(VersionCommit {
                agent_uuid: agent.uuid.clone(),
                parent_id: Some(v1.version_id.clone()),
                op_type: "modify".into(),
                local_content: Some("mine".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(conflict3.remote_content.as_deref(), Some("merged content"));
        let remote = store
            .resolve_conflict(&conflict3.version_id, "remote", None, None)
            .unwrap();
        assert_eq!(remote.op_type, "modify");
        assert_eq!(remote.local_content.as_deref(), Some("merged content"));

        // Unknown strategies and non-conflict versions are rejected.
        assert!(store.resolve_conflict(&v1.version_id, "local", None, None).is_err());
        let conflict4 = store
            .append_version(VersionCommit {
                agent_uuid: agent.uuid.clone(),
                parent_id: Some(v1.version_id.clone()),
                op_type: "modify".into(),
                ..Default::default()
            })
            .unwrap();
        assert!(store.resolve_conflict(&conflict4.version_id, "bogus", None, None).is_err());
        // Resolving twice is rejected.
        store
            .resolve_conflict(&conflict4.version_id, "local", None, None)
            .unwrap();
        assert!(store.resolve_conflict(&conflict4.version_id, "local", None, None).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn web_console_serves_fluent2_html() {
        let dir = temp_test_dir("console");
        let state = Arc::new(HubState::open(dir.clone()).unwrap());
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        state.port.store(port, Ordering::Relaxed);
        state.store.ensure_self_hub(port, "127.0.0.1").unwrap();

        let router = build_router(state.clone());
        let server = tokio::spawn(async move {
            let service = router.into_make_service_with_connect_info::<SocketAddr>();
            let _ = axum::serve(listener, service).await;
        });

        // GET / returns the Fluent 2 console in Simplified Chinese.
        let (code, body) = http_get(port, "/").await;
        assert_eq!(code, 200);
        assert!(body.contains("Omini Chat Net"));
        assert!(body.contains("网页控制台"));
        assert!(body.contains("#0F6CBD"));
        assert!(body.contains("智能体配置"));
        assert!(body.contains("设备管理"));
        assert!(body.contains("版本与冲突"));
        assert!(body.contains("多中心状态"));
        assert!(body.contains("Powered by Omini Net"));
        assert!(body.contains("<svg"));
        assert!(!body.contains("http://cdn"));
        assert!(!body.contains("https://fonts"));

        // GET /api/chatnet/v1/status returns the CamelCase IPC contract.
        let (code, body) = http_get(port, "/api/chatnet/v1/status").await;
        assert_eq!(code, 200);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["running"], true);
        assert_eq!(value["broadcastName"], "Omini Chat Net");
        assert_eq!(value["dbEncrypted"], true);
        assert_eq!(value["port"], port);
        assert!(
            value["consoleUrl"]
                .as_str()
                .unwrap()
                .starts_with("http://127.0.0.1:")
        );
        assert!(value["agents"].is_array());
        assert!(value["versions"].is_array());
        assert!(value["hubs"].is_array());
        let hubs = value["hubs"].as_array().unwrap();
        assert!(
            hubs.iter()
                .any(|hub| hub["isSelf"] == true && hub["isPrimary"] == true)
        );

        // Agents can be created over the REST API used by the console.
        let create_body = json!({
            "name": "助手",
            "avatarText": "助",
            "avatarColor": "#0F6CBD",
            "systemPrompt": "你是助手",
            "modelName": "gpt-4o"
        });
        let addr = format!("127.0.0.1:{port}");
        let stream = TcpStream::connect(&addr).await.unwrap();
        let (mut reader, mut writer) = stream.into_split();
        let payload = create_body.to_string();
        let request = format!(
            "POST /api/chatnet/v1/agents HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        writer.write_all(request.as_bytes()).await.unwrap();
        let mut buffer = Vec::new();
        reader.read_to_end(&mut buffer).await.unwrap();
        let (code, body) = split_http_response(&buffer);
        assert_eq!(code, 201, "unexpected agent create response: {body}");
        let agent: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(agent["name"], "助手");
        assert!(agent["uuid"].as_str().unwrap().len() >= 32);

        server.abort();
        let _ = server.await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}

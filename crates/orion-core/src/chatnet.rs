/*
 * Copyright (c) 2026-2027 iCerya
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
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

use axum::extract::{ConnectInfo, Path as AxumPath, Query, Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    CONTENT_TYPE,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use base64::Engine as _;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Deserializer, Serialize};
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
pub const DEFAULT_CONSOLE_PORT: u16 = 9501;

/// Backwards-compatible alias for [`DEFAULT_CONSOLE_PORT`].
pub const DEFAULT_PORT: u16 = DEFAULT_CONSOLE_PORT;

/// Default HTTP port of the companion Omini Chat web client.
pub const DEFAULT_CHAT_PORT: u16 = 9500;

/// Device id used by the hub itself when it briefly locks an agent to persist a
/// web chat turn.
const HUB_CHAT_DEVICE_ID: &str = "hub:local";
const HUB_CHAT_DEVICE_NAME: &str = "Omini Chat Web";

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
const AVATAR_ROUTE_PREFIX: &str = "/api/chatnet/v1/avatars/";
const AVATAR_STORAGE_PREFIX: &str = "avatars/";
const MAX_AVATAR_BYTES: usize = 8 * 1024 * 1024;
const ASSET_ROUTE_PREFIX: &str = "/api/chatnet/v1/assets/";
const ATTACHMENT_ROUTE_PREFIX: &str = "/api/chatnet/v1/attachments/";
/// Message attachments live next to the picture assets under `File/Pictures/attachments/`.
const ATTACHMENT_STORAGE_DIR: &str = "attachments";
const MAX_ATTACHMENT_BYTES: usize = 16 * 1024 * 1024;
/// Picture asset folders accepted by the generic asset upload/serve endpoints.
const ASSET_KINDS: [&str; 3] = ["avatars", "backgrounds", "appearances"];

const DEVICE_COLUMNS: &str =
    "device_id, name, device_type, ip, mac, online, NULL, paired_at_ms";
const AGENT_COLUMNS: &str = "uuid, name, avatar_text, avatar_color, system_prompt, model_name, \
     locked_by_device_id, locked_by_device_name, lock_expires_at_ms, created_at_ms, \
     description, avatar_image, provider_id, model_id";
const VERSION_COLUMNS: &str = "version_id, parent_id, agent_uuid, agent_name, op_type, actor, \
     summary, local_content, remote_content, resolved, created_at_ms";
const HUB_COLUMNS: &str =
    "hub_id, name, ip, port, is_self, is_primary, connected, sync_status, latency_ms";
const CONVERSATION_COLUMNS: &str =
    "id, agent_uuid, title, created_at_ms, updated_at_ms, pinned";
const MESSAGE_COLUMNS: &str = "id, conversation_id, role, content, model_name, created_at_ms, \
     active_index, variants_json, attachments_json, updated_at_ms";
const MEMORY_COLUMNS: &str = "id, agent_uuid, content, category, importance, pinned, \
     source_conversation_id, created_at_ms, updated_at_ms";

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
    /// Character / roleplay description shown on the chat welcome screen.
    pub description: String,
    /// Image avatar URL path (`/api/chatnet/v1/avatars/<file>`) or data URL.
    pub avatar_image: Option<String>,
    /// Linked chat provider row id (see [`ChatProviderConfig`]).
    pub provider_id: Option<String>,
    /// Linked chat model row id (see [`ChatModelConfig`]).
    pub model_id: Option<String>,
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
    pub console_url: Option<String>, // e.g. "http://127.0.0.1:9501/" when running
    pub chat_url: Option<String>,    // e.g. "http://127.0.0.1:9500/" when running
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

/// A chat conversation owned by an agent (SQLCipher `chat_conversations` table).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatConversation {
    pub id: String,
    pub agent_uuid: String,
    pub title: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    /// Pinned conversations sort before unpinned ones.
    pub pinned: bool,
}

/// A file attached to a chat message. `url` points at the attachment route.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessageAttachment {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub size: u64,
    pub url: String,
}

/// One revision of a message's content. User messages and assistant messages
/// keep every prior revision so switching variants never loses history.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessageVariant {
    pub id: String,
    pub content: String,
    pub model_name: Option<String>,
    pub created_at_ms: u64,
}

/// One chat message inside a conversation (SQLCipher `chat_messages` table).
/// `content` mirrors the active variant for convenience; `active_index` selects
/// which entry of `variants` is current.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub conversation_id: String,
    pub role: String, // "user" | "assistant" | "system"
    pub content: String,
    pub active_index: usize,
    pub variants: Vec<MessageVariant>,
    pub attachments: Vec<MessageAttachment>,
    pub model_name: Option<String>,
    pub created_at_ms: u64,
}

impl ChatMessage {
    /// Content of the currently selected variant (falls back to `content`).
    pub fn active_content(&self) -> String {
        self.variants
            .get(self.active_index)
            .map(|variant| variant.content.clone())
            .unwrap_or_else(|| self.content.clone())
    }
}

/// Legacy single-provider OpenAI-compatible configuration stored in
/// `chat_provider_config`. New multi-provider setups use [`ChatProviderConfig`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyProviderConfig {
    pub base_url: String,
    pub api_key: String,
    pub default_model: String,
    pub temperature: f32,
}

/// One model configured under a provider (`chat_models` table).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatModelConfig {
    pub id: String,
    pub provider_id: String,
    pub model_id: String,
    pub display_name: String,
    pub context_length: Option<u32>,
    pub temperature: f64,
    pub enabled: bool,
    pub created_at_ms: u64,
}

/// A configured model provider with nested models (`chat_providers` table).
/// The raw API key never leaves the store in this view; only a masked preview.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatProviderConfig {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub base_url: String,
    pub has_api_key: bool,
    pub api_key_preview: String,
    pub enabled: bool,
    pub sync_to_devices: bool,
    pub models: Vec<ChatModelConfig>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Provider export used by device/hub sync (`GET /providers/export-sync`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatProviderExport {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub base_url: String,
    pub api_key: String,
    pub enabled: bool,
    pub sync_to_devices: bool,
    pub models: Vec<ChatModelConfig>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// One entry of an agent's relationship map. `affix` is a free-form custom
/// prefix/suffix label (e.g. "「搭档」" or "青梅竹马").
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RelationshipItem {
    pub id: String,
    pub target_name: String,
    pub affix: String,
    pub description: String,
}

/// Basic generation settings of an agent (`AgentFullConfig.basic`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentBasicConfig {
    pub temperature: f64,
    pub top_p: f64,
    pub top_e: Option<f64>,
    /// `None` means unlimited context; the UI exposes this through a switch.
    pub context_count: Option<u32>,
    /// `"off" | "low" | "medium" | "high" | "max"`.
    pub reasoning_effort: String,
    pub max_tokens: Option<u32>,
    pub stream: bool,
    pub chat_background_landscape: Option<String>,
    pub chat_background_portrait: Option<String>,
}

impl Default for AgentBasicConfig {
    fn default() -> Self {
        Self {
            temperature: 0.7,
            top_p: 1.0,
            top_e: None,
            context_count: None,
            reasoning_effort: "off".to_string(),
            max_tokens: None,
            stream: true,
            chat_background_landscape: None,
            chat_background_portrait: None,
        }
    }
}

/// One example user/assistant exchange in the character design.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExampleDialoguePair {
    pub id: String,
    pub user: String,
    pub assistant: String,
}

/// Legacy databases stored `character.exampleDialogues` as a plain string. Any
/// non-array value (including that legacy string) deserializes to an empty vec so
/// old configs keep loading cleanly.
fn deserialize_example_dialogues<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<ExampleDialoguePair>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    match value {
        Value::Array(_) => serde_json::from_value(value).map_err(serde::de::Error::custom),
        _ => Ok(Vec::new()),
    }
}

/// One custom entry of the user profile (`prefix: value` pairs).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomProfileField {
    pub id: String,
    pub prefix: String,
    pub value: String,
}

/// The user profile an agent uses to address and understand its user
/// (`AgentFullConfig.character.userProfile`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UserProfileConfig {
    pub call_me: String,
    pub gender: String,
    pub pronouns: String,
    pub occupation: String,
    pub location: String,
    pub custom_fields: Vec<CustomProfileField>,
}

/// Character design fields of an agent (`AgentFullConfig.character`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentCharacterConfig {
    pub basic_setting: String,
    pub appearance_text: String,
    /// Uploaded image URLs under `/api/chatnet/v1/assets/appearances/...`.
    pub appearance_images: Vec<String>,
    pub personality: String,
    pub speech_style: String,
    #[serde(default, deserialize_with = "deserialize_example_dialogues")]
    pub example_dialogues: Vec<ExampleDialoguePair>,
    pub relationships: Vec<RelationshipItem>,
    pub user_profile: UserProfileConfig,
}

/// System prompt settings of an agent (`AgentFullConfig.prompt`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentPromptConfig {
    pub system_prompt: String,
    pub inject_datetime: bool,
}

/// Memory extraction settings of an agent (`AgentFullConfig.memory`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentMemoryConfig {
    pub enabled: bool,
    /// Extract new memories automatically after each chat turn.
    pub auto_extract: bool,
    pub extract_model_id: String,
    pub max_memories: u32,
    /// Only memories at or above this importance (1..=5) are extracted/injected.
    pub min_importance: u32,
    /// `"system" | "user_message" | "off"`.
    pub inject_mode: String,
    pub extract_prompt: String,
}

impl Default for AgentMemoryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_extract: false,
            extract_model_id: String::new(),
            max_memories: 20,
            min_importance: 1,
            inject_mode: "system".to_string(),
            extract_prompt: String::new(),
        }
    }
}

/// Toggles for the built-in local tools (`AgentFullConfig.localTools`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentLocalToolsConfig {
    pub calculator: bool,
    pub ask_user: bool,
    pub query_location: bool,
    pub query_time: bool,
    pub query_clipboard: bool,
}

/// Extra request body/headers merged into provider requests.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentCustomRequestConfig {
    pub extra_body_json: String,
    pub extra_headers_json: String,
}

/// One regex post-processing rule (`AgentFullConfig.regex.rules`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RegexRule {
    pub id: String,
    pub name: String,
    pub pattern: String,
    pub replacement: String,
    /// `"user" | "assistant" | "both"`.
    pub scope: String,
    /// `"visual_only" | "replace_only" | "both"`.
    pub mode: String,
    pub enabled: bool,
}

impl Default for RegexRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            pattern: String::new(),
            replacement: String::new(),
            scope: "both".to_string(),
            mode: "visual_only".to_string(),
            enabled: true,
        }
    }
}

/// Regex settings of an agent (`AgentFullConfig.regex`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentRegexConfig {
    pub enabled: bool,
    pub rules: Vec<RegexRule>,
}

/// Full extended configuration of an agent, persisted as JSON in
/// `agents.config_json` and exchanged through
/// `GET / PUT /api/chatnet/v1/agents/{uuid}/config`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentFullConfig {
    pub basic: AgentBasicConfig,
    pub character: AgentCharacterConfig,
    pub prompt: AgentPromptConfig,
    pub memory: AgentMemoryConfig,
    pub local_tools: AgentLocalToolsConfig,
    pub custom_request: AgentCustomRequestConfig,
    pub regex: AgentRegexConfig,
}

impl Default for AgentFullConfig {
    fn default() -> Self {
        Self {
            basic: AgentBasicConfig::default(),
            character: AgentCharacterConfig::default(),
            prompt: AgentPromptConfig::default(),
            memory: AgentMemoryConfig::default(),
            local_tools: AgentLocalToolsConfig::default(),
            custom_request: AgentCustomRequestConfig::default(),
            regex: AgentRegexConfig::default(),
        }
    }
}

/// One long-term memory entry of an agent (`chat_agent_memories` table).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAgentMemory {
    pub id: String,
    pub agent_uuid: String,
    pub content: String,
    pub category: String,
    pub importance: u32,
    pub pinned: bool,
    pub source_conversation_id: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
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

fn normalize_optional_id(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Partial update for [`ChatStore::update_agent_full`]. `None` keeps the stored
/// value; `Some(None)` clears an optional field.
#[derive(Debug, Clone)]
pub struct AgentUpdate {
    pub uuid: String,
    pub name: String,
    pub avatar_text: Option<String>,
    pub avatar_color: Option<String>,
    pub system_prompt: Option<String>,
    pub model_name: Option<String>,
    pub description: Option<String>,
    pub avatar_image: Option<Option<String>>,
    pub provider_id: Option<Option<String>>,
    pub model_id: Option<Option<String>>,
}

/// Validates an avatar file name (direct child of the avatars directory only).
fn sanitize_avatar_filename(name: &str) -> Option<&str> {
    if name.is_empty() || name.len() > 128 || name.starts_with('.') {
        return None;
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        return None;
    }
    let ext = name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase())?;
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        Some(name)
    } else {
        None
    }
}

fn avatar_content_type(filename: &str) -> &'static str {
    match filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/png",
    }
}

/// Converts a public avatar value (`/api/chatnet/v1/avatars/<file>`) back to the
/// relative storage path (`avatars/<file>`). Data URLs pass through unchanged.
fn stored_avatar_value(public: Option<&str>) -> Option<String> {
    let value = public?.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(file) = value.strip_prefix(AVATAR_ROUTE_PREFIX) {
        if sanitize_avatar_filename(file).is_some() {
            return Some(format!("{AVATAR_STORAGE_PREFIX}{file}"));
        }
        return None;
    }
    if value.starts_with(AVATAR_STORAGE_PREFIX) {
        return Some(value.to_string());
    }
    Some(value.to_string())
}

/// Decodes any base64 `data:<mime>;base64,<payload>` URL into `(mime, bytes)`.
/// Used for chat attachments, which are not limited to images.
fn decode_attachment_data_url(data_url: &str) -> Result<(String, Vec<u8>)> {
    let trimmed = data_url.trim();
    let rest = trimmed
        .strip_prefix("data:")
        .ok_or_else(|| OrionError::InvalidInput("attachment must be a data URL".into()))?;
    let (meta, payload) = rest
        .split_once(',')
        .ok_or_else(|| OrionError::InvalidInput("attachment data URL is malformed".into()))?;
    let mut parts = meta.split(';');
    let mime = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let is_base64 = parts.any(|part| part.eq_ignore_ascii_case("base64"));
    if !is_base64 {
        return Err(OrionError::InvalidInput(
            "attachment data URL must be base64 encoded".into(),
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|err| OrionError::InvalidInput(format!("invalid attachment data: {err}")))?;
    if bytes.is_empty() {
        return Err(OrionError::InvalidInput("attachment is empty".into()));
    }
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(OrionError::InvalidInput(
            "attachment exceeds the 16 MB limit".into(),
        ));
    }
    Ok((
        if mime.is_empty() {
            "application/octet-stream".to_string()
        } else {
            mime
        },
        bytes,
    ))
}

/// Maps a MIME type to a safe lowercase file extension.
fn extension_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/markdown" => "md",
        "text/csv" => "csv",
        "text/html" => "html",
        "application/json" => "json",
        "application/zip" => "zip",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        _ => "bin",
    }
}

/// Maps an attachment file extension to its serving Content-Type.
fn attachment_content_type(filename: &str) -> &'static str {
    match filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("pdf") => "application/pdf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("md") => "text/markdown; charset=utf-8",
        Some("csv") => "text/csv; charset=utf-8",
        Some("html") => "text/html; charset=utf-8",
        Some("json") => "application/json",
        Some("zip") => "application/zip",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        _ => "application/octet-stream",
    }
}

/// Validates an attachment file name (direct child of the attachments directory).
fn sanitize_attachment_filename(name: &str) -> Option<&str> {
    if name.is_empty() || name.len() > 160 || name.starts_with('.') {
        return None;
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        return None;
    }
    let ext = name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase())?;
    if !ext.is_empty() && ext.len() <= 16 && ext.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        Some(name)
    } else {
        None
    }
}

/// Decodes a base64 `data:image/...` URL into `(extension, bytes)`. Shared by
/// avatar and picture-asset uploads.
fn decode_image_data_url(data_url: &str) -> Result<(String, Vec<u8>)> {
    let trimmed = data_url.trim();
    let rest = trimmed.strip_prefix("data:").ok_or_else(|| {
        OrionError::InvalidInput("image must be a data:image/... URL".into())
    })?;
    let (meta, payload) = rest
        .split_once(',')
        .ok_or_else(|| OrionError::InvalidInput("image data URL is malformed".into()))?;
    let mut parts = meta.split(';');
    let mime = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let is_base64 = parts.any(|part| part.eq_ignore_ascii_case("base64"));
    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        other => {
            return Err(OrionError::InvalidInput(format!(
                "unsupported image type: {other}"
            )));
        }
    };
    if !is_base64 {
        return Err(OrionError::InvalidInput(
            "image data URL must be base64 encoded".into(),
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|err| OrionError::InvalidInput(format!("invalid image data: {err}")))?;
    if bytes.is_empty() {
        return Err(OrionError::InvalidInput("image is empty".into()));
    }
    if bytes.len() > MAX_AVATAR_BYTES {
        return Err(OrionError::InvalidInput(
            "image exceeds the 8 MB limit".into(),
        ));
    }
    Ok((ext.to_string(), bytes))
}

/// Canonicalizes user-typed invite codes: strips spaces/dashes, uppercases, and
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

fn normalize_protocol(raw: &str) -> Result<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "openai" | "anthropic" | "gemini" | "ollama" => Ok(normalized),
        other => Err(OrionError::InvalidInput(format!(
            "unknown provider protocol: {other} (expected openai, anthropic, gemini, or ollama)"
        ))),
    }
}

/// Masked API key preview, e.g. `sk-••••1234`. Never reveals the full key.
fn api_key_preview(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 4 {
        return "••••".to_string();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    if chars.len() > 8 {
        let prefix: String = chars[..3].iter().collect();
        format!("{prefix}••••{tail}")
    } else {
        format!("••••{tail}")
    }
}

#[derive(Debug, Clone)]
struct ProviderRow {
    id: String,
    name: String,
    protocol: String,
    base_url: String,
    api_key: String,
    enabled: bool,
    sync_to_devices: bool,
    created_at_ms: u64,
    updated_at_ms: u64,
}

#[derive(Debug, Clone)]
struct ResolvedChatTarget {
    protocol: String,
    base_url: String,
    api_key: String,
    model: Option<String>,
    temperature: Option<f32>,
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
            created_at_ms INTEGER NOT NULL,
            config_json TEXT NOT NULL DEFAULT '{}'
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
        );
        CREATE TABLE IF NOT EXISTS chat_conversations (
            id TEXT PRIMARY KEY,
            agent_uuid TEXT NOT NULL,
            title TEXT NOT NULL,
            created_at_ms INTEGER NOT NULL,
            updated_at_ms INTEGER NOT NULL,
            pinned INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_chat_conversations_agent
            ON chat_conversations (agent_uuid, updated_at_ms);
        CREATE TABLE IF NOT EXISTS chat_messages (
            id TEXT PRIMARY KEY,
            conversation_id TEXT NOT NULL,
            role TEXT NOT NULL,
            content TEXT NOT NULL,
            model_name TEXT,
            created_at_ms INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_chat_messages_conversation
            ON chat_messages (conversation_id, created_at_ms);
        CREATE TABLE IF NOT EXISTS chat_provider_config (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS chat_providers (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            protocol TEXT NOT NULL,
            base_url TEXT NOT NULL,
            api_key TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1,
            sync_to_devices INTEGER NOT NULL DEFAULT 1,
            created_at_ms INTEGER NOT NULL,
            updated_at_ms INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS chat_models (
            id TEXT PRIMARY KEY,
            provider_id TEXT NOT NULL,
            model_id TEXT NOT NULL,
            display_name TEXT NOT NULL,
            context_length INTEGER,
            temperature REAL NOT NULL DEFAULT 0.7,
            enabled INTEGER NOT NULL DEFAULT 1,
            created_at_ms INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_chat_models_provider
            ON chat_models (provider_id, created_at_ms);
        CREATE TABLE IF NOT EXISTS chat_agent_memories (
            id TEXT PRIMARY KEY,
            agent_uuid TEXT NOT NULL,
            content TEXT NOT NULL,
            category TEXT NOT NULL DEFAULT 'general',
            importance INTEGER NOT NULL DEFAULT 3,
            created_at_ms INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_chat_agent_memories_agent
            ON chat_agent_memories (agent_uuid, created_at_ms);",
    )
    .map_err(db_err)?;
    // Additive migration for existing `omini-chat.db` files: add the character
    // fields to `agents` only when they are missing, so no data is ever lost.
    ensure_column(conn, "agents", "description", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "agents", "avatar_image", "TEXT")?;
    ensure_column(conn, "agents", "provider_id", "TEXT")?;
    ensure_column(conn, "agents", "model_id", "TEXT")?;
    ensure_column(conn, "agents", "config_json", "TEXT NOT NULL DEFAULT '{}'")?;
    // Conversation pin flag (additive for existing databases).
    ensure_column(
        conn,
        "chat_conversations",
        "pinned",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    // Message variants + attachments (additive; legacy rows wrap into one variant).
    ensure_column(
        conn,
        "chat_messages",
        "active_index",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "chat_messages",
        "variants_json",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;
    ensure_column(
        conn,
        "chat_messages",
        "attachments_json",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;
    ensure_column(
        conn,
        "chat_messages",
        "updated_at_ms",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    // Memory metadata columns (pinned entries, provenance, last update time).
    ensure_column(
        conn,
        "chat_agent_memories",
        "pinned",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(conn, "chat_agent_memories", "source_conversation_id", "TEXT")?;
    ensure_column(
        conn,
        "chat_agent_memories",
        "updated_at_ms",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    backfill_message_variants(conn)?;
    Ok(())
}

/// Wraps every legacy message (empty `variants_json`) into a single variant so
/// older databases keep working with the variant-aware API.
fn backfill_message_variants(conn: &Connection) -> Result<()> {
    let mut stmt = conn
        .prepare(
            "SELECT id, content, model_name, created_at_ms FROM chat_messages \
             WHERE variants_json IS NULL OR TRIM(variants_json) IN ('', '[]')",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(db_err)?;
    let mut pending = Vec::new();
    for row in rows {
        pending.push(row.map_err(db_err)?);
    }
    for (id, content, model_name, created_at_ms) in pending {
        let variant = MessageVariant {
            id: id.clone(),
            content,
            model_name,
            created_at_ms: created_at_ms.max(0) as u64,
        };
        let json = serde_json::to_string(&vec![variant]).map_err(|err| {
            OrionError::Parse(format!("cannot serialize message variant: {err}"))
        })?;
        conn.execute(
            "UPDATE chat_messages SET variants_json = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![json, created_at_ms, id],
        )
        .map_err(db_err)?;
    }
    Ok(())
}

/// Adds `column` to `table` when it does not exist yet. Duplicate-column errors
/// from concurrent migrations are ignored.
fn ensure_column(conn: &Connection, table: &str, column: &str, definition: &str) -> Result<()> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(db_err)?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(db_err)?;
    for name in names {
        if name.map_err(db_err)? == column {
            return Ok(());
        }
    }
    let altered = conn.execute(
        &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
        [],
    );
    match altered {
        Ok(_) => Ok(()),
        Err(err) if err.to_string().contains("duplicate column name") => Ok(()),
        Err(err) => Err(db_err(err)),
    }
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

fn public_avatar_image(stored: Option<String>) -> Option<String> {
    stored.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else if let Some(file) = trimmed.strip_prefix(AVATAR_STORAGE_PREFIX) {
            Some(format!("{AVATAR_ROUTE_PREFIX}{file}"))
        } else {
            Some(trimmed.to_string())
        }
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
        description: row.get(10)?,
        avatar_image: public_avatar_image(row.get(11)?),
        provider_id: row.get(12)?,
        model_id: row.get(13)?,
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

fn conversation_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatConversation> {
    Ok(ChatConversation {
        id: row.get(0)?,
        agent_uuid: row.get(1)?,
        title: row.get(2)?,
        created_at_ms: row.get::<_, i64>(3)? as u64,
        updated_at_ms: row.get::<_, i64>(4)? as u64,
        pinned: row.get::<_, i64>(5).unwrap_or(0) != 0,
    })
}

fn message_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatMessage> {
    let id: String = row.get(0)?;
    let conversation_id: String = row.get(1)?;
    let role: String = row.get(2)?;
    let content: String = row.get(3)?;
    let model_name: Option<String> = row.get(4)?;
    let created_at_ms = row.get::<_, i64>(5)?.max(0) as u64;
    let active_index_raw = row.get::<_, i64>(6).unwrap_or(0).max(0) as usize;
    let variants_json: String = row.get(7).unwrap_or_default();
    let attachments_json: String = row.get(8).unwrap_or_default();

    // Legacy rows (before variants existed) wrap the stored content into a
    // single-element variant list on read.
    let mut variants: Vec<MessageVariant> =
        serde_json::from_str(&variants_json).unwrap_or_default();
    if variants.is_empty() {
        variants.push(MessageVariant {
            id: id.clone(),
            content: content.clone(),
            model_name: model_name.clone(),
            created_at_ms,
        });
    }
    let active_index = active_index_raw.min(variants.len() - 1);
    let content = variants
        .get(active_index)
        .map(|variant| variant.content.clone())
        .unwrap_or(content);
    let attachments: Vec<MessageAttachment> =
        serde_json::from_str(&attachments_json).unwrap_or_default();
    Ok(ChatMessage {
        id,
        conversation_id,
        role,
        content,
        active_index,
        variants,
        attachments,
        model_name,
        created_at_ms,
    })
}

fn memory_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatAgentMemory> {
    let created_at_ms = row.get::<_, i64>(7)?.max(0) as u64;
    let updated_at_ms = row.get::<_, i64>(8)?.max(0) as u64;
    Ok(ChatAgentMemory {
        id: row.get(0)?,
        agent_uuid: row.get(1)?,
        content: row.get(2)?,
        category: row.get(3)?,
        importance: row.get::<_, i64>(4)?.clamp(1, 5) as u32,
        pinned: row.get::<_, i64>(5)? != 0,
        source_conversation_id: row.get(6)?,
        created_at_ms,
        updated_at_ms: if updated_at_ms > 0 {
            updated_at_ms
        } else {
            created_at_ms
        },
    })
}

/// Clamps numeric settings and normalizes enum-like strings so a hand-edited
/// config can never put the store into an invalid state.
fn sanitize_agent_config(mut config: AgentFullConfig) -> AgentFullConfig {
    let basic = &mut config.basic;
    if !basic.temperature.is_finite() {
        basic.temperature = 0.7;
    }
    basic.temperature = basic.temperature.clamp(0.0, 2.0);
    if !basic.top_p.is_finite() {
        basic.top_p = 1.0;
    }
    basic.top_p = basic.top_p.clamp(0.0, 1.0);
    if let Some(top_e) = basic.top_e {
        if !top_e.is_finite() {
            basic.top_e = None;
        } else {
            basic.top_e = Some(top_e.clamp(0.0, 1.0));
        }
    }
    basic.reasoning_effort = match basic.reasoning_effort.trim().to_ascii_lowercase().as_str() {
        "low" => "low",
        "medium" => "medium",
        "high" => "high",
        "max" => "max",
        _ => "off",
    }
    .to_string();
    if config.memory.max_memories == 0 {
        config.memory.max_memories = 20;
    }
    config.memory.max_memories = config.memory.max_memories.clamp(1, 500);
    config.memory.min_importance = config.memory.min_importance.clamp(1, 5);
    config.memory.inject_mode = match config.memory.inject_mode.trim().to_ascii_lowercase().as_str() {
        "user_message" | "user" => "user_message",
        "off" | "none" => "off",
        _ => "system",
    }
    .to_string();
    for rule in &mut config.regex.rules {
        rule.scope = match rule.scope.trim().to_ascii_lowercase().as_str() {
            "user" => "user",
            "assistant" => "assistant",
            _ => "both",
        }
        .to_string();
        rule.mode = match rule.mode.trim().to_ascii_lowercase().as_str() {
            "replace_only" => "replace_only",
            "both" => "both",
            _ => "visual_only",
        }
        .to_string();
    }
    config
}

/// Formats the current UTC time as `YYYY-MM-DD HH:MM:SS` without pulling in a
/// date-time crate (used for `prompt.injectDatetime`).
fn current_datetime_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// The datetime suffix appended to the last outgoing user message when
/// `prompt.injectDatetime` is enabled. It deliberately never touches the system
/// prompt so prompt-prefix caching stays intact.
fn datetime_injection_suffix() -> String {
    format!("[当前时间: {}]", current_datetime_utc())
}

/// Converts days since the Unix epoch into a proleptic Gregorian `(y, m, d)`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn config_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM chat_provider_config WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn config_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO chat_provider_config (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(db_err)?;
    Ok(())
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
        std::fs::create_dir_all(base_dir.join("File").join("Pictures").join("avatars"))?;
        std::fs::create_dir_all(
            base_dir
                .join("File")
                .join("Pictures")
                .join(ATTACHMENT_STORAGE_DIR),
        )?;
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
    #[allow(clippy::too_many_arguments)]
    pub fn insert_agent(
        &self,
        name: &str,
        avatar_text: &str,
        avatar_color: &str,
        system_prompt: Option<&str>,
        model_name: Option<&str>,
    ) -> Result<ChatAgent> {
        self.insert_agent_full(
            name,
            avatar_text,
            avatar_color,
            system_prompt,
            model_name,
            "",
            None,
            None,
            None,
        )
    }

    /// Creates a new agent including character description, image avatar, and the
    /// linked provider/model. A `data:image/...` avatar is saved to
    /// `File/Pictures/avatars/` and stored as a relative path.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_agent_full(
        &self,
        name: &str,
        avatar_text: &str,
        avatar_color: &str,
        system_prompt: Option<&str>,
        model_name: Option<&str>,
        description: &str,
        avatar_image: Option<&str>,
        provider_id: Option<&str>,
        model_id: Option<&str>,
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
        let avatar_image = avatar_image
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| self.store_avatar_value(value))
            .transpose()?;
        let provider_id = normalize_optional_id(provider_id);
        let model_id = normalize_optional_id(model_id);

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
            description: description.trim().to_string(),
            avatar_image: public_avatar_image(avatar_image),
            provider_id,
            model_id,
        };
        let inner = self.lock_inner();
        inner
            .conn
            .execute(
                "INSERT INTO agents (uuid, name, avatar_text, avatar_color, system_prompt, model_name, \
                 locked_by_device_id, locked_by_device_name, lock_expires_at_ms, created_at_ms, \
                 description, avatar_image, provider_id, model_id) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL, NULL, ?7, ?8, ?9, ?10, ?11)",
                params![
                    agent.uuid,
                    agent.name,
                    agent.avatar_text,
                    agent.avatar_color,
                    agent.system_prompt,
                    agent.model_name,
                    agent.created_at_ms as i64,
                    agent.description,
                    stored_avatar_value(agent.avatar_image.as_deref()),
                    agent.provider_id,
                    agent.model_id,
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
        self.update_agent_full(AgentUpdate {
            uuid: uuid.to_string(),
            name: name.to_string(),
            avatar_text: avatar_text.map(str::to_string),
            avatar_color: avatar_color.map(str::to_string),
            system_prompt: Some(system_prompt.to_string()),
            model_name: Some(model_name.to_string()),
            description: None,
            avatar_image: None,
            provider_id: None,
            model_id: None,
        })
    }

    /// Updates any subset of an agent's editable fields. Absent fields keep their
    /// stored value; `Some(None)` clears an optional field.
    pub fn update_agent_full(&self, update: AgentUpdate) -> Result<ChatAgent> {
        let name = update.name.trim();
        if name.is_empty() {
            return Err(OrionError::InvalidInput("agent name is empty".into()));
        }
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!("SELECT {AGENT_COLUMNS} FROM agents WHERE uuid = ?1"),
                params![update.uuid],
                agent_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("agent {} not found", update.uuid)))?;
        let avatar_text = update
            .avatar_text
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.chars().take(4).collect::<String>())
            .unwrap_or_else(|| existing.avatar_text.clone());
        let avatar_color = update
            .avatar_color
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| existing.avatar_color.clone());
        let system_prompt = update
            .system_prompt
            .unwrap_or_else(|| existing.system_prompt.clone());
        let model_name = update
            .model_name
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| existing.model_name.clone());
        let description = update
            .description
            .map(|value| value.trim().to_string())
            .unwrap_or_else(|| existing.description.clone());
        let avatar_image = match update.avatar_image {
            None => existing.avatar_image.clone(),
            Some(None) => None,
            Some(Some(value)) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(self.store_avatar_value(trimmed)?)
                }
            }
        };
        let provider_id = match update.provider_id {
            None => existing.provider_id.clone(),
            Some(value) => normalize_optional_id(value.as_deref()),
        };
        let model_id = match update.model_id {
            None => existing.model_id.clone(),
            Some(value) => normalize_optional_id(value.as_deref()),
        };
        let stored_avatar = stored_avatar_value(avatar_image.as_deref());
        inner
            .conn
            .execute(
                "UPDATE agents SET name = ?1, avatar_text = ?2, avatar_color = ?3, \
                 system_prompt = ?4, model_name = ?5, description = ?6, avatar_image = ?7, \
                 provider_id = ?8, model_id = ?9 WHERE uuid = ?10",
                params![
                    name,
                    avatar_text,
                    avatar_color,
                    system_prompt,
                    model_name,
                    description,
                    stored_avatar,
                    provider_id,
                    model_id,
                    update.uuid,
                ],
            )
            .map_err(db_err)?;
        Ok(ChatAgent {
            name: name.to_string(),
            avatar_text,
            avatar_color,
            system_prompt,
            model_name,
            description,
            avatar_image: public_avatar_image(stored_avatar),
            provider_id,
            model_id,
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

    // -- extended agent configuration (agents.config_json) ------------------

    /// Loads `AgentFullConfig` for an agent. Missing/empty JSON yields defaults.
    pub fn get_agent_config(&self, uuid: &str) -> Result<AgentFullConfig> {
        let inner = self.lock_inner();
        let raw: String = inner
            .conn
            .query_row(
                "SELECT config_json FROM agents WHERE uuid = ?1",
                params![uuid],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("agent {uuid} not found")))?
            .unwrap_or_default();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(AgentFullConfig::default());
        }
        serde_json::from_str(trimmed)
            .map(sanitize_agent_config)
            .map_err(|err| OrionError::Parse(format!("invalid agent config JSON: {err}")))
    }

    /// Persists `AgentFullConfig` into `agents.config_json` and returns the
    /// sanitized config.
    pub fn set_agent_config(&self, uuid: &str, config: &AgentFullConfig) -> Result<AgentFullConfig> {
        let sanitized = sanitize_agent_config(config.clone());
        let json = serde_json::to_string(&sanitized)
            .map_err(|err| OrionError::Parse(format!("cannot serialize agent config: {err}")))?;
        let inner = self.lock_inner();
        let changed = inner
            .conn
            .execute(
                "UPDATE agents SET config_json = ?1 WHERE uuid = ?2",
                params![json, uuid],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Err(OrionError::NotFound(format!("agent {uuid} not found")));
        }
        Ok(sanitized)
    }

    // -- agent memories (chat_agent_memories) -------------------------------

    pub fn list_agent_memories(&self, agent_uuid: &str) -> Result<Vec<ChatAgentMemory>> {
        let inner = self.lock_inner();
        let mut stmt = inner
            .conn
            .prepare(&format!(
                "SELECT {MEMORY_COLUMNS} FROM chat_agent_memories WHERE agent_uuid = ?1 \
                 ORDER BY pinned DESC, created_at_ms ASC, rowid ASC"
            ))
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![agent_uuid], memory_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_agent_memory(
        &self,
        agent_uuid: &str,
        content: &str,
        category: Option<&str>,
        importance: Option<u32>,
        pinned: Option<bool>,
        source_conversation_id: Option<&str>,
    ) -> Result<ChatAgentMemory> {
        let content = content.trim();
        if content.is_empty() {
            return Err(OrionError::InvalidInput("memory content is empty".into()));
        }
        let category = category
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("general")
            .to_string();
        let importance = importance.unwrap_or(3).clamp(1, 5);
        let inner = self.lock_inner();
        let exists: i64 = inner
            .conn
            .query_row(
                "SELECT count(*) FROM agents WHERE uuid = ?1",
                params![agent_uuid],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        if exists == 0 {
            return Err(OrionError::NotFound(format!(
                "agent {agent_uuid} not found"
            )));
        }
        let now = now_ms();
        let memory = ChatAgentMemory {
            id: Uuid::new_v4().to_string(),
            agent_uuid: agent_uuid.to_string(),
            content: content.to_string(),
            category,
            importance,
            pinned: pinned.unwrap_or(false),
            source_conversation_id: normalize_optional_id(source_conversation_id),
            created_at_ms: now,
            updated_at_ms: now,
        };
        inner
            .conn
            .execute(
                "INSERT INTO chat_agent_memories (id, agent_uuid, content, category, importance, \
                 pinned, source_conversation_id, created_at_ms, updated_at_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    memory.id,
                    memory.agent_uuid,
                    memory.content,
                    memory.category,
                    memory.importance as i64,
                    memory.pinned as i64,
                    memory.source_conversation_id,
                    memory.created_at_ms as i64,
                    memory.updated_at_ms as i64,
                ],
            )
            .map_err(db_err)?;
        Ok(memory)
    }

    /// Applies a partial update to a memory. `None` keeps the stored value.
    pub fn update_agent_memory(
        &self,
        id: &str,
        content: Option<&str>,
        category: Option<&str>,
        importance: Option<u32>,
        pinned: Option<bool>,
    ) -> Result<ChatAgentMemory> {
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!("SELECT {MEMORY_COLUMNS} FROM chat_agent_memories WHERE id = ?1"),
                params![id],
                memory_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("memory {id} not found")))?;
        let content = match content {
            Some(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    return Err(OrionError::InvalidInput("memory content is empty".into()));
                }
                trimmed.to_string()
            }
            None => existing.content,
        };
        let category = category
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or(existing.category);
        let importance = importance.unwrap_or(existing.importance).clamp(1, 5);
        let pinned = pinned.unwrap_or(existing.pinned);
        let updated_at_ms = now_ms();
        inner
            .conn
            .execute(
                "UPDATE chat_agent_memories SET content = ?1, category = ?2, importance = ?3, \
                 pinned = ?4, updated_at_ms = ?5 WHERE id = ?6",
                params![
                    content,
                    category,
                    importance as i64,
                    pinned as i64,
                    updated_at_ms as i64,
                    id,
                ],
            )
            .map_err(db_err)?;
        Ok(ChatAgentMemory {
            content,
            category,
            importance,
            pinned,
            updated_at_ms,
            ..existing
        })
    }

    pub fn delete_agent_memory(&self, id: &str) -> Result<bool> {
        let inner = self.lock_inner();
        let changed = inner
            .conn
            .execute("DELETE FROM chat_agent_memories WHERE id = ?1", params![id])
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    // -- picture asset storage (File/Pictures/<kind>) -----------------------

    /// Directory of a picture asset kind (`avatars` | `backgrounds` | `appearances`).
    fn asset_dir(&self, kind: &str) -> Option<PathBuf> {
        let kind = ASSET_KINDS.iter().find(|allowed| **allowed == kind)?;
        Some(self.base_dir.join("File").join("Pictures").join(kind))
    }

    /// Path of a stored avatar image (only direct children are addressable).
    pub fn avatar_path(&self, filename: &str) -> Option<PathBuf> {
        self.asset_path("avatars", filename)
    }

    /// Path of a stored picture asset (only direct children are addressable).
    pub fn asset_path(&self, kind: &str, filename: &str) -> Option<PathBuf> {
        let safe = sanitize_avatar_filename(filename)?;
        Some(self.asset_dir(kind)?.join(safe))
    }

    /// Saves decoded image bytes as `File/Pictures/<kind>/<uuid>.<ext>` and
    /// returns the relative storage path `<kind>/<file>`.
    fn save_asset_bytes(&self, kind: &str, ext: &str, bytes: &[u8]) -> Result<String> {
        let dir = self
            .asset_dir(kind)
            .ok_or_else(|| OrionError::InvalidInput(format!("unknown asset kind: {kind}")))?;
        let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
            return Err(OrionError::InvalidInput(format!(
                "unsupported image extension: {ext}"
            )));
        }
        std::fs::create_dir_all(&dir)?;
        let filename = format!("{}.{ext}", Uuid::new_v4().simple());
        std::fs::write(dir.join(&filename), bytes)?;
        Ok(format!("{kind}/{filename}"))
    }

    /// Saves decoded image bytes as `File/Pictures/avatars/<uuid>.<ext>` and
    /// returns the relative storage path `avatars/<file>`.
    pub fn save_avatar_bytes(&self, ext: &str, bytes: &[u8]) -> Result<String> {
        self.save_asset_bytes("avatars", ext, bytes)
    }

    /// Accepts a base64 data URL, saves it under `File/Pictures/{kind}/`, and
    /// returns the public route `/api/chatnet/v1/assets/{kind}/{filename}`.
    pub fn save_asset_data_url(&self, kind: &str, data_url: &str) -> Result<String> {
        if self.asset_dir(kind).is_none() {
            return Err(OrionError::InvalidInput(format!("unknown asset kind: {kind}")));
        }
        let (ext, bytes) = decode_image_data_url(data_url)?;
        let stored = self.save_asset_bytes(kind, &ext, &bytes)?;
        let filename = stored.trim_start_matches(&format!("{kind}/"));
        Ok(format!("{ASSET_ROUTE_PREFIX}{kind}/{filename}"))
    }

    /// Accepts a base64 data URL, saves it on disk, and returns the public route
    /// `/api/chatnet/v1/avatars/<file>`.
    pub fn save_avatar_data_url(&self, data_url: &str) -> Result<String> {
        let (ext, bytes) = decode_image_data_url(data_url)?;
        let stored = self.save_avatar_bytes(&ext, &bytes)?;
        let filename = stored.trim_start_matches(AVATAR_STORAGE_PREFIX);
        Ok(format!("{AVATAR_ROUTE_PREFIX}{filename}"))
    }

    // -- message attachments (File/Pictures/attachments) --------------------

    fn attachment_dir(&self) -> PathBuf {
        self.base_dir
            .join("File")
            .join("Pictures")
            .join(ATTACHMENT_STORAGE_DIR)
    }

    /// Path of a stored attachment (only direct children are addressable).
    pub fn attachment_path(&self, filename: &str) -> Option<PathBuf> {
        let safe = sanitize_attachment_filename(filename)?;
        Some(self.attachment_dir().join(safe))
    }

    /// Decodes a data URL attachment, stores it under `File/Pictures/attachments/`
    /// and returns its DTO with a public `/api/chatnet/v1/attachments/<file>` URL.
    pub fn save_attachment(
        &self,
        name: &str,
        mime_type: Option<&str>,
        data_url: &str,
    ) -> Result<MessageAttachment> {
        let (mime, bytes) = decode_attachment_data_url(data_url)?;
        let mime_type = mime_type
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_else(|| mime.clone());
        // Prefer the extension of the original name when it is safe, otherwise
        // derive one from the MIME type.
        let ext = name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .filter(|ext| {
                !ext.is_empty()
                    && ext.len() <= 16
                    && ext.chars().all(|ch| ch.is_ascii_alphanumeric())
            })
            .unwrap_or_else(|| extension_for_mime(&mime).to_string());
        let dir = self.attachment_dir();
        std::fs::create_dir_all(&dir)?;
        let filename = format!("{}.{ext}", Uuid::new_v4().simple());
        std::fs::write(dir.join(&filename), &bytes)?;
        let name = name.trim();
        let name = if name.is_empty() {
            format!("attachment.{ext}")
        } else {
            name.chars().take(200).collect()
        };
        Ok(MessageAttachment {
            id: Uuid::new_v4().to_string(),
            name,
            mime_type,
            size: bytes.len() as u64,
            url: format!("{ATTACHMENT_ROUTE_PREFIX}{filename}"),
        })
    }

    /// Normalizes an avatar input into the relative storage form. Data URLs are
    /// decoded and persisted; public route paths are mapped back to `avatars/...`.
    fn store_avatar_value(&self, value: &str) -> Result<String> {
        let trimmed = value.trim();
        if trimmed.starts_with("data:") {
            let (ext, bytes) = decode_image_data_url(trimmed)?;
            return self.save_avatar_bytes(&ext, &bytes);
        }
        if let Some(file) = trimmed.strip_prefix(AVATAR_ROUTE_PREFIX) {
            let filename = sanitize_avatar_filename(file).ok_or_else(|| {
                OrionError::InvalidInput("invalid avatar filename".into())
            })?;
            return Ok(format!("{AVATAR_STORAGE_PREFIX}{filename}"));
        }
        if let Some(file) = trimmed.strip_prefix(AVATAR_STORAGE_PREFIX) {
            let filename = sanitize_avatar_filename(file).ok_or_else(|| {
                OrionError::InvalidInput("invalid avatar filename".into())
            })?;
            return Ok(format!("{AVATAR_STORAGE_PREFIX}{filename}"));
        }
        Err(OrionError::InvalidInput(
            "avatar must be a data:image/... URL or an uploaded avatar path".into(),
        ))
    }

    // -- multi-provider & multi-model configuration -------------------------

    fn provider_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProviderRow> {
        Ok(ProviderRow {
            id: row.get(0)?,
            name: row.get(1)?,
            protocol: row.get(2)?,
            base_url: row.get(3)?,
            api_key: row.get(4)?,
            enabled: row.get::<_, i64>(5)? != 0,
            sync_to_devices: row.get::<_, i64>(6)? != 0,
            created_at_ms: row.get::<_, i64>(7)? as u64,
            updated_at_ms: row.get::<_, i64>(8)? as u64,
        })
    }

    fn model_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatModelConfig> {
        Ok(ChatModelConfig {
            id: row.get(0)?,
            provider_id: row.get(1)?,
            model_id: row.get(2)?,
            display_name: row.get(3)?,
            context_length: row.get::<_, Option<i64>>(4)?.map(|value| value.max(0) as u32),
            temperature: row.get(5)?,
            enabled: row.get::<_, i64>(6)? != 0,
            created_at_ms: row.get::<_, i64>(7)? as u64,
        })
    }

    fn provider_row_locked(conn: &Connection, id: &str) -> Result<Option<ProviderRow>> {
        conn.query_row(
            "SELECT id, name, protocol, base_url, api_key, enabled, sync_to_devices, \
             created_at_ms, updated_at_ms FROM chat_providers WHERE id = ?1",
            params![id],
            Self::provider_from_row,
        )
        .optional()
        .map_err(db_err)
    }

    fn list_models_locked(conn: &Connection, provider_id: &str) -> Result<Vec<ChatModelConfig>> {
        let mut stmt = conn
            .prepare(
                "SELECT id, provider_id, model_id, display_name, context_length, temperature, \
                 enabled, created_at_ms FROM chat_models WHERE provider_id = ?1 \
                 ORDER BY created_at_ms ASC, rowid ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![provider_id], Self::model_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    fn provider_view_locked(conn: &Connection, row: &ProviderRow) -> Result<ChatProviderConfig> {
        Ok(ChatProviderConfig {
            id: row.id.clone(),
            name: row.name.clone(),
            protocol: row.protocol.clone(),
            base_url: row.base_url.clone(),
            has_api_key: !row.api_key.trim().is_empty(),
            api_key_preview: api_key_preview(&row.api_key),
            enabled: row.enabled,
            sync_to_devices: row.sync_to_devices,
            models: Self::list_models_locked(conn, &row.id)?,
            created_at_ms: row.created_at_ms,
            updated_at_ms: row.updated_at_ms,
        })
    }

    /// Lists all providers with their nested models. API keys are masked.
    pub fn list_providers(&self) -> Result<Vec<ChatProviderConfig>> {
        let inner = self.lock_inner();
        let mut stmt = inner
            .conn
            .prepare(
                "SELECT id, name, protocol, base_url, api_key, enabled, sync_to_devices, \
                 created_at_ms, updated_at_ms FROM chat_providers \
                 ORDER BY created_at_ms ASC, rowid ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], Self::provider_from_row)
            .map_err(db_err)?;
        let mut providers = Vec::new();
        for row in rows {
            let row = row.map_err(db_err)?;
            providers.push(Self::provider_view_locked(&inner.conn, &row)?);
        }
        Ok(providers)
    }

    pub fn get_provider(&self, id: &str) -> Result<Option<ChatProviderConfig>> {
        let inner = self.lock_inner();
        let row = Self::provider_row_locked(&inner.conn, id)?;
        match row {
            Some(row) => Ok(Some(Self::provider_view_locked(&inner.conn, &row)?)),
            None => Ok(None),
        }
    }

    /// Creates a provider. Returns the masked view.
    pub fn create_provider(
        &self,
        name: &str,
        protocol: &str,
        base_url: &str,
        api_key: &str,
        sync_to_devices: bool,
    ) -> Result<ChatProviderConfig> {
        let name = name.trim();
        if name.is_empty() {
            return Err(OrionError::InvalidInput("provider name is empty".into()));
        }
        let protocol = normalize_protocol(protocol)?;
        let base_url = base_url.trim().trim_end_matches('/').to_string();
        if base_url.is_empty() {
            return Err(OrionError::InvalidInput("provider base URL is empty".into()));
        }
        let now = now_ms();
        let row = ProviderRow {
            id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            protocol,
            base_url,
            api_key: api_key.trim().to_string(),
            enabled: true,
            sync_to_devices,
            created_at_ms: now,
            updated_at_ms: now,
        };
        let inner = self.lock_inner();
        inner
            .conn
            .execute(
                "INSERT INTO chat_providers (id, name, protocol, base_url, api_key, enabled, \
                 sync_to_devices, created_at_ms, updated_at_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    row.id,
                    row.name,
                    row.protocol,
                    row.base_url,
                    row.api_key,
                    row.enabled as i64,
                    row.sync_to_devices as i64,
                    row.created_at_ms as i64,
                    row.updated_at_ms as i64,
                ],
            )
            .map_err(db_err)?;
        Self::provider_view_locked(&inner.conn, &row)
    }

    /// Updates a provider. A `None`/empty API key keeps the stored key.
    pub fn update_provider(
        &self,
        id: &str,
        name: Option<&str>,
        protocol: Option<&str>,
        base_url: Option<&str>,
        api_key: Option<&str>,
        enabled: Option<bool>,
        sync_to_devices: Option<bool>,
    ) -> Result<ChatProviderConfig> {
        let inner = self.lock_inner();
        let existing = Self::provider_row_locked(&inner.conn, id)?
            .ok_or_else(|| OrionError::NotFound(format!("provider {id} not found")))?;
        let name = name
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(existing.name.as_str())
            .to_string();
        let protocol = match protocol.map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => normalize_protocol(value)?,
            None => existing.protocol.clone(),
        };
        let base_url = base_url
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.trim_end_matches('/').to_string())
            .unwrap_or(existing.base_url.clone());
        let api_key = api_key
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or(existing.api_key.clone());
        let updated = ProviderRow {
            id: existing.id.clone(),
            name,
            protocol,
            base_url,
            api_key,
            enabled: enabled.unwrap_or(existing.enabled),
            sync_to_devices: sync_to_devices.unwrap_or(existing.sync_to_devices),
            created_at_ms: existing.created_at_ms,
            updated_at_ms: now_ms(),
        };
        inner
            .conn
            .execute(
                "UPDATE chat_providers SET name = ?1, protocol = ?2, base_url = ?3, api_key = ?4, \
                 enabled = ?5, sync_to_devices = ?6, updated_at_ms = ?7 WHERE id = ?8",
                params![
                    updated.name,
                    updated.protocol,
                    updated.base_url,
                    updated.api_key,
                    updated.enabled as i64,
                    updated.sync_to_devices as i64,
                    updated.updated_at_ms as i64,
                    updated.id,
                ],
            )
            .map_err(db_err)?;
        Self::provider_view_locked(&inner.conn, &updated)
    }

    /// Deletes a provider and cascade-deletes its models.
    pub fn delete_provider(&self, id: &str) -> Result<bool> {
        let inner = self.lock_inner();
        inner
            .conn
            .execute(
                "DELETE FROM chat_models WHERE provider_id = ?1",
                params![id],
            )
            .map_err(db_err)?;
        let changed = inner
            .conn
            .execute("DELETE FROM chat_providers WHERE id = ?1", params![id])
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    /// Adds a model under an existing provider.
    pub fn add_model(
        &self,
        provider_id: &str,
        model_id: &str,
        display_name: &str,
        context_length: Option<u32>,
        temperature: Option<f64>,
    ) -> Result<ChatModelConfig> {
        let model_id = model_id.trim();
        if model_id.is_empty() {
            return Err(OrionError::InvalidInput("model id is empty".into()));
        }
        let display_name = display_name.trim();
        let display_name = if display_name.is_empty() {
            model_id.to_string()
        } else {
            display_name.to_string()
        };
        let temperature = temperature
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 2.0))
            .unwrap_or(0.7);
        let inner = self.lock_inner();
        if Self::provider_row_locked(&inner.conn, provider_id)?.is_none() {
            return Err(OrionError::NotFound(format!(
                "provider {provider_id} not found"
            )));
        }
        let model = ChatModelConfig {
            id: Uuid::new_v4().to_string(),
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            display_name,
            context_length,
            temperature,
            enabled: true,
            created_at_ms: now_ms(),
        };
        inner
            .conn
            .execute(
                "INSERT INTO chat_models (id, provider_id, model_id, display_name, context_length, \
                 temperature, enabled, created_at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    model.id,
                    model.provider_id,
                    model.model_id,
                    model.display_name,
                    model.context_length.map(|value| value as i64),
                    model.temperature,
                    model.enabled as i64,
                    model.created_at_ms as i64,
                ],
            )
            .map_err(db_err)?;
        Ok(model)
    }

    pub fn delete_model(&self, id: &str) -> Result<bool> {
        let inner = self.lock_inner();
        let changed = inner
            .conn
            .execute("DELETE FROM chat_models WHERE id = ?1", params![id])
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    fn model_row_locked(conn: &Connection, id: &str) -> Result<Option<ChatModelConfig>> {
        conn.query_row(
            "SELECT id, provider_id, model_id, display_name, context_length, temperature, \
             enabled, created_at_ms FROM chat_models WHERE id = ?1",
            params![id],
            Self::model_from_row,
        )
        .optional()
        .map_err(db_err)
    }

    /// Partial update of a model (`PUT /api/chatnet/v1/models/{id}`). `None`
    /// fields keep their stored value.
    pub fn update_model(
        &self,
        id: &str,
        enabled: Option<bool>,
        display_name: Option<&str>,
        temperature: Option<f64>,
        context_length: Option<u32>,
    ) -> Result<ChatModelConfig> {
        let inner = self.lock_inner();
        let existing = Self::model_row_locked(&inner.conn, id)?
            .ok_or_else(|| OrionError::NotFound(format!("model {id} not found")))?;
        let display_name = display_name
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| existing.display_name.clone());
        let temperature = temperature
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 2.0))
            .unwrap_or(existing.temperature);
        let updated = ChatModelConfig {
            enabled: enabled.unwrap_or(existing.enabled),
            display_name,
            temperature,
            context_length: context_length.or(existing.context_length),
            ..existing
        };
        inner
            .conn
            .execute(
                "UPDATE chat_models SET display_name = ?1, context_length = ?2, \
                 temperature = ?3, enabled = ?4 WHERE id = ?5",
                params![
                    updated.display_name,
                    updated.context_length.map(|value| value as i64),
                    updated.temperature,
                    updated.enabled as i64,
                    updated.id,
                ],
            )
            .map_err(db_err)?;
        Ok(updated)
    }

    /// Inserts scanned model ids under a provider. Models that already exist for
    /// the provider keep their stored state (including `enabled`); newly inserted
    /// models use `default_enabled`. Returns `(added_count, all_provider_models)`.
    pub fn upsert_scanned_models(
        &self,
        provider_id: &str,
        model_ids: &[String],
        default_enabled: bool,
    ) -> Result<(usize, Vec<ChatModelConfig>)> {
        let inner = self.lock_inner();
        if Self::provider_row_locked(&inner.conn, provider_id)?.is_none() {
            return Err(OrionError::NotFound(format!(
                "provider {provider_id} not found"
            )));
        }
        let tx = inner.conn.unchecked_transaction().map_err(db_err)?;
        let mut seen: Vec<String> = Vec::new();
        let mut added = 0usize;
        {
            let mut find = tx
                .prepare(
                    "SELECT id FROM chat_models WHERE provider_id = ?1 AND model_id = ?2 LIMIT 1",
                )
                .map_err(db_err)?;
            let mut insert = tx
                .prepare(
                    "INSERT INTO chat_models (id, provider_id, model_id, display_name, \
                     context_length, temperature, enabled, created_at_ms) \
                     VALUES (?1, ?2, ?3, ?4, NULL, 0.7, ?5, ?6)",
                )
                .map_err(db_err)?;
            for raw in model_ids {
                let model_id = raw.trim();
                if model_id.is_empty() || seen.iter().any(|item| item == model_id) {
                    continue;
                }
                seen.push(model_id.to_string());
                let exists = find
                    .query_row(params![provider_id, model_id], |row| row.get::<_, String>(0))
                    .optional()
                    .map_err(db_err)?;
                if exists.is_some() {
                    continue;
                }
                insert
                    .execute(params![
                        Uuid::new_v4().to_string(),
                        provider_id,
                        model_id,
                        model_id,
                        default_enabled as i64,
                        now_ms() as i64,
                    ])
                    .map_err(db_err)?;
                added += 1;
            }
        }
        tx.commit().map_err(db_err)?;
        let models = Self::list_models_locked(&inner.conn, provider_id)?;
        Ok((added, models))
    }

    /// Raw provider credentials used by server-side scans and probes. Never
    /// exposed over HTTP.
    pub fn provider_credentials(&self, id: &str) -> Result<Option<(String, String, String)>> {
        let inner = self.lock_inner();
        Ok(Self::provider_row_locked(&inner.conn, id)?
            .map(|row| (row.protocol, row.base_url, row.api_key)))
    }

    /// Full provider export (including raw API keys) for providers marked
    /// `sync_to_devices = 1`, used to flow credentials to other paired devices.
    pub fn export_sync_providers(&self) -> Result<Vec<ChatProviderExport>> {
        let inner = self.lock_inner();
        let mut stmt = inner
            .conn
            .prepare(
                "SELECT id, name, protocol, base_url, api_key, enabled, sync_to_devices, \
                 created_at_ms, updated_at_ms FROM chat_providers WHERE sync_to_devices = 1 \
                 ORDER BY created_at_ms ASC, rowid ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], Self::provider_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let row = row.map_err(db_err)?;
            out.push(ChatProviderExport {
                models: Self::list_models_locked(&inner.conn, &row.id)?,
                id: row.id,
                name: row.name,
                protocol: row.protocol,
                base_url: row.base_url,
                api_key: row.api_key,
                enabled: row.enabled,
                sync_to_devices: row.sync_to_devices,
                created_at_ms: row.created_at_ms,
                updated_at_ms: row.updated_at_ms,
            });
        }
        Ok(out)
    }

    /// Resolves which provider/model a chat turn should use.
    ///
    /// Precedence: explicit request override → the agent's linked provider/model →
    /// the first enabled provider in `chat_providers` with its first enabled model.
    /// Returns `None` when no multi-provider configuration exists.
    fn resolve_chat_target(
        &self,
        agent_provider_id: Option<&str>,
        agent_model_id: Option<&str>,
        override_provider_id: Option<&str>,
        override_model_id: Option<&str>,
    ) -> Result<Option<ResolvedChatTarget>> {
        let inner = self.lock_inner();
        let conn = &inner.conn;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, protocol, base_url, api_key, enabled, sync_to_devices, \
                 created_at_ms, updated_at_ms FROM chat_providers \
                 ORDER BY created_at_ms ASC, rowid ASC",
            )
            .map_err(db_err)?;
        let all_rows = stmt
            .query_map([], Self::provider_from_row)
            .map_err(db_err)?;
        let mut all = Vec::new();
        for row in all_rows {
            all.push(row.map_err(db_err)?);
        }
        if all.is_empty() {
            return Ok(None);
        }

        let mut provider: Option<ProviderRow> = None;
        let mut model_row: Option<ChatModelConfig> = None;

        // 1. Explicit request provider override.
        if let Some(pid) = normalize_optional_id(override_provider_id) {
            if let Some(found) = all.iter().find(|p| p.id == pid) {
                provider = Some(found.clone());
            }
        }
        // 2. Agent-linked provider.
        if provider.is_none() {
            if let Some(pid) = normalize_optional_id(agent_provider_id) {
                if let Some(found) = all.iter().find(|p| p.id == pid) {
                    provider = Some(found.clone());
                }
            }
        }
        // 3. Model override alone: locate an enabled provider containing it.
        let model_ref = normalize_optional_id(override_model_id)
            .or_else(|| normalize_optional_id(agent_model_id));
        if provider.is_none() {
            if let Some(mref) = model_ref.as_deref() {
                for candidate in all.iter().filter(|p| p.enabled) {
                    let models = Self::list_models_locked(conn, &candidate.id)?;
                    if models.iter().any(|m| m.id == mref || m.model_id == mref) {
                        provider = Some(candidate.clone());
                        break;
                    }
                }
            }
        }
        // 4. First enabled provider as fallback.
        if provider.is_none() {
            provider = all
                .iter()
                .find(|p| p.enabled)
                .or_else(|| all.first())
                .cloned();
        }

        let Some(provider) = provider else {
            return Ok(None);
        };
        let models = Self::list_models_locked(conn, &provider.id)?;
        if let Some(mref) = model_ref.as_deref() {
            model_row = models
                .iter()
                .find(|m| m.id == mref)
                .or_else(|| models.iter().find(|m| m.model_id == mref))
                .cloned();
        }
        if model_row.is_none() {
            model_row = models
                .iter()
                .find(|m| m.enabled)
                .or_else(|| models.first())
                .cloned();
        }
        Ok(Some(ResolvedChatTarget {
            protocol: provider.protocol,
            base_url: provider.base_url,
            api_key: provider.api_key,
            model: model_row.as_ref().map(|m| m.model_id.clone()),
            temperature: model_row.as_ref().map(|m| m.temperature as f32),
        }))
    }

    // -- chat extension tables (chat_conversations / chat_messages) ---------

    pub fn list_conversations(&self, agent_uuid: Option<&str>) -> Result<Vec<ChatConversation>> {
        let inner = self.lock_inner();
        let mut out = Vec::new();
        let sql = format!(
            "SELECT {CONVERSATION_COLUMNS} FROM chat_conversations \
             ORDER BY pinned DESC, updated_at_ms DESC, rowid DESC"
        );
        match agent_uuid {
            Some(uuid) => {
                let mut stmt = inner
                    .conn
                    .prepare(&format!(
                        "SELECT {CONVERSATION_COLUMNS} \
                         FROM chat_conversations WHERE agent_uuid = ?1 \
                         ORDER BY pinned DESC, updated_at_ms DESC, rowid DESC"
                    ))
                    .map_err(db_err)?;
                let rows = stmt
                    .query_map(params![uuid], conversation_from_row)
                    .map_err(db_err)?;
                for row in rows {
                    out.push(row.map_err(db_err)?);
                }
            }
            None => {
                let mut stmt = inner.conn.prepare(&sql).map_err(db_err)?;
                let rows = stmt.query_map([], conversation_from_row).map_err(db_err)?;
                for row in rows {
                    out.push(row.map_err(db_err)?);
                }
            }
        }
        Ok(out)
    }

    pub fn get_conversation(&self, id: &str) -> Result<Option<ChatConversation>> {
        let inner = self.lock_inner();
        inner
            .conn
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM chat_conversations WHERE id = ?1"
                ),
                params![id],
                conversation_from_row,
            )
            .optional()
            .map_err(db_err)
    }

    /// Creates a conversation for an existing agent. The default title is `新对话`.
    pub fn create_conversation(
        &self,
        agent_uuid: &str,
        title: Option<&str>,
    ) -> Result<ChatConversation> {
        let inner = self.lock_inner();
        let exists: i64 = inner
            .conn
            .query_row(
                "SELECT count(*) FROM agents WHERE uuid = ?1",
                params![agent_uuid],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        if exists == 0 {
            return Err(OrionError::NotFound(format!(
                "agent {agent_uuid} not found"
            )));
        }
        let now = now_ms();
        let conversation = ChatConversation {
            id: Uuid::new_v4().to_string(),
            agent_uuid: agent_uuid.to_string(),
            title: title
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| "新对话".to_string()),
            created_at_ms: now,
            updated_at_ms: now,
            pinned: false,
        };
        inner
            .conn
            .execute(
                "INSERT INTO chat_conversations (id, agent_uuid, title, created_at_ms, updated_at_ms, pinned) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    conversation.id,
                    conversation.agent_uuid,
                    conversation.title,
                    conversation.created_at_ms as i64,
                    conversation.updated_at_ms as i64,
                    conversation.pinned as i64,
                ],
            )
            .map_err(db_err)?;
        Ok(conversation)
    }

    /// Updates a conversation's title and/or pin flag, returning the new row.
    pub fn update_conversation(
        &self,
        id: &str,
        title: Option<&str>,
        pinned: Option<bool>,
    ) -> Result<ChatConversation> {
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM chat_conversations WHERE id = ?1"
                ),
                params![id],
                conversation_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("conversation {id} not found")))?;
        let title = match title {
            Some(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    return Err(OrionError::InvalidInput(
                        "conversation title is empty".into(),
                    ));
                }
                trimmed.to_string()
            }
            None => existing.title.clone(),
        };
        let pinned = pinned.unwrap_or(existing.pinned);
        let now = now_ms();
        inner
            .conn
            .execute(
                "UPDATE chat_conversations SET title = ?1, pinned = ?2, updated_at_ms = ?3 \
                 WHERE id = ?4",
                params![title, pinned as i64, now as i64, id],
            )
            .map_err(db_err)?;
        Ok(ChatConversation {
            title,
            pinned,
            updated_at_ms: now,
            ..existing
        })
    }

    /// Duplicates a conversation under the same agent, copying every message
    /// (including variants and attachments) in chronological order.
    pub fn duplicate_conversation(&self, id: &str) -> Result<ChatConversation> {
        let inner = self.lock_inner();
        let original = inner
            .conn
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM chat_conversations WHERE id = ?1"
                ),
                params![id],
                conversation_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("conversation {id} not found")))?;
        let now = now_ms();
        let copy = ChatConversation {
            id: Uuid::new_v4().to_string(),
            agent_uuid: original.agent_uuid.clone(),
            title: format!("{} (副本)", original.title),
            created_at_ms: now,
            updated_at_ms: now,
            pinned: false,
        };
        let tx = inner.conn.unchecked_transaction().map_err(db_err)?;
        tx.execute(
            "INSERT INTO chat_conversations (id, agent_uuid, title, created_at_ms, updated_at_ms, pinned) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                copy.id,
                copy.agent_uuid,
                copy.title,
                copy.created_at_ms as i64,
                copy.updated_at_ms as i64,
                copy.pinned as i64,
            ],
        )
        .map_err(db_err)?;
        let mut stmt = tx
            .prepare(
                "SELECT id, conversation_id, role, content, model_name, created_at_ms, \
                 active_index, variants_json, attachments_json, updated_at_ms \
                 FROM chat_messages WHERE conversation_id = ?1 \
                 ORDER BY created_at_ms ASC, rowid ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![id], message_from_row)
            .map_err(db_err)?;
        let mut messages = Vec::new();
        for row in rows {
            messages.push(row.map_err(db_err)?);
        }
        drop(stmt);
        for (index, message) in messages.into_iter().enumerate() {
            let variants_json = serde_json::to_string(&message.variants).map_err(|err| {
                OrionError::Parse(format!("cannot serialize message variants: {err}"))
            })?;
            let attachments_json =
                serde_json::to_string(&message.attachments).map_err(|err| {
                    OrionError::Parse(format!("cannot serialize message attachments: {err}"))
                })?;
            tx.execute(
                "INSERT INTO chat_messages (id, conversation_id, role, content, model_name, \
                 created_at_ms, active_index, variants_json, attachments_json, updated_at_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    Uuid::new_v4().to_string(),
                    copy.id,
                    message.role,
                    message.content,
                    message.model_name,
                    message.created_at_ms as i64,
                    message.active_index as i64,
                    variants_json,
                    attachments_json,
                    now as i64 + index as i64,
                ],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(copy)
    }

    /// Moves a conversation to another existing agent.
    pub fn move_conversation(&self, id: &str, target_agent_uuid: &str) -> Result<ChatConversation> {
        let target_agent_uuid = target_agent_uuid.trim();
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM chat_conversations WHERE id = ?1"
                ),
                params![id],
                conversation_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("conversation {id} not found")))?;
        let agent_exists: i64 = inner
            .conn
            .query_row(
                "SELECT count(*) FROM agents WHERE uuid = ?1",
                params![target_agent_uuid],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        if agent_exists == 0 {
            return Err(OrionError::NotFound(format!(
                "agent {target_agent_uuid} not found"
            )));
        }
        let now = now_ms();
        inner
            .conn
            .execute(
                "UPDATE chat_conversations SET agent_uuid = ?1, updated_at_ms = ?2 WHERE id = ?3",
                params![target_agent_uuid, now as i64, id],
            )
            .map_err(db_err)?;
        Ok(ChatConversation {
            agent_uuid: target_agent_uuid.to_string(),
            updated_at_ms: now,
            ..existing
        })
    }

    /// Deletes a conversation together with all of its messages.
    pub fn delete_conversation(&self, id: &str) -> Result<bool> {
        let inner = self.lock_inner();
        let tx = inner.conn.unchecked_transaction().map_err(db_err)?;
        tx.execute(
            "DELETE FROM chat_messages WHERE conversation_id = ?1",
            params![id],
        )
        .map_err(db_err)?;
        let changed = tx
            .execute("DELETE FROM chat_conversations WHERE id = ?1", params![id])
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(changed > 0)
    }

    /// Lists the messages of a conversation in chronological order.
    pub fn list_messages(&self, conversation_id: &str) -> Result<Vec<ChatMessage>> {
        let inner = self.lock_inner();
        let mut stmt = inner
            .conn
            .prepare(&format!(
                "SELECT {MESSAGE_COLUMNS} FROM chat_messages WHERE conversation_id = ?1 \
                 ORDER BY created_at_ms ASC, rowid ASC"
            ))
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![conversation_id], message_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Loads a single message by id.
    pub fn get_message(&self, id: &str) -> Result<Option<ChatMessage>> {
        let inner = self.lock_inner();
        inner
            .conn
            .query_row(
                &format!("SELECT {MESSAGE_COLUMNS} FROM chat_messages WHERE id = ?1"),
                params![id],
                message_from_row,
            )
            .optional()
            .map_err(db_err)
    }

    /// Appends a message with one initial variant and no attachments.
    pub fn insert_message(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        model_name: Option<&str>,
    ) -> Result<ChatMessage> {
        self.insert_message_full(conversation_id, role, content, model_name, &[])
    }

    /// Appends a message with one initial variant and optional attachments.
    pub fn insert_message_full(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        model_name: Option<&str>,
        attachments: &[MessageAttachment],
    ) -> Result<ChatMessage> {
        let role = role.trim();
        if !matches!(role, "user" | "assistant" | "system") {
            return Err(OrionError::InvalidInput(format!(
                "unknown chat message role: {role}"
            )));
        }
        let inner = self.lock_inner();
        let conversation = inner
            .conn
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} \
                     FROM chat_conversations WHERE id = ?1"
                ),
                params![conversation_id],
                conversation_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| {
                OrionError::NotFound(format!("conversation {conversation_id} not found"))
            })?;
        let now = now_ms();
        let message_id = Uuid::new_v4().to_string();
        let message = ChatMessage {
            id: message_id.clone(),
            conversation_id: conversation_id.to_string(),
            role: role.to_string(),
            content: content.to_string(),
            active_index: 0,
            variants: vec![MessageVariant {
                id: Uuid::new_v4().to_string(),
                content: content.to_string(),
                model_name: model_name.map(str::to_string),
                created_at_ms: now,
            }],
            attachments: attachments.to_vec(),
            model_name: model_name.map(str::to_string),
            created_at_ms: now,
        };
        let variants_json = serde_json::to_string(&message.variants)
            .map_err(|err| OrionError::Parse(format!("cannot serialize message variants: {err}")))?;
        let attachments_json = serde_json::to_string(&message.attachments).map_err(|err| {
            OrionError::Parse(format!("cannot serialize message attachments: {err}"))
        })?;
        inner
            .conn
            .execute(
                "INSERT INTO chat_messages (id, conversation_id, role, content, model_name, \
                 created_at_ms, active_index, variants_json, attachments_json, updated_at_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    message.id,
                    message.conversation_id,
                    message.role,
                    message.content,
                    message.model_name,
                    message.created_at_ms as i64,
                    message.active_index as i64,
                    variants_json,
                    attachments_json,
                    now as i64,
                ],
            )
            .map_err(db_err)?;
        let title = if role == "user" && conversation.title == "新对话" {
            let trimmed = content.trim();
            let candidate: String = trimmed.chars().take(24).collect();
            if candidate.is_empty() {
                conversation.title.clone()
            } else if trimmed.chars().count() > 24 {
                format!("{candidate}…")
            } else {
                candidate
            }
        } else {
            conversation.title.clone()
        };
        inner
            .conn
            .execute(
                "UPDATE chat_conversations SET title = ?1, updated_at_ms = ?2 WHERE id = ?3",
                params![title, now as i64, conversation_id],
            )
            .map_err(db_err)?;
        Ok(message)
    }

    /// Persists which variant of a message is the active one.
    pub fn select_message_variant(&self, id: &str, active_index: usize) -> Result<ChatMessage> {
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!("SELECT {MESSAGE_COLUMNS} FROM chat_messages WHERE id = ?1"),
                params![id],
                message_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("message {id} not found")))?;
        if active_index >= existing.variants.len() {
            return Err(OrionError::InvalidInput(format!(
                "activeIndex {active_index} is out of range ({} variants)",
                existing.variants.len()
            )));
        }
        let content = existing.variants[active_index].content.clone();
        let now = now_ms();
        inner
            .conn
            .execute(
                "UPDATE chat_messages SET active_index = ?1, content = ?2, updated_at_ms = ?3 \
                 WHERE id = ?4",
                params![active_index as i64, content, now as i64, id],
            )
            .map_err(db_err)?;
        Ok(ChatMessage {
            content,
            active_index,
            ..existing
        })
    }

    /// Appends a new content variant to a message and makes it the active one,
    /// preserving every previous variant and all other rows.
    pub fn append_message_variant(
        &self,
        id: &str,
        content: &str,
        model_name: Option<&str>,
    ) -> Result<ChatMessage> {
        let content = content.trim();
        if content.is_empty() {
            return Err(OrionError::InvalidInput(
                "message variant content is empty".into(),
            ));
        }
        let inner = self.lock_inner();
        let existing = inner
            .conn
            .query_row(
                &format!("SELECT {MESSAGE_COLUMNS} FROM chat_messages WHERE id = ?1"),
                params![id],
                message_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("message {id} not found")))?;
        let now = now_ms();
        let variant = MessageVariant {
            id: Uuid::new_v4().to_string(),
            content: content.to_string(),
            model_name: model_name.map(str::to_string).or_else(|| existing.model_name.clone()),
            created_at_ms: now,
        };
        let mut variants = existing.variants.clone();
        variants.push(variant);
        let active_index = variants.len() - 1;
        let variants_json = serde_json::to_string(&variants)
            .map_err(|err| OrionError::Parse(format!("cannot serialize message variants: {err}")))?;
        let model_name = model_name
            .map(str::to_string)
            .or(existing.model_name.clone());
        inner
            .conn
            .execute(
                "UPDATE chat_messages SET variants_json = ?1, active_index = ?2, content = ?3, \
                 model_name = ?4, updated_at_ms = ?5 WHERE id = ?6",
                params![
                    variants_json,
                    active_index as i64,
                    content,
                    model_name,
                    now as i64,
                    id,
                ],
            )
            .map_err(db_err)?;
        Ok(ChatMessage {
            content: content.to_string(),
            active_index,
            variants,
            model_name,
            ..existing
        })
    }

    /// Appends an immutable `modify` version record for a chat turn on top of the
    /// agent's current head.
    pub fn append_chat_version(
        &self,
        agent_uuid: &str,
        actor: &str,
        summary: &str,
        content: &str,
    ) -> Result<ChatVersion> {
        let inner = self.lock_inner();
        let agent = inner
            .conn
            .query_row(
                &format!("SELECT {AGENT_COLUMNS} FROM agents WHERE uuid = ?1"),
                params![agent_uuid],
                agent_from_row,
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| OrionError::NotFound(format!("agent {agent_uuid} not found")))?;
        let head = latest_version_locked(&inner.conn, agent_uuid)?;
        let version = ChatVersion {
            version_id: Uuid::new_v4().to_string(),
            parent_id: head.map(|version| version.version_id),
            agent_uuid: agent_uuid.to_string(),
            agent_name: agent.name,
            op_type: "modify".to_string(),
            actor: actor.to_string(),
            summary: summary.to_string(),
            local_content: Some(content.to_string()),
            remote_content: None,
            resolved: true,
            created_at_ms: now_ms(),
        };
        insert_version_locked(&inner.conn, &version)?;
        Ok(version)
    }

    // -- provider configuration (chat_provider_config) -----------------------

    pub fn get_provider_config(&self) -> Result<LegacyProviderConfig> {
        let inner = self.lock_inner();
        let default_model = config_get(&inner.conn, "defaultModel")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "gpt-4o-mini".to_string());
        let temperature = config_get(&inner.conn, "temperature")
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(0.7);
        Ok(LegacyProviderConfig {
            base_url: config_get(&inner.conn, "baseUrl").unwrap_or_default(),
            api_key: config_get(&inner.conn, "apiKey").unwrap_or_default(),
            default_model,
            temperature,
        })
    }

    /// Saves the legacy provider configuration. An empty API key keeps the stored key.
    pub fn set_provider_config(&self, update: &LegacyProviderConfig) -> Result<LegacyProviderConfig> {
        let inner = self.lock_inner();
        let existing_key = config_get(&inner.conn, "apiKey").unwrap_or_default();
        let api_key = if update.api_key.trim().is_empty() {
            existing_key
        } else {
            update.api_key.trim().to_string()
        };
        let base_url = update.base_url.trim().trim_end_matches('/').to_string();
        let default_model = update.default_model.trim().to_string();
        let default_model = if default_model.is_empty() {
            "gpt-4o-mini".to_string()
        } else {
            default_model
        };
        let temperature = if update.temperature.is_finite() {
            update.temperature.clamp(0.0, 2.0)
        } else {
            0.7
        };
        config_set(&inner.conn, "baseUrl", &base_url)?;
        config_set(&inner.conn, "apiKey", &api_key)?;
        config_set(&inner.conn, "defaultModel", &default_model)?;
        config_set(&inner.conn, "temperature", &temperature.to_string())?;
        Ok(LegacyProviderConfig {
            base_url,
            api_key,
            default_model,
            temperature,
        })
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
    chat_port: AtomicU16,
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
            port: AtomicU16::new(DEFAULT_CONSOLE_PORT),
            chat_port: AtomicU16::new(DEFAULT_CHAT_PORT),
            local_ip: crate::localsend::local_ipv4(),
            beacon_socket: Mutex::new(None),
        })
    }

    fn port(&self) -> u16 {
        self.port.load(Ordering::Relaxed)
    }

    fn chat_port(&self) -> u16 {
        self.chat_port.load(Ordering::Relaxed)
    }

    fn console_url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port())
    }

    fn chat_url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.chat_port())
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
            chat_url: Some(self.chat_url()),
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
    chat_shutdown_tx: Option<oneshot::Sender<()>>,
    chat_server_task: tokio::task::JoinHandle<()>,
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
        chat_url: None,
        port: DEFAULT_CONSOLE_PORT,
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
            chat_url: None,
            port: DEFAULT_CONSOLE_PORT,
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

/// Starts the Omini Chat Net hub: the web console server (`9501`), the companion
/// Omini Chat web client (`9500`), and the UDP discovery beacon.
///
/// When `port` is `None`, [`DEFAULT_CONSOLE_PORT`] is tried first and an
/// OS-assigned port is used if it is already occupied. The companion chat server
/// always tries [`DEFAULT_CHAT_PORT`] first and falls back to an OS-assigned port
/// only when it is busy.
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
        None => match TcpListener::bind((Ipv4Addr::UNSPECIFIED, DEFAULT_CONSOLE_PORT)).await {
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
    let chat_listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, DEFAULT_CHAT_PORT)).await {
        Ok(listener) => listener,
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
            TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
                .await
                .map_err(|err| OrionError::Other(format!("cannot bind Omini Chat web port: {err}")))?
        }
        Err(err) => {
            return Err(OrionError::Other(format!(
                "cannot bind Omini Chat web port: {err}"
            )));
        }
    };
    let bound_port = listener
        .local_addr()
        .map_err(|err| OrionError::Other(format!("cannot read Omini Chat Net address: {err}")))?
        .port();
    let bound_chat_port = chat_listener
        .local_addr()
        .map_err(|err| OrionError::Other(format!("cannot read Omini Chat web address: {err}")))?
        .port();
    state.port.store(bound_port, Ordering::Relaxed);
    state.chat_port.store(bound_chat_port, Ordering::Relaxed);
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

    let (chat_shutdown_tx, chat_shutdown_rx) = oneshot::channel::<()>();
    let chat_router = build_chat_router(state.clone());
    let chat_server_task = tokio::spawn(async move {
        let service = chat_router.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(chat_listener, service)
            .with_graceful_shutdown(async move {
                let _ = chat_shutdown_rx.await;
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
        chat_shutdown_tx: Some(chat_shutdown_tx),
        chat_server_task,
        beacon_task,
    });
    Ok(state.status())
}

/// Stops the hub, releasing the console port, the companion chat port, and the
/// UDP beacon socket.
pub async fn stop() {
    let taken = runtime_slot().lock().await.take();
    if let Some(mut runtime) = taken {
        if let Some(tx) = runtime.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = runtime.chat_shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = runtime.beacon_task.take() {
            task.abort();
            let _ = task.await;
        }
        runtime.server_task.abort();
        let _ = runtime.server_task.await;
        runtime.chat_server_task.abort();
        let _ = runtime.chat_server_task.await;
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
#[allow(clippy::too_many_arguments)]
pub async fn create_agent(
    name: String,
    avatar_text: String,
    avatar_color: String,
    system_prompt: Option<String>,
    model_name: Option<String>,
    description: Option<String>,
    avatar_image: Option<String>,
    provider_id: Option<String>,
    model_id: Option<String>,
) -> Result<ChatAgent> {
    with_store(move |store| {
        store.insert_agent_full(
            &name,
            &avatar_text,
            &avatar_color,
            system_prompt.as_deref(),
            model_name.as_deref(),
            description.as_deref().unwrap_or_default(),
            avatar_image.as_deref(),
            provider_id.as_deref(),
            model_id.as_deref(),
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

/// REST surface shared by the web console (`:9501`) and the companion Omini Chat
/// web client (`:9500`). Both servers expose `/api/chatnet/v1/...`; the chat
/// server additionally aliases the chat endpoints under `/api/chat/...`.
fn api_routes() -> Router<Arc<HubState>> {
    Router::new()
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
        .route(
            "/api/chatnet/v1/conversations",
            get(http_list_conversations).post(http_create_conversation),
        )
        .route(
            "/api/chatnet/v1/conversations/{id}",
            put(http_update_conversation).delete(http_delete_conversation),
        )
        .route(
            "/api/chatnet/v1/conversations/{id}/regenerate-title",
            post(http_regenerate_conversation_title),
        )
        .route(
            "/api/chatnet/v1/conversations/{id}/duplicate",
            post(http_duplicate_conversation),
        )
        .route(
            "/api/chatnet/v1/conversations/{id}/move",
            post(http_move_conversation),
        )
        .route(
            "/api/chatnet/v1/conversations/{id}/messages",
            get(http_list_messages).post(http_send_message),
        )
        .route(
            "/api/chatnet/v1/provider",
            get(http_get_provider).put(http_put_provider),
        )
        .route(
            "/api/chatnet/v1/avatars",
            post(http_upload_avatar),
        )
        .route(
            "/api/chatnet/v1/avatars/{filename}",
            get(http_get_avatar),
        )
        .route(
            "/api/chatnet/v1/providers",
            get(http_list_providers).post(http_create_provider),
        )
        .route(
            "/api/chatnet/v1/providers/export-sync",
            get(http_export_sync_providers),
        )
        .route(
            "/api/chatnet/v1/providers/{id}",
            put(http_update_provider).delete(http_delete_provider),
        )
        .route(
            "/api/chatnet/v1/providers/{id}/models",
            post(http_add_model),
        )
        .route(
            "/api/chatnet/v1/providers/{id}/scan-models",
            post(http_scan_models),
        )
        .route(
            "/api/chatnet/v1/providers/{id}/test-model",
            post(http_test_model),
        )
        .route(
            "/api/chatnet/v1/models/{id}",
            put(http_update_model).delete(http_delete_model),
        )
        .route(
            "/api/chatnet/v1/agents/{uuid}/config",
            get(http_get_agent_config).put(http_put_agent_config),
        )
        .route(
            "/api/chatnet/v1/agents/{uuid}/memories",
            get(http_list_agent_memories).post(http_add_agent_memory),
        )
        .route(
            "/api/chatnet/v1/messages/{id}/select",
            put(http_select_message_variant),
        )
        .route(
            "/api/chatnet/v1/messages/{id}/edit",
            put(http_edit_message),
        )
        .route(
            "/api/chatnet/v1/messages/{id}/edit-resend",
            post(http_edit_resend_message),
        )
        .route(
            "/api/chatnet/v1/messages/{id}/regenerate",
            post(http_regenerate_message),
        )
        .route(
            "/api/chatnet/v1/attachments",
            post(http_upload_attachment),
        )
        .route(
            "/api/chatnet/v1/attachments/{filename}",
            get(http_get_attachment),
        )
        .route(
            "/api/chatnet/v1/memories/{id}",
            delete(http_delete_agent_memory).put(http_update_agent_memory),
        )
        .route("/api/chatnet/v1/assets/{kind}", post(http_upload_asset))
        .route(
            "/api/chatnet/v1/assets/{kind}/{filename}",
            get(http_get_asset),
        )
        .layer(axum::middleware::from_fn(cors_middleware))
}

/// Adds permissive localhost CORS headers to every response so the desktop UI
/// and the local web console can call the REST API from any origin.
fn apply_cors_headers(headers: &mut HeaderMap) {
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(
        ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
    );
    headers.insert(
        ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Authorization"),
    );
}

async fn cors_middleware(request: Request, next: Next) -> Response {
    if request.method() == Method::OPTIONS {
        let mut response = StatusCode::NO_CONTENT.into_response();
        apply_cors_headers(response.headers_mut());
        return response;
    }
    let mut response = next.run(request).await;
    apply_cors_headers(response.headers_mut());
    response
}

fn build_router(state: Arc<HubState>) -> Router {
    api_routes().route("/", get(http_console)).with_state(state)
}

fn build_chat_router(state: Arc<HubState>) -> Router {
    api_routes()
        .route("/", get(http_chat_web))
        .route(
            "/api/chat/conversations",
            get(http_list_conversations).post(http_create_conversation),
        )
        .route(
            "/api/chat/conversations/{id}",
            put(http_update_conversation).delete(http_delete_conversation),
        )
        .route(
            "/api/chat/conversations/{id}/regenerate-title",
            post(http_regenerate_conversation_title),
        )
        .route(
            "/api/chat/conversations/{id}/duplicate",
            post(http_duplicate_conversation),
        )
        .route(
            "/api/chat/conversations/{id}/move",
            post(http_move_conversation),
        )
        .route(
            "/api/chat/conversations/{id}/messages",
            get(http_list_messages).post(http_send_message),
        )
        .route(
            "/api/chat/provider",
            get(http_get_provider).put(http_put_provider),
        )
        .route("/api/chat/avatars", post(http_upload_avatar))
        .route("/api/chat/avatars/{filename}", get(http_get_avatar))
        .route(
            "/api/chat/providers",
            get(http_list_providers).post(http_create_provider),
        )
        .route(
            "/api/chat/providers/export-sync",
            get(http_export_sync_providers),
        )
        .route(
            "/api/chat/providers/{id}",
            put(http_update_provider).delete(http_delete_provider),
        )
        .route("/api/chat/providers/{id}/models", post(http_add_model))
        .route(
            "/api/chat/providers/{id}/scan-models",
            post(http_scan_models),
        )
        .route(
            "/api/chat/providers/{id}/test-model",
            post(http_test_model),
        )
        .route(
            "/api/chat/models/{id}",
            put(http_update_model).delete(http_delete_model),
        )
        .route(
            "/api/chat/agents/{uuid}/config",
            get(http_get_agent_config).put(http_put_agent_config),
        )
        .route(
            "/api/chat/agents/{uuid}/memories",
            get(http_list_agent_memories).post(http_add_agent_memory),
        )
        .route(
            "/api/chat/memories/{id}",
            delete(http_delete_agent_memory).put(http_update_agent_memory),
        )
        .route(
            "/api/chat/messages/{id}/select",
            put(http_select_message_variant),
        )
        .route("/api/chat/messages/{id}/edit", put(http_edit_message))
        .route(
            "/api/chat/messages/{id}/edit-resend",
            post(http_edit_resend_message),
        )
        .route(
            "/api/chat/messages/{id}/regenerate",
            post(http_regenerate_message),
        )
        .route("/api/chat/attachments", post(http_upload_attachment))
        .route(
            "/api/chat/attachments/{filename}",
            get(http_get_attachment),
        )
        .route("/api/chat/assets/{kind}", post(http_upload_asset))
        .route(
            "/api/chat/assets/{kind}/{filename}",
            get(http_get_asset),
        )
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

async fn http_console(State(state): State<Arc<HubState>>) -> Html<String> {
    Html(crate::chatnet_console::console_html(&state.chat_url()))
}

async fn http_chat_web(State(state): State<Arc<HubState>>) -> Html<String> {
    Html(crate::chat_web::chat_web_html(
        &state.chat_url(),
        &state.console_url(),
    ))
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
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    avatar_image: Option<String>,
    #[serde(default)]
    provider_id: Option<String>,
    #[serde(default)]
    model_id: Option<String>,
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
    match state.store.insert_agent_full(
        &body.name,
        &body.avatar_text,
        &body.avatar_color,
        body.system_prompt.as_deref(),
        body.model_name.as_deref(),
        body.description.as_deref().unwrap_or_default(),
        body.avatar_image.as_deref(),
        body.provider_id.as_deref(),
        body.model_id.as_deref(),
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
    #[serde(default)]
    description: Option<String>,
    /// Empty string clears the image avatar; omitted keeps the stored value.
    #[serde(default)]
    avatar_image: Option<String>,
    /// Empty string clears the linked provider; omitted keeps the stored value.
    #[serde(default)]
    provider_id: Option<String>,
    /// Empty string clears the linked model; omitted keeps the stored value.
    #[serde(default)]
    model_id: Option<String>,
}

async fn http_update_agent(
    State(state): State<Arc<HubState>>,
    Json(body): Json<UpdateAgentRequest>,
) -> Response {
    match state.store.update_agent_full(AgentUpdate {
        uuid: body.uuid,
        name: body.name,
        avatar_text: body.avatar_text,
        avatar_color: body.avatar_color,
        system_prompt: body.system_prompt,
        model_name: body.model_name,
        description: body.description,
        avatar_image: body.avatar_image.map(Some),
        provider_id: body.provider_id.map(Some),
        model_id: body.model_id.map(Some),
    }) {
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
            port: body.port.unwrap_or(DEFAULT_CONSOLE_PORT),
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
// Chat extension APIs (conversations, messages, provider config)
// ---------------------------------------------------------------------------

#[allow(deprecated)] // ring is our TLS backend; aws-lc-rs is deliberately not pulled in.
fn ensure_crypto_provider() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationQuery {
    #[serde(default)]
    agent_uuid: Option<String>,
}

async fn http_list_conversations(
    State(state): State<Arc<HubState>>,
    Query(query): Query<ConversationQuery>,
) -> Response {
    match state.store.list_conversations(query.agent_uuid.as_deref()) {
        Ok(conversations) => Json(conversations).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateConversationRequest {
    agent_uuid: String,
    #[serde(default)]
    title: Option<String>,
}

async fn http_create_conversation(
    State(state): State<Arc<HubState>>,
    Json(body): Json<CreateConversationRequest>,
) -> Response {
    match state
        .store
        .create_conversation(&body.agent_uuid, body.title.as_deref())
    {
        Ok(conversation) => (StatusCode::CREATED, Json(conversation)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_delete_conversation(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.store.delete_conversation(&id) {
        Ok(true) => Json(json!({ "ok": true, "deleted": true })).into_response(),
        Ok(false) => api_error(
            StatusCode::NOT_FOUND,
            format!("conversation {id} not found"),
        ),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateConversationRequest {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    pinned: Option<bool>,
}

async fn http_update_conversation(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<UpdateConversationRequest>,
) -> Response {
    match state
        .store
        .update_conversation(&id, body.title.as_deref(), body.pinned)
    {
        Ok(conversation) => Json(conversation).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MoveConversationRequest {
    target_agent_uuid: String,
}

async fn http_duplicate_conversation(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.store.duplicate_conversation(&id) {
        Ok(conversation) => (StatusCode::CREATED, Json(conversation)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_move_conversation(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<MoveConversationRequest>,
) -> Response {
    match state
        .store
        .move_conversation(&id, &body.target_agent_uuid)
    {
        Ok(conversation) => Json(conversation).into_response(),
        Err(err) => error_response(err),
    }
}

/// Builds a one-message chat history for a standalone prompt.
fn single_prompt_history(text: &str) -> Vec<ChatMessage> {
    vec![ChatMessage {
        id: "title-prompt".to_string(),
        conversation_id: String::new(),
        role: "user".to_string(),
        content: text.to_string(),
        active_index: 0,
        variants: vec![MessageVariant {
            id: "title-prompt-v0".to_string(),
            content: text.to_string(),
            model_name: None,
            created_at_ms: 0,
        }],
        attachments: Vec::new(),
        model_name: None,
        created_at_ms: 0,
    }]
}

/// Cleans an LLM-produced title: first non-empty line, no wrapping quotes, at
/// most 20 characters.
fn sanitize_generated_title(raw: &str) -> Option<String> {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let mut title = line
        .trim_matches(|ch: char| {
            matches!(ch, '"' | '\'' | '`' | '“' | '”' | '‘' | '’' | '「' | '」' | '《' | '》')
        })
        .trim()
        .to_string();
    if title.chars().count() > 20 {
        title = title.chars().take(20).collect();
    }
    let title = title.trim().to_string();
    if title.is_empty() { None } else { Some(title) }
}

/// Fallback title derived from the first user message (up to 18 characters).
fn fallback_conversation_title(first_user_message: &str) -> Option<String> {
    let collapsed: String = first_user_message
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        return None;
    }
    let title: String = collapsed.chars().take(18).collect();
    Some(title.trim().to_string()).filter(|value| !value.is_empty())
}

/// Asks the agent's configured LLM for a concise Chinese conversation title.
/// Returns `None` when no provider/model is configured or the call fails.
async fn generate_title_with_llm(
    state: &HubState,
    agent: &ChatAgent,
    first_user_message: &str,
) -> Option<String> {
    let legacy = state.store.get_provider_config().ok()?;
    let target = state
        .store
        .resolve_chat_target(agent.provider_id.as_deref(), agent.model_id.as_deref(), None, None)
        .ok()
        .flatten();
    let (protocol, base_url, api_key, temperature, model) = match target {
        Some(target) if !target.base_url.trim().is_empty() && !target.api_key.trim().is_empty() => {
            let model = target.model.clone().unwrap_or_else(|| {
                if !legacy.default_model.trim().is_empty() {
                    legacy.default_model.clone()
                } else {
                    "gpt-4o-mini".to_string()
                }
            });
            (
                target.protocol,
                target.base_url,
                target.api_key,
                target.temperature.unwrap_or(legacy.temperature),
                model,
            )
        }
        _ if !legacy.base_url.trim().is_empty() && !legacy.api_key.trim().is_empty() => (
            "openai".to_string(),
            legacy.base_url.clone(),
            legacy.api_key.clone(),
            legacy.temperature,
            legacy.default_model.clone(),
        ),
        _ => return None,
    };
    let excerpt: String = first_user_message.trim().chars().take(2000).collect();
    let prompt = format!(
        "请为下面这段对话生成一个简洁的中文标题，不超过 20 个字，不要使用引号或标点符号，只输出标题本身。\n\n用户消息：\n{excerpt}"
    );
    let history = single_prompt_history(&prompt);
    let messages = build_llm_messages_for(&protocol, "", &history, false, None);
    let reply = call_provider_chat(
        &protocol,
        &base_url,
        &api_key,
        temperature,
        &model,
        "",
        &messages,
    )
    .await
    .ok()?;
    sanitize_generated_title(&reply)
}

async fn http_regenerate_conversation_title(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let conversation = match state.store.get_conversation(&id) {
        Ok(Some(conversation)) => conversation,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, format!("conversation {id} not found")),
        Err(err) => return error_response(err),
    };
    let messages = state.store.list_messages(&id).unwrap_or_default();
    let first_user = messages
        .iter()
        .find(|message| message.role == "user")
        .map(ChatMessage::active_content)
        .unwrap_or_default();
    let mut title = None;
    if let Ok(Some(agent)) = state.store.get_agent(&conversation.agent_uuid) {
        title = generate_title_with_llm(&state, &agent, &first_user).await;
    }
    let title = title
        .or_else(|| fallback_conversation_title(&first_user))
        .unwrap_or_else(|| conversation.title.clone());
    match state.store.update_conversation(&id, Some(&title), None) {
        Ok(conversation) => Json(conversation).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_list_messages(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.store.get_conversation(&id) {
        Ok(Some(_)) => match state.store.list_messages(&id) {
            Ok(messages) => Json(messages).into_response(),
            Err(err) => error_response(err),
        },
        Ok(None) => api_error(StatusCode::NOT_FOUND, format!("conversation {id} not found")),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SendMessageRequest {
    content: String,
    #[serde(default)]
    attachments: Vec<MessageAttachment>,
    #[serde(default)]
    provider_id: Option<String>,
    #[serde(default)]
    model_id: Option<String>,
}

/// Acquires the hub's short-lived per-agent write lock for a chat turn.
fn acquire_chat_lock(state: &HubState, agent_uuid: &str) -> std::result::Result<AgentLock, Response> {
    match state.store.acquire_lock(
        agent_uuid,
        HUB_CHAT_DEVICE_ID,
        HUB_CHAT_DEVICE_NAME,
        Some(15_000),
    ) {
        Ok(LockOutcome::Granted(lock)) => Ok(lock),
        Ok(LockOutcome::Busy(lock)) => Err(api_error(
            StatusCode::CONFLICT,
            format!("agent is locked by {}", lock.device_name),
        )),
        Err(err) => Err(error_response(err)),
    }
}

async fn http_send_message(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<SendMessageRequest>,
) -> Response {
    let content = body.content.trim().to_string();
    if content.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "message content is empty");
    }
    let conversation = match state.store.get_conversation(&id) {
        Ok(Some(conversation)) => conversation,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, format!("conversation {id} not found")),
        Err(err) => return error_response(err),
    };
    let agent = match state.store.get_agent(&conversation.agent_uuid) {
        Ok(Some(agent)) => agent,
        Ok(None) => {
            return api_error(
                StatusCode::NOT_FOUND,
                format!("agent {} not found", conversation.agent_uuid),
            );
        }
        Err(err) => return error_response(err),
    };

    // Acquire the agent's per-agent write mutex briefly while the turn is persisted.
    let lock = match acquire_chat_lock(&state, &agent.uuid) {
        Ok(lock) => lock,
        Err(response) => return response,
    };

    let result = process_chat_message(
        &state,
        &conversation,
        &agent,
        &content,
        &body.attachments,
        body.provider_id.as_deref(),
        body.model_id.as_deref(),
    )
    .await;
    let _ = state
        .store
        .release_lock(&lock.agent_uuid, Some(HUB_CHAT_DEVICE_ID));

    match result {
        Ok((user_message, assistant_message)) => Json(json!({
            "userMessage": user_message,
            "assistantMessage": assistant_message,
        }))
        .into_response(),
        Err(err) => error_response(err),
    }
}

async fn process_chat_message(
    state: &HubState,
    conversation: &ChatConversation,
    agent: &ChatAgent,
    content: &str,
    attachments: &[MessageAttachment],
    provider_override: Option<&str>,
    model_override: Option<&str>,
) -> Result<(ChatMessage, ChatMessage)> {
    let user_message = state.store.insert_message_full(
        &conversation.id,
        "user",
        content,
        None,
        attachments,
    )?;
    let history = state.store.list_messages(&conversation.id)?;
    let reply = generate_assistant_reply(state, agent, &history, provider_override, model_override)
        .await?;
    let assistant_message = state.store.insert_message(
        &conversation.id,
        "assistant",
        &reply.text,
        Some(&reply.model),
    )?;
    let summary = format!(
        "Chat turn in conversation \"{}\" ({} messages)",
        conversation.title,
        history.len() + 1
    );
    let version_content = format!("user: {content}\nassistant: {}", reply.text);
    state.store.append_chat_version(
        &agent.uuid,
        "hub:chat-web",
        &summary,
        &version_content,
    )?;
    Ok((user_message, assistant_message))
}

// ---------------------------------------------------------------------------
// Message variants (select / edit / edit-resend / regenerate)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectVariantRequest {
    active_index: usize,
}

async fn http_select_message_variant(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<SelectVariantRequest>,
) -> Response {
    match state.store.select_message_variant(&id, body.active_index) {
        Ok(message) => Json(message).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditMessageRequest {
    content: String,
}

async fn http_edit_message(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<EditMessageRequest>,
) -> Response {
    let content = body.content.trim();
    if content.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "message content is empty");
    }
    match state.store.append_message_variant(&id, content, None) {
        Ok(message) => Json(message).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditResendRequest {
    content: String,
    #[serde(default)]
    provider_id: Option<String>,
    #[serde(default)]
    model_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegenerateRequest {
    #[serde(default)]
    provider_id: Option<String>,
    #[serde(default)]
    model_id: Option<String>,
}

async fn http_edit_resend_message(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<EditResendRequest>,
) -> Response {
    let content = body.content.trim().to_string();
    if content.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "message content is empty");
    }
    let message = match state.store.get_message(&id) {
        Ok(Some(message)) => message,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, format!("message {id} not found")),
        Err(err) => return error_response(err),
    };
    if message.role != "user" {
        return api_error(
            StatusCode::BAD_REQUEST,
            "edit-resend requires a user message",
        );
    }
    let (conversation, agent) = match chat_context_for(&state, &message.conversation_id) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let lock = match acquire_chat_lock(&state, &agent.uuid) {
        Ok(lock) => lock,
        Err(response) => return response,
    };
    let result = process_edit_resend(
        &state,
        &conversation,
        &agent,
        &id,
        &content,
        body.provider_id.as_deref(),
        body.model_id.as_deref(),
    )
    .await;
    let _ = state
        .store
        .release_lock(&lock.agent_uuid, Some(HUB_CHAT_DEVICE_ID));
    match result {
        Ok((user_message, assistant_message)) => Json(json!({
            "userMessage": user_message,
            "assistantMessage": assistant_message,
        }))
        .into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_regenerate_message(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<RegenerateRequest>,
) -> Response {
    let message = match state.store.get_message(&id) {
        Ok(Some(message)) => message,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, format!("message {id} not found")),
        Err(err) => return error_response(err),
    };
    if message.role != "assistant" {
        return api_error(
            StatusCode::BAD_REQUEST,
            "regenerate requires an assistant message",
        );
    }
    let (conversation, agent) = match chat_context_for(&state, &message.conversation_id) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let lock = match acquire_chat_lock(&state, &agent.uuid) {
        Ok(lock) => lock,
        Err(response) => return response,
    };
    let result = process_regenerate(
        &state,
        &conversation,
        &agent,
        &id,
        body.provider_id.as_deref(),
        body.model_id.as_deref(),
    )
    .await;
    let _ = state
        .store
        .release_lock(&lock.agent_uuid, Some(HUB_CHAT_DEVICE_ID));
    match result {
        Ok(assistant_message) => Json(assistant_message).into_response(),
        Err(err) => error_response(err),
    }
}

/// Loads the conversation and its owning agent for a message operation.
fn chat_context_for(
    state: &HubState,
    conversation_id: &str,
) -> std::result::Result<(ChatConversation, ChatAgent), Response> {
    let conversation = match state.store.get_conversation(conversation_id) {
        Ok(Some(conversation)) => conversation,
        Ok(None) => {
            return Err(api_error(
                StatusCode::NOT_FOUND,
                format!("conversation {conversation_id} not found"),
            ));
        }
        Err(err) => return Err(error_response(err)),
    };
    let agent = match state.store.get_agent(&conversation.agent_uuid) {
        Ok(Some(agent)) => agent,
        Ok(None) => {
            return Err(api_error(
                StatusCode::NOT_FOUND,
                format!("agent {} not found", conversation.agent_uuid),
            ));
        }
        Err(err) => return Err(error_response(err)),
    };
    Ok((conversation, agent))
}

/// Appends the edited text as a new variant on the user message, regenerates the
/// reply from the context up to that message, and appends the reply as a new
/// variant on the following assistant message (or creates one). Subsequent
/// messages are never touched.
async fn process_edit_resend(
    state: &HubState,
    conversation: &ChatConversation,
    agent: &ChatAgent,
    user_message_id: &str,
    content: &str,
    provider_override: Option<&str>,
    model_override: Option<&str>,
) -> Result<(ChatMessage, ChatMessage)> {
    let user_message = state
        .store
        .append_message_variant(user_message_id, content, None)?;
    let messages = state.store.list_messages(&conversation.id)?;
    let index = messages
        .iter()
        .position(|message| message.id == user_message.id)
        .ok_or_else(|| {
            OrionError::NotFound(format!("message {} not found", user_message.id))
        })?;
    let history = &messages[..=index];
    let reply =
        generate_assistant_reply(state, agent, history, provider_override, model_override).await?;
    let following = messages.get(index + 1);
    let assistant_message = match following {
        Some(next) if next.role == "assistant" => {
            let updated = state
                .store
                .append_message_variant(&next.id, &reply.text, Some(&reply.model))?;
            updated
        }
        _ => state.store.insert_message(
            &conversation.id,
            "assistant",
            &reply.text,
            Some(&reply.model),
        )?,
    };
    let summary = format!(
        "Edited and resent in conversation \"{}\"",
        conversation.title
    );
    let version_content = format!("user: {content}\nassistant: {}", reply.text);
    state.store.append_chat_version(
        &agent.uuid,
        "hub:chat-web",
        &summary,
        &version_content,
    )?;
    Ok((user_message, assistant_message))
}

/// Regenerates an assistant reply from the context preceding it and appends it
/// as a new variant, preserving all prior variants and later messages.
async fn process_regenerate(
    state: &HubState,
    conversation: &ChatConversation,
    agent: &ChatAgent,
    assistant_message_id: &str,
    provider_override: Option<&str>,
    model_override: Option<&str>,
) -> Result<ChatMessage> {
    let messages = state.store.list_messages(&conversation.id)?;
    let index = messages
        .iter()
        .position(|message| message.id == assistant_message_id)
        .ok_or_else(|| {
            OrionError::NotFound(format!("message {assistant_message_id} not found"))
        })?;
    let history = &messages[..index];
    let reply =
        generate_assistant_reply(state, agent, history, provider_override, model_override).await?;
    let assistant_message = state.store.append_message_variant(
        assistant_message_id,
        &reply.text,
        Some(&reply.model),
    )?;
    let summary = format!("Regenerated reply in conversation \"{}\"", conversation.title);
    state.store.append_chat_version(
        &agent.uuid,
        "hub:chat-web",
        &summary,
        &reply.text,
    )?;
    Ok(assistant_message)
}

// ---------------------------------------------------------------------------
// Message attachments (File/Pictures/attachments)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadAttachmentRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    mime_type: Option<String>,
    data_url: String,
}

async fn http_upload_attachment(
    State(state): State<Arc<HubState>>,
    Json(body): Json<UploadAttachmentRequest>,
) -> Response {
    match state
        .store
        .save_attachment(&body.name, body.mime_type.as_deref(), &body.data_url)
    {
        Ok(attachment) => (StatusCode::CREATED, Json(attachment)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_get_attachment(
    State(state): State<Arc<HubState>>,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    let Some(path) = state.store.attachment_path(&filename) else {
        return api_error(StatusCode::BAD_REQUEST, "invalid attachment filename");
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let content_type = attachment_content_type(&filename);
            let mut response = bytes.into_response();
            response
                .headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
            response
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            api_error(StatusCode::NOT_FOUND, format!("attachment {filename} not found"))
        }
        Err(err) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("cannot read attachment {filename}: {err}"),
        ),
    }
}

/// The reply text plus the model that produced it.
struct GeneratedReply {
    text: String,
    model: String,
}

/// Wire protocol family used to shape an outgoing chat payload. Anything that
/// is not Anthropic or Gemini (OpenAI, Ollama, other OpenAI-compatible servers)
/// uses the OpenAI chat-completions format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChatProtocol {
    OpenAi,
    Anthropic,
    Gemini,
}

fn chat_protocol(raw: &str) -> ChatProtocol {
    match raw.trim().to_ascii_lowercase().as_str() {
        "anthropic" => ChatProtocol::Anthropic,
        "gemini" => ChatProtocol::Gemini,
        _ => ChatProtocol::OpenAi,
    }
}

/// One outgoing message after attachment resolution: the folded text plus any
/// images encoded as base64 (MIME, data).
struct PreparedOutgoing {
    role: String,
    text: String,
    images: Vec<(String, String)>,
    has_attachments: bool,
}

/// Safe basename lookup for a stored attachment file (no path separators, no
/// dotfiles / traversal).
fn sanitize_attachment_basename(name: &str) -> Option<&str> {
    let name = name.trim().rsplit('/').next()?.split('?').next()?;
    if name.is_empty() || name.len() > 160 || name.starts_with('.') {
        return None;
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        return None;
    }
    Some(name)
}

/// Resolves the stored filename of an attachment from its public `url` (or `id`).
fn attachment_filename(att: &MessageAttachment) -> Option<String> {
    let url = att.url.trim();
    let from_url = (!url.is_empty())
        .then(|| sanitize_attachment_basename(url))
        .flatten();
    let from_id = sanitize_attachment_basename(att.id.trim());
    from_url.or(from_id).map(str::to_string)
}

/// Whether an attachment should be inlined as UTF-8 text instead of a binary
/// content part.
fn is_text_attachment(mime: &str, name: &str) -> bool {
    let mime = mime.trim().to_ascii_lowercase();
    if mime.starts_with("text/") {
        return true;
    }
    if matches!(
        mime.as_str(),
        "application/json"
            | "application/xml"
            | "application/javascript"
            | "application/x-javascript"
            | "application/yaml"
            | "application/x-yaml"
            | "application/toml"
            | "application/csv"
    ) {
        return true;
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "txt"
            | "md"
            | "markdown"
            | "json"
            | "jsonl"
            | "csv"
            | "tsv"
            | "log"
            | "xml"
            | "yaml"
            | "yml"
            | "toml"
            | "ini"
            | "js"
            | "ts"
            | "tsx"
            | "jsx"
            | "py"
            | "rs"
            | "go"
            | "java"
            | "c"
            | "h"
            | "css"
            | "html"
            | "sql"
            | "sh"
    )
}

/// Maximum number of UTF-8 bytes of a text attachment folded into the prompt.
const MAX_TEXT_ATTACHMENT_SNIPPET: usize = 16 * 1024;

/// Reads an attachment's stored bytes from `attachments_dir`, if present.
fn read_attachment_bytes(
    attachments_dir: Option<&Path>,
    att: &MessageAttachment,
) -> Option<(String, Vec<u8>)> {
    let dir = attachments_dir?;
    let filename = attachment_filename(att)?;
    let path = dir.join(&filename);
    let bytes = std::fs::read(path).ok()?;
    Some((filename, bytes))
}

/// Turns chat history into protocol-neutral outgoing messages: text attachments
/// are folded into the text, image attachments are kept as base64 parts, and
/// the optional datetime suffix is appended to the last user message's text.
fn prepare_outgoing_messages(
    history: &[ChatMessage],
    inject_datetime: bool,
    attachments_dir: Option<&Path>,
) -> Vec<PreparedOutgoing> {
    let mut outgoing: Vec<PreparedOutgoing> = Vec::new();
    for message in history {
        if message.role != "user" && message.role != "assistant" {
            continue;
        }
        let mut text = message.active_content();
        let mut images = Vec::new();
        let mut has_attachments = false;
        for att in &message.attachments {
            has_attachments = true;
            let display_name = if att.name.trim().is_empty() {
                attachment_filename(att).unwrap_or_else(|| "attachment".to_string())
            } else {
                att.name.trim().to_string()
            };
            let mime = att.mime_type.trim().to_ascii_lowercase();
            let mime = if mime.is_empty() {
                "application/octet-stream".to_string()
            } else {
                mime
            };
            let stored = read_attachment_bytes(attachments_dir, att);
            if mime.starts_with("image/") {
                match stored {
                    Some((_, bytes)) if !bytes.is_empty() => {
                        let encoded =
                            base64::engine::general_purpose::STANDARD.encode(&bytes);
                        images.push((mime, encoded));
                    }
                    _ => {
                        text.push_str(&format!("\n[附件: {display_name} ({mime})]"));
                    }
                }
            } else if is_text_attachment(&mime, &att.name) {
                match stored {
                    Some((_, bytes)) => {
                        let take = bytes.len().min(MAX_TEXT_ATTACHMENT_SNIPPET);
                        let snippet = String::from_utf8_lossy(&bytes[..take]);
                        text.push_str(&format!("\n[附件: {display_name}]\n{snippet}"));
                    }
                    None => {
                        text.push_str(&format!("\n[附件: {display_name} ({mime})]"));
                    }
                }
            } else {
                text.push_str(&format!("\n[附件: {display_name} ({mime})]"));
            }
        }
        outgoing.push(PreparedOutgoing {
            role: message.role.clone(),
            text,
            images,
            has_attachments,
        });
    }
    if inject_datetime {
        if let Some(last_user) = outgoing.iter_mut().rev().find(|m| m.role == "user") {
            let suffix = datetime_injection_suffix();
            if last_user.text.is_empty() {
                last_user.text = suffix;
            } else {
                last_user.text.push('\n');
                last_user.text.push_str(&suffix);
            }
        }
    }
    outgoing
}

/// Shapes prepared outgoing messages into the provider-specific JSON payload.
fn format_llm_messages(
    protocol: ChatProtocol,
    system_prompt: &str,
    outgoing: &[PreparedOutgoing],
) -> Vec<Value> {
    let system_prompt = system_prompt.trim();
    let mut messages: Vec<Value> = Vec::new();
    match protocol {
        ChatProtocol::OpenAi => {
            if !system_prompt.is_empty() {
                messages.push(json!({ "role": "system", "content": system_prompt }));
            }
            for message in outgoing {
                let content = if message.images.is_empty() && !message.has_attachments {
                    Value::String(message.text.clone())
                } else {
                    let mut parts = vec![json!({ "type": "text", "text": message.text })];
                    for (mime, data) in &message.images {
                        let data_uri = format!("data:{mime};base64,{data}");
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": { "url": data_uri },
                        }));
                    }
                    Value::Array(parts)
                };
                messages.push(json!({ "role": message.role, "content": content }));
            }
        }
        ChatProtocol::Anthropic => {
            // The Anthropic system prompt is a top-level field, not a message.
            for message in outgoing {
                let content = if message.images.is_empty() {
                    Value::String(message.text.clone())
                } else {
                    let mut parts = Vec::new();
                    for (mime, data) in &message.images {
                        parts.push(json!({
                            "type": "image",
                            "source": {
                                "type": "base64",
                                "media_type": mime,
                                "data": data,
                            },
                        }));
                    }
                    parts.push(json!({ "type": "text", "text": message.text }));
                    Value::Array(parts)
                };
                messages.push(json!({ "role": message.role, "content": content }));
            }
        }
        ChatProtocol::Gemini => {
            // The Gemini system prompt is a top-level `systemInstruction`.
            for message in outgoing {
                let mut parts = vec![json!({ "text": message.text })];
                for (mime, data) in &message.images {
                    parts.push(json!({
                        "inline_data": { "mime_type": mime, "data": data },
                    }));
                }
                let role = if message.role == "assistant" {
                    "model"
                } else {
                    "user"
                };
                messages.push(json!({ "role": role, "parts": parts }));
            }
        }
    }
    messages
}

/// Builds the outgoing chat payload for a protocol, reading image/file
/// attachments from `attachments_dir` when provided.
fn build_llm_messages_for(
    protocol: &str,
    system_prompt: &str,
    history: &[ChatMessage],
    inject_datetime: bool,
    attachments_dir: Option<&Path>,
) -> Vec<Value> {
    let outgoing = prepare_outgoing_messages(history, inject_datetime, attachments_dir);
    format_llm_messages(chat_protocol(protocol), system_prompt, &outgoing)
}

/// Builds the outgoing OpenAI-compatible `messages[]` payload for a chat call.
///
/// `system_prompt` is kept byte-stable and never carries the datetime, so prompt
/// prefix caching stays effective. When `inject_datetime` is enabled, the time
/// stamp is appended to the very end of the last outgoing user message instead.
#[allow(dead_code)] // convenience wrapper used by tests; production calls pass the protocol.
fn build_llm_messages(
    system_prompt: &str,
    history: &[ChatMessage],
    inject_datetime: bool,
) -> Vec<Value> {
    build_llm_messages_for("openai", system_prompt, history, inject_datetime, None)
}

/// Resolves the effective system prompt of an agent without any volatile data.
fn effective_system_prompt(state: &HubState, agent: &ChatAgent) -> String {
    let agent_config = state
        .store
        .get_agent_config(&agent.uuid)
        .unwrap_or_default();
    let mut prompt = agent_config.prompt.system_prompt.trim().to_string();
    if prompt.is_empty() {
        prompt = agent.system_prompt.trim().to_string();
    }
    if prompt.is_empty() {
        prompt = agent.description.trim().to_string();
    }
    prompt
}

/// Resolves the provider/model target and generates one assistant reply for the
/// supplied conversation history. Each history message contributes its active
/// variant's content.
async fn generate_assistant_reply(
    state: &HubState,
    agent: &ChatAgent,
    history: &[ChatMessage],
    provider_override: Option<&str>,
    model_override: Option<&str>,
) -> Result<GeneratedReply> {
    let legacy = state.store.get_provider_config()?;
    let product_name = brand::get().omini_chat_net.chat_product_name.clone();
    let agent_model = agent.model_name.trim();
    let agent_model_usable = !agent_model.is_empty() && agent_model != product_name;

    let agent_config = state
        .store
        .get_agent_config(&agent.uuid)
        .unwrap_or_default();
    let system_prompt = effective_system_prompt(state, agent);
    let inject_datetime = agent_config.prompt.inject_datetime;
    let attachments_dir = state.store.attachment_dir();

    // Multi-provider resolution: request override → agent's linked provider/model
    // → first enabled provider in `chat_providers`.
    let target = state.store.resolve_chat_target(
        agent.provider_id.as_deref(),
        agent.model_id.as_deref(),
        provider_override,
        model_override,
    )?;

    if let Some(target) = target {
        let model = target.model.clone().unwrap_or_else(|| {
            if agent_model_usable {
                agent_model.to_string()
            } else if !legacy.default_model.trim().is_empty() {
                legacy.default_model.clone()
            } else {
                "gpt-4o-mini".to_string()
            }
        });
        let text = if target.base_url.trim().is_empty() || target.api_key.trim().is_empty() {
            local_assistant_reply(agent)
        } else {
            let temperature = target.temperature.unwrap_or(legacy.temperature);
            let messages = build_llm_messages_for(
                &target.protocol,
                &system_prompt,
                history,
                inject_datetime,
                Some(&attachments_dir),
            );
            call_provider_chat(
                &target.protocol,
                &target.base_url,
                &target.api_key,
                temperature,
                &model,
                &system_prompt,
                &messages,
            )
            .await?
        };
        return Ok(GeneratedReply { text, model });
    }

    let model = if agent_model_usable {
        agent_model.to_string()
    } else {
        legacy.default_model.clone()
    };
    let text = if legacy.base_url.trim().is_empty() || legacy.api_key.trim().is_empty() {
        local_assistant_reply(agent)
    } else {
        let messages = build_llm_messages_for(
            "openai",
            &system_prompt,
            history,
            inject_datetime,
            Some(&attachments_dir),
        );
        call_provider_chat(
            "openai",
            &legacy.base_url,
            &legacy.api_key,
            legacy.temperature,
            &model,
            &system_prompt,
            &messages,
        )
        .await?
    };
    Ok(GeneratedReply { text, model })
}

/// Helpful offline reply used until an OpenAI-compatible provider is configured.
fn local_assistant_reply(agent: &ChatAgent) -> String {
    format!(
        "你好，我是「{}」。当前还没有配置大模型 API Key，所以这条回复由本地助手生成。\n\n\
         请点击右上角的「模型与供应商」，在右侧抽屉中添加模型供应商（Base URL、API Key）与模型，之后即可开始真正的 AI 对话。\n\n\
         你的消息已经安全保存到 SQLCipher 加密数据库，并追加了一条新的版本记录。",
        agent.name
    )
}

/// Default completion cap for Anthropic calls (`max_tokens` is required there).
const ANTHROPIC_MAX_TOKENS: u32 = 4096;

/// Sends a chat completion to a provider using its native wire protocol.
/// `messages` must already be shaped for `protocol` (see
/// [`build_llm_messages_for`]); `system_prompt` is sent as a top-level field
/// for Anthropic and Gemini.
async fn call_provider_chat(
    protocol: &str,
    base_url: &str,
    api_key: &str,
    temperature: f32,
    model: &str,
    system_prompt: &str,
    messages: &[Value],
) -> Result<String> {
    match chat_protocol(protocol) {
        ChatProtocol::OpenAi => {
            call_chat_completion(base_url, api_key, temperature, model, messages).await
        }
        ChatProtocol::Anthropic => {
            ensure_crypto_provider();
            let client = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(90))
                .build()
                .map_err(|err| OrionError::Other(format!("cannot build HTTP client: {err}")))?;
            let base = base_url.trim().trim_end_matches('/');
            let url = if base.ends_with("/v1") {
                format!("{base}/messages")
            } else {
                format!("{base}/v1/messages")
            };
            let mut payload = json!({
                "model": model,
                "max_tokens": ANTHROPIC_MAX_TOKENS,
                "temperature": temperature,
                "messages": messages,
            });
            let system_prompt = system_prompt.trim();
            if !system_prompt.is_empty() {
                payload["system"] = Value::String(system_prompt.to_string());
            }
            let mut request = client
                .post(&url)
                .header("anthropic-version", "2023-06-01")
                .header("Content-Type", "application/json")
                .json(&payload);
            let api_key = api_key.trim();
            if !api_key.is_empty() {
                request = request.header("x-api-key", api_key);
            }
            let response = request
                .send()
                .await
                .map_err(|err| OrionError::Other(format!("model API request failed: {err}")))?;
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(OrionError::Other(format!(
                    "model API returned HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 300)
                )));
            }
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|err| OrionError::Parse(format!("invalid model API response: {err}")))?;
            let reply = parsed
                .get("content")
                .and_then(Value::as_array)
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter_map(|block| block.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join("")
                })
                .unwrap_or_default();
            let reply = reply.trim();
            if reply.is_empty() {
                return Err(OrionError::Parse(
                    "model API response has no message content".into(),
                ));
            }
            Ok(reply.to_string())
        }
        ChatProtocol::Gemini => {
            ensure_crypto_provider();
            let client = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(90))
                .build()
                .map_err(|err| OrionError::Other(format!("cannot build HTTP client: {err}")))?;
            let base = base_url.trim().trim_end_matches('/');
            let api_key = api_key.trim();
            let mut url = reqwest::Url::parse(&format!("{base}/models/{model}:generateContent"))
                .map_err(|err| {
                    OrionError::InvalidInput(format!("invalid provider base URL: {err}"))
                })?;
            if !api_key.is_empty() {
                url.query_pairs_mut().append_pair("key", api_key);
            }
            let mut payload = json!({
                "contents": messages,
                "generationConfig": { "temperature": temperature },
            });
            let system_prompt = system_prompt.trim();
            if !system_prompt.is_empty() {
                payload["systemInstruction"] = json!({
                    "parts": [{ "text": system_prompt }],
                });
            }
            let response = client
                .post(url)
                .json(&payload)
                .send()
                .await
                .map_err(|err| OrionError::Other(format!("model API request failed: {err}")))?;
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(OrionError::Other(format!(
                    "model API returned HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 300)
                )));
            }
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|err| OrionError::Parse(format!("invalid model API response: {err}")))?;
            let reply = parsed
                .pointer("/candidates/0/content/parts")
                .and_then(Value::as_array)
                .map(|parts| {
                    parts
                        .iter()
                        .filter_map(|part| part.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join("")
                })
                .unwrap_or_default();
            let reply = reply.trim();
            if reply.is_empty() {
                return Err(OrionError::Parse(
                    "model API response has no message content".into(),
                ));
            }
            Ok(reply.to_string())
        }
    }
}

async fn call_chat_completion(
    base_url: &str,
    api_key: &str,
    temperature: f32,
    model: &str,
    messages: &[Value],
) -> Result<String> {
    ensure_crypto_provider();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|err| OrionError::Other(format!("cannot build HTTP client: {err}")))?;
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let payload = json!({
        "model": model,
        "messages": messages,
        "temperature": temperature,
    });
    let response = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&payload)
        .send()
        .await
        .map_err(|err| OrionError::Other(format!("model API request failed: {err}")))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        let snippet: String = text.chars().take(300).collect();
        return Err(OrionError::Other(format!(
            "model API returned HTTP {}: {snippet}",
            status.as_u16()
        )));
    }
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|err| OrionError::Parse(format!("invalid model API response: {err}")))?;
    let reply = parsed
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| OrionError::Parse("model API response has no message content".into()))?;
    Ok(reply.to_string())
}

fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 4 {
        return "••••".to_string();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("••••••••{tail}")
}

fn provider_view(config: &LegacyProviderConfig) -> Value {
    json!({
        "baseUrl": config.base_url,
        "hasApiKey": !config.api_key.trim().is_empty(),
        "apiKeyMasked": mask_api_key(&config.api_key),
        "defaultModel": config.default_model,
        "temperature": config.temperature,
    })
}

async fn http_get_provider(State(state): State<Arc<HubState>>) -> Response {
    match state.store.get_provider_config() {
        Ok(config) => Json(provider_view(&config)).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderRequest {
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    default_model: Option<String>,
    #[serde(default)]
    temperature: Option<f32>,
}

async fn http_put_provider(
    State(state): State<Arc<HubState>>,
    Json(body): Json<ProviderRequest>,
) -> Response {
    let current = match state.store.get_provider_config() {
        Ok(config) => config,
        Err(err) => return error_response(err),
    };
    let update = LegacyProviderConfig {
        base_url: body.base_url.unwrap_or(current.base_url),
        api_key: body.api_key.unwrap_or(current.api_key),
        default_model: body.default_model.unwrap_or(current.default_model),
        temperature: body.temperature.unwrap_or(current.temperature),
    };
    match state.store.set_provider_config(&update) {
        Ok(saved) => Json(provider_view(&saved)).into_response(),
        Err(err) => error_response(err),
    }
}

// ---------------------------------------------------------------------------
// Avatar image upload/serving (File/Pictures/avatars)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadAvatarRequest {
    data_url: String,
}

async fn http_upload_avatar(
    State(state): State<Arc<HubState>>,
    Json(body): Json<UploadAvatarRequest>,
) -> Response {
    match state.store.save_avatar_data_url(&body.data_url) {
        Ok(avatar_image) => Json(json!({ "avatarImage": avatar_image })).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_get_avatar(
    State(state): State<Arc<HubState>>,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    let Some(path) = state.store.avatar_path(&filename) else {
        return api_error(StatusCode::BAD_REQUEST, "invalid avatar filename");
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let content_type = avatar_content_type(&filename);
            let mut response = bytes.into_response();
            response.headers_mut().insert(
                CONTENT_TYPE,
                HeaderValue::from_static(content_type),
            );
            response
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            api_error(StatusCode::NOT_FOUND, format!("avatar {filename} not found"))
        }
        Err(err) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("cannot read avatar {filename}: {err}"),
        ),
    }
}

// ---------------------------------------------------------------------------
// Multi-provider & multi-model management (chat_providers / chat_models)
// ---------------------------------------------------------------------------

async fn http_list_providers(State(state): State<Arc<HubState>>) -> Response {
    match state.store.list_providers() {
        Ok(providers) => Json(providers).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateProviderRequest {
    name: String,
    protocol: String,
    base_url: String,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    sync_to_devices: Option<bool>,
}

async fn http_create_provider(
    State(state): State<Arc<HubState>>,
    Json(body): Json<CreateProviderRequest>,
) -> Response {
    match state.store.create_provider(
        &body.name,
        &body.protocol,
        &body.base_url,
        body.api_key.as_deref().unwrap_or_default(),
        body.sync_to_devices.unwrap_or(true),
    ) {
        Ok(provider) => (StatusCode::CREATED, Json(provider)).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProviderRequest {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    protocol: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    sync_to_devices: Option<bool>,
}

async fn http_update_provider(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<UpdateProviderRequest>,
) -> Response {
    match state.store.update_provider(
        &id,
        body.name.as_deref(),
        body.protocol.as_deref(),
        body.base_url.as_deref(),
        body.api_key.as_deref(),
        body.enabled,
        body.sync_to_devices,
    ) {
        Ok(provider) => Json(provider).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_delete_provider(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.store.delete_provider(&id) {
        Ok(true) => Json(json!({ "ok": true, "deleted": true })).into_response(),
        Ok(false) => api_error(StatusCode::NOT_FOUND, format!("provider {id} not found")),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddModelRequest {
    model_id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    context_length: Option<u32>,
    #[serde(default)]
    temperature: Option<f64>,
}

async fn http_add_model(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<AddModelRequest>,
) -> Response {
    match state.store.add_model(
        &id,
        &body.model_id,
        body.display_name.as_deref().unwrap_or_default(),
        body.context_length,
        body.temperature,
    ) {
        Ok(model) => (StatusCode::CREATED, Json(model)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_delete_model(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.store.delete_model(&id) {
        Ok(true) => Json(json!({ "ok": true, "deleted": true })).into_response(),
        Ok(false) => api_error(StatusCode::NOT_FOUND, format!("model {id} not found")),
        Err(err) => error_response(err),
    }
}

async fn http_export_sync_providers(State(state): State<Arc<HubState>>) -> Response {
    match state.store.export_sync_providers() {
        Ok(providers) => Json(providers).into_response(),
        Err(err) => error_response(err),
    }
}

// ---------------------------------------------------------------------------
// Provider model scan, connectivity probe, model updates, agent config,
// memory, and picture assets
// ---------------------------------------------------------------------------

/// Truncates an upstream response body for error messages.
fn truncate_text(text: &str, limit: usize) -> String {
    let snippet: String = text.chars().take(limit).collect();
    if text.chars().count() > limit {
        format!("{snippet}…")
    } else {
        snippet
    }
}

/// Sends a prepared request and returns `(status, body_text)`.
async fn send_text_request(
    request: reqwest::RequestBuilder,
    label: &str,
) -> Result<(reqwest::StatusCode, String)> {
    let response = request
        .send()
        .await
        .map_err(|err| OrionError::Other(format!("{label} request failed: {err}")))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    Ok((status, text))
}

/// Extracts model ids from a provider's `/models` JSON response.
fn parse_model_ids(protocol: &str, parsed: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    match protocol {
        "gemini" => {
            if let Some(models) = parsed.get("models").and_then(Value::as_array) {
                for model in models {
                    if let Some(name) = model.get("name").and_then(Value::as_str) {
                        let id = name.trim().strip_prefix("models/").unwrap_or(name.trim());
                        if !id.is_empty() {
                            ids.push(id.to_string());
                        }
                    }
                }
            }
        }
        _ => {
            if let Some(data) = parsed.get("data").and_then(Value::as_array) {
                for model in data {
                    if let Some(id) = model.get("id").and_then(Value::as_str) {
                        let id = id.trim();
                        if !id.is_empty() {
                            ids.push(id.to_string());
                        }
                    }
                }
            }
        }
    }
    ids
}

/// Queries the remote models endpoint of a provider and returns discovered
/// model ids. Supports OpenAI, Anthropic, and Gemini protocols.
async fn fetch_provider_models(
    protocol: &str,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<String>> {
    ensure_crypto_provider();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|err| OrionError::Other(format!("cannot build HTTP client: {err}")))?;
    let base = base_url.trim().trim_end_matches('/');
    let api_key = api_key.trim();
    let protocol = protocol.trim().to_ascii_lowercase();
    let protocol = protocol.as_str();

    match protocol {
        "openai" | "ollama" => {
            let url = format!("{base}/models");
            let mut request = client.get(&url).header("Accept", "application/json");
            if !api_key.is_empty() {
                request = request.bearer_auth(api_key);
            }
            let (status, text) = send_text_request(request, "model scan").await?;
            if !status.is_success() {
                return Err(OrionError::Other(format!(
                    "provider returned HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 200)
                )));
            }
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|err| OrionError::Parse(format!("invalid models response: {err}")))?;
            Ok(parse_model_ids("openai", &parsed))
        }
        "anthropic" => {
            let candidates = if base.ends_with("/v1") {
                vec![format!("{base}/models")]
            } else {
                vec![format!("{base}/v1/models"), format!("{base}/models")]
            };
            let mut last_error = String::from("no models endpoint reachable");
            for url in candidates {
                let mut request = client
                    .get(&url)
                    .header("anthropic-version", "2023-06-01")
                    .header("Accept", "application/json");
                if !api_key.is_empty() {
                    request = request.header("x-api-key", api_key);
                }
                let (status, text) = send_text_request(request, "model scan").await?;
                if status.is_success() {
                    let parsed: Value = serde_json::from_str(&text).map_err(|err| {
                        OrionError::Parse(format!("invalid models response: {err}"))
                    })?;
                    return Ok(parse_model_ids("anthropic", &parsed));
                }
                last_error = format!(
                    "provider returned HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 200)
                );
            }
            Err(OrionError::Other(last_error))
        }
        "gemini" => {
            let mut url = reqwest::Url::parse(&format!("{base}/models"))
                .map_err(|err| OrionError::InvalidInput(format!("invalid provider base URL: {err}")))?;
            if !api_key.is_empty() {
                url.query_pairs_mut().append_pair("key", api_key);
            }
            let (status, text) = send_text_request(client.get(url), "model scan").await?;
            if !status.is_success() {
                return Err(OrionError::Other(format!(
                    "provider returned HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 200)
                )));
            }
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|err| OrionError::Parse(format!("invalid models response: {err}")))?;
            Ok(parse_model_ids("gemini", &parsed))
        }
        other => Err(OrionError::InvalidInput(format!(
            "unknown provider protocol: {other}"
        ))),
    }
}

/// Sends a minimal connectivity probe (`max_tokens: 8`, `"Reply OK"`) to a
/// provider/model and returns the model's reply text.
async fn probe_provider_model(
    protocol: &str,
    base_url: &str,
    api_key: &str,
    model_id: &str,
) -> Result<String> {
    ensure_crypto_provider();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|err| OrionError::Other(format!("cannot build HTTP client: {err}")))?;
    let base = base_url.trim().trim_end_matches('/');
    let api_key = api_key.trim();
    let protocol = protocol.trim().to_ascii_lowercase();
    let protocol = protocol.as_str();

    match protocol {
        "anthropic" => {
            let url = if base.ends_with("/v1") {
                format!("{base}/messages")
            } else {
                format!("{base}/v1/messages")
            };
            let payload = json!({
                "model": model_id,
                "max_tokens": 8,
                "messages": [{ "role": "user", "content": "Reply OK" }]
            });
            let mut request = client
                .post(&url)
                .header("anthropic-version", "2023-06-01")
                .json(&payload);
            if !api_key.is_empty() {
                request = request.header("x-api-key", api_key);
            }
            let (status, text) = send_text_request(request, "connectivity probe").await?;
            if !status.is_success() {
                return Err(OrionError::Other(format!(
                    "HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 200)
                )));
            }
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|err| OrionError::Parse(format!("invalid model response: {err}")))?;
            let reply = parsed
                .pointer("/content/0/text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if reply.is_empty() {
                return Err(OrionError::Parse("model response has no text content".into()));
            }
            Ok(reply.to_string())
        }
        "gemini" => {
            let mut url = reqwest::Url::parse(&format!("{base}/models/{model_id}:generateContent"))
                .map_err(|err| {
                    OrionError::InvalidInput(format!("invalid provider base URL: {err}"))
                })?;
            if !api_key.is_empty() {
                url.query_pairs_mut().append_pair("key", api_key);
            }
            let payload = json!({
                "contents": [{ "role": "user", "parts": [{ "text": "Reply OK" }] }],
                "generationConfig": { "maxOutputTokens": 8 }
            });
            let (status, text) =
                send_text_request(client.post(url).json(&payload), "connectivity probe").await?;
            if !status.is_success() {
                return Err(OrionError::Other(format!(
                    "HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 200)
                )));
            }
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|err| OrionError::Parse(format!("invalid model response: {err}")))?;
            let reply = parsed
                .pointer("/candidates/0/content/parts/0/text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if reply.is_empty() {
                return Err(OrionError::Parse("model response has no text content".into()));
            }
            Ok(reply.to_string())
        }
        _ => {
            let url = format!("{base}/chat/completions");
            let payload = json!({
                "model": model_id,
                "messages": [{ "role": "user", "content": "Reply OK" }],
                "max_tokens": 8
            });
            let mut request = client.post(&url).json(&payload);
            if !api_key.is_empty() {
                request = request.bearer_auth(api_key);
            }
            let (status, text) = send_text_request(request, "connectivity probe").await?;
            if !status.is_success() {
                return Err(OrionError::Other(format!(
                    "HTTP {}: {}",
                    status.as_u16(),
                    truncate_text(&text, 200)
                )));
            }
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|err| OrionError::Parse(format!("invalid model response: {err}")))?;
            let reply = parsed
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if reply.is_empty() {
                return Err(OrionError::Parse("model response has no text content".into()));
            }
            Ok(reply.to_string())
        }
    }
}

/// `POST /api/chatnet/v1/providers/{id}/scan-models`: discovers the provider's
/// remote models and upserts them into `chat_models`. Existing models keep
/// their enabled state. Newly discovered models default to enabled only when
/// the scan returns a short list (≤ 5 models), otherwise the user picks.
async fn http_scan_models(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let credentials = match state.store.provider_credentials(&id) {
        Ok(Some(credentials)) => credentials,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, format!("provider {id} not found")),
        Err(err) => return error_response(err),
    };
    let (protocol, base_url, api_key) = credentials;
    let model_ids = match fetch_provider_models(&protocol, &base_url, &api_key).await {
        Ok(ids) => ids,
        Err(err) => return api_error(StatusCode::BAD_GATEWAY, err),
    };
    let default_enabled = model_ids.len() <= 5;
    match state
        .store
        .upsert_scanned_models(&id, &model_ids, default_enabled)
    {
        Ok((added, models)) => Json(json!({
            "scannedCount": model_ids.len(),
            "addedCount": added,
            "models": models,
        }))
        .into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestModelRequest {
    model_id: String,
}

/// `POST /api/chatnet/v1/providers/{id}/test-model`: minimal connectivity probe.
async fn http_test_model(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<TestModelRequest>,
) -> Response {
    let model_id = body.model_id.trim().to_string();
    if model_id.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "modelId is empty");
    }
    let credentials = match state.store.provider_credentials(&id) {
        Ok(Some(credentials)) => credentials,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, format!("provider {id} not found")),
        Err(err) => return error_response(err),
    };
    let (protocol, base_url, api_key) = credentials;
    let started = Instant::now();
    let result = probe_provider_model(&protocol, &base_url, &api_key, &model_id).await;
    let latency_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    match result {
        Ok(reply) => Json(json!({
            "ok": true,
            "latencyMs": latency_ms,
            "message": reply,
        }))
        .into_response(),
        Err(err) => Json(json!({
            "ok": false,
            "latencyMs": latency_ms,
            "message": err.to_string(),
        }))
        .into_response(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateModelRequest {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    temperature: Option<f64>,
    #[serde(default)]
    context_length: Option<u32>,
}

async fn http_update_model(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<UpdateModelRequest>,
) -> Response {
    match state.store.update_model(
        &id,
        body.enabled,
        body.display_name.as_deref(),
        body.temperature,
        body.context_length,
    ) {
        Ok(model) => Json(model).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_get_agent_config(
    State(state): State<Arc<HubState>>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    match state.store.get_agent_config(&uuid) {
        Ok(config) => Json(config).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_put_agent_config(
    State(state): State<Arc<HubState>>,
    AxumPath(uuid): AxumPath<String>,
    Json(config): Json<AgentFullConfig>,
) -> Response {
    match state.store.set_agent_config(&uuid, &config) {
        Ok(saved) => Json(saved).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_list_agent_memories(
    State(state): State<Arc<HubState>>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    match state.store.get_agent(&uuid) {
        Ok(Some(_)) => match state.store.list_agent_memories(&uuid) {
            Ok(memories) => Json(memories).into_response(),
            Err(err) => error_response(err),
        },
        Ok(None) => api_error(StatusCode::NOT_FOUND, format!("agent {uuid} not found")),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddMemoryRequest {
    content: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    importance: Option<u32>,
    #[serde(default)]
    pinned: Option<bool>,
    #[serde(default)]
    source_conversation_id: Option<String>,
}

async fn http_add_agent_memory(
    State(state): State<Arc<HubState>>,
    AxumPath(uuid): AxumPath<String>,
    Json(body): Json<AddMemoryRequest>,
) -> Response {
    match state.store.add_agent_memory(
        &uuid,
        &body.content,
        body.category.as_deref(),
        body.importance,
        body.pinned,
        body.source_conversation_id.as_deref(),
    ) {
        Ok(memory) => (StatusCode::CREATED, Json(memory)).into_response(),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateMemoryRequest {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    importance: Option<u32>,
    #[serde(default)]
    pinned: Option<bool>,
}

async fn http_update_agent_memory(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<UpdateMemoryRequest>,
) -> Response {
    match state.store.update_agent_memory(
        &id,
        body.content.as_deref(),
        body.category.as_deref(),
        body.importance,
        body.pinned,
    ) {
        Ok(memory) => Json(memory).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_delete_agent_memory(
    State(state): State<Arc<HubState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.store.delete_agent_memory(&id) {
        Ok(true) => Json(json!({ "ok": true, "deleted": true })).into_response(),
        Ok(false) => api_error(StatusCode::NOT_FOUND, format!("memory {id} not found")),
        Err(err) => error_response(err),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadAssetRequest {
    data_url: String,
}

async fn http_upload_asset(
    State(state): State<Arc<HubState>>,
    AxumPath(kind): AxumPath<String>,
    Json(body): Json<UploadAssetRequest>,
) -> Response {
    if !ASSET_KINDS.contains(&kind.as_str()) {
        return api_error(
            StatusCode::BAD_REQUEST,
            format!("unknown asset kind: {kind}"),
        );
    }
    match state.store.save_asset_data_url(&kind, &body.data_url) {
        Ok(url) => Json(json!({ "url": url })).into_response(),
        Err(err) => error_response(err),
    }
}

async fn http_get_asset(
    State(state): State<Arc<HubState>>,
    AxumPath((kind, filename)): AxumPath<(String, String)>,
) -> Response {
    if !ASSET_KINDS.contains(&kind.as_str()) {
        return api_error(
            StatusCode::BAD_REQUEST,
            format!("unknown asset kind: {kind}"),
        );
    }
    let Some(path) = state.store.asset_path(&kind, &filename) else {
        return api_error(StatusCode::BAD_REQUEST, "invalid asset filename");
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let content_type = avatar_content_type(&filename);
            let mut response = bytes.into_response();
            response
                .headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
            response
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            api_error(StatusCode::NOT_FOUND, format!("asset {filename} not found"))
        }
        Err(err) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("cannot read asset {filename}: {err}"),
        ),
    }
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

    async fn http_request(port: u16, method: &str, path: &str, body: Option<&Value>) -> (u16, String) {
        let addr = format!("127.0.0.1:{port}");
        let mut stream = TcpStream::connect(&addr).await.unwrap();
        let payload = body.map(Value::to_string).unwrap_or_default();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut buffer = Vec::new();
        stream.read_to_end(&mut buffer).await.unwrap();
        split_http_response(&buffer)
    }

    /// Spawns the console router and the companion chat router on ephemeral ports.
    async fn spawn_console_and_chat(
        dir: &Path,
    ) -> (
        Arc<HubState>,
        u16,
        u16,
        tokio::task::JoinHandle<()>,
        tokio::task::JoinHandle<()>,
    ) {
        let state = Arc::new(HubState::open(dir.to_path_buf()).unwrap());
        let console_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let console_port = console_listener.local_addr().unwrap().port();
        let chat_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let chat_port = chat_listener.local_addr().unwrap().port();
        state.port.store(console_port, Ordering::Relaxed);
        state.chat_port.store(chat_port, Ordering::Relaxed);
        state
            .store
            .ensure_self_hub(console_port, "127.0.0.1")
            .unwrap();

        let console_router = build_router(state.clone());
        let console_task = tokio::spawn(async move {
            let service = console_router.into_make_service_with_connect_info::<SocketAddr>();
            let _ = axum::serve(console_listener, service).await;
        });
        let chat_router = build_chat_router(state.clone());
        let chat_task = tokio::spawn(async move {
            let service = chat_router.into_make_service_with_connect_info::<SocketAddr>();
            let _ = axum::serve(chat_listener, service).await;
        });
        (state, console_port, chat_port, console_task, chat_task)
    }

    #[tokio::test]
    async fn web_console_serves_fluent2_html() {
        let dir = temp_test_dir("console");
        let (_state, port, chat_port, server, chat_server) = spawn_console_and_chat(&dir).await;

        // GET / returns the Fluent 2 console in Simplified Chinese.
        let (code, body) = http_get(port, "/").await;
        assert_eq!(code, 200);
        assert!(body.contains("Omini Chat Net"));
        assert!(body.contains("Chat Net 控制台"));
        assert!(body.contains("#0F6CBD"));
        assert!(body.contains(">设备<"));
        assert!(body.contains(">智能体<"));
        assert!(body.contains(">模型供应商<"));
        assert!(body.contains(">数据<"));
        assert!(body.contains(">多中心<"));
        assert!(body.contains("添加供应商"));
        assert!(body.contains("文字头像"));
        assert!(body.contains("图片头像"));
        assert!(body.contains("角色描述"));
        assert!(body.contains("SQLCipher 加密运行中"));
        assert!(body.contains("打开 AI 聊天 (:9500)"));
        assert!(body.contains(&format!("http://127.0.0.1:{chat_port}/")));
        // Create/edit forms live in the right-side drawer, never inline in the main UI.
        assert!(body.contains("class=\"drawer\""));
        assert!(body.contains("新建智能体"));
        assert!(body.contains("编辑智能体"));
        assert!(body.contains("查看差异"));
        assert!(body.contains("drawer-scrim"));
        let before_script = body.split("<script>").next().unwrap();
        assert!(
            !before_script.contains("<form"),
            "the main console UI must not contain inline forms"
        );
        assert!(body.contains("Powered by Omini Net"));
        assert!(body.contains("<svg"));
        assert!(!body.contains("http://cdn"));
        assert!(!body.contains("https://fonts"));

        // GET /api/chatnet/v1/status returns the camelCase IPC contract.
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
        assert!(
            value["chatUrl"]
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
        let (code, body) =
            http_request(port, "POST", "/api/chatnet/v1/agents", Some(&create_body)).await;
        assert_eq!(code, 201, "unexpected agent create response: {body}");
        let agent: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(agent["name"], "助手");
        assert!(agent["uuid"].as_str().unwrap().len() >= 32);

        server.abort();
        chat_server.abort();
        let _ = server.await;
        let _ = chat_server.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn chat_web_serves_fluent2_html_and_chat_roundtrip_persists() {
        let dir = temp_test_dir("chatweb");
        let (state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        // The companion :9500 client serves the Fluent 2 Omini Chat web UI.
        let (code, body) = http_get(chat_port, "/").await;
        assert_eq!(code, 200);
        assert!(body.contains("Omini Chat"));
        assert!(body.contains("<title>Omini Chat</title>"));
        assert!(body.contains("#0F6CBD"));
        assert!(body.contains("模型与供应商"));
        assert!(body.contains("角色设置"));
        assert!(body.contains("管理控制台 (:9501)"));
        assert!(body.contains("新建对话"));
        assert!(body.contains("对话列表"));
        assert!(body.contains("SQLCipher 已加密"));
        assert!(body.contains("class=\"drawer\""));
        assert!(body.contains("Temperature"));
        assert!(body.contains("文字头像"));
        assert!(body.contains("图片头像"));
        assert!(body.contains("角色描述"));
        assert!(body.contains("新建角色"));
        assert!(body.contains(&format!("http://127.0.0.1:{console_port}/")));
        assert!(!body.contains("http://cdn"));
        assert!(!body.contains("https://fonts"));

        // The chat server advertises both live URLs.
        let (code, body) = http_get(chat_port, "/api/chatnet/v1/status").await;
        assert_eq!(code, 200);
        let status: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            status["chatUrl"].as_str().unwrap(),
            format!("http://127.0.0.1:{chat_port}/")
        );
        assert_eq!(
            status["consoleUrl"].as_str().unwrap(),
            format!("http://127.0.0.1:{console_port}/")
        );

        // The chat web client shares the exact /api/chatnet/v1/ agent endpoints.
        let (code, body) = http_request(
            chat_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({
                "name": "写作助手",
                "avatarText": "写",
                "avatarColor": "#0F6CBD",
                "systemPrompt": "你是一位简洁的中文写作助手",
                "modelName": "gpt-4o"
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected agent create response: {body}");
        let agent: Value = serde_json::from_str(&body).unwrap();
        let agent_uuid = agent["uuid"].as_str().unwrap().to_string();

        // Create a conversation through the /api/chat/ alias on :9500.
        let (code, body) = http_request(
            chat_port,
            "POST",
            "/api/chat/conversations",
            Some(&json!({ "agentUuid": agent_uuid, "title": "新对话" })),
        )
        .await;
        assert_eq!(code, 201, "unexpected conversation create response: {body}");
        let conversation: Value = serde_json::from_str(&body).unwrap();
        let conversation_id = conversation["id"].as_str().unwrap().to_string();
        assert_eq!(conversation["agentUuid"], agent_uuid);

        // Send a message: without a provider key the local assistant replies, and the
        // turn is persisted to SQLCipher plus an immutable version record.
        let (code, body) = http_request(
            chat_port,
            "POST",
            &format!("/api/chat/conversations/{conversation_id}/messages"),
            Some(&json!({ "content": "你好，帮我写一句开场白" })),
        )
        .await;
        assert_eq!(code, 200, "unexpected send response: {body}");
        let turn: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(turn["userMessage"]["role"], "user");
        assert_eq!(turn["userMessage"]["content"], "你好，帮我写一句开场白");
        assert_eq!(turn["assistantMessage"]["role"], "assistant");
        let reply = turn["assistantMessage"]["content"].as_str().unwrap();
        assert!(reply.contains("模型与供应商"), "local reply should guide configuration: {reply}");
        assert_eq!(turn["userMessage"]["conversationId"], conversation_id);

        // Messages are readable from the console port under /api/chatnet/v1/.
        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
        )
        .await;
        assert_eq!(code, 200);
        let messages: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[1]["role"], "assistant");

        // Conversations are listed for the agent, and titled from the first message.
        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/conversations?agentUuid={agent_uuid}"),
        )
        .await;
        assert_eq!(code, 200);
        let list: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["id"], conversation_id);
        assert!(list[0]["title"].as_str().unwrap().contains("你好"));

        // Store-level verification: rows landed in the chat_* tables and versions.
        let stored_messages = state.store.list_messages(&conversation_id).unwrap();
        assert_eq!(stored_messages.len(), 2);
        let versions = state.store.list_versions(Some(&agent_uuid)).unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].op_type, "modify");
        assert_eq!(versions[0].actor, "hub:chat-web");
        assert!(
            versions[0]
                .local_content
                .as_deref()
                .unwrap()
                .contains("你好，帮我写一句开场白")
        );
        // The per-agent write lock was released after the turn.
        assert!(state.store.current_lock(&agent_uuid).is_none());

        // Provider config roundtrip: the key is stored in SQLCipher and masked on GET.
        let (code, body) = http_request(
            chat_port,
            "PUT",
            "/api/chat/provider",
            Some(&json!({
                "baseUrl": "https://api.example.com/v1/",
                "apiKey": "sk-secret-123456",
                "defaultModel": "gpt-4o-mini",
                "temperature": 0.3
            })),
        )
        .await;
        assert_eq!(code, 200, "unexpected provider save response: {body}");
        assert!(!body.contains("sk-secret-123456"), "API key must be masked");
        let (code, body) = http_get(console_port, "/api/chatnet/v1/provider").await;
        assert_eq!(code, 200);
        let provider: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(provider["baseUrl"], "https://api.example.com/v1");
        assert_eq!(provider["hasApiKey"], true);
        assert!(provider["apiKeyMasked"].as_str().unwrap().ends_with("3456"));
        assert_eq!(provider["defaultModel"], "gpt-4o-mini");
        assert!((provider["temperature"].as_f64().unwrap() - 0.3).abs() < 1e-4);
        assert!(!body.contains("sk-secret-123456"));
        assert_eq!(
            state.store.get_provider_config().unwrap().api_key,
            "sk-secret-123456"
        );

        // Deleting the conversation removes it together with its messages.
        let (code, _) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/conversations/{conversation_id}"),
            None,
        )
        .await;
        assert_eq!(code, 200);
        assert!(state.store.list_messages(&conversation_id).unwrap().is_empty());
        let (code, _) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/conversations/{conversation_id}"),
            None,
        )
        .await;
        assert_eq!(code, 404);

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    async fn http_get_raw(port: u16, path: &str) -> (u16, String, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut buffer = Vec::new();
        stream.read_to_end(&mut buffer).await.unwrap();
        let split = buffer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map(|index| index + 4)
            .unwrap_or(buffer.len());
        let head = String::from_utf8_lossy(&buffer[..split]).to_string();
        let status = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        (status, head, buffer[split..].to_vec())
    }

    fn test_avatar_data_url() -> String {
        use base64::Engine as _;
        let bytes = b"ominichat-avatar-png-bytes";
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    }

    #[tokio::test]
    async fn avatar_upload_saves_to_pictures_and_serves_back() {
        let dir = temp_test_dir("avatars");
        let (_state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        // Upload a PNG data URL; the file lands in File/Pictures/avatars/.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/avatars",
            Some(&json!({ "dataUrl": test_avatar_data_url() })),
        )
        .await;
        assert_eq!(code, 200, "unexpected avatar upload response: {body}");
        let uploaded: Value = serde_json::from_str(&body).unwrap();
        let avatar_image = uploaded["avatarImage"].as_str().unwrap().to_string();
        let filename = avatar_image
            .strip_prefix("/api/chatnet/v1/avatars/")
            .expect("avatarImage must point at the avatar route");
        assert!(filename.ends_with(".png"));
        let saved = dir.join("File").join("Pictures").join("avatars").join(filename);
        assert!(saved.is_file(), "avatar file must exist on disk: {}", saved.display());
        assert_eq!(std::fs::read(&saved).unwrap(), b"ominichat-avatar-png-bytes");

        // GET serves the exact bytes with the matching Content-Type.
        let (code, head, body_bytes) =
            http_get_raw(console_port, &avatar_image).await;
        assert_eq!(code, 200);
        assert!(head.to_ascii_lowercase().contains("content-type: image/png"), "{head}");
        assert_eq!(body_bytes, b"ominichat-avatar-png-bytes");

        // The :9500 chat server exposes the same avatar route.
        let (code, _, body_bytes) = http_get_raw(chat_port, &avatar_image).await;
        assert_eq!(code, 200);
        assert_eq!(body_bytes, b"ominichat-avatar-png-bytes");

        // Path traversal attempts never reach other files.
        let (code, _) = http_get(console_port, "/api/chatnet/v1/avatars/..%2F..%2Fomini-chat.db").await;
        assert_ne!(code, 200, "path traversal must be rejected");
        let (code, _) = http_get(console_port, "/api/chatnet/v1/avatars/..%2Favatars%2Fother.png").await;
        assert_ne!(code, 200, "nested paths must be rejected");

        // Unsupported / malformed uploads are rejected with 400.
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/avatars",
            Some(&json!({ "dataUrl": "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=" })),
        )
        .await;
        assert_eq!(code, 400);
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/avatars",
            Some(&json!({ "dataUrl": "not-a-data-url" })),
        )
        .await;
        assert_eq!(code, 400);

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn multi_provider_and_model_crud_masks_keys_and_exports() {
        let dir = temp_test_dir("providers");
        let (state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        // Create a synced provider; the raw key is never echoed back.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "OpenAI",
                "protocol": "openai",
                "baseUrl": "https://api.example.com/v1/",
                "apiKey": "sk-secret-123456",
                "syncToDevices": true
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected provider create response: {body}");
        assert!(!body.contains("sk-secret-123456"), "raw API key must never be returned");
        let provider: Value = serde_json::from_str(&body).unwrap();
        let provider_id = provider["id"].as_str().unwrap().to_string();
        assert_eq!(provider["name"], "OpenAI");
        assert_eq!(provider["protocol"], "openai");
        assert_eq!(provider["baseUrl"], "https://api.example.com/v1");
        assert_eq!(provider["hasApiKey"], true);
        assert_eq!(provider["apiKeyPreview"], "sk-••••3456");
        assert_eq!(provider["syncToDevices"], true);
        assert_eq!(provider["enabled"], true);
        assert!(provider["models"].as_array().unwrap().is_empty());

        // Second provider is local-only (syncToDevices = false).
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "Local LLM",
                "protocol": "openai",
                "baseUrl": "http://192.168.1.50:8000/v1",
                "apiKey": "local-key-9999",
                "syncToDevices": false
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected provider create response: {body}");
        let local_provider: Value = serde_json::from_str(&body).unwrap();
        let local_provider_id = local_provider["id"].as_str().unwrap().to_string();

        // Invalid protocol is rejected.
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "Bad",
                "protocol": "ftp",
                "baseUrl": "https://bad.example.com"
            })),
        )
        .await;
        assert_eq!(code, 400);

        // Add models under the OpenAI provider.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{provider_id}/models"),
            Some(&json!({
                "modelId": "gpt-4o-mini",
                "displayName": "GPT-4o mini",
                "contextLength": 128000,
                "temperature": 0.4
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected model create response: {body}");
        let model: Value = serde_json::from_str(&body).unwrap();
        let model_row_id = model["id"].as_str().unwrap().to_string();
        assert_eq!(model["providerId"], provider_id);
        assert_eq!(model["modelId"], "gpt-4o-mini");
        assert_eq!(model["displayName"], "GPT-4o mini");
        assert_eq!(model["contextLength"], 128000);
        assert!((model["temperature"].as_f64().unwrap() - 0.4).abs() < 1e-6);
        assert_eq!(model["enabled"], true);

        // Adding a model to an unknown provider is a 404.
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers/does-not-exist/models",
            Some(&json!({ "modelId": "x" })),
        )
        .await;
        assert_eq!(code, 404);

        // List (also reachable via the :9500 /api/chat alias) returns nested models, masked keys.
        let (code, body) = http_get(chat_port, "/api/chat/providers").await;
        assert_eq!(code, 200);
        assert!(!body.contains("sk-secret-123456"));
        assert!(!body.contains("local-key-9999"));
        let listed: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(listed.len(), 2);
        let openai = listed.iter().find(|p| p["id"] == provider_id.as_str()).unwrap();
        assert_eq!(openai["models"].as_array().unwrap().len(), 1);
        assert_eq!(openai["models"][0]["modelId"], "gpt-4o-mini");
        assert_eq!(openai["apiKeyPreview"], "sk-••••3456");

        // Updating with an empty API key keeps the stored key.
        let (code, body) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/providers/{provider_id}"),
            Some(&json!({
                "name": "OpenAI (Edited)",
                "apiKey": "",
                "syncToDevices": false
            })),
        )
        .await;
        assert_eq!(code, 200, "unexpected provider update response: {body}");
        let updated: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(updated["name"], "OpenAI (Edited)");
        assert_eq!(updated["syncToDevices"], false);
        assert_eq!(updated["hasApiKey"], true);
        assert_eq!(updated["apiKeyPreview"], "sk-••••3456");
        assert_eq!(updated["models"].as_array().unwrap().len(), 1);
        assert_eq!(
            state.store.list_providers().unwrap().iter()
                .find(|p| p.id == provider_id).unwrap().api_key_preview,
            "sk-••••3456"
        );

        // Export-sync includes only sync_to_devices providers, with raw keys.
        let (code, body) = http_get(console_port, "/api/chatnet/v1/providers/export-sync").await;
        assert_eq!(code, 200);
        let exported: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(exported.len(), 0, "both providers have sync disabled now");

        // Re-enable sync on OpenAI and verify the export contains its raw key + models.
        let (code, _) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/providers/{provider_id}"),
            Some(&json!({ "syncToDevices": true })),
        )
        .await;
        assert_eq!(code, 200);
        let (code, body) = http_get(console_port, "/api/chatnet/v1/providers/export-sync").await;
        assert_eq!(code, 200);
        let exported: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(exported.len(), 1);
        assert_eq!(exported[0]["id"], provider_id.as_str());
        assert_eq!(exported[0]["apiKey"], "sk-secret-123456");
        assert_eq!(exported[0]["models"].as_array().unwrap().len(), 1);
        assert!(
            exported.iter().all(|p| p["id"] != local_provider_id.as_str()),
            "providers without sync_to_devices must not be exported"
        );

        // Delete a model, then delete a provider (cascade deletes its models).
        let (code, _) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/models/{model_row_id}"),
            None,
        )
        .await;
        assert_eq!(code, 200);
        let (code, _) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/models/{model_row_id}"),
            None,
        )
        .await;
        assert_eq!(code, 404);
        let (code, _) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{local_provider_id}/models"),
            Some(&json!({ "modelId": "llama3", "displayName": "Llama 3" })),
        )
        .await;
        assert_eq!(code, 201);
        let (code, body) = http_get(console_port, "/api/chatnet/v1/providers").await;
        assert_eq!(code, 200);
        let listed: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(listed.len(), 2);

        let (code, _) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/providers/{local_provider_id}"),
            None,
        )
        .await;
        assert_eq!(code, 200);
        let (code, _) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/providers/{local_provider_id}"),
            None,
        )
        .await;
        assert_eq!(code, 404);
        let remaining = state.store.list_providers().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, provider_id);
        assert!(
            !state.store.delete_model("llama3").unwrap(),
            "cascade delete must remove the provider's models"
        );

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn agent_character_fields_roundtrip_through_sqlcipher() {
        let dir = temp_test_dir("agentcharacter");
        let (state, console_port, _chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        // Provider + model for the agent link.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "OpenAI",
                "protocol": "openai",
                "baseUrl": "https://api.example.com/v1",
                "apiKey": "sk-agent-test-1234"
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected provider create response: {body}");
        let provider_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{provider_id}/models"),
            Some(&json!({ "modelId": "gpt-4o", "displayName": "GPT-4o", "temperature": 0.6 })),
        )
        .await;
        assert_eq!(code, 201, "unexpected model create response: {body}");
        let model_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();

        // Create the agent with description + data-URL avatar + provider/model links.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({
                "name": "艾莉娅",
                "avatarText": "艾",
                "avatarColor": "#0F6CBD",
                "description": "一位来自星空的温柔向导。",
                "avatarImage": test_avatar_data_url(),
                "providerId": provider_id,
                "modelId": model_id,
                "modelName": "gpt-4o"
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected agent create response: {body}");
        let agent: Value = serde_json::from_str(&body).unwrap();
        let agent_uuid = agent["uuid"].as_str().unwrap().to_string();
        assert_eq!(agent["name"], "艾莉娅");
        assert_eq!(agent["description"], "一位来自星空的温柔向导。");
        assert_eq!(agent["providerId"], provider_id);
        assert_eq!(agent["modelId"], model_id);
        let avatar_route = agent["avatarImage"].as_str().unwrap().to_string();
        let filename = avatar_route
            .strip_prefix("/api/chatnet/v1/avatars/")
            .expect("data-URL avatar must be persisted and exposed via the avatar route");
        assert!(
            dir.join("File").join("Pictures").join("avatars").join(filename).is_file(),
            "avatar image must be saved under File/Pictures/avatars/"
        );

        // An agent created without an image avatar keeps `avatarImage = null`.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({ "name": "文字角色", "avatarText": "字" })),
        )
        .await;
        assert_eq!(code, 201);
        let plain: Value = serde_json::from_str(&body).unwrap();
        assert!(plain["avatarImage"].is_null());
        assert_eq!(plain["description"], "");

        // Update the agent's description, avatar and provider link.
        let (code, body) = http_request(
            console_port,
            "PUT",
            "/api/chatnet/v1/agents",
            Some(&json!({
                "uuid": agent_uuid,
                "name": "艾莉娅",
                "description": "更新后的角色描述",
                "avatarImage": "",
                "providerId": "",
                "modelId": "",
                "systemPrompt": "你是艾莉娅。"
            })),
        )
        .await;
        assert_eq!(code, 200, "unexpected agent update response: {body}");
        let updated: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(updated["description"], "更新后的角色描述");
        assert!(updated["avatarImage"].is_null());
        assert!(updated["providerId"].is_null());
        assert_eq!(updated["systemPrompt"], "你是艾莉娅。");

        // Restore the image + provider link, then verify the SQLCipher roundtrip.
        let (code, body) = http_request(
            console_port,
            "PUT",
            "/api/chatnet/v1/agents",
            Some(&json!({
                "uuid": agent_uuid,
                "name": "艾莉娅",
                "description": "一位来自星空的温柔向导。",
                "avatarImage": avatar_route,
                "providerId": provider_id,
                "modelId": model_id
            })),
        )
        .await;
        assert_eq!(code, 200, "unexpected agent update response: {body}");

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;

        // Re-open the encrypted database from disk: every field survived.
        let reopened = ChatStore::open(&dir).unwrap();
        let stored = reopened.get_agent(&agent_uuid).unwrap().unwrap();
        assert_eq!(stored.description, "一位来自星空的温柔向导。");
        assert_eq!(stored.avatar_image.as_deref(), Some(avatar_route.as_str()));
        assert_eq!(stored.provider_id.as_deref(), Some(provider_id.as_str()));
        assert_eq!(stored.model_id.as_deref(), Some(model_id.as_str()));
        assert_eq!(stored.system_prompt, "你是艾莉娅。");
        let stored_models = reopened.list_providers().unwrap();
        assert_eq!(stored_models[0].models.len(), 1);
        assert_eq!(stored_models[0].models[0].model_id, "gpt-4o");
        let _ = state;

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn model_id_parsers_handle_openai_anthropic_and_gemini_shapes() {
        let openai = json!({ "data": [{ "id": "gpt-4o" }, { "id": " gpt-4o-mini " }, { "id": "" }] });
        assert_eq!(
            parse_model_ids("openai", &openai),
            vec!["gpt-4o".to_string(), "gpt-4o-mini".to_string()]
        );
        assert_eq!(
            parse_model_ids("anthropic", &openai),
            vec!["gpt-4o".to_string(), "gpt-4o-mini".to_string()]
        );
        let gemini = json!({
            "models": [
                { "name": "models/gemini-2.0-flash" },
                { "name": "models/gemini-2.5-pro" }
            ]
        });
        assert_eq!(
            parse_model_ids("gemini", &gemini),
            vec!["gemini-2.0-flash".to_string(), "gemini-2.5-pro".to_string()]
        );
        let empty = json!({ "object": "list", "data": [] });
        assert!(parse_model_ids("openai", &empty).is_empty());
    }

    #[tokio::test]
    async fn agent_full_config_roundtrip_through_sqlcipher() {
        let dir = temp_test_dir("agentconfig");
        let (_state, console_port, _chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        // Create an agent, then read its default config.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({ "name": "艾莉娅", "avatarText": "艾" })),
        )
        .await;
        assert_eq!(code, 201, "unexpected agent create response: {body}");
        let uuid = serde_json::from_str::<Value>(&body).unwrap()["uuid"]
            .as_str()
            .unwrap()
            .to_string();

        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/agents/{uuid}/config"),
        )
        .await;
        assert_eq!(code, 200, "unexpected config get response: {body}");
        let defaults: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(defaults["basic"]["temperature"], 0.7);
        assert_eq!(defaults["basic"]["topP"], 1.0);
        assert!(defaults["basic"]["contextCount"].is_null());
        assert_eq!(defaults["basic"]["reasoningEffort"], "off");
        assert_eq!(defaults["basic"]["stream"], true);
        assert_eq!(defaults["memory"]["maxMemories"], 20);
        assert_eq!(defaults["prompt"]["injectDatetime"], false);
        assert_eq!(defaults["localTools"]["calculator"], false);
        assert_eq!(defaults["regex"]["enabled"], false);
        assert!(defaults["regex"]["rules"].as_array().unwrap().is_empty());
        assert!(defaults["character"]["relationships"].as_array().unwrap().is_empty());

        let full_config = json!({
            "basic": {
                "temperature": 0.4,
                "topP": 0.9,
                "topE": 0.5,
                "contextCount": 12,
                "reasoningEffort": "high",
                "maxTokens": 2048,
                "stream": false,
                "chatBackgroundLandscape": "/api/chatnet/v1/assets/backgrounds/landscape.png",
                "chatBackgroundPortrait": "/api/chatnet/v1/assets/backgrounds/portrait.png"
            },
            "character": {
                "basicSetting": "来自星空的温柔向导",
                "appearanceText": "银色长发，星辰瞳色",
                "appearanceImages": ["/api/chatnet/v1/assets/appearances/a.png"],
                "personality": "温柔、耐心",
                "speechStyle": "轻声细语",
                "exampleDialogues": "你好呀，旅人。",
                "relationships": [
                    { "id": "rel-1", "targetName": "小明", "affix": "青梅竹马", "description": "一起长大的伙伴" },
                    { "id": "rel-2", "targetName": "导师", "affix": "「引路人」", "description": "教会她观星" }
                ]
            },
            "prompt": { "systemPrompt": "你是艾莉娅，请保持角色设定。", "injectDatetime": true },
            "memory": {
                "enabled": true,
                "extractModelId": "gpt-4o-mini",
                "maxMemories": 42,
                "extractPrompt": "请从对话中提取长期记忆。"
            },
            "localTools": {
                "calculator": true,
                "askUser": false,
                "queryLocation": true,
                "queryTime": false,
                "queryClipboard": true
            },
            "customRequest": {
                "extraBodyJson": "{\"top_k\": 40}",
                "extraHeadersJson": "{\"X-Test\": \"1\"}"
            },
            "regex": {
                "enabled": true,
                "rules": [
                    {
                        "id": "rule-1",
                        "name": "隐藏思考过程",
                        "pattern": "<think>[\\s\\S]*?</think>",
                        "replacement": "",
                        "scope": "assistant",
                        "mode": "visual_only",
                        "enabled": true
                    }
                ]
            }
        });

        let (code, body) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/agents/{uuid}/config"),
            Some(&full_config),
        )
        .await;
        assert_eq!(code, 200, "unexpected config save response: {body}");
        let saved: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(saved["character"]["relationships"][1]["affix"], "「引路人」");
        assert_eq!(saved["regex"]["rules"][0]["mode"], "visual_only");

        // GET returns the exact persisted structure.
        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/agents/{uuid}/config"),
        )
        .await;
        assert_eq!(code, 200);
        let loaded: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(loaded["basic"]["contextCount"], 12);
        assert_eq!(loaded["basic"]["reasoningEffort"], "high");
        assert_eq!(loaded["basic"]["chatBackgroundPortrait"], "/api/chatnet/v1/assets/backgrounds/portrait.png");
        assert_eq!(loaded["character"]["appearanceImages"][0], "/api/chatnet/v1/assets/appearances/a.png");
        assert_eq!(loaded["character"]["relationships"].as_array().unwrap().len(), 2);
        assert_eq!(loaded["prompt"]["systemPrompt"], "你是艾莉娅，请保持角色设定。");
        assert_eq!(loaded["memory"]["maxMemories"], 42);
        assert_eq!(loaded["localTools"]["queryClipboard"], true);
        assert_eq!(loaded["customRequest"]["extraBodyJson"], "{\"top_k\": 40}");
        assert_eq!(loaded["regex"]["rules"][0]["pattern"], "<think>[\\s\\S]*?</think>");

        // Unknown agents are a 404 on both verbs.
        let (code, _) = http_get(console_port, "/api/chatnet/v1/agents/does-not-exist/config").await;
        assert_eq!(code, 404);
        let (code, _) = http_request(
            console_port,
            "PUT",
            "/api/chatnet/v1/agents/does-not-exist/config",
            Some(&full_config),
        )
        .await;
        assert_eq!(code, 404);

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;

        // Re-open the encrypted database from disk: the config survived.
        let reopened = ChatStore::open(&dir).unwrap();
        let persisted = reopened.get_agent_config(&uuid).unwrap();
        assert!((persisted.basic.temperature - 0.4).abs() < 1e-9);
        assert!((persisted.basic.top_p - 0.9).abs() < 1e-9);
        assert_eq!(persisted.basic.top_e, Some(0.5));
        assert_eq!(persisted.basic.context_count, Some(12));
        assert_eq!(persisted.basic.reasoning_effort, "high");
        assert_eq!(persisted.basic.max_tokens, Some(2048));
        assert!(!persisted.basic.stream);
        assert_eq!(persisted.character.relationships.len(), 2);
        assert_eq!(persisted.character.relationships[0].affix, "青梅竹马");
        assert_eq!(persisted.prompt.system_prompt, "你是艾莉娅，请保持角色设定。");
        assert!(persisted.prompt.inject_datetime);
        assert!(persisted.memory.enabled);
        assert_eq!(persisted.memory.max_memories, 42);
        assert!(persisted.local_tools.calculator);
        assert_eq!(persisted.custom_request.extra_headers_json, "{\"X-Test\": \"1\"}");
        assert!(persisted.regex.enabled);
        assert_eq!(persisted.regex.rules.len(), 1);
        assert_eq!(persisted.regex.rules[0].scope, "assistant");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn chat_agent_memories_crud_persists() {
        let dir = temp_test_dir("agentmemories");
        let (_state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({ "name": "记忆助手", "avatarText": "记" })),
        )
        .await;
        assert_eq!(code, 201, "unexpected agent create response: {body}");
        let uuid = serde_json::from_str::<Value>(&body).unwrap()["uuid"]
            .as_str()
            .unwrap()
            .to_string();

        // Fresh agent has no memories.
        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/agents/{uuid}/memories"),
        )
        .await;
        assert_eq!(code, 200);
        assert!(serde_json::from_str::<Vec<Value>>(&body).unwrap().is_empty());

        // Add a memory with explicit category and importance.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/agents/{uuid}/memories"),
            Some(&json!({ "content": "用户喜欢喝乌龙茶", "category": "preference", "importance": 5 })),
        )
        .await;
        assert_eq!(code, 201, "unexpected memory create response: {body}");
        let first: Value = serde_json::from_str(&body).unwrap();
        let first_id = first["id"].as_str().unwrap().to_string();
        assert_eq!(first["agentUuid"], uuid);
        assert_eq!(first["content"], "用户喜欢喝乌龙茶");
        assert_eq!(first["category"], "preference");
        assert_eq!(first["importance"], 5);
        assert!(first["createdAtMs"].as_u64().unwrap() > 0);

        // Defaults apply when category/importance are omitted; importance clamps to 1..=5.
        let (code, body) = http_request(
            chat_port,
            "POST",
            &format!("/api/chatnet/v1/agents/{uuid}/memories"),
            Some(&json!({ "content": "用户是一名工程师", "importance": 99 })),
        )
        .await;
        assert_eq!(code, 201, "unexpected memory create response: {body}");
        let second: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(second["category"], "general");
        assert_eq!(second["importance"], 5);

        // Validation: empty content is 400, unknown agent is 404.
        let (code, _) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/agents/{uuid}/memories"),
            Some(&json!({ "content": "   " })),
        )
        .await;
        assert_eq!(code, 400);
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents/does-not-exist/memories",
            Some(&json!({ "content": "x" })),
        )
        .await;
        assert_eq!(code, 404);
        let (code, _) = http_get(console_port, "/api/chatnet/v1/agents/does-not-exist/memories").await;
        assert_eq!(code, 404);

        // List returns both rows in creation order.
        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/agents/{uuid}/memories"),
        )
        .await;
        assert_eq!(code, 200);
        let listed: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0]["content"], "用户喜欢喝乌龙茶");
        assert_eq!(listed[1]["content"], "用户是一名工程师");

        // Delete removes one row; deleting again is a 404.
        let (code, body) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/memories/{first_id}"),
            None,
        )
        .await;
        assert_eq!(code, 200, "unexpected memory delete response: {body}");
        let (code, _) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/memories/{first_id}"),
            None,
        )
        .await;
        assert_eq!(code, 404);
        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/agents/{uuid}/memories"),
        )
        .await;
        assert_eq!(code, 200);
        let listed: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["content"], "用户是一名工程师");

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;

        // Re-open the encrypted database: the remaining memory survived.
        let reopened = ChatStore::open(&dir).unwrap();
        let persisted = reopened.list_agent_memories(&uuid).unwrap();
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].content, "用户是一名工程师");
        assert_eq!(persisted[0].category, "general");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn picture_assets_upload_and_serve_for_backgrounds_and_appearances() {
        let dir = temp_test_dir("assets");
        let (_state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        for kind in ["backgrounds", "appearances"] {
            let (code, body) = http_request(
                console_port,
                "POST",
                &format!("/api/chatnet/v1/assets/{kind}"),
                Some(&json!({ "dataUrl": test_avatar_data_url() })),
            )
            .await;
            assert_eq!(code, 200, "unexpected {kind} upload response: {body}");
            let uploaded: Value = serde_json::from_str(&body).unwrap();
            let url = uploaded["url"].as_str().unwrap().to_string();
            let prefix = format!("/api/chatnet/v1/assets/{kind}/");
            let filename = url
                .strip_prefix(&prefix)
                .unwrap_or_else(|| panic!("asset url must point at the {kind} route: {url}"));
            assert!(filename.ends_with(".png"));
            let saved = dir
                .join("File")
                .join("Pictures")
                .join(kind)
                .join(filename);
            assert!(saved.is_file(), "asset file must exist on disk: {}", saved.display());
            assert_eq!(std::fs::read(&saved).unwrap(), b"ominichat-avatar-png-bytes");

            // GET serves the exact bytes with the matching Content-Type.
            let (code, head, bytes) = http_get_raw(console_port, &url).await;
            assert_eq!(code, 200, "asset GET failed for {url}");
            assert!(head.to_ascii_lowercase().contains("content-type: image/png"), "{head}");
            assert_eq!(bytes, b"ominichat-avatar-png-bytes");

            // The :9500 chat server exposes the same asset routes via /api/chat/.
            let chat_url = url.replace("/api/chatnet/v1/", "/api/chat/");
            let (code, _, bytes) = http_get_raw(chat_port, &chat_url).await;
            assert_eq!(code, 200, "chat alias asset GET failed for {chat_url}");
            assert_eq!(bytes, b"ominichat-avatar-png-bytes");
        }

        // Unknown kinds and path traversal are rejected.
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/assets/secrets",
            Some(&json!({ "dataUrl": test_avatar_data_url() })),
        )
        .await;
        assert_eq!(code, 400);
        let (code, _) = http_get(console_port, "/api/chatnet/v1/assets/backgrounds/..%2F..%2Fomini-chat.db").await;
        assert_ne!(code, 200, "path traversal must be rejected");
        let (code, _) = http_get(console_port, "/api/chatnet/v1/assets/secrets/other.png").await;
        assert_ne!(code, 200);
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/assets/backgrounds",
            Some(&json!({ "dataUrl": "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=" })),
        )
        .await;
        assert_eq!(code, 400);
        let (code, _) = http_get(console_port, "/api/chatnet/v1/assets/backgrounds/missing.png").await;
        assert_eq!(code, 404);

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spawns a tiny mock OpenAI-compatible provider on an ephemeral port.
    /// `/v1/models` requires `Authorization: Bearer sk-scan-test`; `/v1/chat/completions`
    /// answers "OK" for every model except `broken-model` (HTTP 500).
    async fn spawn_mock_provider(model_ids: &[&'static str]) -> (u16, tokio::task::JoinHandle<()>) {
        let models: Vec<Value> = model_ids.iter().map(|id| json!({ "id": id })).collect();
        let router = Router::new()
            .route(
                "/v1/models",
                get(move |headers: axum::http::HeaderMap| {
                    let models = models.clone();
                    async move {
                        let auth = headers
                            .get("authorization")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or("");
                        if auth != "Bearer sk-scan-test" {
                            return (
                                StatusCode::UNAUTHORIZED,
                                Json(json!({ "error": "invalid api key" })),
                            )
                                .into_response();
                        }
                        Json(json!({ "object": "list", "data": models })).into_response()
                    }
                }),
            )
            .route(
                "/v1/chat/completions",
                post(|Json(body): Json<Value>| async move {
                    let model = body["model"].as_str().unwrap_or("").to_string();
                    if model == "broken-model" {
                        return (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(json!({ "error": "mock failure" })),
                        )
                            .into_response();
                    }
                    Json(json!({
                        "choices": [{ "message": { "role": "assistant", "content": "OK" } }]
                    }))
                    .into_response()
                }),
            );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (port, task)
    }

    #[tokio::test]
    async fn model_toggle_and_provider_scan_and_test_endpoints() {
        let dir = temp_test_dir("modelscan");
        let (_state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        // Large remote catalog (> 5 models): newly discovered models start disabled.
        let big_models: Vec<&'static str> = vec![
            "mock-model-1",
            "mock-model-2",
            "mock-model-3",
            "mock-model-4",
            "mock-model-5",
            "mock-model-6",
            "broken-model",
        ];
        let (big_port, big_task) = spawn_mock_provider(&big_models).await;
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "Mock Big",
                "protocol": "openai",
                "baseUrl": format!("http://127.0.0.1:{big_port}/v1"),
                "apiKey": "sk-scan-test"
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected provider create response: {body}");
        let big_provider_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();

        // scan-models (also reachable via the :9500 /api/chat alias).
        let (code, body) = http_request(
            chat_port,
            "POST",
            &format!("/api/chat/providers/{big_provider_id}/scan-models"),
            None,
        )
        .await;
        assert_eq!(code, 200, "unexpected scan response: {body}");
        let scanned: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(scanned["scannedCount"], 7);
        assert_eq!(scanned["addedCount"], 7);
        let models = scanned["models"].as_array().unwrap();
        assert_eq!(models.len(), 7);
        assert!(
            models.iter().all(|model| model["enabled"] == false),
            "a catalog larger than 5 models must default to disabled: {body}"
        );
        let first_model_id = models[0]["id"].as_str().unwrap().to_string();
        assert_eq!(models[0]["modelId"], "mock-model-1");
        assert_eq!(models[0]["displayName"], "mock-model-1");
        assert_eq!(models[0]["providerId"], big_provider_id.as_str());

        // Enable one model with PUT /models/{id}.
        let (code, body) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/models/{first_model_id}"),
            Some(&json!({ "enabled": true, "displayName": "Mock 1", "temperature": 0.2, "contextLength": 64000 })),
        )
        .await;
        assert_eq!(code, 200, "unexpected model update response: {body}");
        let updated: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(updated["enabled"], true);
        assert_eq!(updated["displayName"], "Mock 1");
        assert!((updated["temperature"].as_f64().unwrap() - 0.2).abs() < 1e-6);
        assert_eq!(updated["contextLength"], 64000);

        // Disable a different model and verify partial updates keep other fields.
        let second_model_id = models[1]["id"].as_str().unwrap().to_string();
        let (code, body) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/models/{second_model_id}"),
            Some(&json!({ "displayName": "Renamed 2" })),
        )
        .await;
        assert_eq!(code, 200, "unexpected model update response: {body}");
        let renamed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(renamed["displayName"], "Renamed 2");
        assert_eq!(renamed["enabled"], false);
        let (code, _) = http_request(
            console_port,
            "PUT",
            "/api/chatnet/v1/models/does-not-exist",
            Some(&json!({ "enabled": true })),
        )
        .await;
        assert_eq!(code, 404);

        // Re-scanning adds nothing and preserves the user's enabled/renamed state.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{big_provider_id}/scan-models"),
            None,
        )
        .await;
        assert_eq!(code, 200, "unexpected rescan response: {body}");
        let rescanned: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(rescanned["scannedCount"], 7);
        assert_eq!(rescanned["addedCount"], 0);
        let rescanned_models = rescanned["models"].as_array().unwrap();
        let rescanned_first = rescanned_models
            .iter()
            .find(|model| model["id"] == first_model_id.as_str())
            .unwrap();
        assert_eq!(rescanned_first["enabled"], true);
        assert_eq!(rescanned_first["displayName"], "Mock 1");
        let rescanned_second = rescanned_models
            .iter()
            .find(|model| model["id"] == second_model_id.as_str())
            .unwrap();
        assert_eq!(rescanned_second["displayName"], "Renamed 2");

        // Small remote catalog (<= 5 models): newly discovered models start enabled.
        let small_port_result = spawn_mock_provider(&["small-a", "small-b"]).await;
        let (small_port, small_task) = small_port_result;
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "Mock Small",
                "protocol": "openai",
                "baseUrl": format!("http://127.0.0.1:{small_port}/v1"),
                "apiKey": "sk-scan-test"
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected provider create response: {body}");
        let small_provider_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{small_provider_id}/scan-models"),
            None,
        )
        .await;
        assert_eq!(code, 200, "unexpected scan response: {body}");
        let scanned: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(scanned["scannedCount"], 2);
        assert_eq!(scanned["addedCount"], 2);
        assert!(scanned["models"]
            .as_array()
            .unwrap()
            .iter()
            .all(|model| model["enabled"] == true));

        // Wrong API key: the mock rejects the scan with 401 → endpoint returns 502.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "Mock Bad Key",
                "protocol": "openai",
                "baseUrl": format!("http://127.0.0.1:{small_port}/v1"),
                "apiKey": "sk-wrong"
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected provider create response: {body}");
        let bad_provider_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{bad_provider_id}/scan-models"),
            None,
        )
        .await;
        assert_eq!(code, 502, "unexpected bad-key scan response: {body}");
        assert!(body.contains("401"), "error should surface the upstream status: {body}");

        // Unknown provider for scan/test is a 404.
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers/does-not-exist/scan-models",
            None,
        )
        .await;
        assert_eq!(code, 404);

        // Connectivity probe: success reports ok + latency + reply.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{big_provider_id}/test-model"),
            Some(&json!({ "modelId": "mock-model-1" })),
        )
        .await;
        assert_eq!(code, 200, "unexpected test-model response: {body}");
        let probe: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(probe["ok"], true);
        assert!(probe["latencyMs"].is_u64(), "latencyMs must be a number: {body}");
        assert_eq!(probe["message"], "OK");

        // Connectivity probe: upstream failure reports ok=false with the error message.
        let (code, body) = http_request(
            chat_port,
            "POST",
            &format!("/api/chat/providers/{big_provider_id}/test-model"),
            Some(&json!({ "modelId": "broken-model" })),
        )
        .await;
        assert_eq!(code, 200, "unexpected test-model response: {body}");
        let probe: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(probe["ok"], false);
        assert!(probe["latencyMs"].is_u64());
        assert!(
            probe["message"].as_str().unwrap().contains("500"),
            "failure message should include the upstream status: {body}"
        );

        // Empty modelId is rejected.
        let (code, _) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/providers/{big_provider_id}/test-model"),
            Some(&json!({ "modelId": "  " })),
        )
        .await;
        assert_eq!(code, 400);
        let (code, _) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers/does-not-exist/test-model",
            Some(&json!({ "modelId": "x" })),
        )
        .await;
        assert_eq!(code, 404);

        console_task.abort();
        chat_task.abort();
        big_task.abort();
        small_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = big_task.await;
        let _ = small_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn test_message(id: &str, role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            id: id.to_string(),
            conversation_id: "conv-1".to_string(),
            role: role.to_string(),
            content: content.to_string(),
            active_index: 0,
            variants: vec![MessageVariant {
                id: format!("{id}-v0"),
                content: content.to_string(),
                model_name: None,
                created_at_ms: 1,
            }],
            attachments: Vec::new(),
            model_name: None,
            created_at_ms: 1,
        }
    }

    #[test]
    fn datetime_injection_appends_to_last_user_message_not_system_prompt() {
        let history = vec![
            test_message("u1", "user", "first question"),
            test_message("a1", "assistant", "first answer"),
            test_message("u2", "user", "second question"),
        ];
        let with_time = build_llm_messages("You are a star guide.", &history, true);
        let without_time = build_llm_messages("You are a star guide.", &history, false);

        // The system prompt is byte-identical whether injection is on or off:
        // prefix caching must not be broken by a volatile timestamp.
        assert_eq!(with_time[0], without_time[0]);
        assert_eq!(with_time[0]["role"], "system");
        assert_eq!(with_time[0]["content"], "You are a star guide.");
        assert!(
            !with_time[0]["content"]
                .as_str()
                .unwrap()
                .contains("当前时间")
        );

        // The stamp lands at the very end of the LAST outgoing user message.
        let last = with_time.last().unwrap();
        assert_eq!(last["role"], "user");
        let content = last["content"].as_str().unwrap();
        assert!(
            content.starts_with("second question\n[当前时间: "),
            "unexpected last user content: {content}"
        );
        assert!(content.ends_with(']'));
        // Earlier user and assistant messages stay untouched.
        assert_eq!(with_time[1]["content"], "first question");
        assert_eq!(with_time[2]["content"], "first answer");

        // No injection means no stamp anywhere.
        assert!(
            without_time
                .iter()
                .all(|message| !message["content"].as_str().unwrap().contains("当前时间"))
        );

        // Active variant content is what gets sent, not stale stored content.
        let mut edited = test_message("u3", "user", "old text");
        edited.variants.push(MessageVariant {
            id: "u3-v1".into(),
            content: "new text".into(),
            model_name: None,
            created_at_ms: 2,
        });
        edited.active_index = 1;
        let messages = build_llm_messages("", &[edited], false);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["content"], "new text");
    }

    #[test]
    fn build_llm_messages_embeds_image_and_text_attachments() {
        let dir = temp_test_dir("llm-attachments");
        let store = ChatStore::open(&dir).unwrap();
        let png = base64::engine::general_purpose::STANDARD.encode([137u8, 80, 78, 71, 13]);
        let image_att = store
            .save_attachment(
                "photo.png",
                Some("image/png"),
                &format!("data:image/png;base64,{png}"),
            )
            .unwrap();
        // A plain text file dropped straight into the attachment directory.
        let attachment_dir = store.attachment_dir();
        std::fs::create_dir_all(&attachment_dir).unwrap();
        std::fs::write(attachment_dir.join("notes.txt"), "hello from notes").unwrap();
        let text_att = MessageAttachment {
            id: "text-1".to_string(),
            name: "notes.txt".to_string(),
            mime_type: "text/plain".to_string(),
            size: 16,
            url: format!("{ATTACHMENT_ROUTE_PREFIX}notes.txt"),
        };

        let mut message = test_message("u1", "user", "describe this");
        message.attachments = vec![image_att.clone(), text_att];
        let history = vec![message];

        // OpenAI-compatible shape: content parts with an image_url data URI, and
        // the text attachment folded into the text part.
        let openai = build_llm_messages_for(
            "openai",
            "sys",
            &history,
            false,
            Some(&attachment_dir),
        );
        assert_eq!(openai[0]["role"], "system");
        let parts = openai[1]["content"].as_array().expect("content parts");
        assert_eq!(parts[0]["type"], "text");
        let text = parts[0]["text"].as_str().unwrap();
        assert!(text.starts_with("describe this"));
        assert!(text.contains("[附件: notes.txt]\nhello from notes"));
        assert_eq!(parts[1]["type"], "image_url");
        let data_uri = parts[1]["image_url"]["url"].as_str().unwrap();
        assert!(data_uri.starts_with("data:image/png;base64,"), "{data_uri}");
        assert!(data_uri.ends_with(&png));

        // Ollama uses the same OpenAI-compatible shape.
        let ollama = build_llm_messages_for(
            "ollama",
            "sys",
            &history,
            false,
            Some(&attachment_dir),
        );
        assert_eq!(ollama[1]["content"], openai[1]["content"]);

        // Without an attachment directory the image degrades to a text marker.
        let no_dir = build_llm_messages("sys", &history, false);
        let parts = no_dir[1]["content"].as_array().unwrap();
        assert!(parts[0]["text"]
            .as_str()
            .unwrap()
            .contains("[附件: photo.png (image/png)]"));

        // Anthropic shape: image block with base64 source + text block.
        let anthropic = build_llm_messages_for(
            "anthropic",
            "sys",
            &history,
            false,
            Some(&attachment_dir),
        );
        assert_eq!(anthropic.len(), 1, "system prompt is a top-level field");
        let blocks = anthropic[0]["content"].as_array().unwrap();
        assert_eq!(blocks[0]["type"], "image");
        assert_eq!(blocks[0]["source"]["type"], "base64");
        assert_eq!(blocks[0]["source"]["media_type"], "image/png");
        assert_eq!(blocks[0]["source"]["data"], png);
        assert_eq!(blocks[1]["type"], "text");
        assert!(blocks[1]["text"].as_str().unwrap().contains("notes.txt"));

        // Gemini shape: inline_data beside the text part, assistant -> model.
        let mut assistant = test_message("a1", "assistant", "a painting");
        assistant.attachments = vec![image_att];
        let gemini = build_llm_messages_for(
            "gemini",
            "sys",
            &[history[0].clone(), assistant],
            false,
            Some(&attachment_dir),
        );
        assert_eq!(gemini[0]["role"], "user");
        let parts = gemini[0]["parts"].as_array().unwrap();
        assert!(parts[0]["text"]
            .as_str()
            .unwrap()
            .starts_with("describe this"));
        assert_eq!(parts[1]["inline_data"]["mime_type"], "image/png");
        assert_eq!(parts[1]["inline_data"]["data"], png);
        assert_eq!(gemini[1]["role"], "model");
        assert_eq!(gemini[1]["parts"][1]["inline_data"]["data"], png);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn conversation_management_endpoints_rename_pin_duplicate_move_delete() {
        let dir = temp_test_dir("conversation-management");
        let (_state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        // Two agents so a conversation can be moved between them.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({ "name": "甲", "avatarText": "甲" })),
        )
        .await;
        assert_eq!(code, 201, "{body}");
        let agent_a = serde_json::from_str::<Value>(&body).unwrap()["uuid"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({ "name": "乙", "avatarText": "乙" })),
        )
        .await;
        assert_eq!(code, 201, "{body}");
        let agent_b = serde_json::from_str::<Value>(&body).unwrap()["uuid"]
            .as_str()
            .unwrap()
            .to_string();

        // Create through the /api/chat alias, then add one turn of messages.
        let (code, body) = http_request(
            chat_port,
            "POST",
            "/api/chat/conversations",
            Some(&json!({ "agentUuid": agent_a, "title": "旧标题" })),
        )
        .await;
        assert_eq!(code, 201, "{body}");
        let conversation_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_request(
            chat_port,
            "POST",
            &format!("/api/chat/conversations/{conversation_id}/messages"),
            Some(&json!({ "content": "你好，请帮我总结一下今天的工作" })),
        )
        .await;
        assert_eq!(code, 200, "{body}");

        // Rename via PUT on :9501, then pin via PUT on :9500.
        let (code, body) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/conversations/{conversation_id}"),
            Some(&json!({ "title": "新标题" })),
        )
        .await;
        assert_eq!(code, 200, "{body}");
        let renamed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(renamed["title"], "新标题");
        assert_eq!(renamed["pinned"], false);

        let (code, body) = http_request(
            chat_port,
            "PUT",
            &format!("/api/chat/conversations/{conversation_id}"),
            Some(&json!({ "pinned": true })),
        )
        .await;
        assert_eq!(code, 200, "{body}");
        let pinned: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(pinned["title"], "新标题");
        assert_eq!(pinned["pinned"], true);

        // A newer unpinned conversation still sorts after the pinned one.
        let (code, body) = http_request(
            chat_port,
            "POST",
            "/api/chat/conversations",
            Some(&json!({ "agentUuid": agent_a, "title": "普通对话" })),
        )
        .await;
        assert_eq!(code, 201, "{body}");
        let other_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/conversations?agentUuid={agent_a}"),
        )
        .await;
        assert_eq!(code, 200);
        let list: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(list[0]["id"], conversation_id);
        assert_eq!(list[0]["pinned"], true);
        assert_eq!(list[1]["id"], other_id);

        // Duplicate: new conversation titled "<title> (副本)" with all messages.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/conversations/{conversation_id}/duplicate"),
            None,
        )
        .await;
        assert_eq!(code, 201, "{body}");
        let copy: Value = serde_json::from_str(&body).unwrap();
        let copy_id = copy["id"].as_str().unwrap().to_string();
        assert_ne!(copy_id, conversation_id);
        assert_eq!(copy["title"], "新标题 (副本)");
        assert_eq!(copy["agentUuid"], agent_a.as_str());
        let (_, original_messages) = http_get(
            chat_port,
            &format!("/api/chat/conversations/{conversation_id}/messages"),
        )
        .await;
        let (_, copied_messages) = http_get(
            chat_port,
            &format!("/api/chat/conversations/{copy_id}/messages"),
        )
        .await;
        let original_messages: Vec<Value> = serde_json::from_str(&original_messages).unwrap();
        let copied_messages: Vec<Value> = serde_json::from_str(&copied_messages).unwrap();
        assert_eq!(original_messages.len(), 2);
        assert_eq!(copied_messages.len(), original_messages.len());
        assert_eq!(copied_messages[0]["content"], original_messages[0]["content"]);
        assert_eq!(copied_messages[1]["content"], original_messages[1]["content"]);
        assert_eq!(copied_messages[0]["variants"].as_array().unwrap().len(), 1);
        assert_eq!(copied_messages[0]["attachments"], json!([]));

        // Move to another agent; unknown target agents are rejected.
        let (code, body) = http_request(
            chat_port,
            "POST",
            &format!("/api/chat/conversations/{conversation_id}/move"),
            Some(&json!({ "targetAgentUuid": agent_b })),
        )
        .await;
        assert_eq!(code, 200, "{body}");
        let moved: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(moved["agentUuid"], agent_b.as_str());
        let (code, _) = http_request(
            chat_port,
            "POST",
            &format!("/api/chat/conversations/{other_id}/move"),
            Some(&json!({ "targetAgentUuid": "does-not-exist" })),
        )
        .await;
        assert_eq!(code, 404);

        // Regenerate title with no provider configured falls back to the first
        // user message, truncated to 18 characters.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/conversations/{conversation_id}/regenerate-title"),
            None,
        )
        .await;
        assert_eq!(code, 200, "{body}");
        let regenerated: Value = serde_json::from_str(&body).unwrap();
        let expected: String = "你好，请帮我总结一下今天的工作".chars().take(18).collect();
        assert_eq!(regenerated["title"], expected);

        // Delete removes the conversation and its messages.
        let (code, body) = http_request(
            console_port,
            "DELETE",
            &format!("/api/chatnet/v1/conversations/{conversation_id}"),
            None,
        )
        .await;
        assert_eq!(code, 200, "{body}");
        let deleted: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(deleted["deleted"], true);
        let (code, _) = http_get(
            console_port,
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
        )
        .await;
        assert_eq!(code, 404);

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Mock OpenAI-compatible provider that echoes the last user message back as
    /// `reply:<content>` and records every request body it receives.
    async fn spawn_echo_provider() -> (u16, Arc<Mutex<Vec<Value>>>, tokio::task::JoinHandle<()>) {
        let captured: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let captured_clone = captured.clone();
        let router = Router::new().route(
            "/v1/chat/completions",
            post(move |Json(body): Json<Value>| {
                let captured = captured_clone.clone();
                async move {
                    captured.lock().unwrap().push(body.clone());
                    let messages = body["messages"].as_array().cloned().unwrap_or_default();
                    let last_user = messages
                        .iter()
                        .rev()
                        .find(|message| message["role"].as_str() == Some("user"))
                        .and_then(|message| message["content"].as_str())
                        .unwrap_or("")
                        .to_string();
                    Json(json!({
                        "choices": [{
                            "message": { "role": "assistant", "content": format!("reply:{last_user}") }
                        }]
                    }))
                }
            }),
        );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (port, captured, task)
    }

    #[tokio::test]
    async fn message_variants_edit_resend_select_and_regenerate_persist() {
        let dir = temp_test_dir("variants");
        let (_state, console_port, _chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;
        let (mock_port, captured, mock_task) = spawn_echo_provider().await;

        // Agent with a system prompt and datetime injection enabled.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({ "name": "星之旅人", "avatarText": "星" })),
        )
        .await;
        assert_eq!(code, 201, "unexpected agent create response: {body}");
        let agent_uuid = serde_json::from_str::<Value>(&body).unwrap()["uuid"]
            .as_str()
            .unwrap()
            .to_string();

        let (code, body) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/agents/{agent_uuid}/config"),
            Some(&json!({
                "prompt": { "systemPrompt": "你是测试助手。", "injectDatetime": true }
            })),
        )
        .await;
        assert_eq!(code, 200, "unexpected agent config response: {body}");

        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/providers",
            Some(&json!({
                "name": "Echo",
                "protocol": "openai",
                "baseUrl": format!("http://127.0.0.1:{mock_port}/v1"),
                "apiKey": "sk-echo-test"
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected provider create response: {body}");

        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/conversations",
            Some(&json!({ "agentUuid": agent_uuid })),
        )
        .await;
        assert_eq!(code, 201, "unexpected conversation create response: {body}");
        let conversation_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();

        // First turn: the datetime stamp must land on the outgoing user message,
        // never on the system prompt.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
            Some(&json!({ "content": "第一句" })),
        )
        .await;
        assert_eq!(code, 200, "unexpected send response: {body}");
        let first: Value = serde_json::from_str(&body).unwrap();
        let user1 = first["userMessage"].clone();
        let assistant1 = first["assistantMessage"].clone();
        assert_eq!(user1["variants"].as_array().unwrap().len(), 1);
        assert_eq!(user1["activeIndex"], 0);
        assert_eq!(user1["content"], "第一句");
        let reply1 = assistant1["content"].as_str().unwrap();
        assert!(reply1.starts_with("reply:第一句\n[当前时间: "), "{reply1}");
        assert!(reply1.ends_with(']'));

        {
            let recorded = captured.lock().unwrap();
            let request = recorded.last().unwrap();
            let messages = request["messages"].as_array().unwrap();
            assert_eq!(messages[0]["role"], "system");
            assert_eq!(messages[0]["content"], "你是测试助手。");
            assert!(!messages[0]["content"].as_str().unwrap().contains("当前时间"));
            let last = messages.last().unwrap();
            assert_eq!(last["role"], "user");
            assert!(last["content"].as_str().unwrap().starts_with("第一句\n[当前时间: "));
        }

        // Second turn.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
            Some(&json!({ "content": "第二句" })),
        )
        .await;
        assert_eq!(code, 200, "unexpected send response: {body}");

        let (_, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
        )
        .await;
        let before: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(before.len(), 4);
        let user1_id = user1["id"].as_str().unwrap().to_string();
        let assistant1_id = assistant1["id"].as_str().unwrap().to_string();
        let later_ids: Vec<String> = before[2..]
            .iter()
            .map(|message| message["id"].as_str().unwrap().to_string())
            .collect();
        let later_contents: Vec<String> = before[2..]
            .iter()
            .map(|message| message["content"].as_str().unwrap().to_string())
            .collect();

        // edit-resend on the first user message: new user variant + new assistant
        // variant on the FOLLOWING assistant message; later messages untouched.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/messages/{user1_id}/edit-resend"),
            Some(&json!({ "content": "改写后的第一句" })),
        )
        .await;
        assert_eq!(code, 200, "unexpected edit-resend response: {body}");
        let edited: Value = serde_json::from_str(&body).unwrap();
        let edited_user = &edited["userMessage"];
        assert_eq!(edited_user["id"], user1_id.as_str());
        assert_eq!(edited_user["variants"].as_array().unwrap().len(), 2);
        assert_eq!(edited_user["activeIndex"], 1);
        assert_eq!(edited_user["content"], "改写后的第一句");
        assert_eq!(edited_user["variants"][0]["content"], "第一句");
        let edited_assistant = &edited["assistantMessage"];
        assert_eq!(edited_assistant["id"], assistant1_id.as_str());
        assert_eq!(edited_assistant["variants"].as_array().unwrap().len(), 2);
        assert_eq!(edited_assistant["activeIndex"], 1);
        assert!(
            edited_assistant["content"]
                .as_str()
                .unwrap()
                .starts_with("reply:改写后的第一句")
        );
        assert_eq!(edited_assistant["variants"][0]["content"], reply1);

        // The model saw context only up to the edited user message.
        {
            let recorded = captured.lock().unwrap();
            let request = recorded.last().unwrap();
            let messages = request["messages"].as_array().unwrap();
            assert_eq!(messages.len(), 2, "edit-resend context: {messages:?}");
            assert_eq!(messages[0]["role"], "system");
            assert_eq!(messages[1]["role"], "user");
            assert!(
                messages[1]["content"]
                    .as_str()
                    .unwrap()
                    .starts_with("改写后的第一句\n[当前时间: ")
            );
        }

        let (_, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
        )
        .await;
        let after: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(after.len(), 4, "edit-resend must not add or drop messages");
        let after_later_ids: Vec<String> = after[2..]
            .iter()
            .map(|message| message["id"].as_str().unwrap().to_string())
            .collect();
        let after_later_contents: Vec<String> = after[2..]
            .iter()
            .map(|message| message["content"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(after_later_ids, later_ids);
        assert_eq!(after_later_contents, later_contents);

        // select persists active_index in SQLCipher across store reloads.
        let (code, body) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/messages/{user1_id}/select"),
            Some(&json!({ "activeIndex": 0 })),
        )
        .await;
        assert_eq!(code, 200, "unexpected select response: {body}");
        let selected: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(selected["activeIndex"], 0);
        assert_eq!(selected["content"], "第一句");
        assert_eq!(selected["variants"].as_array().unwrap().len(), 2);

        let (code, _) = http_request(
            console_port,
            "PUT",
            &format!("/api/chatnet/v1/messages/{user1_id}/select"),
            Some(&json!({ "activeIndex": 99 })),
        )
        .await;
        assert_eq!(code, 400, "out-of-range variant index must be rejected");

        {
            let reloaded = ChatStore::open(&dir).unwrap();
            let persisted = reloaded.get_message(&user1_id).unwrap().unwrap();
            assert_eq!(persisted.active_index, 0);
            assert_eq!(persisted.content, "第一句");
            assert_eq!(persisted.variants.len(), 2);
            assert_eq!(persisted.variants[1].content, "改写后的第一句");
        }

        // regenerate on the assistant message: appends a variant, keeps history.
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/messages/{assistant1_id}/regenerate"),
            Some(&json!({})),
        )
        .await;
        assert_eq!(code, 200, "unexpected regenerate response: {body}");
        let regenerated: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(regenerated["id"], assistant1_id.as_str());
        assert_eq!(regenerated["variants"].as_array().unwrap().len(), 3);
        assert_eq!(regenerated["activeIndex"], 2);
        assert_eq!(regenerated["variants"][0]["content"], reply1);
        assert!(
            regenerated["variants"][1]["content"]
                .as_str()
                .unwrap()
                .starts_with("reply:改写后的第一句")
        );
        // The context preceding the regenerated reply is the active (index 0)
        // variant of the user message.
        {
            let recorded = captured.lock().unwrap();
            let request = recorded.last().unwrap();
            let messages = request["messages"].as_array().unwrap();
            assert_eq!(messages.len(), 2, "regenerate context: {messages:?}");
            assert_eq!(messages[0]["content"], "你是测试助手。");
            assert!(
                messages[1]["content"]
                    .as_str()
                    .unwrap()
                    .starts_with("第一句\n[当前时间: ")
            );
        }
        assert!(
            regenerated["content"]
                .as_str()
                .unwrap()
                .starts_with("reply:第一句")
        );

        // Regenerating must not touch the surrounding messages either.
        let (_, body) = http_get(
            console_port,
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
        )
        .await;
        let final_messages: Vec<Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(final_messages.len(), 4);
        let final_later_ids: Vec<String> = final_messages[2..]
            .iter()
            .map(|message| message["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(final_later_ids, later_ids);

        console_task.abort();
        chat_task.abort();
        mock_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = mock_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn attachments_upload_serve_and_attach_to_messages() {
        let dir = temp_test_dir("attachments");
        let (_state, console_port, chat_port, console_task, chat_task) =
            spawn_console_and_chat(&dir).await;

        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/attachments",
            Some(&json!({
                "name": "note.txt",
                "mimeType": "text/plain",
                "dataUrl": "data:text/plain;base64,aGVsbG8="
            })),
        )
        .await;
        assert_eq!(code, 201, "unexpected attachment upload response: {body}");
        let attachment: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(attachment["name"], "note.txt");
        assert_eq!(attachment["mimeType"], "text/plain");
        assert_eq!(attachment["size"], 5);
        assert!(!attachment["id"].as_str().unwrap().is_empty());
        let url = attachment["url"].as_str().unwrap().to_string();
        let filename = url
            .strip_prefix("/api/chatnet/v1/attachments/")
            .unwrap()
            .to_string();
        assert!(filename.ends_with(".txt"));
        assert!(dir
            .join("File")
            .join("Pictures")
            .join("attachments")
            .join(&filename)
            .is_file());

        let (code, head, bytes) = http_get_raw(console_port, &url).await;
        assert_eq!(code, 200);
        assert!(head.to_ascii_lowercase().contains("content-type: text/plain"));
        assert_eq!(bytes, b"hello");

        // The :9500 chat server exposes the same attachment via /api/chat/.
        let chat_url = url.replace("/api/chatnet/v1/", "/api/chat/");
        let (code, _, bytes) = http_get_raw(chat_port, &chat_url).await;
        assert_eq!(code, 200);
        assert_eq!(bytes, b"hello");

        // Traversal and unknown names are rejected.
        let (code, _) = http_get(console_port, "/api/chatnet/v1/attachments/..%2F..%2Fomini-chat.db").await;
        assert_ne!(code, 200);
        let (code, _) = http_get(console_port, "/api/chatnet/v1/attachments/missing.txt").await;
        assert_eq!(code, 404);

        // Attachments travel with the user message.
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/agents",
            Some(&json!({ "name": "附件助手" })),
        )
        .await;
        assert_eq!(code, 201, "{body}");
        let agent_uuid = serde_json::from_str::<Value>(&body).unwrap()["uuid"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_request(
            console_port,
            "POST",
            "/api/chatnet/v1/conversations",
            Some(&json!({ "agentUuid": agent_uuid })),
        )
        .await;
        assert_eq!(code, 201, "{body}");
        let conversation_id = serde_json::from_str::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (code, body) = http_request(
            console_port,
            "POST",
            &format!("/api/chatnet/v1/conversations/{conversation_id}/messages"),
            Some(&json!({ "content": "看看这个文件", "attachments": [attachment] })),
        )
        .await;
        assert_eq!(code, 200, "unexpected send response: {body}");
        let sent: Value = serde_json::from_str(&body).unwrap();
        let stored = sent["userMessage"]["attachments"].as_array().unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0]["url"], url.as_str());
        assert_eq!(stored[0]["name"], "note.txt");

        console_task.abort();
        chat_task.abort();
        let _ = console_task.await;
        let _ = chat_task.await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_profile_and_example_dialogues_roundtrip_through_sqlcipher() {
        let dir = temp_test_dir("profile");
        let store = ChatStore::open(&dir).unwrap();
        let agent = store.insert_agent("艾莉娅", "艾", "#0F6CBD", None, None).unwrap();

        let config = AgentFullConfig {
            character: AgentCharacterConfig {
                example_dialogues: vec![
                    ExampleDialoguePair {
                        id: "d1".into(),
                        user: "你好".into(),
                        assistant: "你好呀，旅人。".into(),
                    },
                    ExampleDialoguePair {
                        id: "d2".into(),
                        user: "你在看什么？".into(),
                        assistant: "在看星星。".into(),
                    },
                ],
                relationships: vec![RelationshipItem {
                    id: "rel-1".into(),
                    target_name: "小明".into(),
                    affix: "青梅竹马".into(),
                    description: "一起长大的伙伴".into(),
                }],
                user_profile: UserProfileConfig {
                    call_me: "旅人".into(),
                    gender: "女".into(),
                    pronouns: "她".into(),
                    occupation: "观星者".into(),
                    location: "北境".into(),
                    custom_fields: vec![CustomProfileField {
                        id: "f1".into(),
                        prefix: "爱好".into(),
                        value: "看星星".into(),
                    }],
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let saved = store.set_agent_config(&agent.uuid, &config).unwrap();
        assert_eq!(saved.character.example_dialogues.len(), 2);
        drop(store);

        // Re-open the encrypted database from disk: everything survived.
        let reopened = ChatStore::open(&dir).unwrap();
        let loaded = reopened.get_agent_config(&agent.uuid).unwrap();
        assert_eq!(loaded.character.example_dialogues.len(), 2);
        assert_eq!(loaded.character.example_dialogues[1].id, "d2");
        assert_eq!(loaded.character.example_dialogues[1].user, "你在看什么？");
        assert_eq!(loaded.character.example_dialogues[1].assistant, "在看星星。");
        assert_eq!(loaded.character.user_profile.call_me, "旅人");
        assert_eq!(loaded.character.user_profile.gender, "女");
        assert_eq!(loaded.character.user_profile.pronouns, "她");
        assert_eq!(loaded.character.user_profile.occupation, "观星者");
        assert_eq!(loaded.character.user_profile.location, "北境");
        assert_eq!(loaded.character.user_profile.custom_fields.len(), 1);
        assert_eq!(loaded.character.user_profile.custom_fields[0].prefix, "爱好");
        assert_eq!(loaded.character.user_profile.custom_fields[0].value, "看星星");

        // Serialized shape is camelCase as expected by the UI.
        let json = serde_json::to_value(&loaded).unwrap();
        assert_eq!(json["character"]["userProfile"]["callMe"], "旅人");
        assert_eq!(
            json["character"]["userProfile"]["customFields"][0]["prefix"],
            "爱好"
        );
        assert_eq!(json["character"]["exampleDialogues"][0]["user"], "你好");
        assert_eq!(
            json["character"]["exampleDialogues"][0]["assistant"],
            "你好呀，旅人。"
        );

        // Legacy databases stored exampleDialogues as a plain string: it must
        // deserialize into an empty structured list without failing.
        let legacy: AgentFullConfig = serde_json::from_str(
            r#"{"character":{"exampleDialogues":"旧版字符串对话","relationships":[]}}"#,
        )
        .unwrap();
        assert!(legacy.character.example_dialogues.is_empty());
        assert!(legacy.character.user_profile.call_me.is_empty());

        // A legacy config_json row loads cleanly through get_agent_config too.
        reopened
            .lock_inner()
            .conn
            .execute(
                "UPDATE agents SET config_json = ?1 WHERE uuid = ?2",
                params![
                    r#"{"character":{"exampleDialogues":"旧版字符串对话"}}"#,
                    agent.uuid
                ],
            )
            .unwrap();
        let legacy_loaded = reopened.get_agent_config(&agent.uuid).unwrap();
        assert!(legacy_loaded.character.example_dialogues.is_empty());
        assert_eq!(legacy_loaded.character.user_profile.call_me, "");

        // Memory metadata (pinned / updatedAtMs) round-trips through SQLCipher.
        let memory = reopened
            .add_agent_memory(&agent.uuid, "用户喜欢喝乌龙茶", Some("preference"), Some(4), Some(true), Some("conv-1"))
            .unwrap();
        assert!(memory.pinned);
        assert_eq!(memory.source_conversation_id.as_deref(), Some("conv-1"));
        assert!(memory.updated_at_ms >= memory.created_at_ms);
        let updated = reopened
            .update_agent_memory(&memory.id, Some("用户喜欢喝乌龙茶和咖啡"), None, Some(5), Some(false))
            .unwrap();
        assert_eq!(updated.content, "用户喜欢喝乌龙茶和咖啡");
        assert_eq!(updated.category, "preference");
        assert_eq!(updated.importance, 5);
        assert!(!updated.pinned);
        assert!(updated.updated_at_ms >= memory.updated_at_ms);
        let listed = reopened.list_agent_memories(&agent.uuid).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].content, "用户喜欢喝乌龙茶和咖啡");
        assert_eq!(listed[0].importance, 5);

        let _ = std::fs::remove_dir_all(&dir);
    }
}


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
//! Download Assistant engine — Motrix-style sidecar architecture.
//!
//! Omini ORION spawns the external `aria2c` binary as a subprocess and controls it
//! exclusively over localhost JSON-RPC 2.0 (`http://127.0.0.1:<rpc_port>/jsonrpc`).
//! aria2 is never linked into the binary, so this crate stays Apache-2.0.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{OrionError, Result};

/// Message returned when no `aria2c` binary can be located.
pub const ARIA2_NOT_FOUND_MESSAGE: &str =
    "aria2c binary not found — install aria2 (e.g. `brew install aria2`) or set its path in Settings";

// ---------------------------------------------------------------------------
// Shared data types (IPC contract with the UI)
// ---------------------------------------------------------------------------

fn default_max_concurrent() -> u32 {
    5
}

fn default_max_conn() -> u32 {
    16
}

fn default_split() -> u32 {
    16
}

fn default_zero_str() -> String {
    "0".to_string()
}

fn default_true() -> bool {
    true
}

fn default_rpc_port() -> u16 {
    16800
}

/// Download Assistant preferences persisted in the app settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSettings {
    #[serde(default)]
    pub default_dir: String, // Empty means system Downloads dir
    #[serde(default)]
    pub ask_dir_each_time: bool,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent_downloads: u32, // default 5
    #[serde(default = "default_max_conn")]
    pub max_connection_per_server: u32, // default 16
    #[serde(default = "default_split")]
    pub split: u32, // default 16
    #[serde(default = "default_zero_str")]
    pub max_overall_download_limit: String, // "0" = unlimited, or e.g. "10M", "500K"
    #[serde(default = "default_zero_str")]
    pub max_overall_upload_limit: String, // "0" = unlimited
    #[serde(default = "default_true")]
    pub continue_download: bool, // default true
    #[serde(default = "default_true")]
    pub auto_rename: bool, // default true
    #[serde(default = "default_rpc_port")]
    pub rpc_port: u16, // default 16800
    #[serde(default)]
    pub aria2_path: String, // Empty = auto-detect
    #[serde(default)]
    pub user_agent: String,
    #[serde(default)]
    pub proxy: String,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            default_dir: String::new(),
            ask_dir_each_time: false,
            max_concurrent_downloads: default_max_concurrent(),
            max_connection_per_server: default_max_conn(),
            split: default_split(),
            max_overall_download_limit: default_zero_str(),
            max_overall_upload_limit: default_zero_str(),
            continue_download: default_true(),
            auto_rename: default_true(),
            rpc_port: default_rpc_port(),
            aria2_path: String::new(),
            user_agent: String::new(),
            proxy: String::new(),
        }
    }
}

/// One download task reported by the engine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub gid: String,
    pub name: String,
    pub status: String, // "active" | "waiting" | "paused" | "complete" | "error" | "removed"
    pub total_length: u64,
    pub completed_length: u64,
    pub download_speed: u64,
    pub upload_speed: u64,
    pub connections: u32,
    pub dir: String,
    pub error_message: Option<String>,
    pub percent: f64, // 0.0..=100.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarProgress {
    Clear,
    Indeterminate,
    Percent(u64),
}

/// Weight active downloads by bytes, widening before summing and scaling.
pub fn compute_active_download_progress(tasks: &[DownloadTask]) -> TaskbarProgress {
    let mut active = tasks
        .iter()
        .filter(|task| task.status == "active")
        .peekable();
    if active.peek().is_none() {
        return TaskbarProgress::Clear;
    }
    let (completed, total) = active.fold((0u128, 0u128), |(done, size), task| {
        (
            done + u128::from(task.completed_length),
            size + u128::from(task.total_length),
        )
    });
    if total == 0 {
        TaskbarProgress::Indeterminate
    } else {
        TaskbarProgress::Percent(((completed * 100 / total).min(100)) as u64)
    }
}

pub fn is_running() -> bool {
    matches!(probe_engine(), EngineProbe::Running)
}

/// Query only the fields needed for background progress updates.
pub async fn active_download_progress() -> Result<TaskbarProgress> {
    let keys = json!(["gid", "status", "completedLength", "totalLength"]);
    let value = active_rpc()?.call("aria2.tellActive", vec![keys]).await?;
    let tasks: Vec<_> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_task)
        .collect();
    Ok(compute_active_download_progress(&tasks))
}

/// Snapshot of the Download Assistant engine and its task list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStatus {
    pub engine_available: bool,
    pub running: bool,
    pub aria2_path: Option<String>,
    pub aria2_version: Option<String>,
    pub rpc_port: u16,
    pub default_dir: String,
    pub download_speed: u64,
    pub upload_speed: u64,
    pub num_active: u32,
    pub num_waiting: u32,
    pub num_stopped: u32,
    pub tasks: Vec<DownloadTask>,
}

// ---------------------------------------------------------------------------
// Binary discovery
// ---------------------------------------------------------------------------

/// Locates the `aria2c` executable.
///
/// A non-empty `custom_path` that points to a file wins; otherwise a bundled sidecar
/// next to the executable, `PATH`, and the common macOS/Linux/Windows install
/// locations are probed, in that order.
pub fn find_aria2c(custom_path: &str) -> Option<PathBuf> {
    let custom = custom_path.trim();
    if !custom.is_empty() {
        let path = PathBuf::from(custom);
        if path.is_file() {
            return Some(path);
        }
    }

    let exe = if cfg!(windows) { "aria2c.exe" } else { "aria2c" };
    // Prefer a bundled sidecar next to the executable (Tauri `externalBin`), then
    // the `binaries` subdirectory, so release builds work with zero install.
    if let Ok(current) = std::env::current_exe() {
        if let Some(exe_dir) = current.parent() {
            for dir in [exe_dir.to_path_buf(), exe_dir.join("binaries")] {
                let candidate = dir.join(exe);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(windows)]
    let common: &[&str] = &[
        r"C:\Program Files\aria2\aria2c.exe",
        r"C:\Program Files (x86)\aria2\aria2c.exe",
    ];
    #[cfg(not(windows))]
    let common: &[&str] = &[
        "/opt/homebrew/bin/aria2c",
        "/usr/local/bin/aria2c",
        "/usr/bin/aria2c",
        "/opt/local/bin/aria2c",
    ];

    common
        .iter()
        .map(PathBuf::from)
        .find(|candidate| candidate.is_file())
}

// ---------------------------------------------------------------------------
// Subprocess lifecycle
// ---------------------------------------------------------------------------

struct EngineState {
    child: Child,
    path: PathBuf,
    version: String,
    secret: String,
    port: u16,
}

fn state_slot() -> &'static Mutex<Option<EngineState>> {
    static STATE: OnceLock<Mutex<Option<EngineState>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(None))
}

fn lock_state() -> std::sync::MutexGuard<'static, Option<EngineState>> {
    state_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Result of checking whether our `aria2c` child process is still alive.
enum EngineProbe {
    Absent,
    Running,
    Exited,
}

fn probe_engine() -> EngineProbe {
    let mut guard = lock_state();
    let probe = match guard.as_mut() {
        None => return EngineProbe::Absent,
        Some(state) => match state.child.try_wait() {
            Ok(None) => EngineProbe::Running,
            Ok(Some(_)) => EngineProbe::Exited,
            Err(_) => {
                // Treat an unqueryable child as dead and reap it.
                let _ = state.child.kill();
                let _ = state.child.wait();
                EngineProbe::Exited
            }
        },
    };
    if matches!(probe, EngineProbe::Exited) {
        // The child has already exited (reaped by try_wait or just killed).
        guard.take();
    }
    probe
}

#[derive(Clone)]
struct RpcTarget {
    port: u16,
    secret: String,
    path: PathBuf,
    version: String,
}

fn live_target() -> Option<RpcTarget> {
    if !matches!(probe_engine(), EngineProbe::Running) {
        return None;
    }
    let guard = lock_state();
    guard.as_ref().map(|state| RpcTarget {
        port: state.port,
        secret: state.secret.clone(),
        path: state.path.clone(),
        version: state.version.clone(),
    })
}

/// Directory new downloads go to when a task does not specify one.
fn resolve_dir(settings: &DownloadSettings) -> PathBuf {
    let custom = settings.default_dir.trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir)
}

fn normalize_limit(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Builds the `aria2c` command line from the user's settings.
fn build_command(
    binary: &Path,
    settings: &DownloadSettings,
    dir: &Path,
    port: u16,
    secret: &str,
) -> Command {
    let mut command = Command::new(binary);
    command
        .arg("--enable-rpc=true")
        .arg("--rpc-listen-all=false")
        .arg(format!("--rpc-listen-port={port}"))
        .arg(format!("--rpc-secret={secret}"))
        .arg(format!("--dir={}", dir.display()))
        .arg(format!(
            "--max-concurrent-downloads={}",
            settings.max_concurrent_downloads.max(1)
        ))
        .arg(format!(
            "--max-connection-per-server={}",
            settings.max_connection_per_server.max(1)
        ))
        .arg(format!("--split={}", settings.split.max(1)))
        .arg(format!(
            "--max-overall-download-limit={}",
            normalize_limit(&settings.max_overall_download_limit)
        ))
        .arg(format!(
            "--max-overall-upload-limit={}",
            normalize_limit(&settings.max_overall_upload_limit)
        ))
        .arg(format!("--continue={}", settings.continue_download))
        .arg(format!("--auto-file-renaming={}", settings.auto_rename))
        // Ignore any user-level ~/.aria2/aria2.conf so settings stay authoritative.
        .arg("--no-conf=true")
        .arg("--summary-interval=0")
        .arg("--console-log-level=notice")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if !settings.user_agent.trim().is_empty() {
        command.arg(format!("--user-agent={}", settings.user_agent.trim()));
    }
    if !settings.proxy.trim().is_empty() {
        command.arg(format!("--all-proxy={}", settings.proxy.trim()));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
}

fn stopped_status(found: Option<PathBuf>, settings: &DownloadSettings) -> DownloadStatus {
    DownloadStatus {
        engine_available: found.is_some(),
        running: false,
        aria2_path: found.as_ref().map(|path| path.display().to_string()),
        aria2_version: None,
        rpc_port: settings.rpc_port,
        default_dir: resolve_dir(settings).display().to_string(),
        download_speed: 0,
        upload_speed: 0,
        num_active: 0,
        num_waiting: 0,
        num_stopped: 0,
        tasks: Vec::new(),
    }
}

/// Spawns the `aria2c` subprocess and waits until its JSON-RPC endpoint responds.
///
/// If the engine is already running this returns the current status unchanged.
pub async fn start(settings: &DownloadSettings) -> Result<DownloadStatus> {
    if live_target().is_some() {
        return Ok(status(settings).await);
    }

    let binary = find_aria2c(&settings.aria2_path)
        .ok_or_else(|| OrionError::NotFound(ARIA2_NOT_FOUND_MESSAGE.to_string()))?;
    let dir = resolve_dir(settings);
    let _ = std::fs::create_dir_all(&dir);
    let secret = uuid::Uuid::new_v4().to_string();
    let port = settings.rpc_port;

    let child = build_command(&binary, settings, &dir, port, &secret)
        .spawn()
        .map_err(|err| {
            OrionError::Other(format!(
                "failed to start aria2c ({}): {err}",
                binary.display()
            ))
        })?;

    {
        let mut guard = lock_state();
        *guard = Some(EngineState {
            child,
            path: binary.clone(),
            version: String::new(),
            secret: secret.clone(),
            port,
        });
    }

    // Poll `aria2.getVersion` until the RPC endpoint answers (up to 3 seconds).
    let client = RpcClient::new(port, &secret)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut last_error = String::new();
    let mut version: Option<String> = None;

    loop {
        match probe_engine() {
            EngineProbe::Running => {}
            EngineProbe::Absent => {
                return Err(OrionError::Other(
                    "aria2c process was stopped during startup".into(),
                ));
            }
            EngineProbe::Exited => {
                return Err(OrionError::Other(
                    "aria2c exited before its RPC endpoint became ready".into(),
                ));
            }
        }

        match client.call("aria2.getVersion", Vec::new()).await {
            Ok(value) => {
                version = Some(
                    value
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_string(),
                );
                break;
            }
            Err(err) => last_error = err.to_string(),
        }

        if Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let Some(version) = version else {
        stop().await;
        return Err(OrionError::Other(format!(
            "aria2c RPC did not become ready within 3 seconds: {last_error}"
        )));
    };

    {
        let mut guard = lock_state();
        if let Some(state) = guard.as_mut() {
            state.version = version;
        }
    }

    Ok(status(settings).await)
}

/// Stops the `aria2c` subprocess: best-effort `aria2.shutdown` followed by a kill.
pub async fn stop() {
    let target = {
        let guard = lock_state();
        match guard.as_ref() {
            None => return,
            Some(state) => RpcTarget {
                port: state.port,
                secret: state.secret.clone(),
                path: state.path.clone(),
                version: state.version.clone(),
            },
        }
    };

    if let Ok(client) = RpcClient::new(target.port, &target.secret) {
        let _ = tokio::time::timeout(
            Duration::from_secs(1),
            client.call("aria2.shutdown", Vec::new()),
        )
        .await;
    }

    // Give aria2 a moment to exit on its own before killing it.
    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        {
            let mut guard = lock_state();
            let Some(state) = guard.as_mut() else {
                return;
            };
            match state.child.try_wait() {
                Ok(None) => {}
                Ok(Some(_)) | Err(_) => {
                    guard.take();
                    return;
                }
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let mut guard = lock_state();
    if let Some(mut state) = guard.take() {
        let _ = state.child.kill();
        let _ = state.child.wait();
    }
}

// ---------------------------------------------------------------------------
// JSON-RPC 2.0 client
// ---------------------------------------------------------------------------

struct RpcClient {
    http: reqwest::Client,
    url: String,
    secret: String,
}

impl RpcClient {
    fn new(port: u16, secret: &str) -> Result<Self> {
        crate::ensure_crypto_provider();
        let http = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|err| OrionError::Other(format!("cannot build HTTP client: {err}")))?;
        Ok(Self {
            http,
            url: format!("http://127.0.0.1:{port}/jsonrpc"),
            secret: secret.to_string(),
        })
    }

    /// Calls one aria2 JSON-RPC method, prepending the `token:<secret>` parameter.
    async fn call(&self, method: &str, params: Vec<Value>) -> Result<Value> {
        let mut full = Vec::with_capacity(params.len() + 1);
        full.push(Value::String(format!("token:{}", self.secret)));
        full.extend(params);

        let request = json!({
            "jsonrpc": "2.0",
            "id": uuid::Uuid::new_v4().to_string(),
            "method": method,
            "params": full,
        });

        let response = self
            .http
            .post(&self.url)
            .json(&request)
            .send()
            .await
            .map_err(|err| OrionError::Other(format!("aria2 RPC request failed: {err}")))?;
        let value: Value = response
            .json()
            .await
            .map_err(|err| OrionError::Other(format!("aria2 RPC returned invalid JSON: {err}")))?;

        if let Some(error) = value.get("error") {
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unknown error");
            let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
            return Err(OrionError::Other(format!(
                "aria2 {method} failed ({code}): {message}"
            )));
        }

        Ok(value.get("result").cloned().unwrap_or(Value::Null))
    }
}

/// Returns an RPC client for the running engine, or an error when it is stopped.
fn active_rpc() -> Result<RpcClient> {
    match live_target() {
        Some(target) => RpcClient::new(target.port, &target.secret),
        None => Err(OrionError::Other("download engine is not running".into())),
    }
}

/// Returns an RPC client for a running engine, starting it first when needed.
async fn ensure_rpc(settings: &DownloadSettings) -> Result<RpcClient> {
    if live_target().is_none() {
        start(settings).await?;
    }
    active_rpc()
}

// ---------------------------------------------------------------------------
// Status / task parsing
// ---------------------------------------------------------------------------

fn json_u64(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::String(text)) => text.parse().unwrap_or(0),
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        _ => 0,
    }
}

fn field_u64(value: &Value, key: &str) -> u64 {
    json_u64(value.get(key))
}

fn path_basename(path: &str) -> Option<String> {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

fn uri_basename(uri: &str) -> Option<String> {
    let without_query = uri.split(['?', '#']).next().unwrap_or(uri);
    let trimmed = without_query.trim_end_matches('/');
    trimmed
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// Picks a clean display name: torrent name, then file basename, then URI basename.
fn display_name(value: &Value, gid: &str) -> String {
    if let Some(name) = value
        .pointer("/bittorrent/info/name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
    {
        return name.to_string();
    }
    if let Some(name) = value
        .pointer("/files/0/path")
        .and_then(Value::as_str)
        .and_then(path_basename)
    {
        return name;
    }
    if let Some(name) = value
        .pointer("/files/0/uris/0/uri")
        .and_then(Value::as_str)
        .and_then(uri_basename)
    {
        return name;
    }
    gid.to_string()
}

fn parse_task(value: &Value) -> Option<DownloadTask> {
    let gid = value.get("gid")?.as_str()?.to_string();
    let status = value
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let total_length = field_u64(value, "totalLength");
    let completed_length = field_u64(value, "completedLength");
    let download_speed = field_u64(value, "downloadSpeed");
    let upload_speed = field_u64(value, "uploadSpeed");
    let connections = field_u64(value, "connections").min(u32::MAX as u64) as u32;
    let dir = value
        .get("dir")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let error_message = value
        .get("errorMessage")
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
        .map(str::to_string);
    let name = display_name(value, &gid);
    let percent = if total_length > 0 {
        ((completed_length as f64 / total_length as f64) * 100.0).clamp(0.0, 100.0)
    } else if status == "complete" {
        100.0
    } else {
        0.0
    };

    Some(DownloadTask {
        gid,
        name,
        status,
        total_length,
        completed_length,
        download_speed,
        upload_speed,
        connections,
        dir,
        error_message,
        percent,
    })
}

/// Queries the engine and fills in the dynamic fields of `base`.
async fn fetch_status(client: &RpcClient, mut base: DownloadStatus) -> DownloadStatus {
    let global = client
        .call("aria2.getGlobalStat", Vec::new())
        .await
        .unwrap_or(Value::Null);
    base.download_speed = field_u64(&global, "downloadSpeed");
    base.upload_speed = field_u64(&global, "uploadSpeed");
    base.num_active = field_u64(&global, "numActive").min(u32::MAX as u64) as u32;
    base.num_waiting = field_u64(&global, "numWaiting").min(u32::MAX as u64) as u32;
    base.num_stopped = field_u64(&global, "numStopped").min(u32::MAX as u64) as u32;

    let queries: [(&str, Vec<Value>); 3] = [
        ("aria2.tellActive", Vec::new()),
        ("aria2.tellWaiting", vec![json!(0), json!(100)]),
        ("aria2.tellStopped", vec![json!(0), json!(100)]),
    ];
    let mut tasks = Vec::new();
    for (method, params) in queries {
        let Ok(value) = client.call(method, params).await else {
            continue;
        };
        if let Some(items) = value.as_array() {
            tasks.extend(items.iter().filter_map(parse_task));
        }
    }
    base.tasks = tasks;
    base
}

/// Current engine status. Never fails: reports a stopped engine when `aria2c`
/// is missing or the subprocess is not running.
pub async fn status(settings: &DownloadSettings) -> DownloadStatus {
    let found = find_aria2c(&settings.aria2_path);
    let default_dir = resolve_dir(settings).display().to_string();

    let Some(target) = live_target() else {
        return stopped_status(found, settings);
    };
    let Ok(client) = RpcClient::new(target.port, &target.secret) else {
        return stopped_status(found, settings);
    };

    let base = DownloadStatus {
        engine_available: true,
        running: true,
        aria2_path: Some(target.path.display().to_string()),
        aria2_version: if target.version.is_empty() {
            None
        } else {
            Some(target.version.clone())
        },
        rpc_port: target.port,
        default_dir,
        download_speed: 0,
        upload_speed: 0,
        num_active: 0,
        num_waiting: 0,
        num_stopped: 0,
        tasks: Vec::new(),
    };
    fetch_status(&client, base).await
}

// ---------------------------------------------------------------------------
// Task operations
// ---------------------------------------------------------------------------

async fn rpc_add_uri(
    client: &RpcClient,
    uris: Vec<String>,
    dir: Option<String>,
    out: Option<String>,
    headers: Option<Vec<String>>,
    user_agent: Option<String>,
    split: Option<u32>,
) -> Result<String> {
    let uris: Vec<String> = uris
        .into_iter()
        .map(|uri| uri.trim().to_string())
        .filter(|uri| !uri.is_empty())
        .collect();
    if uris.is_empty() {
        return Err(OrionError::InvalidInput(
            "at least one URI is required".into(),
        ));
    }

    let mut options = serde_json::Map::new();
    if let Some(dir) = dir.filter(|value| !value.trim().is_empty()) {
        options.insert("dir".into(), json!(dir.trim()));
    }
    if let Some(out) = out.filter(|value| !value.trim().is_empty()) {
        options.insert("out".into(), json!(out.trim()));
    }
    if let Some(headers) = headers.filter(|values| !values.is_empty()) {
        options.insert("header".into(), json!(headers));
    }
    if let Some(user_agent) = user_agent.filter(|value| !value.trim().is_empty()) {
        options.insert("user-agent".into(), json!(user_agent.trim()));
    }
    if let Some(split) = split.filter(|value| *value > 0) {
        options.insert("split".into(), json!(split.to_string()));
    }

    let result = client
        .call("aria2.addUri", vec![json!(uris), Value::Object(options)])
        .await?;
    result
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| OrionError::Other("aria2.addUri returned an unexpected result".into()))
}

/// Adds a URI download, starting the engine first if needed. Returns the task GID.
pub async fn add_uri(
    uris: Vec<String>,
    dir: Option<String>,
    out: Option<String>,
    headers: Option<Vec<String>>,
    user_agent: Option<String>,
    split: Option<u32>,
    settings: &DownloadSettings,
) -> Result<String> {
    let client = ensure_rpc(settings).await?;
    rpc_add_uri(&client, uris, dir, out, headers, user_agent, split).await
}

async fn rpc_add_torrent(
    client: &RpcClient,
    torrent_path: &Path,
    dir: Option<String>,
) -> Result<String> {
    let bytes = std::fs::read(torrent_path)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);

    let mut options = serde_json::Map::new();
    if let Some(dir) = dir.filter(|value| !value.trim().is_empty()) {
        options.insert("dir".into(), json!(dir.trim()));
    }

    // aria2.addTorrent([token, torrent, uris, options])
    let result = client
        .call(
            "aria2.addTorrent",
            vec![json!(encoded), json!([]), Value::Object(options)],
        )
        .await?;
    result
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| OrionError::Other("aria2.addTorrent returned an unexpected result".into()))
}

/// Adds a `.torrent` download, starting the engine first if needed. Returns the GID.
pub async fn add_torrent(
    torrent_path: &Path,
    dir: Option<String>,
    settings: &DownloadSettings,
) -> Result<String> {
    let client = ensure_rpc(settings).await?;
    rpc_add_torrent(&client, torrent_path, dir).await
}

/// Pauses an active or waiting download.
pub async fn pause(gid: &str) -> Result<()> {
    let client = active_rpc()?;
    client.call("aria2.forcePause", vec![json!(gid)]).await?;
    Ok(())
}

/// Resumes a paused download.
pub async fn resume(gid: &str) -> Result<()> {
    let client = active_rpc()?;
    client.call("aria2.unpause", vec![json!(gid)]).await?;
    Ok(())
}

/// Removes a download: `forceRemove` for live tasks, otherwise clears the result.
pub async fn remove(gid: &str) -> Result<()> {
    let client = active_rpc()?;
    match client.call("aria2.forceRemove", vec![json!(gid)]).await {
        Ok(_) => {}
        Err(first_error) => {
            if client
                .call("aria2.removeDownloadResult", vec![json!(gid)])
                .await
                .is_err()
            {
                return Err(first_error);
            }
        }
    }
    // Best-effort: also clear the stopped-list entry left behind by forceRemove.
    let _ = client
        .call("aria2.removeDownloadResult", vec![json!(gid)])
        .await;
    Ok(())
}

/// Pauses all downloads.
pub async fn pause_all() -> Result<()> {
    let client = active_rpc()?;
    client.call("aria2.forcePauseAll", Vec::new()).await?;
    Ok(())
}

/// Resumes all paused downloads.
pub async fn resume_all() -> Result<()> {
    let client = active_rpc()?;
    client.call("aria2.unpauseAll", Vec::new()).await?;
    Ok(())
}

/// Clears all stopped (complete/error/removed) results.
pub async fn purge_stopped() -> Result<()> {
    let client = active_rpc()?;
    client.call("aria2.purgeDownloadResult", Vec::new()).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Settings propagation
// ---------------------------------------------------------------------------

async fn rpc_change_global_options(
    client: &RpcClient,
    settings: &DownloadSettings,
) -> Result<()> {
    // aria2 only allows a subset of options to change at runtime; the remaining
    // startup options (split, user-agent, proxy, dir, ...) apply on next start.
    let mut options = serde_json::Map::new();
    options.insert(
        "max-concurrent-downloads".into(),
        json!(settings.max_concurrent_downloads.max(1).to_string()),
    );
    options.insert(
        "max-overall-download-limit".into(),
        json!(normalize_limit(&settings.max_overall_download_limit)),
    );
    options.insert(
        "max-overall-upload-limit".into(),
        json!(normalize_limit(&settings.max_overall_upload_limit)),
    );
    client
        .call("aria2.changeGlobalOption", vec![Value::Object(options)])
        .await?;
    Ok(())
}

/// Pushes updated settings to a running engine. A stopped engine is a no-op.
pub async fn apply_settings(settings: &DownloadSettings) -> Result<()> {
    let Some(target) = live_target() else {
        return Ok(());
    };
    let client = RpcClient::new(target.port, &target.secret)?;
    rpc_change_global_options(&client, settings).await
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::State;
    use axum::routing::post;
    use axum::{Json, Router};
    use std::sync::Arc;
    use tokio::net::TcpListener;

    fn task(status: &str, done: u64, total: u64) -> DownloadTask {
        parse_task(&json!({
            "gid": "1", "status": status, "completedLength": done.to_string(),
            "totalLength": total.to_string()
        }))
        .unwrap()
    }

    #[test]
    fn empty_progress_clears() {
        assert_eq!(
            compute_active_download_progress(&[]),
            TaskbarProgress::Clear
        );
    }

    #[test]
    fn inactive_progress_clears() {
        for status in ["paused", "error", "complete", "removed", "waiting"] {
            assert_eq!(
                compute_active_download_progress(&[task(status, 1, 2)]),
                TaskbarProgress::Clear
            );
        }
    }

    #[test]
    fn progress_weights_bytes_and_caps_at_100() {
        let tasks = [task("active", 5, 10), task("active", 10, 90)];
        assert_eq!(
            compute_active_download_progress(&tasks),
            TaskbarProgress::Percent(15)
        );
        let huge = task("active", u64::MAX, u64::MAX - 1);
        assert_eq!(
            compute_active_download_progress(&[huge.clone(), huge]),
            TaskbarProgress::Percent(100)
        );
    }

    #[test]
    fn unknown_progress_is_indeterminate() {
        assert_eq!(
            compute_active_download_progress(&[task("active", 0, 0)]),
            TaskbarProgress::Indeterminate
        );
    }

    #[test]
    fn progress_ignores_paused_bytes() {
        let tasks = [task("active", 1, 3), task("paused", 90, 100)];
        assert_eq!(
            compute_active_download_progress(&tasks),
            TaskbarProgress::Percent(33)
        );
    }

    #[derive(Clone, Default)]
    struct MockState {
        requests: Arc<Mutex<Vec<Value>>>,
    }

    async fn mock_rpc(State(state): State<MockState>, Json(body): Json<Value>) -> Json<Value> {
        state.requests.lock().unwrap().push(body.clone());
        let method = body
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let id = body.get("id").cloned().unwrap_or(Value::Null);

        let result = match method {
            "aria2.getVersion" => json!({ "version": "1.37.0", "enabledFeatures": [] }),
            "aria2.getGlobalStat" => json!({
                "downloadSpeed": "2048",
                "uploadSpeed": "64",
                "numActive": "1",
                "numWaiting": "3",
                "numStopped": "2",
                "numStoppedTotal": "2"
            }),
            "aria2.tellActive" => json!([
                {
                    "gid": "gid-active",
                    "status": "active",
                    "totalLength": "1000",
                    "completedLength": "250",
                    "downloadSpeed": "500",
                    "uploadSpeed": "10",
                    "connections": "4",
                    "dir": "/tmp/downloads",
                    "files": [{
                        "index": "1",
                        "path": "/tmp/downloads/ubuntu.iso",
                        "uris": [{ "uri": "https://example.com/ubuntu.iso", "status": "used" }]
                    }]
                }
            ]),
            "aria2.tellWaiting" => json!([
                {
                    "gid": "gid-paused",
                    "status": "paused",
                    "totalLength": "2000",
                    "completedLength": "1000",
                    "downloadSpeed": "0",
                    "uploadSpeed": "0",
                    "connections": "0",
                    "dir": "/tmp/downloads",
                    "files": [{
                        "path": "/tmp/downloads/archive.zip",
                        "uris": [{ "uri": "https://example.com/archive.zip?token=abc" }]
                    }]
                },
                {
                    "gid": "gid-waiting-torrent",
                    "status": "waiting",
                    "totalLength": "0",
                    "completedLength": "0",
                    "downloadSpeed": "0",
                    "uploadSpeed": "0",
                    "connections": "0",
                    "dir": "/tmp/downloads",
                    "bittorrent": { "info": { "name": "Ubuntu 24.04.torrent-stage" } },
                    "files": []
                },
                {
                    "gid": "gid-waiting-uri",
                    "status": "waiting",
                    "totalLength": "4000",
                    "completedLength": "0",
                    "downloadSpeed": "0",
                    "uploadSpeed": "0",
                    "connections": "0",
                    "dir": "/tmp/downloads",
                    "files": [{
                        "path": "",
                        "uris": [{ "uri": "https://cdn.example.com/files/report.pdf?x=1#y" }]
                    }]
                }
            ]),
            "aria2.tellStopped" => json!([
                {
                    "gid": "gid-done",
                    "status": "complete",
                    "totalLength": "500",
                    "completedLength": "500",
                    "downloadSpeed": "0",
                    "uploadSpeed": "0",
                    "connections": "0",
                    "dir": "/tmp/downloads",
                    "files": [{ "path": "/tmp/downloads/done.bin", "uris": [] }]
                },
                {
                    "gid": "gid-error",
                    "status": "error",
                    "totalLength": "500",
                    "completedLength": "0",
                    "downloadSpeed": "0",
                    "uploadSpeed": "0",
                    "connections": "0",
                    "dir": "/tmp/downloads",
                    "errorMessage": "HTTP 404",
                    "files": [{
                        "path": "/tmp/downloads/missing.bin",
                        "uris": [{ "uri": "https://example.com/missing.bin" }]
                    }]
                }
            ]),
            "aria2.addUri" | "aria2.addTorrent" => json!("gid-new"),
            "aria2.changeGlobalOption" => json!("OK"),
            "aria2.forceRemove" | "aria2.removeDownloadResult" | "aria2.unpause"
            | "aria2.forcePause" | "aria2.forcePauseAll" | "aria2.unpauseAll"
            | "aria2.purgeDownloadResult" | "aria2.shutdown" => json!("gid-ok"),
            _ => json!("OK"),
        };

        Json(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    async fn spawn_mock_aria2() -> (RpcClient, MockState, tokio::task::JoinHandle<()>) {
        let state = MockState::default();
        let app = Router::new()
            .route("/jsonrpc", post(mock_rpc))
            .with_state(state.clone());
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = RpcClient::new(port, "test-secret").unwrap();
        (client, state, handle)
    }

    fn base_status() -> DownloadStatus {
        DownloadStatus {
            engine_available: true,
            running: true,
            aria2_path: Some("/usr/bin/aria2c".into()),
            aria2_version: Some("1.37.0".into()),
            rpc_port: 16800,
            default_dir: "/tmp/downloads".into(),
            download_speed: 0,
            upload_speed: 0,
            num_active: 0,
            num_waiting: 0,
            num_stopped: 0,
            tasks: Vec::new(),
        }
    }

    #[test]
    fn settings_defaults_and_serde() {
        let defaults = DownloadSettings::default();
        assert_eq!(defaults.default_dir, "");
        assert!(!defaults.ask_dir_each_time);
        assert_eq!(defaults.max_concurrent_downloads, 5);
        assert_eq!(defaults.max_connection_per_server, 16);
        assert_eq!(defaults.split, 16);
        assert_eq!(defaults.max_overall_download_limit, "0");
        assert_eq!(defaults.max_overall_upload_limit, "0");
        assert!(defaults.continue_download);
        assert!(defaults.auto_rename);
        assert_eq!(defaults.rpc_port, 16800);
        assert_eq!(defaults.aria2_path, "");
        assert_eq!(defaults.user_agent, "");
        assert_eq!(defaults.proxy, "");

        // Missing fields in persisted JSON fall back to the same defaults.
        let parsed: DownloadSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(parsed.max_concurrent_downloads, 5);
        assert_eq!(parsed.max_connection_per_server, 16);
        assert_eq!(parsed.split, 16);
        assert_eq!(parsed.max_overall_download_limit, "0");
        assert_eq!(parsed.max_overall_upload_limit, "0");
        assert!(parsed.continue_download);
        assert!(parsed.auto_rename);
        assert_eq!(parsed.rpc_port, 16800);

        // camelCase round-trip.
        let original = DownloadSettings {
            default_dir: "/tmp/dl".into(),
            ask_dir_each_time: true,
            max_concurrent_downloads: 3,
            max_connection_per_server: 8,
            split: 4,
            max_overall_download_limit: "10M".into(),
            max_overall_upload_limit: "500K".into(),
            continue_download: false,
            auto_rename: false,
            rpc_port: 17000,
            aria2_path: "/opt/aria2c".into(),
            user_agent: "OminiORION/1.0".into(),
            proxy: "http://127.0.0.1:7890".into(),
        };
        let text = serde_json::to_string(&original).unwrap();
        assert!(text.contains("\"maxConcurrentDownloads\":3"));
        assert!(text.contains("\"rpcPort\":17000"));
        assert!(text.contains("\"aria2Path\":\"/opt/aria2c\""));
        let round_trip: DownloadSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(round_trip.default_dir, "/tmp/dl");
        assert_eq!(round_trip.max_overall_download_limit, "10M");
        assert_eq!(round_trip.proxy, "http://127.0.0.1:7890");
    }

    #[test]
    fn finds_custom_binary_only_when_it_is_a_file() {
        let temp = std::env::temp_dir().join(format!("orion-aria2-{}", uuid::Uuid::new_v4()));
        std::fs::write(&temp, b"#!/bin/sh\n").unwrap();
        let found = find_aria2c(temp.to_str().unwrap());
        assert_eq!(found, Some(temp.clone()));
        std::fs::remove_file(&temp).unwrap();

        // A nonexistent custom path falls back to probing (must not panic).
        let _ = find_aria2c("/definitely/not/here/aria2c");
    }

    #[tokio::test]
    async fn parses_global_stat_and_task_lists() {
        let (client, state, handle) = spawn_mock_aria2().await;
        let result = fetch_status(&client, base_status()).await;

        assert!(result.engine_available);
        assert!(result.running);
        assert_eq!(result.download_speed, 2048);
        assert_eq!(result.upload_speed, 64);
        assert_eq!(result.num_active, 1);
        assert_eq!(result.num_waiting, 3);
        assert_eq!(result.num_stopped, 2);
        assert_eq!(result.tasks.len(), 6);

        let active = &result.tasks[0];
        assert_eq!(active.gid, "gid-active");
        assert_eq!(active.name, "ubuntu.iso");
        assert_eq!(active.status, "active");
        assert_eq!(active.total_length, 1000);
        assert_eq!(active.completed_length, 250);
        assert_eq!(active.download_speed, 500);
        assert_eq!(active.upload_speed, 10);
        assert_eq!(active.connections, 4);
        assert_eq!(active.dir, "/tmp/downloads");
        assert!(active.error_message.is_none());
        assert!((active.percent - 25.0).abs() < f64::EPSILON);

        let paused = &result.tasks[1];
        assert_eq!(paused.gid, "gid-paused");
        assert_eq!(paused.name, "archive.zip");
        assert_eq!(paused.status, "paused");
        assert!((paused.percent - 50.0).abs() < f64::EPSILON);

        let torrent = &result.tasks[2];
        assert_eq!(torrent.gid, "gid-waiting-torrent");
        assert_eq!(torrent.name, "Ubuntu 24.04.torrent-stage");
        assert_eq!(torrent.status, "waiting");
        assert_eq!(torrent.percent, 0.0);

        let uri_only = &result.tasks[3];
        assert_eq!(uri_only.gid, "gid-waiting-uri");
        assert_eq!(uri_only.name, "report.pdf");

        let done = &result.tasks[4];
        assert_eq!(done.name, "done.bin");
        assert_eq!(done.status, "complete");
        assert!((done.percent - 100.0).abs() < f64::EPSILON);

        let failed = &result.tasks[5];
        assert_eq!(failed.name, "missing.bin");
        assert_eq!(failed.status, "error");
        assert_eq!(failed.error_message.as_deref(), Some("HTTP 404"));
        assert_eq!(failed.percent, 0.0);

        // Every RPC call carries the bearer token as its first parameter.
        let requests = state.requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        for request in requests.iter() {
            assert_eq!(request["jsonrpc"], "2.0");
            assert_eq!(request["params"][0], "token:test-secret");
        }
        assert_eq!(requests[1]["method"], "aria2.tellActive");
        assert_eq!(requests[2]["method"], "aria2.tellWaiting");
        assert_eq!(requests[2]["params"][1], 0);
        assert_eq!(requests[2]["params"][2], 100);
        assert_eq!(requests[3]["method"], "aria2.tellStopped");
        drop(requests);

        handle.abort();
    }

    #[tokio::test]
    async fn add_uri_sends_options_and_returns_gid() {
        let (client, state, handle) = spawn_mock_aria2().await;
        let gid = rpc_add_uri(
            &client,
            vec![
                " https://example.com/a.iso ".into(),
                "".into(),
                "https://mirror.example.com/a.iso".into(),
            ],
            Some("/tmp/custom".into()),
            Some("renamed.iso".into()),
            Some(vec!["Authorization: Bearer x".into()]),
            Some("OminiORION/1.0".into()),
            Some(8),
        )
        .await
        .unwrap();
        assert_eq!(gid, "gid-new");

        let requests = state.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request["method"], "aria2.addUri");
        assert_eq!(request["params"][0], "token:test-secret");
        assert_eq!(
            request["params"][1],
            json!(["https://example.com/a.iso", "https://mirror.example.com/a.iso"])
        );
        let options = &request["params"][2];
        assert_eq!(options["dir"], "/tmp/custom");
        assert_eq!(options["out"], "renamed.iso");
        assert_eq!(options["header"], json!(["Authorization: Bearer x"]));
        assert_eq!(options["user-agent"], "OminiORION/1.0");
        assert_eq!(options["split"], "8");
        drop(requests);

        handle.abort();
    }

    #[tokio::test]
    async fn add_uri_rejects_empty_uris() {
        let (client, state, handle) = spawn_mock_aria2().await;
        let err = rpc_add_uri(&client, vec!["  ".into()], None, None, None, None, None)
            .await
            .unwrap_err();
        assert!(matches!(err, OrionError::InvalidInput(_)));
        assert!(state.requests.lock().unwrap().is_empty());
        handle.abort();
    }

    #[tokio::test]
    async fn add_torrent_base64_encodes_file_bytes() {
        let (client, state, handle) = spawn_mock_aria2().await;

        let torrent_path =
            std::env::temp_dir().join(format!("orion-test-{}.torrent", uuid::Uuid::new_v4()));
        // Small bencoded payload; aria2 is never actually contacted in tests.
        let payload = b"d8:announce35:http://tracker.example.com/announce4:infod4:name4:testee";
        std::fs::write(&torrent_path, payload).unwrap();

        let gid = rpc_add_torrent(&client, &torrent_path, Some("/tmp/torrents".into()))
            .await
            .unwrap();
        assert_eq!(gid, "gid-new");

        let requests = state.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request["method"], "aria2.addTorrent");
        assert_eq!(request["params"][0], "token:test-secret");
        let encoded = request["params"][1].as_str().unwrap();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap();
        assert_eq!(decoded, payload);
        assert_eq!(request["params"][2], json!([]));
        assert_eq!(request["params"][3]["dir"], "/tmp/torrents");
        drop(requests);

        std::fs::remove_file(&torrent_path).unwrap();
        handle.abort();
    }

    #[tokio::test]
    async fn apply_settings_uses_change_global_option() {
        let (client, state, handle) = spawn_mock_aria2().await;
        let settings = DownloadSettings {
            max_concurrent_downloads: 7,
            max_overall_download_limit: "10M".into(),
            max_overall_upload_limit: "".into(),
            ..DownloadSettings::default()
        };
        rpc_change_global_options(&client, &settings).await.unwrap();

        let requests = state.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request["method"], "aria2.changeGlobalOption");
        assert_eq!(request["params"][0], "token:test-secret");
        let options = &request["params"][1];
        assert_eq!(options["max-concurrent-downloads"], "7");
        assert_eq!(options["max-overall-download-limit"], "10M");
        assert_eq!(options["max-overall-upload-limit"], "0");
        drop(requests);

        handle.abort();
    }

    #[tokio::test]
    async fn task_operations_call_expected_methods() {
        let (client, state, handle) = spawn_mock_aria2().await;
        client
            .call("aria2.forcePause", vec![json!("gid-1")])
            .await
            .unwrap();
        client
            .call("aria2.unpause", vec![json!("gid-1")])
            .await
            .unwrap();
        client
            .call("aria2.forceRemove", vec![json!("gid-1")])
            .await
            .unwrap();
        client
            .call("aria2.removeDownloadResult", vec![json!("gid-1")])
            .await
            .unwrap();
        client.call("aria2.forcePauseAll", vec![]).await.unwrap();
        client.call("aria2.unpauseAll", vec![]).await.unwrap();
        client
            .call("aria2.purgeDownloadResult", vec![])
            .await
            .unwrap();

        let requests = state.requests.lock().unwrap();
        let methods: Vec<&str> = requests
            .iter()
            .map(|request| request["method"].as_str().unwrap())
            .collect();
        assert_eq!(
            methods,
            vec![
                "aria2.forcePause",
                "aria2.unpause",
                "aria2.forceRemove",
                "aria2.removeDownloadResult",
                "aria2.forcePauseAll",
                "aria2.unpauseAll",
                "aria2.purgeDownloadResult",
            ]
        );
        drop(requests);
        handle.abort();
    }

    #[test]
    fn parse_task_falls_back_to_gid_and_handles_empty_totals() {
        let task = parse_task(&json!({
            "gid": "abcdef",
            "status": "complete",
            "totalLength": "0",
            "completedLength": "0",
            "files": []
        }))
        .unwrap();
        assert_eq!(task.name, "abcdef");
        assert_eq!(task.percent, 100.0);
        assert!(task.error_message.is_none());

        let active = parse_task(&json!({
            "gid": "abc",
            "status": "active",
            "totalLength": "0",
            "completedLength": "0"
        }))
        .unwrap();
        assert_eq!(active.percent, 0.0);

        assert!(parse_task(&json!({ "status": "active" })).is_none());
    }
}

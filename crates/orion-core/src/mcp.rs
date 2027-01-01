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
//! Local MCP (Model Context Protocol) server over Streamable HTTP.
//!
//! Exposes every Omini ORION core capability as an MCP tool through a JSON-RPC 2.0
//! endpoint (`POST /mcp`) bound to loopback only. `GET /mcp` returns a small health /
//! server-info JSON document for easy inspection.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::downloader::DownloadSettings;
use crate::{file_audit, rename};
use crate::qrcode::QrOptions;
use crate::unzip::FilenameSliceRule;
use crate::{
    OrionError, Result, chatnet, checksum, compare, downloader, localsend, pack, qrcode, textconf, transfer,
    unzip,
};

/// Default loopback port for the MCP endpoint.
pub const DEFAULT_PORT: u16 = 19317;

/// MCP protocol version supported by this server.
const PROTOCOL_VERSION: &str = "2024-11-05";

/// Server name reported in `initialize` and `GET /mcp`.
const SERVER_NAME: &str = "omini-orion";

/// Runtime state of the running MCP server.
#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub running: bool,
    /// Endpoint URL, e.g. `http://127.0.0.1:19317/mcp`.
    pub endpoint: String,
    pub port: u16,
    pub tool_count: usize,
    pub tools: Vec<String>,
}

struct McpRuntime {
    port: u16,
    task: tokio::task::JoinHandle<()>,
}

fn runtime_slot() -> &'static Mutex<Option<McpRuntime>> {
    static RUNTIME: OnceLock<Mutex<Option<McpRuntime>>> = OnceLock::new();
    RUNTIME.get_or_init(|| Mutex::new(None))
}

fn lock_runtime() -> std::sync::MutexGuard<'static, Option<McpRuntime>> {
    runtime_slot().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Current MCP server status. Lists the available tools even when stopped.
pub fn status() -> McpStatus {
    let tools = tool_names();
    let (running, port) = {
        let guard = lock_runtime();
        match guard.as_ref() {
            Some(runtime) => (true, runtime.port),
            None => (false, DEFAULT_PORT),
        }
    };
    McpStatus {
        running,
        endpoint: format!("http://127.0.0.1:{port}/mcp"),
        port,
        tool_count: tools.len(),
        tools,
    }
}

/// Start the MCP server on loopback. When `port` is `None`, [`DEFAULT_PORT`] is tried
/// first and an OS-assigned port is used if it is already occupied.
pub async fn start(port: Option<u16>) -> Result<McpStatus> {
    stop().await;

    let listener = match port {
        Some(requested) => TcpListener::bind((Ipv4Addr::LOCALHOST, requested))
            .await
            .map_err(|err| OrionError::Other(format!("cannot bind MCP port {requested}: {err}")))?,
        None => match TcpListener::bind((Ipv4Addr::LOCALHOST, DEFAULT_PORT)).await {
            Ok(listener) => listener,
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                    .await
                    .map_err(|err| OrionError::Other(format!("cannot bind MCP port: {err}")))?
            }
            Err(err) => {
                return Err(OrionError::Other(format!("cannot bind MCP port: {err}")));
            }
        },
    };
    let bound_port = listener
        .local_addr()
        .map_err(|err| OrionError::Other(format!("cannot read MCP address: {err}")))?
        .port();

    let app = Router::new().route("/mcp", get(get_mcp).post(post_mcp));
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    {
        let mut guard = lock_runtime();
        *guard = Some(McpRuntime {
            port: bound_port,
            task,
        });
    }
    Ok(status())
}

/// Stop the MCP server if it is running.
pub async fn stop() {
    let taken = lock_runtime().take();
    if let Some(runtime) = taken {
        runtime.task.abort();
        let _ = runtime.task.await;
    }
}

// ---------------------------------------------------------------------------
// HTTP handlers
// ---------------------------------------------------------------------------

/// `GET /mcp`: health / server info for easy inspection.
async fn get_mcp() -> Json<Value> {
    let status = status();
    Json(json!({
        "name": SERVER_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "protocolVersion": PROTOCOL_VERSION,
        "status": if status.running { "running" } else { "stopped" },
        "endpoint": status.endpoint,
        "toolCount": status.tool_count,
        "tools": status.tools,
    }))
}

/// `POST /mcp`: JSON-RPC 2.0 request endpoint.
async fn post_mcp(body: Bytes) -> Response {
    let request: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(err) => {
            return json_response(jsonrpc_error(
                Value::Null,
                -32700,
                format!("parse error: {err}"),
            ));
        }
    };

    match request {
        Value::Array(items) => {
            let mut responses = Vec::new();
            for item in items {
                if let Some(response) = handle_request(item).await {
                    responses.push(response);
                }
            }
            if responses.is_empty() {
                StatusCode::ACCEPTED.into_response()
            } else {
                json_response(Value::Array(responses))
            }
        }
        other => match handle_request(other).await {
            Some(response) => json_response(response),
            None => StatusCode::ACCEPTED.into_response(),
        },
    }
}

fn json_response(value: Value) -> Response {
    (StatusCode::OK, Json(value)).into_response()
}

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message.into() },
    })
}

/// Handle a single JSON-RPC message. Returns `None` for notifications.
async fn handle_request(request: Value) -> Option<Value> {
    let Some(object) = request.as_object() else {
        return Some(jsonrpc_error(
            Value::Null,
            -32600,
            "invalid request: expected a JSON object",
        ));
    };
    let id = object.get("id").cloned();
    let is_notification = id.is_none();
    let response_id = id.unwrap_or(Value::Null);

    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return Some(jsonrpc_error(
            response_id,
            -32600,
            "invalid request: missing method",
        ));
    };
    let params = object.get("params").cloned().unwrap_or(Value::Null);

    // Notifications (including `notifications/initialized`) never get a body.
    if is_notification || method.starts_with("notifications/") {
        return None;
    }

    let response = match method {
        "initialize" => jsonrpc_result(
            response_id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": SERVER_NAME,
                    "version": env!("CARGO_PKG_VERSION"),
                },
            }),
        ),
        "ping" => jsonrpc_result(response_id, json!({})),
        "tools/list" => jsonrpc_result(response_id, json!({ "tools": tool_catalog() })),
        "tools/call" => handle_tools_call(response_id, &params).await,
        other => jsonrpc_error(
            response_id,
            -32601,
            format!("method not found: {other}"),
        ),
    };
    Some(response)
}

async fn handle_tools_call(id: Value, params: &Value) -> Value {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return jsonrpc_error(id, -32602, "invalid params: missing tool name");
    };
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !arguments.is_object() {
        return jsonrpc_error(id, -32602, "invalid params: arguments must be an object");
    }

    let (text, is_error) = match call_tool(name, arguments).await {
        Ok(text) => (text, false),
        Err(message) => (message, true),
    };
    jsonrpc_result(
        id,
        json!({
            "content": [{ "type": "text", "text": text }],
            "isError": is_error,
        }),
    )
}

// ---------------------------------------------------------------------------
// Tool catalog
// ---------------------------------------------------------------------------

fn qr_options_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "contentType": { "type": "string", "enum": ["text", "url", "wifi"], "description": "Content type" },
            "text": { "type": "string", "description": "Text or URL payload (contentType text/url)" },
            "wifiSsid": { "type": "string", "description": "WiFi SSID (contentType wifi)" },
            "wifiPassword": { "type": "string", "description": "WiFi password" },
            "wifiEncryption": { "type": "string", "enum": ["WPA", "WEP", "nopass"], "description": "WiFi encryption" },
            "wifiHidden": { "type": "boolean", "description": "Whether the WiFi network is hidden" },
            "size": { "type": "integer", "minimum": 64, "maximum": 2048, "description": "Output size in pixels (default 320)" },
            "ecLevel": { "type": "string", "enum": ["L", "M", "Q", "H"], "description": "Error correction level (default M)" },
            "margin": { "type": "integer", "minimum": 0, "maximum": 10, "description": "Quiet zone margin in modules (default 4)" },
            "bgColor": { "type": "string", "description": "Background color hex or 'transparent'" },
            "fgMode": { "type": "string", "enum": ["solid", "gradient", "image"], "description": "Foreground fill mode" },
            "fgColor": { "type": "string", "description": "Solid foreground color hex" },
            "gradientStart": { "type": "string", "description": "Gradient start color (top)" },
            "gradientEnd": { "type": "string", "description": "Gradient end color (bottom)" },
            "maskImage": { "type": "string", "description": "Data URL of the foreground image (fgMode image)" },
            "dotShape": { "type": "string", "enum": ["square", "rounded", "dot", "diamond"], "description": "Data module shape" },
            "eyeShape": { "type": "string", "enum": ["square", "rounded", "circle"], "description": "Finder eye shape" },
            "eyeColor": { "type": "string", "description": "Finder eye color hex (empty = follow foreground fill)" }
        },
        "required": ["contentType"]
    })
}

/// Tool definitions exposed through `tools/list`.
fn tool_catalog() -> Vec<Value> {
    vec![
        json!({
            "name": "quick_pack",
            "description": "Pack files and folders into a .tar or .tar.gz archive.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Files or folders to pack" },
                    "output": { "type": "string", "description": "Output archive path" },
                    "mode": { "type": "string", "enum": ["tar.gz", "tar"], "default": "tar.gz", "description": "Archive format" },
                    "compressionLevel": { "type": "integer", "minimum": 0, "maximum": 9, "default": 6, "description": "Gzip compression level" }
                },
                "required": ["paths", "output"]
            }
        }),
        json!({
            "name": "batch_unzip",
            "description": "Unlock and extract archives in a directory using a passcode template.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Directory containing the archives" },
                    "template": { "type": "string", "description": "Passcode template, e.g. 'XXX{num}' or '{filename}'" },
                    "start": { "type": "integer", "minimum": 0, "description": "First number in the {num} range" },
                    "end": { "type": "integer", "minimum": 0, "description": "Last number in the {num} range" },
                    "outRoot": { "type": "string", "description": "Optional extraction root directory" },
                    "filenameRules": {
                        "type": "array",
                        "description": "Rules used to build {filename} values from archive names",
                        "items": {
                            "type": "object",
                            "properties": {
                                "tokenIndex": { "type": "integer" },
                                "tokenKind": { "type": "string" },
                                "charIndex": { "type": ["integer", "null"] }
                            },
                            "required": ["tokenIndex", "tokenKind"]
                        }
                    }
                },
                "required": ["dir", "template", "start", "end"]
            }
        }),
        json!({
            "name": "unzip_scan_dir",
            "description": "Scan a directory for .zip archives and their tokenized file names.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Directory to scan" }
                },
                "required": ["dir"]
            }
        }),
        json!({
            "name": "file_compare_dirs",
            "description": "Compare file sizes and modification times recursively.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "leftDir": { "type": "string" },
                    "rightDir": { "type": "string" },
                    "addedSide": { "type": "string", "enum": ["left", "right"], "default": "right" }
                },
                "required": ["leftDir", "rightDir"]
            }
        }),
        json!({
            "name": "file_compare_checksum",
            "description": "Compute MD5 and SHA-256 for one or both files and compare them.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "leftPath": { "type": "string" },
                    "rightPath": { "type": "string" }
                },
                "anyOf": [{"required": ["leftPath"]}, {"required": ["rightPath"]}]
            }
        }),
        json!({
            "name": "file_compare_migrate",
            "description": "Copy a file to a relative destination, replacing any existing file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "srcPath": { "type": "string" },
                    "dstDir": { "type": "string" },
                    "relPath": { "type": "string" }
                },
                "required": ["srcPath", "dstDir", "relPath"]
            }
        }),
        json!({
            "name": "file_compare_sync",
            "description": "Copy missing or metadata-different files, overwriting even newer targets. Keep destination-only files.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "srcDir": { "type": "string" },
                    "dstDir": { "type": "string" }
                },
                "required": ["srcDir", "dstDir"]
            }
        }),
        json!({
            "name": "port_guard_list",
            "description": "List listening TCP and bound UDP ports with local addresses and process owners. PID 0 indicates an unavailable owner.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "port_guard_kill",
            "description": "Terminate the process with this PID (SIGTERM on Unix, forced termination on Windows). Unsaved work may be lost.",
            "annotations": { "destructiveHint": true },
            "inputSchema": {
                "type": "object",
                "properties": { "pid": { "type": "integer", "minimum": 2, "maximum": 4294967295u64 } },
                "required": ["pid"]
            }
        }),
        json!({
            "name": "media_convert_images",
            "description": "Convert local images without overwriting files. Resize within optional bounds. ICO is limited to 256 pixels per side.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "targetFormat": { "type": "string", "enum": ["png","jpeg","webp","bmp","ico"] },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100, "default": 85 },
                    "maxWidth": { "type": "integer", "minimum": 1 },
                    "maxHeight": { "type": "integer", "minimum": 1 },
                    "stripMetadata": { "type": "boolean", "default": true, "description": "Set false to retain EXIF for JPEG and PNG." },
                    "outputDir": { "type": "string" }
                },
                "required": ["inputs", "targetFormat"]
            }
        }),
        json!({
            "name": "file_checksum",
            "description": "Compute the MD5 and SHA-256 checksums of a file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to the file" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "textconf_format",
            "description": "Reformat pretty-printed JSON or YAML content.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "format": { "type": "string", "enum": ["json", "yaml"], "description": "Document format" },
                    "content": { "type": "string", "description": "Document content" }
                },
                "required": ["format", "content"]
            }
        }),
        json!({
            "name": "textconf_validate",
            "description": "Validate JSON or YAML content; returns the detected format name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "format": { "type": "string", "enum": ["json", "yaml"], "description": "Document format" },
                    "content": { "type": "string", "description": "Document content" }
                },
                "required": ["format", "content"]
            }
        }),
        json!({
            "name": "textconf_convert",
            "description": "Convert a document between JSON and YAML.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": { "type": "string", "enum": ["json", "yaml"], "description": "Source format" },
                    "to": { "type": "string", "enum": ["json", "yaml"], "description": "Target format" },
                    "content": { "type": "string", "description": "Document content" }
                },
                "required": ["from", "to", "content"]
            }
        }),
        json!({
            "name": "qrcode_generate",
            "description": "Generate a customized SVG QR code from text, a URL, or WiFi credentials.",
            "inputSchema": qr_options_schema()
        }),
        json!({
            "name": "transfer_start",
            "description": "Start the local HTTP file transfer server for a directory.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "directory": { "type": "string", "description": "Directory served over HTTP" },
                    "port": { "type": "integer", "minimum": 1, "maximum": 65535, "description": "Optional port" }
                },
                "required": ["directory"]
            }
        }),
        json!({
            "name": "transfer_status",
            "description": "Get the status of the local HTTP file transfer server.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "transfer_stop",
            "description": "Stop the local HTTP file transfer server.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "duplicate_files_scan",
            "description": "Find duplicate files by size and SHA-256, ranked by wasted bytes.",
            "inputSchema": {"type":"object","required":["rootDir"],"properties":{
                "rootDir":{"type":"string"},"minSizeBytes":{"type":"integer","minimum":0,"default":1}
            }}
        }),
        json!({
            "name": "large_files_scan",
            "description": "List the largest files above an inclusive MiB threshold.",
            "inputSchema": {"type":"object","required":["rootDir","minSizeMb"],"properties":{
                "rootDir":{"type":"string"},"minSizeMb":{"type":"integer","minimum":0},
                "limit":{"type":"integer","minimum":0,"default":200}
            }}
        }),
        json!({
            "name": "batch_rename_preview",
            "description": "Preview filename changes and conflicts. Replacement supports date tokens and ${} counters.",
            "inputSchema": {"type":"object","required":["paths","options"],"properties":{
                "paths":{"type":"array","items":{"type":"string"}},
                "options":{"type":"object","properties":{
                    "search":{"type":"string"},"replace":{"type":"string"},
                    "useRegex":{"type":"boolean"},"caseSensitive":{"type":"boolean"},
                    "matchAll":{"type":"boolean"},"enumerateItems":{"type":"boolean"},
                    "applyTo":{"type":"string","enum":["name","extension","both"],"default":"name"},
                    "textCase":{"type":"string","enum":["none","lower","upper","title","capitalize"],"default":"none"}
                }}
            }}
        }),
        json!({
            "name": "batch_rename_apply",
            "description": "Rename files within their directories. Pass the returned undoPairs as items to undo.",
            "inputSchema": {"type":"object","required":["items"],"properties":{
                "items":{"type":"array","items":{"type":"object","required":["sourcePath","targetPath"],
                    "properties":{"sourcePath":{"type":"string"},"targetPath":{"type":"string"}}}}
            }}
        }),
        json!({
            "name": "omininet_status",
            "description": "Get Omini Net (LocalSend v2) status, peers, and received files.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "omininet_start",
            "description": "Start Omini Net file sharing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Optional broadcast name" },
                    "saveDir": { "type": "string", "description": "Optional receive directory" },
                    "port": { "type": "integer", "minimum": 1, "maximum": 65535, "description": "Optional HTTPS port" }
                }
            }
        }),
        json!({
            "name": "omininet_stop",
            "description": "Stop Omini Net file sharing.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "omininet_scan",
            "description": "Discover Omini Net peers on the local network.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "omininet_send",
            "description": "Send files to an Omini Net peer.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "peerFingerprint": { "type": "string", "description": "Fingerprint of the target peer" },
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Files to send" }
                },
                "required": ["peerFingerprint", "paths"]
            }
        }),
        json!({
            "name": "download_status",
            "description": "Get Download Assistant (aria2) engine status, speeds, and tasks.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "download_add_uri",
            "description": "Add a download task from one or more URIs to the Download Assistant.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "uris": { "type": "array", "items": { "type": "string" }, "description": "Download URIs" },
                    "dir": { "type": "string", "description": "Optional destination directory" },
                    "out": { "type": "string", "description": "Optional output file name" },
                    "headers": { "type": "array", "items": { "type": "string" }, "description": "Optional extra HTTP headers" },
                    "userAgent": { "type": "string", "description": "Optional User-Agent override" },
                    "split": { "type": "integer", "minimum": 1, "description": "Optional connection count" }
                },
                "required": ["uris"]
            }
        }),
        json!({
            "name": "chatnet_status",
            "description": "Get Omini Chat Net hub status: running state, paired devices, agents, version history, hubs, and pending delete authorizations.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "chatnet_list_agents",
            "description": "List the chat agents stored on the Omini Chat Net hub.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "chatnet_list_versions",
            "description": "List the append-only sync version history of Omini Chat Net, optionally filtered by agent.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "agentUuid": { "type": "string", "description": "Optional agent UUID filter" }
                }
            }
        }),
        json!({
            "name": "chatnet_resolve_conflict",
            "description": "Resolve a version conflict by appending an AI-authored ai_revision version with merged content. History is never mutated in place.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "versionId": { "type": "string", "description": "Conflict version ID to resolve" },
                    "mergedContent": { "type": "string", "description": "AI-merged content for the new ai_revision version" },
                    "summary": { "type": "string", "description": "Short summary of the merge" }
                },
                "required": ["versionId", "mergedContent", "summary"]
            }
        }),
        json!({
            "name": "chatnet_request_delete",
            "description": "Request explicit user authorization to delete a chat agent. Waits up to 120 seconds for approval; approved deletes are appended as a delete_authorized version.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "agentUuid": { "type": "string", "description": "Agent UUID to delete" },
                    "targetSummary": { "type": "string", "description": "Human-readable summary of what will be deleted" }
                },
                "required": ["agentUuid", "targetSummary"]
            }
        }),
    ]
}

fn tool_names() -> Vec<String> {
    tool_catalog()
        .iter()
        .filter_map(|tool| tool.get("name").and_then(Value::as_str).map(str::to_string))
        .collect()
}

// ---------------------------------------------------------------------------
// Tool dispatch
// ---------------------------------------------------------------------------

fn arg_str(args: &Value, key: &str) -> std::result::Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("missing or invalid string argument: {key}"))
}

fn arg_opt_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn arg_u32(args: &Value, key: &str) -> std::result::Result<u32, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| format!("missing or invalid integer argument: {key}"))
}

fn arg_opt_u16(args: &Value, key: &str) -> std::result::Result<Option<u16>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|value| u16::try_from(value).ok())
            .map(Some)
            .ok_or_else(|| format!("invalid integer argument: {key}")),
    }
}

fn arg_str_array(args: &Value, key: &str) -> std::result::Result<Vec<String>, String> {
    let items = args
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing or invalid array argument: {key}"))?;
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("argument {key} must contain only strings"))
        })
        .collect()
}

fn to_json<T: Serialize>(value: &T) -> std::result::Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|err| format!("serialization failed: {err}"))
}

/// Run a blocking core-engine task on the blocking thread pool.
async fn run_blocking<F, T>(task: F) -> std::result::Result<T, String>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|err| format!("background task failed: {err}"))?
        .map_err(|err| err.to_string())
}

/// Execute one MCP tool by name.
async fn call_tool(name: &str, args: Value) -> std::result::Result<String, String> {
    match name {
        "quick_pack" => {
            let paths = arg_str_array(&args, "paths")?;
            if paths.is_empty() {
                return Err("paths is empty".into());
            }
            let output = arg_str(&args, "output")?;
            let mode = match arg_opt_str(&args, "mode").as_deref() {
                Some("tar") => pack::PackMode::Tar,
                _ => pack::PackMode::TarGz,
            };
            let compression_level = args
                .get("compressionLevel")
                .and_then(Value::as_u64)
                .unwrap_or(6)
                .min(9) as u32;
            let inputs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
            let output_path = PathBuf::from(output);
            let written = run_blocking(move || {
                pack::pack_with_options(&inputs, &output_path, mode, compression_level, |_| {})
            })
            .await?;
            Ok(written.display().to_string())
        }
        "batch_unzip" => {
            let dir = arg_str(&args, "dir")?;
            let template = arg_str(&args, "template")?;
            let start = arg_u32(&args, "start")?;
            let end = arg_u32(&args, "end")?;
            let out_root = arg_opt_str(&args, "outRoot");
            let rules: Option<Vec<FilenameSliceRule>> = match args.get("filenameRules") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    serde_json::from_value(value.clone())
                        .map_err(|err| format!("invalid filenameRules: {err}"))?,
                ),
            };
            let outcomes = run_blocking(move || {
                unzip::batch_unzip(
                    &PathBuf::from(dir),
                    &template,
                    start,
                    end,
                    out_root.map(PathBuf::from).as_deref(),
                    rules.as_deref(),
                )
            })
            .await?;
            to_json(&outcomes)
        }
        "unzip_scan_dir" => {
            let dir = arg_str(&args, "dir")?;
            let scan = run_blocking(move || unzip::scan_dir(&PathBuf::from(dir))).await?;
            to_json(&scan)
        }
        "file_compare_dirs" => {
            let left_dir = arg_str(&args, "leftDir")?;
            let right_dir = arg_str(&args, "rightDir")?;
            let added_side = arg_opt_str(&args, "addedSide").unwrap_or_else(|| "right".into());
            let result = run_blocking(move || {
                compare::compare_directories(left_dir.as_ref(), right_dir.as_ref(), &added_side)
            })
            .await?;
            to_json(&result)
        }
        "file_compare_checksum" => {
            let left_path = arg_opt_str(&args, "leftPath").map(PathBuf::from);
            let right_path = arg_opt_str(&args, "rightPath").map(PathBuf::from);
            let result = run_blocking(move || {
                compare::compare_file_checksums(left_path.as_deref(), right_path.as_deref())
            })
            .await?;
            to_json(&result)
        }
        "file_compare_migrate" => {
            let src_path = arg_str(&args, "srcPath")?;
            let dst_dir = arg_str(&args, "dstDir")?;
            let rel_path = arg_str(&args, "relPath")?;
            let result = run_blocking(move || {
                compare::migrate_file(src_path.as_ref(), dst_dir.as_ref(), &rel_path)
            })
            .await?;
            to_json(&result)
        }
        "file_compare_sync" => {
            let src_dir = arg_str(&args, "srcDir")?;
            let dst_dir = arg_str(&args, "dstDir")?;
            let result = run_blocking(move || {
                compare::sync_directories(src_dir.as_ref(), dst_dir.as_ref())
            })
            .await?;
            to_json(&result)
        }
        "port_guard_list" => to_json(&run_blocking(crate::port_guard::list_listening_ports).await?),
        "port_guard_kill" => {
            let pid = serde_json::from_value(args["pid"].clone()).map_err(|e| e.to_string())?;
            run_blocking(move || crate::port_guard::kill_process(pid)).await?;
            Ok("Process termination requested".into())
        }
        "media_convert_images" => {
            let req = serde_json::from_value(args).map_err(|e| e.to_string())?;
            to_json(&run_blocking(move || crate::media::convert_images(req)).await?)
        }
        "file_checksum" => {
            let path = arg_str(&args, "path")?;
            let result = run_blocking(move || checksum::compute_file(&PathBuf::from(path))).await?;
            to_json(&result)
        }
        "textconf_format" => {
            let format = arg_str(&args, "format")?;
            let content = arg_str(&args, "content")?;
            let doc_format = textconf::DocFormat::from_name(&format).map_err(|e| e.to_string())?;
            let formatted = run_blocking(move || textconf::format(doc_format, &content)).await?;
            Ok(formatted)
        }
        "textconf_validate" => {
            let format = arg_str(&args, "format")?;
            let content = arg_str(&args, "content")?;
            let doc_format = textconf::DocFormat::from_name(&format).map_err(|e| e.to_string())?;
            run_blocking(move || textconf::validate(doc_format, &content)).await
        }
        "textconf_convert" => {
            let from = arg_str(&args, "from")?;
            let to = arg_str(&args, "to")?;
            let content = arg_str(&args, "content")?;
            let from_format = textconf::DocFormat::from_name(&from).map_err(|e| e.to_string())?;
            let to_format = textconf::DocFormat::from_name(&to).map_err(|e| e.to_string())?;
            run_blocking(move || textconf::convert(from_format, to_format, &content)).await
        }
        "qrcode_generate" => {
            let options: QrOptions = serde_json::from_value(args)
                .map_err(|err| format!("invalid QR options: {err}"))?;
            run_blocking(move || qrcode::generate_custom_svg(&options)).await
        }
        "transfer_start" => {
            let directory = arg_str(&args, "directory")?;
            let port = arg_opt_u16(&args, "port")?;
            let info =
                run_blocking(move || transfer::start(&PathBuf::from(directory), port)).await?;
            to_json(&info)
        }
        "transfer_status" => {
            let info = run_blocking(|| Ok(transfer::status())).await?;
            to_json(&info)
        }
        "transfer_stop" => {
            run_blocking(|| {
                transfer::stop();
                Ok(())
            })
            .await?;
            Ok("stopped".into())
        }
        "duplicate_files_scan" => {
            let root = PathBuf::from(arg_str(&args, "rootDir")?);
            let min = args.get("minSizeBytes").map_or(Ok(1), |v| v.as_u64().ok_or("Invalid minSizeBytes"))?;
            to_json(&run_blocking(move || file_audit::scan_duplicate_files(&root, min)).await?)
        }
        "large_files_scan" => {
            let root = PathBuf::from(arg_str(&args, "rootDir")?);
            let min = args["minSizeMb"].as_u64().ok_or("Invalid minSizeMb")?;
            let limit = args.get("limit").map_or(Ok(200), |v| v.as_u64().ok_or("Invalid limit"))?;
            let limit = usize::try_from(limit).map_err(|_| "Invalid limit")?;
            to_json(&run_blocking(move || file_audit::scan_large_files(&root, min, limit)).await?)
        }
        "batch_rename_preview" => {
            let paths = arg_str_array(&args, "paths")?;
            let options = serde_json::from_value(args["options"].clone()).map_err(|e| e.to_string())?;
            to_json(&run_blocking(move || rename::preview_batch_rename(&paths, &options)).await?)
        }
        "batch_rename_apply" => {
            let items: Vec<rename::RenamePair> = serde_json::from_value(args["items"].clone())
                .map_err(|e| e.to_string())?;
            to_json(&run_blocking(move || rename::apply_batch_rename(&items)).await?)
        }
        "omininet_status" => to_json(&localsend::status().await),
        "omininet_start" => {
            let name = arg_opt_str(&args, "name");
            let save_dir = arg_opt_str(&args, "saveDir");
            let port = arg_opt_u16(&args, "port")?;
            let status = localsend::start(name, save_dir, port)
                .await
                .map_err(|e| e.to_string())?;
            to_json(&status)
        }
        "omininet_stop" => {
            localsend::stop().await;
            Ok("stopped".into())
        }
        "omininet_scan" => {
            let peers = localsend::scan().await.map_err(|e| e.to_string())?;
            to_json(&peers)
        }
        "omininet_send" => {
            let fingerprint = arg_str(&args, "peerFingerprint")?;
            let paths = arg_str_array(&args, "paths")?;
            let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
            let result = localsend::send_files(&fingerprint, &paths)
                .await
                .map_err(|e| e.to_string())?;
            to_json(&result)
        }
        "download_status" => {
            let settings = DownloadSettings::default();
            let status = downloader::status(&settings).await;
            to_json(&status)
        }
        "download_add_uri" => {
            let uris = arg_str_array(&args, "uris")?;
            if uris.iter().all(|uri| uri.trim().is_empty()) {
                return Err("uris is empty".into());
            }
            let dir = arg_opt_str(&args, "dir");
            let out = arg_opt_str(&args, "out");
            let headers = match args.get("headers") {
                None | Some(Value::Null) => None,
                Some(_) => Some(arg_str_array(&args, "headers")?),
            };
            let user_agent = arg_opt_str(&args, "userAgent");
            let split = match args.get("split") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    value
                        .as_u64()
                        .filter(|value| *value > 0)
                        .ok_or_else(|| "invalid integer argument: split".to_string())?
                        as u32,
                ),
            };
            let settings = DownloadSettings::default();
            downloader::add_uri(uris, dir, out, headers, user_agent, split, &settings)
                .await
                .map_err(|e| e.to_string())
        }
        "chatnet_status" => {
            let status = chatnet::status().await;
            to_json(&status)
        }
        "chatnet_list_agents" => {
            let agents = chatnet::list_agents().await.map_err(|e| e.to_string())?;
            to_json(&agents)
        }
        "chatnet_list_versions" => {
            let agent_uuid = arg_opt_str(&args, "agentUuid");
            let versions = chatnet::list_versions(agent_uuid)
                .await
                .map_err(|e| e.to_string())?;
            to_json(&versions)
        }
        "chatnet_resolve_conflict" => {
            let version_id = arg_str(&args, "versionId")?;
            let merged_content = arg_str(&args, "mergedContent")?;
            let summary = arg_str(&args, "summary")?;
            let version = chatnet::resolve_conflict_ai(version_id, merged_content, summary)
                .await
                .map_err(|e| e.to_string())?;
            to_json(&version)
        }
        "chatnet_request_delete" => {
            let agent_uuid = arg_str(&args, "agentUuid")?;
            let target_summary = arg_str(&args, "targetSummary")?;
            let decision = chatnet::request_delete_and_wait(
                agent_uuid,
                target_summary,
                "ai:mcp".to_string(),
                chatnet::DELETE_AUTH_TIMEOUT,
            )
            .await
            .map_err(|e| e.to_string())?;
            let status = match decision.approved {
                Some(true) => "authorized",
                Some(false) => "declined",
                None => "timeout",
            };
            to_json(&json!({
                "requestId": decision.request.request_id,
                "agentUuid": decision.request.agent_uuid,
                "agentName": decision.request.agent_name,
                "targetSummary": decision.request.target_summary,
                "authorized": decision.approved == Some(true),
                "status": status,
            }))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    #[tokio::test]
    async fn audit_and_rename_tools() {
        async fn call(name: &str, args: Value) -> Value {
            serde_json::from_str(&call_tool(name, args).await.unwrap()).unwrap()
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let source = root.join("a.txt");
        std::fs::write(&source, "abc").unwrap();
        std::fs::write(root.join("b.txt"), "abc").unwrap();
        let duplicates = call("duplicate_files_scan", json!({"rootDir":root})).await;
        assert_eq!(duplicates["totalWastedBytes"], 3);
        let large = call("large_files_scan", json!({"rootDir":root,"minSizeMb":0})).await;
        assert_eq!(large["totalMatchedBytes"], 6);
        let preview = call("batch_rename_preview", json!({
            "paths":[source], "options":{"search":"a","replace":"c"}
        })).await;
        assert_eq!(preview[0]["newName"], "c.txt");
        let applied = call("batch_rename_apply", json!({"items":preview})).await;
        assert_eq!(applied["renamedCount"], 1);
        assert!(root.join("c.txt").exists());
        call("batch_rename_apply", json!({"items":applied["undoPairs"]})).await;
        assert_eq!(std::fs::read(source).unwrap(), b"abc");
    }

    /// Minimal HTTP/1.1 client over loopback so the test does not depend on TLS setup.
    async fn http_request(port: u16, method: &str, body: Option<&str>) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let payload = body.unwrap_or("");
        let request = format!(
            "{method} /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut buffer = Vec::new();
        stream.read_to_end(&mut buffer).await.unwrap();
        let text = String::from_utf8_lossy(&buffer).to_string();
        let status = text
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        let raw_body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        (status, decode_chunked(&raw_body))
    }

    fn decode_chunked(body: &str) -> String {
        // axum replies with Content-Length for buffered JSON, but tolerate chunked bodies.
        if !body.starts_with(|ch: char| ch.is_ascii_hexdigit()) || !body.contains("\r\n") {
            return body.to_string();
        }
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

    async fn rpc(port: u16, request: Value) -> Value {
        let (code, body) = http_request(port, "POST", Some(&request.to_string())).await;
        assert_eq!(code, 200, "unexpected HTTP status for {request}");
        serde_json::from_str(&body).unwrap_or_else(|err| panic!("bad JSON ({err}): {body}"))
    }

    #[tokio::test]
    async fn serves_mcp_over_loopback() {
        // Port 0 picks a free ephemeral port so the test never collides with a running app.
        let started = start(Some(0)).await.unwrap();
        assert!(started.running);
        assert_eq!(started.tool_count, 34);
        assert_eq!(started.tools.len(), 34);
        assert_eq!(started.endpoint, format!("http://127.0.0.1:{}/mcp", started.port));
        let port = started.port;

        // GET /mcp health document.
        let (code, body) = http_request(port, "GET", None).await;
        assert_eq!(code, 200);
        let health: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(health["name"], "omini-orion");
        assert_eq!(health["protocolVersion"], "2024-11-05");
        assert_eq!(health["toolCount"], 34);

        // initialize.
        let response = rpc(
            port,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        )
        .await;
        assert_eq!(response["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(response["result"]["capabilities"]["tools"], json!({}));
        assert_eq!(response["result"]["serverInfo"]["name"], "omini-orion");
        assert_eq!(
            response["result"]["serverInfo"]["version"],
            env!("CARGO_PKG_VERSION")
        );

        // notifications/initialized -> 202 Accepted with no JSON-RPC body.
        let (code, body) = http_request(
            port,
            "POST",
            Some(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        )
        .await;
        assert_eq!(code, 202);
        assert!(body.is_empty());

        // ping.
        let response = rpc(
            port,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
        )
        .await;
        assert_eq!(response["result"], json!({}));

        // tools/list.
        let response = rpc(
            port,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }),
        )
        .await;
        let tools = response["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        for expected in [
            "quick_pack",
            "batch_unzip",
            "unzip_scan_dir",
            "file_compare_dirs",
            "file_compare_checksum",
            "file_compare_migrate",
            "file_compare_sync",
            "port_guard_list",
            "port_guard_kill",
            "media_convert_images",
            "file_checksum",
            "textconf_format",
            "textconf_validate",
            "textconf_convert",
            "qrcode_generate",
            "transfer_start",
            "transfer_status",
            "transfer_stop",
            "duplicate_files_scan",
            "large_files_scan",
            "batch_rename_preview",
            "batch_rename_apply",
            "omininet_status",
            "omininet_start",
            "omininet_stop",
            "omininet_scan",
            "omininet_send",
            "download_status",
            "download_add_uri",
            "chatnet_status",
            "chatnet_list_agents",
            "chatnet_list_versions",
            "chatnet_resolve_conflict",
            "chatnet_request_delete",
        ] {
            assert!(names.contains(&expected), "missing tool {expected}");
        }
        for tool in tools {
            assert_eq!(tool["inputSchema"]["type"], "object");
            assert!(tool["description"].as_str().is_some());
        }

        // tools/call: textconf_validate (valid).
        let response = rpc(
            port,
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "textconf_validate",
                    "arguments": { "format": "json", "content": "{\"a\":1}" }
                }
            }),
        )
        .await;
        assert_eq!(response["result"]["isError"], false);
        assert_eq!(response["result"]["content"][0]["type"], "text");
        assert_eq!(response["result"]["content"][0]["text"], "json");

        // tools/call: textconf_validate (invalid document -> tool error, not RPC error).
        let response = rpc(
            port,
            json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "textconf_validate",
                    "arguments": { "format": "json", "content": "{not json" }
                }
            }),
        )
        .await;
        assert_eq!(response["result"]["isError"], true);
        assert!(response.get("error").is_none());

        // tools/call: qrcode_generate.
        let response = rpc(
            port,
            json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "qrcode_generate",
                    "arguments": {
                        "contentType": "text",
                        "text": "hello orion",
                        "size": 128,
                        "fgMode": "gradient"
                    }
                }
            }),
        )
        .await;
        assert_eq!(response["result"]["isError"], false);
        let svg = response["result"]["content"][0]["text"].as_str().unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("qr-fg-grad"));

        // Unknown method -> JSON-RPC error.
        let response = rpc(
            port,
            json!({ "jsonrpc": "2.0", "id": 7, "method": "no/such/method" }),
        )
        .await;
        assert_eq!(response["error"]["code"], -32601);

        // Unknown tool -> tool error result.
        let response = rpc(
            port,
            json!({
                "jsonrpc": "2.0",
                "id": 8,
                "method": "tools/call",
                "params": { "name": "not_a_tool", "arguments": {} }
            }),
        )
        .await;
        assert_eq!(response["result"]["isError"], true);

        stop().await;
        assert!(!status().running);
    }
}

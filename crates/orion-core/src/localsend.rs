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
//! Omini Net: a LocalSend v2 protocol-compatible LAN discovery and file transfer engine.
//!
//! Implements:
//! - UDP multicast discovery on `224.0.0.167:53317` (announce + HTTP register reply).
//! - A LocalSend v2 HTTPS server (self-signed ephemeral certificate) that receives files.
//! - A LocalSend v2 HTTPS/HTTP client that sends files to discovered peers.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket as StdUdpSocket};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{ConnectInfo, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::serve::ListenerExt;
use axum::{Json, Router};
use futures_util::StreamExt;
use rcgen::CertificateParams;
use rustls::DigitallySignedStruct;
use rustls::SignatureScheme;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{
    CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::io::{AsyncRead, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::oneshot;
use tokio_rustls::TlsAcceptor;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::{OrionError, Result};

/// Default LocalSend v2 HTTP(S) port and multicast port.
pub const DEFAULT_PORT: u16 = 53317;
/// LocalSend multicast group (IPv4).
pub const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 167);
/// LocalSend v2 protocol version we announce.
pub const PROTOCOL_VERSION: &str = "2.1";
/// Device type advertised in discovery and register requests.
pub const DEVICE_TYPE: &str = "desktop";
/// Protocol used for our own server (LocalSend defaults to HTTPS).
pub const PROTOCOL: &str = "https";

/// Timeout for discovery `/register` requests only. Transfer requests must not use a
/// short global timeout: `prepare-upload` waits for the remote user's decision and
/// uploads of large files can take minutes.
const REGISTER_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an incoming transfer request stays pending before it is declined.
const PENDING_TRANSFER_TIMEOUT: Duration = Duration::from_secs(120);
/// Minimum interval between throttled transfer progress emissions.
const PROGRESS_THROTTLE: Duration = Duration::from_millis(100);

// ---------------------------------------------------------------------------
// Shared data types (serialized as snake_case to the UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct OminiNetPeer {
    pub fingerprint: String,
    pub alias: String,
    pub ip: String,
    pub port: u16,
    pub protocol: String,
    pub device_model: Option<String>,
    pub device_type: Option<String>,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReceivedFileRecord {
    pub file_name: String,
    pub saved_path: String,
    pub size: u64,
    pub from_alias: String,
    pub received_at_ms: u64,
}

/// A file offered by an incoming `prepare-upload` request awaiting user confirmation.
#[derive(Debug, Clone, Serialize)]
pub struct PendingTransferFile {
    pub id: String,
    pub file_name: String,
    pub size: u64,
    pub file_type: String,
}

/// An incoming transfer request waiting for the user to accept or decline it.
#[derive(Debug, Clone, Serialize)]
pub struct PendingTransfer {
    pub session_id: String,
    pub from_alias: String,
    pub from_ip: String,
    pub from_device_model: Option<String>,
    pub files: Vec<PendingTransferFile>,
    pub total_size: u64,
    pub created_at_ms: u64,
}

/// Live progress of the active Omini Net transfer (outgoing or incoming).
#[derive(Debug, Clone, Serialize)]
pub struct TransferProgress {
    pub direction: String,
    pub peer_alias: String,
    pub current_file: String,
    pub completed_files: usize,
    pub total_files: usize,
    pub transferred_bytes: u64,
    pub total_bytes: u64,
    pub speed_bytes_per_sec: u64,
    /// Completion percentage in `0.0..=100.0`.
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct OminiNetStatus {
    pub running: bool,
    pub local_ip: String,
    pub custom_name: String,
    pub broadcast_alias: String,
    pub port: u16,
    pub protocol: String,
    pub save_dir: String,
    pub fingerprint: String,
    pub peers: Vec<OminiNetPeer>,
    pub received: Vec<ReceivedFileRecord>,
    pub pending: Vec<PendingTransfer>,
    /// Progress of the transfer currently in flight, if any.
    pub active_transfer: Option<TransferProgress>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OminiNetSendResult {
    pub session_id: String,
    pub sent_files: Vec<String>,
    pub failed_files: Vec<String>,
}

// ---------------------------------------------------------------------------
// Wire DTOs (camelCase, matching LocalSend v2)
// ---------------------------------------------------------------------------

fn default_version() -> String {
    PROTOCOL_VERSION.to_string()
}

fn default_protocol() -> String {
    PROTOCOL.to_string()
}

/// UDP multicast discovery message (LocalSend `MulticastDto`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MulticastDto {
    #[serde(default)]
    pub alias: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_type: Option<String>,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default = "default_protocol")]
    pub protocol: String,
    #[serde(default)]
    pub download: bool,
    #[serde(default)]
    pub announce: bool,
    #[serde(default)]
    pub announcement: bool,
}

/// Device information sent in register and prepare-upload requests.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceInfoDto {
    #[serde(default)]
    alias: String,
    #[serde(default = "default_version")]
    version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device_type: Option<String>,
    #[serde(default)]
    fingerprint: String,
    #[serde(default)]
    port: u16,
    #[serde(default = "default_protocol")]
    protocol: String,
    #[serde(default)]
    download: bool,
}

/// Response of `GET /api/localsend/v2/info` and `POST /api/localsend/v2/register`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InfoDto {
    alias: String,
    version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device_type: Option<String>,
    #[serde(default)]
    fingerprint: String,
    #[serde(default)]
    download: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileDto {
    #[serde(default)]
    id: String,
    #[serde(default)]
    file_name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    file_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    metadata: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrepareUploadRequest {
    info: DeviceInfoDto,
    files: HashMap<String, FileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrepareUploadResponse {
    session_id: String,
    files: HashMap<String, String>,
}

// ---------------------------------------------------------------------------
// Helpers: naming, IP detection, sanitization
// ---------------------------------------------------------------------------

/// Broadcast alias rule: `{broadcastPrefix}{custom_name}`, falling back to the local IP.
pub fn format_broadcast_alias(custom_name: &str, local_ip: &str) -> String {
    let prefix = &crate::brand::get().omini_net.broadcast_prefix;
    let trimmed = custom_name.trim();
    if trimmed.is_empty() {
        format!("{prefix}{local_ip}")
    } else {
        format!("{prefix}{trimmed}")
    }
}

/// Device model advertised in discovery and register requests.
fn device_model() -> String {
    crate::brand::get().product.name.clone()
}

/// Best-effort primary local LAN IPv4 address of this machine, falling back to `127.0.0.1`.
pub fn local_ipv4() -> String {
    const PROBES: [&str; 3] = ["8.8.8.8:80", "1.1.1.1:80", "224.0.0.167:53317"];
    for target in PROBES {
        if let Ok(sock) = StdUdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let IpAddr::V4(v4) = addr.ip() {
                        if !v4.is_loopback() && !v4.is_unspecified() {
                            return v4.to_string();
                        }
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

/// Default directory where received files are stored.
pub fn default_save_dir() -> PathBuf {
    if let Some(dir) = dirs::download_dir() {
        return dir;
    }
    if let Some(home) = dirs::home_dir() {
        return home.join("Downloads");
    }
    std::env::temp_dir()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Sanitizes a peer-supplied file name into a single safe path segment.
///
/// Strips directory components (both `/` and `\`), `..`, control characters, and
/// characters that are illegal on Windows. Falls back to `untitled` when nothing
/// usable is left.
pub fn sanitize_file_name(raw: &str) -> String {
    // Keep only the last meaningful path segment so traversal names collapse.
    let last = raw
        .rsplit(['/', '\\'])
        .find(|segment| !segment.is_empty() && *segment != "." && *segment != "..")
        .unwrap_or("");

    let mut cleaned = String::with_capacity(last.len());
    for ch in last.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }

    // Windows does not allow trailing dots or spaces.
    let trimmed = cleaned.trim_end_matches(['.', ' ']);
    let mut result = if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    };

    // Windows reserves these device names regardless of extension.
    const RESERVED: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let stem = result.split('.').next().unwrap_or(&result);
    if RESERVED.iter().any(|reserved| stem.eq_ignore_ascii_case(reserved)) {
        result = format!("_{result}");
    }

    // Limit to 255 bytes on a character boundary.
    if result.len() > 255 {
        let mut end = 255;
        while !result.is_char_boundary(end) {
            end -= 1;
        }
        result.truncate(end);
    }
    result
}

/// Builds the collision-renamed file name for `index` (`0` keeps the original name,
/// `1` yields `stem (1).ext`, `2` yields `stem (2).ext`, ...).
pub fn collision_name(file_name: &str, index: u32) -> String {
    if index == 0 {
        return file_name.to_string();
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.to_string());
    match path.extension().map(|e| e.to_string_lossy().into_owned()) {
        Some(ext) if !ext.is_empty() => format!("{stem} ({index}).{ext}"),
        _ => format!("{stem} ({index})"),
    }
}

/// Finds the first free file name in `dir` for `file_name`, applying collision renaming.
pub fn unique_file_name(dir: &Path, file_name: &str) -> String {
    for index in 0..10_000u32 {
        let candidate = collision_name(file_name, index);
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{}-{}", Uuid::new_v4(), file_name)
}

/// Atomically creates a new unique file in `dir` (no clobbering on collision).
async fn create_unique_file(dir: &Path, file_name: &str) -> std::io::Result<(PathBuf, tokio::fs::File)> {
    for index in 0..10_000u32 {
        let candidate = dir.join(collision_name(file_name, index));
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
            .await
        {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "cannot find an available file name",
    ))
}

fn normalize_protocol(protocol: &str) -> &'static str {
    match protocol.trim().to_ascii_lowercase().as_str() {
        "http" => "http",
        _ => "https",
    }
}

fn host_for_url(ip: &str) -> String {
    let ip = ip.trim();
    if ip.contains(':') && !ip.starts_with('[') {
        format!("[{ip}]")
    } else {
        ip.to_string()
    }
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn mime_type_for(file_name: &str) -> &'static str {
    match Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("txt") | Some("md") | Some("log") => "text/plain",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("zip") => "application/zip",
        Some("mp3") => "audio/mpeg",
        Some("mp4") => "video/mp4",
        _ => "application/octet-stream",
    }
}

fn hex_upper_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02X}")).collect()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Formats an error together with its full `source()` chain for diagnostics.
fn error_chain(err: &dyn std::error::Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut source = err.source();
    while let Some(cause) = source {
        parts.push(cause.to_string());
        source = cause.source();
    }
    parts.join(": ")
}

// ---------------------------------------------------------------------------
// TLS identity (ephemeral self-signed certificate)
// ---------------------------------------------------------------------------

struct TlsIdentity {
    cert_der: CertificateDer<'static>,
    key_der: PrivateKeyDer<'static>,
    cert_pem: String,
    key_pem: String,
    fingerprint: String,
}

fn generate_tls_identity() -> Result<TlsIdentity> {
    // ECDSA P-256 is supported by rustls (ring), OpenSSL, BoringSSL and Dart, so
    // every LocalSend implementation can verify our client certificate.
    let key_pair = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
        .map_err(|e| OrionError::Other(format!("cannot generate TLS key: {e}")))?;
    // Like official LocalSend: CN only, no SANs (peers identify each other by the
    // certificate fingerprint) and rcgen's default validity period.
    let mut params = CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, crate::brand::get().product.name.as_str());
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| OrionError::Other(format!("cannot create self-signed certificate: {e}")))?;

    let cert_der = cert.der().clone();
    let fingerprint = hex_upper_sha256(cert_der.as_ref());
    let cert_pem = cert.pem();
    let key_pem = key_pair.serialize_pem();
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_pair.serialize_der()));

    Ok(TlsIdentity {
        cert_der,
        key_der,
        cert_pem,
        key_pem,
        fingerprint,
    })
}

/// The ring-backed rustls crypto provider.
#[allow(deprecated)] // ring is our TLS backend; aws-lc-rs is deliberately not pulled in.
fn ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Installs the ring crypto provider as the process default exactly once.
fn ensure_crypto_provider() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = ring_provider().install_default();
    });
}

/// Certificate verifier for LocalSend peers.
///
/// LocalSend peers use self-signed certificates without SANs matching their IP
/// address, so neither a CA chain nor the hostname can be checked. Signature
/// checks still use the rustls provider's verification algorithms, so the
/// handshake remains cryptographically sound; the peer's identity is the
/// certificate fingerprint (its SHA-256), not the hostname.
#[derive(Debug)]
struct LocalSendServerCertVerifier;

impl ServerCertVerifier for LocalSendServerCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &ring_provider().signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &ring_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        ring_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Builds the reqwest client used for all outgoing requests.
///
/// The TLS config is assembled by hand (like official LocalSend) because only a
/// preconfigured `rustls::ClientConfig` can carry a custom certificate verifier.
/// reqwest passes such a config straight through, so the client certificate and
/// ALPN have to be set here as well.
///
/// No global request timeout is set: `prepare-upload` blocks while the remote
/// user decides, and uploads of large files can take minutes.
fn build_http_client(cert_pem: &str, key_pem: &str) -> Result<reqwest::Client> {
    ensure_crypto_provider();

    let certs = vec![CertificateDer::from_pem_slice(cert_pem.as_bytes())
        .map_err(|e| OrionError::Other(format!("cannot parse TLS certificate: {e}")))?];
    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes())
        .map_err(|e| OrionError::Other(format!("cannot parse TLS private key: {e}")))?;

    let mut tls_config = rustls::ClientConfig::builder_with_provider(Arc::new(ring_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| OrionError::Other(format!("cannot configure TLS versions: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(LocalSendServerCertVerifier))
        // Present our ephemeral certificate as client certificate so peers that
        // require mTLS (LocalSend v2 HTTPS) accept our register/prepare-upload.
        .with_client_auth_cert(certs, key)
        .map_err(|e| OrionError::Other(format!("cannot configure client certificate: {e}")))?;

    // Must be set explicitly: HTTP/2's flow-control window caps bulk upload
    // throughput, and official LocalSend uses HTTP/1.1 only.
    tls_config.alpn_protocols = vec![b"http/1.1".to_vec()];

    reqwest::Client::builder()
        .tls_backend_preconfigured(tls_config)
        // Peers are on the local network: never dial them through a proxy.
        .no_proxy()
        // Peers never redirect.
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| OrionError::Other(format!("cannot build HTTP client: {e}")))
}

// ---------------------------------------------------------------------------
// Runtime state
// ---------------------------------------------------------------------------

struct SessionFile {
    token: String,
    file_name: String,
    completed: bool,
}

struct UploadSession {
    sender_alias: String,
    files: HashMap<String, SessionFile>,
    /// Progress tracker for the files of this incoming session.
    progress: TransferTracker,
}

struct NetState {
    custom_name: Mutex<String>,
    alias: Mutex<String>,
    local_ip: String,
    port: u16,
    save_dir: Mutex<PathBuf>,
    fingerprint: String,
    peers: Mutex<HashMap<String, OminiNetPeer>>,
    received: Mutex<Vec<ReceivedFileRecord>>,
    sessions: Mutex<HashMap<String, UploadSession>>,
    /// Incoming transfer requests waiting for the user's decision, in arrival order.
    pending: Mutex<Vec<PendingTransfer>>,
    /// Decision senders for pending transfers, keyed by session id.
    pending_decisions: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    multicast_socket: Mutex<Option<Arc<UdpSocket>>>,
    active_transfer: Mutex<Option<TransferProgress>>,
    http: reqwest::Client,
}

impl NetState {
    fn device_info_dto(&self) -> DeviceInfoDto {
        DeviceInfoDto {
            alias: lock(&self.alias).clone(),
            version: PROTOCOL_VERSION.to_string(),
            device_model: Some(device_model()),
            device_type: Some(DEVICE_TYPE.to_string()),
            fingerprint: self.fingerprint.clone(),
            port: self.port,
            protocol: PROTOCOL.to_string(),
            download: false,
        }
    }

    fn info_dto(&self) -> InfoDto {
        InfoDto {
            alias: lock(&self.alias).clone(),
            version: PROTOCOL_VERSION.to_string(),
            device_model: Some(device_model()),
            device_type: Some(DEVICE_TYPE.to_string()),
            fingerprint: self.fingerprint.clone(),
            download: false,
        }
    }

    fn multicast_dto(&self, announce: bool) -> MulticastDto {
        MulticastDto {
            alias: lock(&self.alias).clone(),
            version: PROTOCOL_VERSION.to_string(),
            device_model: Some(device_model()),
            device_type: Some(DEVICE_TYPE.to_string()),
            fingerprint: self.fingerprint.clone(),
            port: self.port,
            protocol: PROTOCOL.to_string(),
            download: false,
            announce,
            announcement: announce,
        }
    }

    fn upsert_peer(&self, dto: &DeviceInfoDto, ip: String) -> Option<OminiNetPeer> {
        if dto.fingerprint.is_empty() || dto.fingerprint == self.fingerprint {
            return None;
        }
        let port = if dto.port == 0 { DEFAULT_PORT } else { dto.port };
        let alias = if dto.alias.trim().is_empty() {
            ip.clone()
        } else {
            dto.alias.trim().to_string()
        };
        let peer = OminiNetPeer {
            fingerprint: dto.fingerprint.clone(),
            alias,
            ip,
            port,
            protocol: normalize_protocol(&dto.protocol).to_string(),
            device_model: dto.device_model.clone(),
            device_type: dto.device_type.clone(),
            last_seen_ms: now_ms(),
        };
        lock(&self.peers).insert(peer.fingerprint.clone(), peer.clone());
        Some(peer)
    }

    fn upsert_peer_from_multicast(&self, msg: &MulticastDto, ip: String) -> Option<OminiNetPeer> {
        if msg.fingerprint.is_empty() || msg.fingerprint == self.fingerprint {
            return None;
        }
        let port = if msg.port == 0 { DEFAULT_PORT } else { msg.port };
        let alias = if msg.alias.trim().is_empty() {
            ip.clone()
        } else {
            msg.alias.trim().to_string()
        };
        let peer = OminiNetPeer {
            fingerprint: msg.fingerprint.clone(),
            alias,
            ip,
            port,
            protocol: normalize_protocol(&msg.protocol).to_string(),
            device_model: msg.device_model.clone(),
            device_type: msg.device_type.clone(),
            last_seen_ms: now_ms(),
        };
        lock(&self.peers).insert(peer.fingerprint.clone(), peer.clone());
        Some(peer)
    }

    fn sorted_peers(&self) -> Vec<OminiNetPeer> {
        let mut peers: Vec<OminiNetPeer> = lock(&self.peers).values().cloned().collect();
        peers.sort_by(|a, b| {
            a.alias
                .to_lowercase()
                .cmp(&b.alias.to_lowercase())
                .then_with(|| a.fingerprint.cmp(&b.fingerprint))
        });
        peers
    }

    fn status(&self) -> OminiNetStatus {
        OminiNetStatus {
            running: true,
            local_ip: self.local_ip.clone(),
            custom_name: lock(&self.custom_name).clone(),
            broadcast_alias: lock(&self.alias).clone(),
            port: self.port,
            protocol: PROTOCOL.to_string(),
            save_dir: lock(&self.save_dir).display().to_string(),
            fingerprint: self.fingerprint.clone(),
            peers: self.sorted_peers(),
            received: lock(&self.received).clone(),
            pending: lock(&self.pending).clone(),
            active_transfer: lock(&self.active_transfer).clone(),
        }
    }

    /// Sends our device info to a discovered peer via `POST /api/localsend/v2/register`.
    async fn register_with_peer(&self, peer: &OminiNetPeer) -> Result<()> {
        let url = format!(
            "{}://{}:{}/api/localsend/v2/register",
            normalize_protocol(&peer.protocol),
            host_for_url(&peer.ip),
            peer.port
        );
        let body = serde_json::to_vec(&self.device_info_dto())
            .map_err(|e| OrionError::Other(format!("cannot serialize register body: {e}")))?;
        let res = self
            .http
            .post(&url)
            .timeout(REGISTER_TIMEOUT)
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|e| {
                OrionError::Other(format!(
                    "register request failed: {}",
                    error_chain(&e)
                ))
            })?;
        if !res.status().is_success() {
            return Err(OrionError::Other(format!(
                "register rejected with HTTP {}",
                res.status()
            )));
        }
        if let Ok(bytes) = res.bytes().await {
            if let Ok(info) = serde_json::from_slice::<InfoDto>(&bytes) {
                if let Some(existing) = lock(&self.peers).get_mut(&peer.fingerprint) {
                    if !info.alias.trim().is_empty() {
                        existing.alias = info.alias.trim().to_string();
                    }
                    if info.device_model.is_some() {
                        existing.device_model = info.device_model;
                    }
                    if info.device_type.is_some() {
                        existing.device_type = info.device_type;
                    }
                }
            }
        }
        Ok(())
    }
}

struct Running {
    state: Arc<NetState>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    server_task: tokio::task::JoinHandle<()>,
    multicast_task: Option<tokio::task::JoinHandle<()>>,
}

fn custom_name_slot() -> &'static Mutex<String> {
    static SLOT: OnceLock<Mutex<String>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(String::new()))
}

fn current_custom_name() -> String {
    lock(custom_name_slot()).clone()
}

fn set_custom_name(name: &str) {
    *lock(custom_name_slot()) = name.trim().to_string();
}

type IncomingHandler = Arc<dyn Fn(PendingTransfer) + Send + Sync>;

fn incoming_handler_slot() -> &'static Mutex<Option<IncomingHandler>> {
    static SLOT: OnceLock<Mutex<Option<IncomingHandler>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Registers an optional callback invoked for every incoming `prepare-upload`
/// request that starts waiting for the user's decision.
///
/// The callback runs synchronously on the server task right after the request is
/// recorded as pending, so a host (e.g. `src-tauri`) can emit an event or show a
/// notification. The decision is made later with [`respond_incoming`].
pub fn set_incoming_handler(handler: IncomingHandler) {
    *lock(incoming_handler_slot()) = Some(handler);
}

type ProgressHandler = Arc<dyn Fn(Option<TransferProgress>) + Send + Sync>;

fn progress_handler_slot() -> &'static Mutex<Option<ProgressHandler>> {
    static SLOT: OnceLock<Mutex<Option<ProgressHandler>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Registers an optional callback invoked whenever the active transfer progress
/// changes (`Some`) and when a transfer finishes or is cancelled (`None`).
pub fn set_progress_handler(handler: Arc<dyn Fn(Option<TransferProgress>) + Send + Sync>) {
    *lock(progress_handler_slot()) = Some(handler);
}

/// Throttled bookkeeping for one transfer (outgoing or incoming).
struct TransferTracker {
    direction: &'static str,
    peer_alias: String,
    current_file: String,
    completed_files: usize,
    total_files: usize,
    transferred_bytes: u64,
    total_bytes: u64,
    started: Instant,
    last_emit: Option<Instant>,
}

impl TransferTracker {
    fn new(
        direction: &'static str,
        peer_alias: String,
        total_files: usize,
        total_bytes: u64,
    ) -> Self {
        Self {
            direction,
            peer_alias,
            current_file: String::new(),
            completed_files: 0,
            total_files,
            transferred_bytes: 0,
            total_bytes,
            started: Instant::now(),
            last_emit: None,
        }
    }

    fn snapshot(&self) -> TransferProgress {
        let elapsed = self.started.elapsed().as_secs_f64();
        let speed_bytes_per_sec = if elapsed > 0.0 {
            (self.transferred_bytes as f64 / elapsed) as u64
        } else {
            0
        };
        let percent = if self.total_bytes > 0 {
            ((self.transferred_bytes as f64 / self.total_bytes as f64) * 100.0).clamp(0.0, 100.0)
        } else if self.total_files > 0 && self.completed_files >= self.total_files {
            100.0
        } else {
            0.0
        };
        TransferProgress {
            direction: self.direction.to_string(),
            peer_alias: self.peer_alias.clone(),
            current_file: self.current_file.clone(),
            completed_files: self.completed_files,
            total_files: self.total_files,
            transferred_bytes: self.transferred_bytes,
            total_bytes: self.total_bytes,
            speed_bytes_per_sec,
            percent,
        }
    }

    /// Returns a snapshot when the throttle window has elapsed.
    fn maybe_snapshot(&mut self) -> Option<TransferProgress> {
        let now = Instant::now();
        let due = self
            .last_emit
            .is_none_or(|last| now.duration_since(last) >= PROGRESS_THROTTLE);
        if !due {
            return None;
        }
        self.last_emit = Some(now);
        Some(self.snapshot())
    }

    /// Returns a snapshot unconditionally and restarts the throttle window.
    fn force_snapshot(&mut self) -> TransferProgress {
        self.last_emit = Some(Instant::now());
        self.snapshot()
    }
}

/// Stores the active transfer progress on the running state and notifies the host.
fn publish_progress(state: &NetState, progress: Option<TransferProgress>) {
    *lock(&state.active_transfer) = progress.clone();
    let handler = lock(progress_handler_slot()).clone();
    if let Some(handler) = handler {
        handler(progress);
    }
}

/// Emits a snapshot from a shared outgoing tracker (forced or throttled).
fn emit_shared_progress(
    state: &NetState,
    tracker: &Mutex<TransferTracker>,
    force: bool,
) {
    let snapshot = {
        let mut tracker = lock(tracker);
        if force {
            Some(tracker.force_snapshot())
        } else {
            tracker.maybe_snapshot()
        }
    };
    if let Some(snapshot) = snapshot {
        publish_progress(state, Some(snapshot));
    }
}

/// Clears the active transfer progress when dropped, covering every exit path
/// (success, error, or cancellation) of an outgoing transfer.
struct ProgressCleanup(Arc<NetState>);

impl Drop for ProgressCleanup {
    fn drop(&mut self) {
        publish_progress(&self.0, None);
    }
}

/// Async reader wrapper that counts the bytes read (used for outgoing uploads).
struct ProgressReader<R> {
    inner: R,
    on_bytes: Box<dyn Fn(u64) + Send>,
}

impl<R: AsyncRead + Unpin> AsyncRead for ProgressReader<R> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        let before = buf.filled().len();
        let poll = Pin::new(&mut this.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &poll {
            let read = buf.filled().len() - before;
            if read > 0 {
                (this.on_bytes)(read as u64);
            }
        }
        poll
    }
}

#[cfg(test)]
fn auto_accept_slot() -> &'static std::sync::atomic::AtomicBool {
    static SLOT: OnceLock<std::sync::atomic::AtomicBool> = OnceLock::new();
    SLOT.get_or_init(|| std::sync::atomic::AtomicBool::new(false))
}

/// Answers incoming transfer requests with `accept` automatically. Test-only.
#[cfg(test)]
pub fn set_auto_accept_for_tests(enabled: bool) {
    auto_accept_slot().store(enabled, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
fn auto_accept_for_tests() -> bool {
    auto_accept_slot().load(std::sync::atomic::Ordering::SeqCst)
}

fn running_slot() -> &'static tokio::sync::Mutex<Option<Running>> {
    static SLOT: OnceLock<tokio::sync::Mutex<Option<Running>>> = OnceLock::new();
    SLOT.get_or_init(|| tokio::sync::Mutex::new(None))
}

// ---------------------------------------------------------------------------
// HTTP server handlers
// ---------------------------------------------------------------------------

/// LocalSend error body shape is `{"message": "..."}`.
fn json_error(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "message": message }))).into_response()
}

async fn handle_info(State(state): State<Arc<NetState>>) -> Json<InfoDto> {
    Json(state.info_dto())
}

async fn handle_register(
    State(state): State<Arc<NetState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<DeviceInfoDto>,
) -> Json<InfoDto> {
    state.upsert_peer(&body, addr.ip().to_string());
    Json(state.info_dto())
}

/// Delivers the user's decision for a pending incoming transfer request.
fn send_decision(state: &NetState, session_id: &str, accept: bool) -> Result<()> {
    let sender = lock(&state.pending_decisions).remove(session_id);
    let Some(sender) = sender else {
        return Err(OrionError::NotFound(format!(
            "no pending transfer request: {session_id}"
        )));
    };
    lock(&state.pending).retain(|entry| entry.session_id != session_id);
    sender.send(accept).map_err(|_| {
        OrionError::Other(format!(
            "pending transfer request is no longer waiting: {session_id}"
        ))
    })
}

/// Accepts or declines an incoming transfer request. Returns `NotFound` when no
/// request with that session id is pending.
pub async fn respond_incoming(session_id: &str, accept: bool) -> Result<()> {
    let state = {
        let guard = running_slot().lock().await;
        match guard.as_ref() {
            Some(running) => running.state.clone(),
            None => return Err(OrionError::Other("Omini Net is not running".to_string())),
        }
    };
    send_decision(&state, session_id, accept)
}

async fn handle_prepare_upload(
    State(state): State<Arc<NetState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(payload): Json<PrepareUploadRequest>,
) -> Response {
    if payload.files.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "No files provided");
    }
    state.upsert_peer(&payload.info, addr.ip().to_string());

    let session_id = Uuid::new_v4().to_string();
    let sender_alias = if payload.info.alias.trim().is_empty() {
        addr.ip().to_string()
    } else {
        payload.info.alias.trim().to_string()
    };

    let mut pending_files: Vec<PendingTransferFile> = Vec::with_capacity(payload.files.len());
    for (file_id, dto) in &payload.files {
        let raw_name = if dto.file_name.trim().is_empty() {
            file_id.as_str()
        } else {
            dto.file_name.as_str()
        };
        pending_files.push(PendingTransferFile {
            id: file_id.clone(),
            file_name: sanitize_file_name(raw_name),
            size: dto.size,
            file_type: dto.file_type.clone(),
        });
    }
    pending_files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    let total_size = pending_files.iter().map(|file| file.size).sum();
    let pending = PendingTransfer {
        session_id: session_id.clone(),
        from_alias: sender_alias.clone(),
        from_ip: addr.ip().to_string(),
        from_device_model: payload.info.device_model.clone(),
        files: pending_files,
        total_size,
        created_at_ms: now_ms(),
    };

    let (decision_tx, decision_rx) = oneshot::channel::<bool>();
    {
        lock(&state.pending_decisions).insert(session_id.clone(), decision_tx);
        lock(&state.pending).push(pending.clone());
    }

    // Notify the host (UI event / OS notification) without holding any lock.
    let handler = lock(incoming_handler_slot()).clone();
    if let Some(handler) = handler {
        handler(pending);
    }
    #[cfg(test)]
    if auto_accept_for_tests() {
        let _ = send_decision(&state, &session_id, true);
    }

    let decision = tokio::time::timeout(PENDING_TRANSFER_TIMEOUT, decision_rx).await;

    // The request is no longer pending, however it was answered.
    lock(&state.pending_decisions).remove(&session_id);
    lock(&state.pending).retain(|entry| entry.session_id != session_id);

    match decision {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) | Ok(Err(_)) => {
            return json_error(StatusCode::FORBIDDEN, "Declined by user");
        }
        Err(_) => {
            return json_error(StatusCode::FORBIDDEN, "Transfer request timed out");
        }
    }

    let mut files = HashMap::with_capacity(payload.files.len());
    let mut tokens = HashMap::with_capacity(payload.files.len());
    for (file_id, dto) in &payload.files {
        let token = Uuid::new_v4().to_string();
        let raw_name = if dto.file_name.trim().is_empty() {
            file_id.as_str()
        } else {
            dto.file_name.as_str()
        };
        files.insert(
            file_id.clone(),
            SessionFile {
                token: token.clone(),
                file_name: sanitize_file_name(raw_name),
                completed: false,
            },
        );
        tokens.insert(file_id.clone(), token);
    }

    let total_files = files.len();
    let mut progress = TransferTracker::new("receive", sender_alias.clone(), total_files, total_size);
    let initial_progress = progress.force_snapshot();
    lock(&state.sessions).insert(
        session_id.clone(),
        UploadSession {
            sender_alias,
            files,
            progress,
        },
    );
    publish_progress(&state, Some(initial_progress));

    (
        StatusCode::OK,
        Json(PrepareUploadResponse {
            session_id,
            files: tokens,
        }),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
struct UploadQuery {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    #[serde(rename = "fileId")]
    file_id: Option<String>,
    token: Option<String>,
}

async fn handle_upload(
    State(state): State<Arc<NetState>>,
    ConnectInfo(_addr): ConnectInfo<SocketAddr>,
    Query(query): Query<UploadQuery>,
    body: Body,
) -> Response {
    let (Some(session_id), Some(file_id), Some(token)) =
        (query.session_id, query.file_id, query.token)
    else {
        return json_error(StatusCode::BAD_REQUEST, "Missing parameters");
    };

    // Validate the session/file/token and read what we need before streaming.
    let (file_name, sender_alias, start_progress) = {
        let mut sessions = lock(&state.sessions);
        let Some(session) = sessions.get_mut(&session_id) else {
            return json_error(StatusCode::FORBIDDEN, "Invalid token or IP address");
        };
        let Some(file) = session.files.get_mut(&file_id) else {
            return json_error(StatusCode::FORBIDDEN, "Invalid token or IP address");
        };
        if file.token != token || file.completed {
            return json_error(StatusCode::FORBIDDEN, "Invalid token or IP address");
        }
        let file_name = file.file_name.clone();
        let sender_alias = session.sender_alias.clone();
        session.progress.current_file = file_name.clone();
        let snapshot = session.progress.force_snapshot();
        (file_name, sender_alias, snapshot)
    };
    publish_progress(&state, Some(start_progress));

    let save_dir = lock(&state.save_dir).clone();
    if let Err(err) = tokio::fs::create_dir_all(&save_dir).await {
        return json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("cannot create save directory: {err}"),
        );
    }

    let (path, file) = match create_unique_file(&save_dir, &file_name).await {
        Ok(value) => value,
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("cannot create file: {err}"),
            );
        }
    };

    let mut writer = tokio::io::BufWriter::new(file);
    let mut stream = body.into_data_stream();
    let mut size: u64 = 0;
    let mut write_error: Option<String> = None;

    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => {
                if let Err(err) = writer.write_all(&bytes).await {
                    write_error = Some(format!("cannot write file: {err}"));
                    break;
                }
                size += bytes.len() as u64;
                let snapshot = {
                    let mut sessions = lock(&state.sessions);
                    sessions
                        .get_mut(&session_id)
                        .and_then(|session| {
                            session.progress.transferred_bytes += bytes.len() as u64;
                            session.progress.maybe_snapshot()
                        })
                };
                if let Some(snapshot) = snapshot {
                    publish_progress(&state, Some(snapshot));
                }
            }
            Err(err) => {
                write_error = Some(format!("cannot read request body: {err}"));
                break;
            }
        }
    }
    if write_error.is_none() {
        if let Err(err) = writer.flush().await {
            write_error = Some(format!("cannot flush file: {err}"));
        }
    }
    drop(writer);

    if let Some(message) = write_error {
        let _ = tokio::fs::remove_file(&path).await;
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, &message);
    }

    let saved_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.clone());

    lock(&state.received).push(ReceivedFileRecord {
        file_name: saved_name,
        saved_path: path.display().to_string(),
        size,
        from_alias: sender_alias,
        received_at_ms: now_ms(),
    });

    let (completion_progress, session_finished) = {
        let mut sessions = lock(&state.sessions);
        match sessions.get_mut(&session_id) {
            Some(session) => {
                if let Some(file) = session.files.get_mut(&file_id) {
                    file.completed = true;
                }
                session.progress.completed_files += 1;
                let all_done = session.files.values().all(|file| file.completed);
                let snapshot = if all_done {
                    let mut snapshot = session.progress.force_snapshot();
                    snapshot.percent = 100.0;
                    Some(snapshot)
                } else {
                    session.progress.maybe_snapshot()
                };
                if all_done {
                    sessions.remove(&session_id);
                }
                (snapshot, all_done)
            }
            // The session was cancelled while the upload was streaming.
            None => (None, false),
        }
    };
    if let Some(snapshot) = completion_progress {
        publish_progress(&state, Some(snapshot));
    }
    if session_finished {
        publish_progress(&state, None);
    }

    StatusCode::OK.into_response()
}

#[derive(Debug, Deserialize)]
struct CancelQuery {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
}

async fn handle_cancel(
    State(state): State<Arc<NetState>>,
    Query(query): Query<CancelQuery>,
) -> StatusCode {
    if let Some(session_id) = query.session_id {
        let removed = lock(&state.sessions).remove(&session_id);
        if removed.is_some() {
            // A cancelled session is no longer transferring.
            publish_progress(&state, None);
        }
    }
    StatusCode::OK
}

fn build_router(state: Arc<NetState>) -> Router {
    Router::new()
        .route("/api/localsend/v2/info", get(handle_info))
        .route("/api/localsend/v2/register", post(handle_register))
        .route(
            "/api/localsend/v2/prepare-upload",
            post(handle_prepare_upload),
        )
        .route("/api/localsend/v2/upload", post(handle_upload))
        .route("/api/localsend/v2/cancel", post(handle_cancel))
        .with_state(state)
}

// ---------------------------------------------------------------------------
// TLS listener for axum
// ---------------------------------------------------------------------------

struct TlsListener {
    tcp: TcpListener,
    acceptor: TlsAcceptor,
}

impl axum::serve::Listener for TlsListener {
    type Io = tokio_rustls::server::TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (stream, addr) = match self.tcp.accept().await {
                Ok(pair) => pair,
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            if let Ok(Ok(tls)) = tokio::time::timeout(Duration::from_secs(5), self.acceptor.accept(stream)).await {
                return (tls, addr);
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.tcp.local_addr()
    }
}

// ---------------------------------------------------------------------------
// UDP multicast discovery
// ---------------------------------------------------------------------------

fn bind_multicast_socket() -> std::io::Result<StdUdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    // Allow Omini ORION and LocalSend to share the same UDP port on one host.
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    {
        socket.set_reuse_port(true)?;
    }
    socket.bind(&SocketAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, DEFAULT_PORT)).into())?;

    if socket
        .join_multicast_v4(&MULTICAST_GROUP, &Ipv4Addr::UNSPECIFIED)
        .is_err()
    {
        // Fall back to joining on the primary interface explicitly.
        let local: Ipv4Addr = local_ipv4()
            .parse()
            .unwrap_or(Ipv4Addr::LOCALHOST);
        socket.join_multicast_v4(&MULTICAST_GROUP, &local)?;
    }

    socket.set_multicast_loop_v4(true)?;
    socket.set_multicast_ttl_v4(1)?;
    if let Ok(local) = local_ipv4().parse::<Ipv4Addr>() {
        if !local.is_loopback() && !local.is_unspecified() {
            let _ = socket.set_multicast_if_v4(&local);
        }
    }
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

fn multicast_target() -> SocketAddr {
    SocketAddr::from(SocketAddrV4::new(MULTICAST_GROUP, DEFAULT_PORT))
}

async fn send_multicast_dto(socket: &UdpSocket, dto: &MulticastDto, target: SocketAddr) -> Result<()> {
    let payload = serde_json::to_vec(dto)
        .map_err(|e| OrionError::Other(format!("cannot serialize multicast message: {e}")))?;
    socket
        .send_to(&payload, target)
        .await
        .map_err(|e| OrionError::Other(format!("multicast send failed: {e}")))?;
    Ok(())
}

async fn send_announce(state: &NetState) -> Result<()> {
    let socket = lock(&state.multicast_socket).clone();
    let Some(socket) = socket else {
        return Ok(());
    };
    let dto = state.multicast_dto(true);
    send_multicast_dto(&socket, &dto, multicast_target()).await
}

async fn multicast_receive_loop(state: Arc<NetState>, socket: Arc<UdpSocket>, target: SocketAddr) {
    let mut buffer = vec![0u8; 65536];
    loop {
        let (len, source) = match socket.recv_from(&mut buffer).await {
            Ok(value) => value,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(message) = serde_json::from_slice::<MulticastDto>(&buffer[..len]) else {
            continue;
        };
        let Some(peer) = state.upsert_peer_from_multicast(&message, source.ip().to_string()) else {
            continue;
        };
        if message.announcement || message.announce {
            let state = state.clone();
            let socket = socket.clone();
            tokio::spawn(async move {
                let dto = state.multicast_dto(false);
                let _ = tokio::join!(
                    send_multicast_dto(&socket, &dto, target),
                    state.register_with_peer(&peer)
                );
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Public lifecycle API
// ---------------------------------------------------------------------------

fn stopped_status() -> OminiNetStatus {
    let local_ip = local_ipv4();
    let custom_name = current_custom_name();
    let broadcast_alias = format_broadcast_alias(&custom_name, &local_ip);
    OminiNetStatus {
        running: false,
        local_ip,
        custom_name,
        broadcast_alias,
        port: DEFAULT_PORT,
        protocol: PROTOCOL.to_string(),
        save_dir: default_save_dir().display().to_string(),
        fingerprint: String::new(),
        peers: Vec::new(),
        received: Vec::new(),
        pending: Vec::new(),
        active_transfer: None,
    }
}

/// Current Omini Net status, whether running or stopped.
pub async fn status() -> OminiNetStatus {
    let guard = running_slot().lock().await;
    match guard.as_ref() {
        Some(running) => running.state.status(),
        None => stopped_status(),
    }
}

/// Starts the Omini Net server and multicast discovery.
///
/// When `port` is `None`, port 53317 is tried first and an OS-assigned port is used
/// if 53317 is already occupied (e.g. by the official LocalSend app).
pub async fn start(
    name: Option<String>,
    save_dir: Option<String>,
    port: Option<u16>,
) -> Result<OminiNetStatus> {
    ensure_crypto_provider();
    stop().await;

    if let Some(name) = name {
        set_custom_name(&name);
    }
    let custom_name = current_custom_name();
    let local_ip = local_ipv4();
    let alias = format_broadcast_alias(&custom_name, &local_ip);

    let mut running = start_instance(custom_name, local_ip, alias, save_dir, port).await?;
    let state = running.state.clone();

    // UDP discovery is optional on networks without multicast.
    match bind_multicast_socket() {
        Ok(std_socket) => match UdpSocket::from_std(std_socket) {
            Ok(udp_socket) => {
                let socket = Arc::new(udp_socket);
                *lock(&state.multicast_socket) = Some(socket.clone());
                let recv_state = state.clone();
                let recv_socket = socket.clone();
                running.multicast_task = Some(tokio::spawn(async move {
                    multicast_receive_loop(recv_state, recv_socket, multicast_target()).await;
                }));
                let _ = send_announce(&state).await;
            }
            Err(_) => {}
        },
        Err(_) => {}
    }

    *running_slot().lock().await = Some(running);
    Ok(state.status())
}

async fn start_instance(
    custom_name: String, local_ip: String, alias: String,
    save_dir: Option<String>, port: Option<u16>,
) -> Result<Running> {
    let identity = generate_tls_identity()?;
    // Bind the HTTPS listener; fall back to an ephemeral port when 53317 is taken.
    let listener = match match port {
        Some(requested) => TcpListener::bind((Ipv4Addr::UNSPECIFIED, requested)).await,
        None => TcpListener::bind((Ipv4Addr::UNSPECIFIED, DEFAULT_PORT)).await,
    } {
        Ok(listener) => listener,
        Err(err) if port.is_none() && err.kind() == std::io::ErrorKind::AddrInUse => {
            TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
                .await
                .map_err(|e| OrionError::Other(format!("cannot bind HTTPS port: {e}")))?
        }
        Err(err) => return Err(OrionError::Other(format!("cannot bind HTTPS port: {err}"))),
    };
    let actual_port = listener
        .local_addr()
        .map_err(|e| OrionError::Other(format!("cannot read bound port: {e}")))?
        .port();

    let save_dir = save_dir
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(default_save_dir);
    tokio::fs::create_dir_all(&save_dir)
        .await
        .map_err(|e| OrionError::Other(format!("cannot create save directory: {e}")))?;

    let mut server_config = rustls::ServerConfig::builder_with_provider(Arc::new(ring_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| OrionError::Other(format!("cannot configure TLS versions: {e}")))?
        .with_no_client_auth()
        .with_single_cert(vec![identity.cert_der.clone()], identity.key_der.clone_key())
        .map_err(|e| OrionError::Other(format!("cannot configure TLS: {e}")))?;
    server_config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let acceptor = TlsAcceptor::from(Arc::new(server_config));

    let http = build_http_client(&identity.cert_pem, &identity.key_pem)?;

    let state = Arc::new(NetState {
        custom_name: Mutex::new(custom_name),
        alias: Mutex::new(alias),
        local_ip,
        port: actual_port,
        save_dir: Mutex::new(save_dir),
        fingerprint: identity.fingerprint.clone(),
        peers: Mutex::new(HashMap::new()),
        received: Mutex::new(Vec::new()),
        sessions: Mutex::new(HashMap::new()),
        pending: Mutex::new(Vec::new()),
        pending_decisions: Mutex::new(HashMap::new()),
        multicast_socket: Mutex::new(None),
        active_transfer: Mutex::new(None),
        http,
    });

    // HTTPS server task.
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let router = build_router(state.clone());
    let tls_listener = TlsListener {
        tcp: listener,
        acceptor,
    }
    .tap_io(|_| {});
    let server_task = tokio::spawn(async move {
        let service = router.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(tls_listener, service)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    Ok(Running {
        state,
        shutdown_tx: Some(shutdown_tx),
        server_task,
        multicast_task: None,
    })
}

/// Stops Omini Net, releasing the HTTPS port and multicast socket.
pub async fn stop() {
    let running = running_slot().lock().await.take();
    if let Some(mut running) = running {
        if let Some(tx) = running.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = running.multicast_task.take() {
            task.abort();
            let _ = task.await;
        }
        running.server_task.abort();
        let _ = running.server_task.await;
        *lock(&running.state.multicast_socket) = None;
        publish_progress(&running.state, None);
    }
}

/// Updates the custom device name. Works whether Omini Net is running or stopped;
/// re-announces immediately when running.
pub async fn set_name(name: &str) -> Result<OminiNetStatus> {
    let trimmed = name.trim().to_string();
    set_custom_name(&trimmed);

    let guard = running_slot().lock().await;
    match guard.as_ref() {
        Some(running) => {
            let alias = format_broadcast_alias(&trimmed, &running.state.local_ip);
            *lock(&running.state.custom_name) = trimmed;
            *lock(&running.state.alias) = alias;
            let _ = send_announce(&running.state).await;
            Ok(running.state.status())
        }
        None => Ok(stopped_status()),
    }
}

/// Triggers a fresh multicast announce and returns the currently known peers.
pub async fn scan() -> Result<Vec<OminiNetPeer>> {
    let state = {
        let guard = running_slot().lock().await;
        match guard.as_ref() {
            Some(running) => running.state.clone(),
            None => return Err(OrionError::Other("Omini Net is not running".to_string())),
        }
    };
    let _ = send_announce(&state).await;
    // Give peers a moment to answer with a register request / multicast reply.
    tokio::time::sleep(Duration::from_millis(600)).await;
    Ok(state.sorted_peers())
}

// ---------------------------------------------------------------------------
// Client: sending files
// ---------------------------------------------------------------------------

struct SendFile {
    id: String,
    path: PathBuf,
    file_name: String,
    size: u64,
}

async fn upload_one<F>(
    client: &reqwest::Client,
    base: &str,
    session_id: &str,
    file_id: &str,
    token: &str,
    path: &Path,
    on_bytes: F,
) -> Result<()>
where
    F: Fn(u64) + Send + 'static,
{
    let file = tokio::fs::File::open(path).await?;
    let reader = ProgressReader {
        inner: file,
        on_bytes: Box::new(on_bytes),
    };
    let body = reqwest::Body::wrap_stream(ReaderStream::new(reader));
    let url = format!(
        "{base}/api/localsend/v2/upload?sessionId={}&fileId={}&token={}",
        percent_encode(session_id),
        percent_encode(file_id),
        percent_encode(token)
    );
    let res = client
        .post(&url)
        .header("Content-Type", "application/octet-stream")
        .body(body)
        .send()
        .await
        .map_err(|e| {
            OrionError::Other(format!(
                "upload request failed for {}: {}",
                path.display(),
                error_chain(&e)
            ))
        })?;
    if !res.status().is_success() {
        let status = res.status();
        let detail = res.text().await.unwrap_or_default();
        return Err(OrionError::Other(if detail.is_empty() {
            format!("upload rejected with HTTP {status}")
        } else {
            format!("upload rejected with HTTP {status}: {detail}")
        }));
    }
    Ok(())
}

/// Sends local files to a discovered peer identified by its fingerprint.
pub async fn send_files(peer_fingerprint: &str, paths: &[PathBuf]) -> Result<OminiNetSendResult> {
    ensure_crypto_provider();

    let state = {
        let guard = running_slot().lock().await;
        match guard.as_ref() {
            Some(running) => running.state.clone(),
            None => return Err(OrionError::Other("Omini Net is not running".to_string())),
        }
    };

    send_from(state, peer_fingerprint, paths).await
}

async fn send_from(
    state: Arc<NetState>, peer_fingerprint: &str, paths: &[PathBuf],
) -> Result<OminiNetSendResult> {
    let peer = lock(&state.peers)
        .get(peer_fingerprint)
        .cloned()
        .ok_or_else(|| OrionError::NotFound(format!("peer not found: {peer_fingerprint}")))?;

    if paths.is_empty() {
        return Err(OrionError::InvalidInput("no files to send".to_string()));
    }

    let mut entries: Vec<SendFile> = Vec::with_capacity(paths.len());
    let mut files_map: HashMap<String, FileDto> = HashMap::with_capacity(paths.len());
    for path in paths {
        let metadata = tokio::fs::metadata(path)
            .await
            .map_err(|e| OrionError::InvalidInput(format!("cannot read {}: {e}", path.display())))?;
        if !metadata.is_file() {
            return Err(OrionError::InvalidInput(format!(
                "not a regular file: {}",
                path.display()
            )));
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_string());
        let id = Uuid::new_v4().to_string();
        files_map.insert(
            id.clone(),
            FileDto {
                id: id.clone(),
                file_name: file_name.clone(),
                size: metadata.len(),
                file_type: mime_type_for(&file_name).to_string(),
                sha256: None,
                preview: None,
                metadata: None,
            },
        );
        entries.push(SendFile {
            id,
            path: path.clone(),
            file_name,
            size: metadata.len(),
        });
    }

    let base = format!(
        "{}://{}:{}",
        normalize_protocol(&peer.protocol),
        host_for_url(&peer.ip),
        peer.port
    );
    let payload = PrepareUploadRequest {
        info: state.device_info_dto(),
        files: files_map,
    };
    let body = serde_json::to_vec(&payload)
        .map_err(|e| OrionError::Other(format!("cannot serialize prepare-upload body: {e}")))?;
    let res = state
        .http
        .post(format!("{base}/api/localsend/v2/prepare-upload"))
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|e| {
            OrionError::Other(format!(
                "prepare-upload request to {base} failed: {}",
                error_chain(&e)
            ))
        })?;

    let status = res.status();
    if status.as_u16() == 204 {
        // Receiver declined to transfer any file (nothing to upload).
        return Ok(OminiNetSendResult {
            session_id: String::new(),
            sent_files: Vec::new(),
            failed_files: entries.into_iter().map(|entry| entry.file_name).collect(),
        });
    }
    if !status.is_success() {
        let detail = res.text().await.unwrap_or_default();
        return Err(OrionError::Other(if detail.is_empty() {
            format!("prepare-upload rejected with HTTP {status}")
        } else {
            format!("prepare-upload rejected with HTTP {status}: {detail}")
        }));
    }

    let bytes = res.bytes().await.map_err(|e| {
        OrionError::Other(format!(
            "cannot read prepare-upload response: {}",
            error_chain(&e)
        ))
    })?;
    let prepared: PrepareUploadResponse = serde_json::from_slice(&bytes)
        .map_err(|e| OrionError::Other(format!("invalid prepare-upload response: {e}")))?;

    let transfer_entries: Vec<&SendFile> = entries
        .iter()
        .filter(|entry| prepared.files.contains_key(&entry.id))
        .collect();
    let total_bytes: u64 = transfer_entries.iter().map(|entry| entry.size).sum();
    let tracker = Arc::new(Mutex::new(TransferTracker::new(
        "send",
        peer.alias.clone(),
        transfer_entries.len(),
        total_bytes,
    )));
    // Clear `active_transfer` on every exit path (success, error, or cancel).
    let _progress_cleanup = ProgressCleanup(state.clone());
    emit_shared_progress(&state, &tracker, true);

    let mut sent_files = Vec::new();
    let mut failed_files = Vec::new();
    let mut upload_errors = Vec::new();
    for entry in &entries {
        let Some(token) = prepared.files.get(&entry.id) else {
            failed_files.push(entry.file_name.clone());
            continue;
        };
        lock(&tracker).current_file = entry.file_name.clone();
        emit_shared_progress(&state, &tracker, true);
        let on_bytes = {
            let tracker = tracker.clone();
            let state = state.clone();
            move |bytes: u64| {
                {
                    let mut tracker = lock(&tracker);
                    tracker.transferred_bytes += bytes;
                }
                emit_shared_progress(&state, &tracker, false);
            }
        };
        match upload_one(
            &state.http,
            &base,
            &prepared.session_id,
            &entry.id,
            token,
            &entry.path,
            on_bytes,
        )
        .await
        {
            Ok(()) => {
                lock(&tracker).completed_files += 1;
                sent_files.push(entry.file_name.clone());
            }
            Err(err) => {
                failed_files.push(entry.file_name.clone());
                upload_errors.push(err.to_string());
            }
        }
        emit_shared_progress(&state, &tracker, true);
    }
    emit_shared_progress(&state, &tracker, true);

    if !upload_errors.is_empty() {
        return Err(OrionError::Other(format!(
            "upload failed for {} of {} file(s) (session {}): {}",
            upload_errors.len(),
            entries.len(),
            prepared.session_id,
            upload_errors.join("; ")
        )));
    }

    Ok(OminiNetSendResult {
        session_id: prepared.session_id,
        sent_files,
        failed_files,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test]
    async fn two_orion_instances_register_and_transfer() {
        let _guard = TEST_GUARD.lock().await;
        ensure_crypto_provider();
        let dir = tempfile::tempdir().unwrap();
        let instance = |name: &str| start_instance(
            "ORION".into(), "127.0.0.1".into(), "Omini ORION".into(),
            Some(dir.path().join(name).display().to_string()), Some(0),
        );
        let a = instance("a").await.unwrap();
        let b = instance("b").await.unwrap();
        // Deliver the announcement over loopback so registration must work
        // even when the multicast response cannot reach the sender.
        let rx = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let tx = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = rx.local_addr().unwrap();
        let task = tokio::spawn(multicast_receive_loop(b.state.clone(), rx, tx.local_addr().unwrap()));
        for state in [&b.state, &a.state] {
            let mut msg = serde_json::to_value(state.multicast_dto(true)).unwrap();
            msg.as_object_mut().unwrap().remove("announce");
            tx.send_to(&serde_json::to_vec(&msg).unwrap(), addr).await.unwrap();
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            while a.state.sorted_peers().is_empty() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        let mut buffer = [0; 4096];
        let len = tokio::time::timeout(Duration::from_secs(2), tx.recv(&mut buffer))
            .await.unwrap().unwrap();
        let reply: serde_json::Value = serde_json::from_slice(&buffer[..len]).unwrap();
        assert_eq!(reply["announcement"], false);
        assert_eq!(reply["announce"], false);
        assert_eq!(reply["fingerprint"], b.state.fingerprint);
        assert_eq!(b.state.sorted_peers().len(), 1);
        assert_eq!(b.state.sorted_peers()[0].fingerprint, a.state.fingerprint);
        assert_eq!(a.state.sorted_peers()[0].fingerprint, b.state.fingerprint);
        let path = dir.path().join("hello.txt");
        std::fs::write(&path, b"hello ORION").unwrap();
        set_auto_accept_for_tests(true);
        let result = send_from(a.state.clone(), &b.state.fingerprint, &[path]).await;
        set_auto_accept_for_tests(false);
        result.unwrap();
        assert_eq!(std::fs::read(dir.path().join("b/hello.txt")).unwrap(), b"hello ORION");
        assert_eq!(lock(&b.state.received).len(), 1);
        task.abort();
        a.server_task.abort();
        b.server_task.abort();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-omininet-{tag}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn test_client() -> reqwest::Client {
        ensure_crypto_provider();
        reqwest::Client::builder()
            .use_rustls_tls()
            .danger_accept_invalid_certs(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
    }

    async fn post_prepare(
        client: &reqwest::Client,
        base: &str,
        alias: &str,
        file_name: &str,
        payload_len: usize,
    ) -> reqwest::Response {
        client
            .post(format!("{base}/api/localsend/v2/prepare-upload"))
            .json(&serde_json::json!({
                "info": {
                    "alias": alias,
                    "version": "2.1",
                    "deviceModel": "Test Sender",
                    "deviceType": "desktop",
                    "fingerprint": "SENDER-FINGERPRINT-0001",
                    "port": 53317,
                    "protocol": "https",
                    "download": false
                },
                "files": {
                    "file-1": {
                        "id": "file-1",
                        "fileName": file_name,
                        "size": payload_len,
                        "fileType": "text/plain"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
    }

    /// Waits until an incoming transfer request is pending, returning its entry.
    async fn wait_for_pending() -> PendingTransfer {
        for _ in 0..250 {
            if let Some(pending) = status().await.pending.into_iter().next() {
                return pending;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no pending transfer request appeared");
    }

    /// Accepts any client certificate, like LocalSend's server does (it
    /// identifies peers by fingerprint instead of a CA chain).
    #[derive(Debug)]
    struct AcceptAnyClientCert;

    impl rustls::server::danger::ClientCertVerifier for AcceptAnyClientCert {
        fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
            &[]
        }

        fn verify_client_cert(
            &self,
            _end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _now: UnixTime,
        ) -> std::result::Result<rustls::server::danger::ClientCertVerified, rustls::Error>
        {
            Ok(rustls::server::danger::ClientCertVerified::assertion())
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(
                message,
                cert,
                dss,
                &ring_provider().signature_verification_algorithms,
            )
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(
                message,
                cert,
                dss,
                &ring_provider().signature_verification_algorithms,
            )
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            ring_provider()
                .signature_verification_algorithms
                .supported_schemes()
        }
    }

    /// The client must present the same certificate whose fingerprint it sends
    /// as `info.fingerprint`; LocalSend's server rejects mismatches with 403.
    #[tokio::test]
    async fn client_presents_identity_certificate() {
        use tokio::io::AsyncReadExt;

        ensure_crypto_provider();
        let identity = generate_tls_identity().unwrap();
        let client = build_http_client(&identity.cert_pem, &identity.key_pem).unwrap();

        let mut server_config = rustls::ServerConfig::builder_with_provider(Arc::new(ring_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_client_cert_verifier(Arc::new(AcceptAnyClientCert))
            .with_single_cert(vec![identity.cert_der.clone()], identity.key_der.clone_key())
            .unwrap();
        server_config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let acceptor = TlsAcceptor::from(Arc::new(server_config));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut tls = acceptor.accept(stream).await.unwrap();
            let peer = tls
                .get_ref()
                .1
                .peer_certificates()
                .and_then(|certs| certs.first().cloned());
            let mut buf = [0u8; 4096];
            let _ = tls.read(&mut buf).await;
            tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                .await
                .unwrap();
            tls.shutdown().await.unwrap();
            peer
        });

        let res = client
            .get(format!("https://{addr}/api/localsend/v2/info"))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status().as_u16(), 200);
        let peer = server
            .await
            .unwrap()
            .expect("client certificate must be presented");
        assert_eq!(hex_upper_sha256(peer.as_ref()), identity.fingerprint);
    }

    #[test]
    fn broadcast_alias_rule() {
        assert_eq!(
            format_broadcast_alias("", "192.168.1.20"),
            "Omini Net | 192.168.1.20"
        );
        assert_eq!(
            format_broadcast_alias("   ", "10.0.0.5"),
            "Omini Net | 10.0.0.5"
        );
        assert_eq!(
            format_broadcast_alias("MyMac", "192.168.1.20"),
            "Omini Net | MyMac"
        );
        assert_eq!(
            format_broadcast_alias("  MyMac  ", "192.168.1.20"),
            "Omini Net | MyMac"
        );
    }

    #[test]
    fn filename_sanitization() {
        assert_eq!(sanitize_file_name("photo.jpg"), "photo.jpg");
        assert_eq!(sanitize_file_name("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_file_name("C:\\Windows\\evil.exe"), "evil.exe");
        assert_eq!(sanitize_file_name("dir/sub/report.txt"), "report.txt");
        assert_eq!(sanitize_file_name(".."), "untitled");
        assert_eq!(sanitize_file_name(""), "untitled");
        assert_eq!(sanitize_file_name("/"), "untitled");
        assert_eq!(sanitize_file_name("a<b>c:d\"e|f?g*h.txt"), "a_b_c_d_e_f_g_h.txt");
        assert_eq!(sanitize_file_name("NUL.txt"), "_NUL.txt");
        assert_eq!(sanitize_file_name("文件 1.txt"), "文件 1.txt");
    }

    #[test]
    fn collision_renaming() {
        assert_eq!(collision_name("hello.txt", 0), "hello.txt");
        assert_eq!(collision_name("hello.txt", 1), "hello (1).txt");
        assert_eq!(collision_name("hello.txt", 2), "hello (2).txt");
        assert_eq!(collision_name("archive.tar.gz", 1), "archive.tar (1).gz");
        assert_eq!(collision_name("README", 1), "README (1)");

        let dir = temp_dir("collision");
        std::fs::write(dir.join("hello.txt"), b"first").unwrap();
        assert_eq!(unique_file_name(&dir, "hello.txt"), "hello (1).txt");
        std::fs::write(dir.join("hello (1).txt"), b"second").unwrap();
        assert_eq!(unique_file_name(&dir, "hello.txt"), "hello (2).txt");
        assert_eq!(unique_file_name(&dir, "other.txt"), "other.txt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn loopback_https_transfer_end_to_end() {
        let _guard = TEST_GUARD.lock().await;
        ensure_crypto_provider();
        // Transfer requests are held for user confirmation by default; this test
        // covers the transport, so answer them automatically.
        set_auto_accept_for_tests(true);

        let save_dir = temp_dir("save");
        let started = start(Some("Test ORION".to_string()), Some(save_dir.display().to_string()), Some(0))
            .await
            .unwrap();
        assert!(started.running);
        assert!(started.port > 0);
        assert_eq!(started.protocol, "https");
        assert_eq!(started.broadcast_alias, "Omini Net | Test ORION");
        assert!(!started.fingerprint.is_empty());
        assert_eq!(started.fingerprint.len(), 64);

        let base = format!("https://127.0.0.1:{}", started.port);
        let client = test_client();

        // 1. GET /api/localsend/v2/info
        let info: serde_json::Value = client
            .get(format!("{base}/api/localsend/v2/info"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(info["alias"], "Omini Net | Test ORION");
        assert_eq!(info["version"], "2.1");
        assert_eq!(info["deviceModel"], "Omini ORION");
        assert_eq!(info["deviceType"], "desktop");
        assert_eq!(info["fingerprint"], started.fingerprint);
        assert_eq!(info["download"], false);

        // 2. POST /api/localsend/v2/register
        let register_status = client
            .post(format!("{base}/api/localsend/v2/register"))
            .json(&serde_json::json!({
                "alias": "Peer Phone",
                "version": "2.1",
                "deviceModel": "iPhone",
                "deviceType": "mobile",
                "fingerprint": "PEER-FINGERPRINT-0001",
                "port": 53317,
                "protocol": "https",
                "download": false
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(register_status.status().as_u16(), 200);

        let after_register = status().await;
        assert_eq!(after_register.peers.len(), 1);
        let peer = &after_register.peers[0];
        assert_eq!(peer.fingerprint, "PEER-FINGERPRINT-0001");
        assert_eq!(peer.alias, "Peer Phone");
        assert_eq!(peer.ip, "127.0.0.1");
        assert_eq!(peer.port, 53317);
        assert_eq!(peer.protocol, "https");
        assert_eq!(peer.device_model.as_deref(), Some("iPhone"));
        assert_eq!(peer.device_type.as_deref(), Some("mobile"));

        // 3. prepare-upload + upload via raw HTTP
        let payload = b"hello from LocalSend protocol\n";
        let prepared: serde_json::Value = client
            .post(format!("{base}/api/localsend/v2/prepare-upload"))
            .json(&serde_json::json!({
                "info": {
                    "alias": "Sender Device",
                    "version": "2.1",
                    "deviceModel": "Test Sender",
                    "deviceType": "desktop",
                    "fingerprint": "SENDER-FINGERPRINT-0001",
                    "port": 53317,
                    "protocol": "https",
                    "download": false
                },
                "files": {
                    "file-1": {
                        "id": "file-1",
                        "fileName": "hello.txt",
                        "size": payload.len(),
                        "fileType": "text/plain"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let session_id = prepared["sessionId"].as_str().unwrap().to_string();
        let token = prepared["files"]["file-1"].as_str().unwrap().to_string();
        assert!(!session_id.is_empty());

        let upload = client
            .post(format!(
                "{base}/api/localsend/v2/upload?sessionId={session_id}&fileId=file-1&token={token}"
            ))
            .body(payload.to_vec())
            .send()
            .await
            .unwrap();
        assert_eq!(upload.status().as_u16(), 200);

        let saved_path = save_dir.join("hello.txt");
        assert!(saved_path.exists());
        assert_eq!(std::fs::read(&saved_path).unwrap(), payload);

        let after_upload = status().await;
        assert_eq!(after_upload.received.len(), 1);
        let record = &after_upload.received[0];
        assert_eq!(record.file_name, "hello.txt");
        assert_eq!(record.saved_path, saved_path.display().to_string());
        assert_eq!(record.size, payload.len() as u64);
        assert_eq!(record.from_alias, "Sender Device");
        assert!(record.received_at_ms > 0);

        // 4. Collision: upload the same file name again in a new session.
        let prepared2: serde_json::Value = client
            .post(format!("{base}/api/localsend/v2/prepare-upload"))
            .json(&serde_json::json!({
                "info": {
                    "alias": "Sender Device",
                    "version": "2.1",
                    "fingerprint": "SENDER-FINGERPRINT-0001",
                    "port": 53317,
                    "protocol": "https",
                    "download": false
                },
                "files": {
                    "file-1": {
                        "id": "file-1",
                        "fileName": "hello.txt",
                        "size": payload.len(),
                        "fileType": "text/plain"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let session2 = prepared2["sessionId"].as_str().unwrap();
        let token2 = prepared2["files"]["file-1"].as_str().unwrap();
        let upload2 = client
            .post(format!(
                "{base}/api/localsend/v2/upload?sessionId={session2}&fileId=file-1&token={token2}"
            ))
            .body(b"second".to_vec())
            .send()
            .await
            .unwrap();
        assert_eq!(upload2.status().as_u16(), 200);
        assert_eq!(
            std::fs::read(save_dir.join("hello (1).txt")).unwrap(),
            b"second"
        );

        // 5. Invalid token is rejected with 403.
        let bad_upload = client
            .post(format!(
                "{base}/api/localsend/v2/upload?sessionId={session2}&fileId=file-1&token=wrong"
            ))
            .body(b"nope".to_vec())
            .send()
            .await
            .unwrap();
        assert_eq!(bad_upload.status().as_u16(), 403);

        // 6. cancel removes the session and returns 200.
        let cancel = client
            .post(format!("{base}/api/localsend/v2/cancel?sessionId={session2}"))
            .send()
            .await
            .unwrap();
        assert_eq!(cancel.status().as_u16(), 200);

        // 7. Client side: send_files to our own server registered as a peer.
        let source_dir = temp_dir("source");
        let source_path = source_dir.join("outgoing.bin");
        let outgoing = b"outgoing file contents \x00\x01\x02";
        std::fs::write(&source_path, outgoing).unwrap();
        {
            let running_guard = running_slot().lock().await;
            let running = running_guard.as_ref().unwrap();
            lock(&running.state.peers).insert(
                "LOOPBACK-PEER".to_string(),
                OminiNetPeer {
                    fingerprint: "LOOPBACK-PEER".to_string(),
                    alias: "Loopback".to_string(),
                    ip: "127.0.0.1".to_string(),
                    port: started.port,
                    protocol: "https".to_string(),
                    device_model: None,
                    device_type: None,
                    last_seen_ms: now_ms(),
                },
            );
        }
        let result = send_files("LOOPBACK-PEER", &[source_path.clone()])
            .await
            .unwrap();
        assert!(!result.session_id.is_empty());
        assert_eq!(result.sent_files, vec!["outgoing.bin".to_string()]);
        assert!(result.failed_files.is_empty());
        assert_eq!(
            std::fs::read(save_dir.join("outgoing.bin")).unwrap(),
            outgoing
        );

        // Unknown peer yields NotFound.
        let missing = send_files("NO-SUCH-PEER", &[source_path.clone()]).await;
        assert!(matches!(missing, Err(OrionError::NotFound(_))));

        stop().await;
        set_auto_accept_for_tests(false);
        let stopped = status().await;
        assert!(!stopped.running);
        assert_eq!(stopped.broadcast_alias, "Omini Net | Test ORION");
        assert!(stopped.peers.is_empty());
        assert!(stopped.received.is_empty());
        assert!(stopped.pending.is_empty());

        let _ = std::fs::remove_dir_all(&save_dir);
        let _ = std::fs::remove_dir_all(&source_dir);
    }

    #[tokio::test]
    async fn incoming_transfer_accept_and_decline() {
        let _guard = TEST_GUARD.lock().await;
        ensure_crypto_provider();
        set_auto_accept_for_tests(false);

        let save_dir = temp_dir("pending");
        let started = start(
            Some("Pending ORION".to_string()),
            Some(save_dir.display().to_string()),
            Some(0),
        )
        .await
        .unwrap();
        let base = format!("https://127.0.0.1:{}", started.port);
        let client = test_client();

        // Capture the incoming-transfer callback payloads.
        let seen: Arc<Mutex<Vec<PendingTransfer>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_by_handler = seen.clone();
        set_incoming_handler(Arc::new(move |pending| {
            lock(&seen_by_handler).push(pending);
        }));

        // --- Accept ---
        let payload = b"pending transfer payload\n";
        let request = tokio::spawn({
            let client = client.clone();
            let base = base.clone();
            async move {
                post_prepare(&client, &base, "Pending Sender", "pending.txt", payload.len()).await
            }
        });

        let pending = wait_for_pending().await;
        assert!(!pending.session_id.is_empty());
        assert_eq!(pending.from_alias, "Pending Sender");
        assert_eq!(pending.from_ip, "127.0.0.1");
        assert_eq!(pending.from_device_model.as_deref(), Some("Test Sender"));
        assert_eq!(pending.files.len(), 1);
        assert_eq!(pending.files[0].id, "file-1");
        assert_eq!(pending.files[0].file_name, "pending.txt");
        assert_eq!(pending.files[0].size, payload.len() as u64);
        assert_eq!(pending.files[0].file_type, "text/plain");
        assert_eq!(pending.total_size, payload.len() as u64);
        assert!(pending.created_at_ms > 0);

        // The host callback received the same request.
        {
            let seen = lock(&seen);
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].session_id, pending.session_id);
        }

        respond_incoming(&pending.session_id, true).await.unwrap();
        let response = request.await.unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let prepared: serde_json::Value = response.json().await.unwrap();
        assert_eq!(prepared["sessionId"], pending.session_id.as_str());
        let token = prepared["files"]["file-1"].as_str().unwrap().to_string();
        assert!(status().await.pending.is_empty());

        let upload = client
            .post(format!(
                "{base}/api/localsend/v2/upload?sessionId={}&fileId=file-1&token={token}",
                pending.session_id
            ))
            .header("Content-Type", "application/octet-stream")
            .body(payload.to_vec())
            .send()
            .await
            .unwrap();
        assert_eq!(upload.status().as_u16(), 200);
        assert_eq!(std::fs::read(save_dir.join("pending.txt")).unwrap(), payload);

        // --- Decline ---
        let request2 = tokio::spawn({
            let client = client.clone();
            let base = base.clone();
            async move {
                post_prepare(&client, &base, "Pending Sender", "declined.txt", 8).await
            }
        });
        let pending2 = wait_for_pending().await;
        assert_ne!(pending2.session_id, pending.session_id);
        respond_incoming(&pending2.session_id, false).await.unwrap();
        let response2 = request2.await.unwrap();
        assert_eq!(response2.status().as_u16(), 403);
        let body: serde_json::Value = response2.json().await.unwrap();
        assert_eq!(body["message"], "Declined by user");
        assert!(status().await.pending.is_empty());
        assert!(!save_dir.join("declined.txt").exists());

        // --- Unknown session ---
        let unknown = respond_incoming("no-such-session", true).await;
        assert!(matches!(unknown, Err(OrionError::NotFound(_))));

        stop().await;
        set_incoming_handler(Arc::new(|_| {}));
        let _ = std::fs::remove_dir_all(&save_dir);
    }

    #[tokio::test]
    async fn loopback_transfer_reports_progress() {
        let _guard = TEST_GUARD.lock().await;
        ensure_crypto_provider();
        set_auto_accept_for_tests(true);

        let save_dir = temp_dir("progress-save");
        let started = start(
            Some("Progress ORION".to_string()),
            Some(save_dir.display().to_string()),
            Some(0),
        )
        .await
        .unwrap();

        let events: Arc<Mutex<Vec<Option<TransferProgress>>>> = Arc::new(Mutex::new(Vec::new()));
        let events_by_handler = events.clone();
        set_progress_handler(Arc::new(move |progress| {
            lock(&events_by_handler).push(progress);
        }));

        {
            let running_guard = running_slot().lock().await;
            let running = running_guard.as_ref().unwrap();
            lock(&running.state.peers).insert(
                "LOOPBACK-PEER".to_string(),
                OminiNetPeer {
                    fingerprint: "LOOPBACK-PEER".to_string(),
                    alias: "Loopback".to_string(),
                    ip: "127.0.0.1".to_string(),
                    port: started.port,
                    protocol: "https".to_string(),
                    device_model: None,
                    device_type: None,
                    last_seen_ms: now_ms(),
                },
            );
        }

        let source_dir = temp_dir("progress-source");
        let source_path = source_dir.join("payload.bin");
        let payload: Vec<u8> = (0..256 * 1024).map(|i| (i % 251) as u8).collect();
        std::fs::write(&source_path, &payload).unwrap();

        let result = send_files("LOOPBACK-PEER", &[source_path])
            .await
            .unwrap();
        assert_eq!(result.sent_files, vec!["payload.bin".to_string()]);

        let recorded = lock(&events).clone();
        let sent: Vec<&TransferProgress> = recorded
            .iter()
            .flatten()
            .filter(|progress| progress.direction == "send")
            .collect();
        let received: Vec<&TransferProgress> = recorded
            .iter()
            .flatten()
            .filter(|progress| progress.direction == "receive")
            .collect();

        assert!(!sent.is_empty(), "outgoing transfer must report progress");
        assert!(!received.is_empty(), "incoming transfer must report progress");
        assert!(sent.iter().all(|p| p.peer_alias == "Loopback"));
        assert!(sent.iter().all(|p| p.total_files == 1));
        assert!(sent.iter().all(|p| p.total_bytes == payload.len() as u64));
        assert!(sent.iter().any(|p| p.current_file == "payload.bin"));
        assert!(sent.iter().any(|p| p.transferred_bytes == payload.len() as u64));
        assert!(sent.iter().any(|p| p.percent >= 100.0));
        assert!(
            sent.iter()
                .all(|p| (0.0..=100.0).contains(&p.percent))
        );
        assert!(received.iter().any(|p| p.total_bytes == payload.len() as u64));
        assert!(received.iter().any(|p| p.percent > 0.0));

        // Progress is cleared when the transfer completes.
        assert!(matches!(recorded.last(), Some(None)));
        assert!(status().await.active_transfer.is_none());

        stop().await;
        set_auto_accept_for_tests(false);
        set_progress_handler(Arc::new(|_| {}));
        let _ = std::fs::remove_dir_all(&save_dir);
        let _ = std::fs::remove_dir_all(&source_dir);
    }
}

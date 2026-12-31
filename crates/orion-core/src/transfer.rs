//! File Transport: serve a local folder over the local network with a QR link.

use std::io::Write;
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Serialize;
use tiny_http::{Header, Request, Response, Server};

use crate::{OrionError, Result};

#[derive(Debug, Clone, Serialize)]
pub struct TransferInfo {
    /// URL other devices on the same network should open.
    pub url: String,
    pub port: u16,
    pub directory: PathBuf,
    /// SVG QR code of `url`.
    pub qr_svg: String,
}

struct Running {
    info: TransferInfo,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

static RUNNING: OnceLock<Mutex<Option<Running>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Running>> {
    RUNNING.get_or_init(|| Mutex::new(None))
}

/// Best-effort local network IP of this machine.
fn local_ip() -> IpAddr {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .map(|a| a.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn listing_html(dir: &Path) -> String {
    let mut items: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    items.sort_by_key(|e| e.file_name());
    let rows: String = items
        .iter()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            format!(
                "<li><a href=\"/{}\">{}</a> <span>{} bytes</span></li>",
                percent_encode(&name),
                html_escape(&name),
                size
            )
        })
        .collect();
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Omini ORION — File Transport</title>\
         <style>body{{font-family:system-ui;margin:2rem;background:#0b1020;color:#e8ecf8}}a{{color:#8ab4ff}}\
         li{{margin:.4rem 0}}span{{opacity:.6;font-size:.85em}}</style></head>\
         <body><h1>Omini ORION — File Transport</h1><ul>{rows}</ul></body></html>"
    )
}

fn handle(request: Request, dir: &Path) {
    let url = request.url().split('?').next().unwrap_or("/").to_string();
    if url == "/" {
        let _ = request.respond(Response::from_string(listing_html(dir)).with_header(
            Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]).unwrap(),
        ));
        return;
    }
    let name = percent_decode(url.trim_start_matches('/'));
    // Only serve direct children of the shared directory.
    let safe = !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && name != ".."
        && name != ".";
    let target = dir.join(&name);
    if safe && target.is_file() {
        match std::fs::File::open(&target) {
            Ok(file) => {
                let _ = request.respond(Response::from_file(file));
            }
            Err(e) => {
                let _ = request.respond(Response::from_string(format!("error: {e}")).with_status_code(500));
            }
        }
    } else {
        let _ = request.respond(Response::from_string("not found").with_status_code(404));
    }
}

/// Start (or restart) the transport server for `directory`.
pub fn start(directory: &Path, port: Option<u16>) -> Result<TransferInfo> {
    if !directory.is_dir() {
        return Err(OrionError::NotFound(directory.display().to_string()));
    }
    stop();

    let server = Server::http(("0.0.0.0", port.unwrap_or(0)))
        .map_err(|e| OrionError::Other(format!("cannot bind port: {e}")))?;
    let actual_port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .ok_or_else(|| OrionError::Other("cannot determine port".into()))?;

    let url = format!("http://{}:{}/", local_ip(), actual_port);
    let info = TransferInfo {
        qr_svg: crate::qrcode::generate_svg(&url, Some(256))?,
        url,
        port: actual_port,
        directory: directory.to_path_buf(),
    };

    let stop_flag = Arc::new(AtomicBool::new(false));
    let flag = stop_flag.clone();
    let dir = directory.to_path_buf();
    let handle = thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            match server.recv_timeout(Duration::from_millis(200)) {
                Ok(Some(request)) => handle(request, &dir),
                Ok(None) => {}
                Err(_) => break,
            }
        }
    });

    *slot().lock().unwrap() = Some(Running {
        info: info.clone(),
        stop: stop_flag,
        handle: Some(handle),
    });
    Ok(info)
}

/// Current transfer server info, if one is running.
pub fn status() -> Option<TransferInfo> {
    slot().lock().unwrap().as_ref().map(|r| r.info.clone())
}

/// Stop the transfer server, if running.
pub fn stop() {
    if let Some(mut running) = slot().lock().unwrap().take() {
        running.stop.store(true, Ordering::Relaxed);
        if let Some(h) = running.handle.take() {
            let _ = h.join();
        }
    }
}

/// Force flush helper used by tests.
#[allow(dead_code)]
fn flush_writer(mut w: impl Write) {
    let _ = w.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_roundtrip() {
        let name = "文件 1 & two.txt";
        assert_eq!(percent_decode(&percent_encode(name)), name);
    }

    #[test]
    fn start_and_stop() {
        let dir = std::env::temp_dir();
        let info = start(&dir, None).unwrap();
        assert!(info.port > 0);
        assert!(status().is_some());
        stop();
        assert!(status().is_none());
    }
}

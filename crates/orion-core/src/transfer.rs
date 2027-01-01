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
//! File Transport: serve a local folder over the local network with a QR link.
//!
//! The web page served to LAN devices is a self-contained Fluent 2 web app with
//! no external requests: the Omini SVG wordmark and all styles/scripts are
//! embedded, and the UI copy is Simplified Chinese.

use std::io::{Cursor, Write};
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
pub(crate) fn local_ip() -> IpAddr {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .map(|a| a.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

pub(crate) fn percent_encode(s: &str) -> String {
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

pub(crate) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Formats a byte count into a compact human-readable size (`B` / `KB` / `MB` / `GB`).
pub(crate) fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

/// Display name of the shared folder.
fn folder_display_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Omini Share".to_string())
}

/// ASCII-safe fallback for the `filename` parameter of `Content-Disposition`.
fn sanitize_zip_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | ' ' => ch,
            _ => '_',
        })
        .collect();
    let trimmed = cleaned.trim_matches([' ', '.', '_']);
    if trimmed.is_empty() {
        "files".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Direct child regular files of `dir`, sorted by name with their sizes.
fn shared_files(dir: &Path) -> Vec<(String, u64)> {
    let mut items: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    items.sort_by_key(|e| e.file_name());
    items
        .iter()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            (name, size)
        })
        .collect()
}

const FILE_ICON_SVG: &str = r##"<svg viewBox="0 0 24 24" width="20" height="20" fill="none" aria-hidden="true"><path d="M6 2.5h7.4l4.6 4.3V19A2.5 2.5 0 0 1 15.5 21.5h-9A2.5 2.5 0 0 1 4 19V5A2.5 2.5 0 0 1 6.5 2.5Z" fill="currentColor" opacity=".18"/><path d="M13 2.5v4.3c0 .6.5 1 1 1h4M8 12h8M8 15.5h6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M6.5 2.5h6.9L18 6.8V19A2.5 2.5 0 0 1 15.5 21.5h-9A2.5 2.5 0 0 1 4 19V5A2.5 2.5 0 0 1 6.5 2.5Z" stroke="currentColor" stroke-width="1.5"/></svg>"##;

fn listing_html(dir: &Path) -> String {
    let brand = crate::brand::get();
    let files = shared_files(dir);
    let file_count = files.len();
    let total_size: u64 = files.iter().map(|(_, size)| *size).sum();
    let folder_name = folder_display_name(dir);

    let rows: String = if files.is_empty() {
        r##"<div class="empty"><div class="empty-icon"><svg viewBox="0 0 24 24" width="36" height="36" fill="none" aria-hidden="true"><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5h3.2c.7 0 1.3.3 1.8.8L12 7.2h6.5A2.5 2.5 0 0 1 21 9.7v7.8a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-10Z" fill="currentColor" opacity=".18"/><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5h3.2c.7 0 1.3.3 1.8.8L12 7.2h6.5A2.5 2.5 0 0 1 21 9.7v7.8a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-10Z" stroke="currentColor" stroke-width="1.5"/></svg></div><div class="empty-title">文件夹为空</div><div class="empty-text">共享文件夹中还没有可下载的文件。</div></div>"##.to_string()
    } else {
        files
            .iter()
            .map(|(name, size)| {
                let escaped = html_escape(name);
                let search_key = html_escape(&name.to_lowercase());
                format!(
                    concat!(
                        r##"<div class="row" data-name="{}">"##,
                        r##"<span class="file-icon" aria-hidden="true">{}</span>"##,
                        r##"<span class="file-name" title="{}">{}</span>"##,
                        r##"<span class="file-size">{}</span>"##,
                        r##"<a class="btn subtle" href="/{}" download="{}"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" aria-hidden="true"><path d="M12 3.5v11m0 0 4-4m-4 4-4-4M4.5 19.5h15" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg><span>下载</span></a>"##,
                        r##"</div>"##
                    ),
                    search_key,
                    FILE_ICON_SVG,
                    escaped,
                    escaped,
                    human_size(*size),
                    percent_encode(name),
                    escaped,
                )
            })
            .collect()
    };

    let template = r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>__TITLE__ · 文件共享</title>
<style>
:root{
  --brand:#0F6CBD;
  --brand-hover:#115EA3;
  --brand-pressed:#0C3B5E;
  --tint:#EBF3FC;
  --tint-hover:#DFEBF7;
  --bg:#F5F5F5;
  --surface:#FFFFFF;
  --border:#E0E0E0;
  --border-strong:#D1D1D1;
  --text:#242424;
  --text-2:#616161;
  --radius-m:8px;
  --radius-l:12px;
  --shadow-2:0 1px 2px rgba(0,0,0,.07),0 2px 8px rgba(0,0,0,.07);
  --shadow-4:0 2px 4px rgba(0,0,0,.08),0 10px 28px rgba(0,0,0,.12);
  --ease:cubic-bezier(.2,0,0,1);
}
*{box-sizing:border-box}
[hidden]{display:none!important}
html{scroll-behavior:smooth}
body{
  margin:0;
  min-height:100vh;
  background:var(--bg);
  color:var(--text);
  font-family:"Segoe UI",system-ui,-apple-system,"PingFang SC","Microsoft YaHei",sans-serif;
  font-size:14px;
  line-height:1.5;
  -webkit-font-smoothing:antialiased;
}
/* ---------- Top navigation ---------- */
.topnav{
  position:sticky;
  top:0;
  z-index:50;
  display:flex;
  align-items:center;
  gap:4px;
  height:48px;
  padding:0 12px;
  background:var(--brand);
  color:#fff;
  box-shadow:0 1px 3px rgba(0,0,0,.16);
}
.brand{
  display:flex;
  align-items:center;
  gap:6px;
  height:36px;
  padding:0 8px;
  margin-right:4px;
  border:0;
  border-radius:4px;
  background:transparent;
  color:#fff;
  cursor:pointer;
  transition:background .15s var(--ease);
}
.brand:hover{background:rgba(255,255,255,.16)}
.brand:active{background:rgba(255,255,255,.24)}
.brand:focus-visible,.nav-btn:focus-visible,.menu-item:focus-visible,.btn:focus-visible{
  outline:2px solid #fff;
  outline-offset:1px;
}
.waffle{display:flex;align-items:center;justify-content:center;width:24px;height:24px}
.brand-logo{display:flex;align-items:center}
.brand-logo svg{height:22px;width:auto;display:block}
.nav-items{display:flex;align-items:center;gap:2px}
.menu{position:relative}
.nav-btn{
  display:inline-flex;
  align-items:center;
  gap:4px;
  height:32px;
  padding:0 10px;
  border:0;
  border-radius:4px;
  background:transparent;
  color:#fff;
  font:inherit;
  font-size:14px;
  cursor:pointer;
  transition:background .15s var(--ease);
}
.nav-btn:hover{background:rgba(255,255,255,.16)}
.nav-btn:active{background:rgba(255,255,255,.24)}
.nav-btn .chevron{transition:transform .2s var(--ease)}
.nav-btn[aria-expanded="true"] .chevron{transform:rotate(180deg)}
.dropdown{
  position:absolute;
  top:calc(100% + 6px);
  left:0;
  min-width:188px;
  padding:4px;
  background:var(--surface);
  color:var(--text);
  border:1px solid var(--border);
  border-radius:var(--radius-m);
  box-shadow:var(--shadow-4);
  transform-origin:top left;
  opacity:0;
  transform:translateY(-6px) scale(.97);
  visibility:hidden;
  pointer-events:none;
  transition:opacity .18s var(--ease),transform .18s var(--ease),visibility 0s linear .18s;
}
.dropdown.open{
  opacity:1;
  transform:translateY(0) scale(1);
  visibility:visible;
  pointer-events:auto;
  transition:opacity .2s var(--ease),transform .2s var(--ease),visibility 0s;
}
.menu-item{
  display:flex;
  align-items:center;
  gap:10px;
  width:100%;
  padding:8px 10px;
  border:0;
  border-radius:4px;
  background:transparent;
  color:var(--text);
  font:inherit;
  font-size:14px;
  text-decoration:none;
  cursor:pointer;
  transition:background .12s var(--ease),transform .1s var(--ease);
}
.menu-item:hover{background:var(--tint)}
.menu-item:active{transform:scale(.98);background:var(--tint-hover)}
.menu-item svg{color:var(--brand);flex:none}
/* ---------- Main / views ---------- */
main{max-width:960px;margin:0 auto;padding:24px 16px 48px}
.view{display:none}
.view.active{display:block;animation:viewIn .28s var(--ease) both}
@keyframes viewIn{
  from{opacity:0;transform:translateY(8px)}
  to{opacity:1;transform:translateY(0)}
}
.card{
  background:var(--surface);
  border:1px solid var(--border);
  border-radius:var(--radius-l);
  box-shadow:var(--shadow-2);
}
.header-card{
  display:flex;
  align-items:center;
  justify-content:space-between;
  flex-wrap:wrap;
  gap:16px;
  padding:20px 24px;
}
.eyebrow{
  color:var(--brand);
  font-size:12px;
  font-weight:600;
  letter-spacing:.04em;
  margin-bottom:2px;
}
.header-card h1{
  margin:0 0 6px;
  font-size:22px;
  font-weight:600;
  line-height:1.3;
  word-break:break-all;
}
.meta{display:flex;align-items:center;flex-wrap:wrap;gap:8px;color:var(--text-2);font-size:13px}
.meta .dot{width:3px;height:3px;border-radius:50%;background:#C8C8C8}
.btn{
  display:inline-flex;
  align-items:center;
  justify-content:center;
  gap:6px;
  height:36px;
  padding:0 16px;
  border-radius:6px;
  border:1px solid transparent;
  font:inherit;
  font-size:14px;
  font-weight:600;
  text-decoration:none;
  white-space:nowrap;
  cursor:pointer;
  transition:background .15s var(--ease),border-color .15s var(--ease),transform .1s var(--ease),box-shadow .15s var(--ease);
}
.btn:active{transform:scale(.97)}
.btn.primary{
  background:var(--brand);
  color:#fff;
  box-shadow:0 1px 2px rgba(0,0,0,.14);
}
.btn.primary:hover{background:var(--brand-hover)}
.btn.primary:active{background:var(--brand-pressed)}
.btn.subtle{
  height:30px;
  padding:0 10px;
  font-size:13px;
  font-weight:500;
  background:transparent;
  color:var(--brand);
  border-color:var(--border-strong);
}
.btn.subtle:hover{background:var(--tint);border-color:var(--brand)}
.toolbar{display:flex;align-items:center;gap:12px;margin:16px 0 12px}
.search{
  position:relative;
  flex:1;
  max-width:340px;
}
.search svg{
  position:absolute;
  left:9px;
  top:50%;
  transform:translateY(-50%);
  color:var(--text-2);
  pointer-events:none;
}
.search input{
  width:100%;
  height:34px;
  padding:0 10px 0 32px;
  border:1px solid var(--border-strong);
  border-radius:6px;
  background:var(--surface);
  color:var(--text);
  font:inherit;
  font-size:14px;
  transition:border-color .15s var(--ease),box-shadow .15s var(--ease);
}
.search input:hover{border-color:#B5B5B5}
.search input:focus{
  outline:none;
  border-color:var(--brand);
  box-shadow:0 0 0 1px var(--brand);
}
.list-card{overflow:hidden}
.row{
  display:flex;
  align-items:center;
  gap:12px;
  padding:10px 16px;
  transition:background .15s var(--ease);
  animation:rowIn .22s var(--ease) both;
}
@keyframes rowIn{
  from{opacity:0;transform:translateY(4px)}
  to{opacity:1;transform:translateY(0)}
}
.row + .row{border-top:1px solid var(--border)}
.row:hover{background:var(--tint)}
.file-icon{
  flex:none;
  display:grid;
  place-items:center;
  width:34px;
  height:34px;
  border-radius:6px;
  background:var(--tint);
  color:var(--brand);
  transition:background .15s var(--ease);
}
.row:hover .file-icon{background:#D6E6F8}
.file-name{
  flex:1;
  min-width:0;
  overflow:hidden;
  text-overflow:ellipsis;
  white-space:nowrap;
  font-size:14px;
  color:var(--text);
}
.file-size{
  flex:none;
  color:var(--text-2);
  font-size:13px;
  font-variant-numeric:tabular-nums;
  white-space:nowrap;
}
.empty{
  padding:48px 24px;
  text-align:center;
  color:var(--text-2);
}
.empty-icon{color:#B5B5B5;margin-bottom:8px}
.empty-title{font-size:16px;font-weight:600;color:var(--text);margin-bottom:4px}
.empty-text{font-size:13px}
/* ---------- Help view ---------- */
.help-head{margin:4px 0 16px}
.help-head h2{margin:0 0 4px;font-size:20px;font-weight:600}
.help-head p{margin:0;color:var(--text-2);font-size:13px}
.qa-list{display:flex;flex-direction:column;gap:12px}
.qa{
  padding:18px 20px;
  transition:transform .18s var(--ease),box-shadow .18s var(--ease);
}
.qa:hover{transform:translateY(-1px);box-shadow:var(--shadow-4)}
.qa h3{
  display:flex;
  align-items:flex-start;
  gap:10px;
  margin:0 0 6px;
  font-size:15px;
  font-weight:600;
  line-height:1.45;
}
.qa .badge{
  flex:none;
  display:grid;
  place-items:center;
  width:22px;
  height:22px;
  margin-top:1px;
  border-radius:50%;
  background:var(--tint);
  color:var(--brand);
  font-size:12px;
  font-weight:700;
}
.qa p{margin:0;color:#424242;font-size:14px;line-height:1.65;padding-left:32px}
.footer{
  display:flex;
  justify-content:center;
  padding:32px 0 8px;
  color:var(--text-2);
  font-size:13px;
}
.footer a{
  color:var(--brand);
  font-weight:600;
  text-decoration:none;
  transition:color .15s var(--ease);
}
.footer a:hover{color:var(--brand-hover);text-decoration:underline}
@media (max-width:640px){
  main{padding:16px 12px 40px}
  .header-card{padding:16px;align-items:flex-start;flex-direction:column}
  .header-card .btn.primary{width:100%}
  .search{max-width:none}
  .row{gap:10px;padding:10px 12px}
  .file-size{display:none}
  .qa{padding:14px 16px}
  .qa p{padding-left:0;margin-top:8px}
}
@media (prefers-reduced-motion:reduce){
  *,*::before,*::after{animation-duration:.01ms!important;transition-duration:.01ms!important}
}
</style>
</head>
<body>
<header class="topnav">
  <button class="brand" id="brandHome" type="button" aria-label="返回文件目录" title="返回文件目录">
    <span class="waffle" aria-hidden="true"><svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor"><circle cx="5" cy="5" r="1.7"/><circle cx="12" cy="5" r="1.7"/><circle cx="19" cy="5" r="1.7"/><circle cx="5" cy="12" r="1.7"/><circle cx="12" cy="12" r="1.7"/><circle cx="19" cy="12" r="1.7"/><circle cx="5" cy="19" r="1.7"/><circle cx="12" cy="19" r="1.7"/><circle cx="19" cy="19" r="1.7"/></svg></span>
    <span class="brand-logo" aria-hidden="true">__LOGO_SVG__</span>
  </button>
  <nav class="nav-items" aria-label="主导航">
    <div class="menu">
      <button class="nav-btn" id="fileMenuBtn" type="button" aria-haspopup="true" aria-expanded="false" aria-controls="fileMenu">
        <span>文件</span>
        <svg class="chevron" viewBox="0 0 24 24" width="14" height="14" fill="none" aria-hidden="true"><path d="M5 8.5 12 15.5 19 8.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>
      </button>
      <div class="dropdown" id="fileMenu" role="menu" aria-label="文件">
        <button class="menu-item" id="gotoFiles" type="button" role="menuitem">
          <svg viewBox="0 0 24 24" width="18" height="18" fill="none" aria-hidden="true"><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5h3.2c.7 0 1.3.3 1.8.8L12 7.2h6.5A2.5 2.5 0 0 1 21 9.7v7.8a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-10Z" fill="currentColor" opacity=".2"/><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5h3.2c.7 0 1.3.3 1.8.8L12 7.2h6.5A2.5 2.5 0 0 1 21 9.7v7.8a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-10Z" stroke="currentColor" stroke-width="1.5"/></svg>
          <span>文件目录</span>
        </button>
        <a class="menu-item" id="menuDownloadAll" href="/download-all" download="__ZIP_ATTR__" role="menuitem">
          <svg viewBox="0 0 24 24" width="18" height="18" fill="none" aria-hidden="true"><path d="M4 7a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7Z" fill="currentColor" opacity=".2"/><path d="M4 7a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7Zm8-2v14M9 9h.01M12 9h.01M15 9h.01M9 12.5h.01M15 12.5h.01" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>
          <span>保存全部</span>
        </a>
      </div>
    </div>
    <button class="nav-btn" id="helpBtn" type="button">
      <span>帮助</span>
    </button>
  </nav>
</header>
<main>
  <section class="view active" id="view-files" aria-label="文件目录">
    <div class="card header-card">
      <div>
        <div class="eyebrow">共享文件夹</div>
        <h1>__FOLDER_NAME__</h1>
        <div class="meta"><span>__FILE_COUNT__ 个文件</span><span class="dot"></span><span>共 __TOTAL_SIZE__</span></div>
      </div>
      <a class="btn primary" id="downloadAllBtn" href="/download-all" download="__ZIP_ATTR__">
        <svg viewBox="0 0 24 24" width="18" height="18" fill="none" aria-hidden="true"><path d="M12 3.5v11m0 0 4-4m-4 4-4-4M4.5 19.5h15" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>
        <span>保存全部 (.zip)</span>
      </a>
    </div>
    <div class="toolbar">
      <div class="search">
        <svg viewBox="0 0 24 24" width="16" height="16" fill="none" aria-hidden="true"><circle cx="10.5" cy="10.5" r="6.5" stroke="currentColor" stroke-width="1.6"/><path d="m15.5 15.5 5 5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>
        <input id="searchInput" type="search" placeholder="搜索文件名…" autocomplete="off" aria-label="搜索文件名">
      </div>
    </div>
    <div class="card list-card" id="fileList">__ROWS__<div class="empty" id="emptySearch" hidden><div class="empty-title">没有找到匹配的文件</div><div class="empty-text">请尝试其他关键词。</div></div></div>
  </section>
  <section class="view" id="view-help" aria-label="帮助">
    <div class="help-head">
      <h2>帮助</h2>
      <p>使用本页面时可能遇到的常见问题。</p>
    </div>
    <div class="qa-list">
      <div class="card qa">
        <h3><span class="badge">1</span><span>无法打开页面或加载缓慢</span></h3>
        <p>请确认手机或电脑与共享设备连接在同一个局域网 / Wi-Fi 下，并检查共享设备上的防火墙是否允许此端口访问。如果网络开启了访客隔离（AP 隔离），设备之间可能无法互相访问。</p>
      </div>
      <div class="card qa">
        <h3><span class="badge">2</span><span>如何一次性保存全部文件</span></h3>
        <p>点击顶栏「文件 → 保存全部」，或点击页面右上角的「保存全部 (.zip)」按钮，即可把当前共享文件夹中的所有文件打包成一个 <code>.zip</code> 压缩包下载。</p>
      </div>
      <div class="card qa">
        <h3><span class="badge">3</span><span>手机端下载后文件保存在哪里</span></h3>
        <p>在 iOS 设备上，下载的文件通常保存在「文件」App 的「下载项」中；在 Android 设备上，文件通常保存在「下载」（Download）目录中。也可以使用浏览器下载列表找到已保存的文件。</p>
      </div>
      <div class="card qa">
        <h3><span class="badge">4</span><span>隐私与安全说明</span></h3>
        <p>文件仅通过当前局域网在设备之间直连传输，不经过任何外部服务器。关闭共享后，此页面链接会立即失效，其他设备将无法再访问。</p>
      </div>
    </div>
    <div class="footer">
      <a href="__POWERED_BY_URL__" target="_blank" rel="noopener noreferrer">__POWERED_BY_TEXT__</a>
    </div>
  </section>
</main>
<script>
(function () {
  var fileMenuBtn = document.getElementById('fileMenuBtn');
  var fileMenu = document.getElementById('fileMenu');
  var views = document.querySelectorAll('.view');
  function setMenu(open) {
    fileMenu.classList.toggle('open', open);
    fileMenuBtn.setAttribute('aria-expanded', open ? 'true' : 'false');
  }
  function showView(id) {
    for (var i = 0; i < views.length; i++) {
      views[i].classList.toggle('active', views[i].id === id);
    }
    window.scrollTo({ top: 0, behavior: 'smooth' });
  }
  fileMenuBtn.addEventListener('click', function (e) {
    e.stopPropagation();
    setMenu(!fileMenu.classList.contains('open'));
  });
  document.addEventListener('click', function (e) {
    if (!fileMenu.contains(e.target)) setMenu(false);
  });
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') setMenu(false);
  });
  document.getElementById('gotoFiles').addEventListener('click', function () {
    setMenu(false);
    showView('view-files');
  });
  document.getElementById('menuDownloadAll').addEventListener('click', function () {
    setMenu(false);
  });
  document.getElementById('helpBtn').addEventListener('click', function () {
    setMenu(false);
    showView('view-help');
  });
  document.getElementById('brandHome').addEventListener('click', function () {
    setMenu(false);
    showView('view-files');
  });
  var search = document.getElementById('searchInput');
  var rows = document.querySelectorAll('.row');
  var emptySearch = document.getElementById('emptySearch');
  search.addEventListener('input', function () {
    var q = search.value.trim().toLowerCase();
    var shown = 0;
    for (var i = 0; i < rows.length; i++) {
      var match = !q || rows[i].getAttribute('data-name').indexOf(q) !== -1;
      rows[i].hidden = !match;
      if (match) shown++;
    }
    if (emptySearch) emptySearch.hidden = shown !== 0 || !q;
  });
})();
</script>
</body>
</html>
"##;

    template
        .replace("__TITLE__", &html_escape(&brand.product.name))
        .replace("__LOGO_SVG__", crate::brand::logo_svg())
        .replace("__FOLDER_NAME__", &html_escape(&folder_name))
        .replace("__FILE_COUNT__", &file_count.to_string())
        .replace("__TOTAL_SIZE__", &human_size(total_size))
        .replace("__ZIP_ATTR__", &html_escape(&format!("{}.zip", folder_name)))
        .replace("__POWERED_BY_URL__", &html_escape(&brand.omini_net.powered_by_url))
        .replace("__POWERED_BY_TEXT__", &html_escape(&brand.omini_net.powered_by_text))
        .replace("__ROWS__", &rows)
}

/// Packs all direct child regular files of `dir` into an in-memory zip archive.
/// Returns `None` when the folder has no files.
fn build_zip(dir: &Path) -> Result<Option<Vec<u8>>> {
    let files = shared_files(dir);
    if files.is_empty() {
        return Ok(None);
    }
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // `Stored` is fast and universally compatible, including mobile browsers.
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored);
    for (name, _) in &files {
        writer
            .start_file(name.as_str(), options)
            .map_err(|e| OrionError::Other(format!("cannot add {name} to archive: {e}")))?;
        let mut source = std::fs::File::open(dir.join(name))?;
        std::io::copy(&mut source, &mut writer)?;
    }
    let cursor = writer
        .finish()
        .map_err(|e| OrionError::Other(format!("cannot finish archive: {e}")))?;
    Ok(Some(cursor.into_inner()))
}

fn handle(request: Request, dir: &Path) {
    let url = request.url().split('?').next().unwrap_or("/").to_string();
    if url == "/" {
        let _ = request.respond(Response::from_string(listing_html(dir)).with_header(
            Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]).unwrap(),
        ));
        return;
    }
    if url == "/download-all" {
        match build_zip(dir) {
            Ok(Some(bytes)) => {
                let folder = folder_display_name(dir);
                let stem = sanitize_zip_stem(&folder);
                let disposition = format!(
                    "attachment; filename=\"{stem}.zip\"; filename*=UTF-8''{}.zip",
                    percent_encode(&folder)
                );
                let content_type = Header::from_bytes(
                    &b"Content-Type"[..],
                    &b"application/zip"[..],
                )
                .unwrap();
                let content_disposition =
                    Header::from_bytes(&b"Content-Disposition"[..], disposition.as_bytes()).unwrap();
                let _ = request.respond(
                    Response::from_data(bytes)
                        .with_header(content_type)
                        .with_header(content_disposition),
                );
            }
            Ok(None) => {
                let _ = request
                    .respond(Response::from_string("not found").with_status_code(404));
            }
            Err(e) => {
                let _ = request.respond(
                    Response::from_string(format!("error: {e}")).with_status_code(500),
                );
            }
        }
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
    use std::io::Read;

    // Tests that start the process-wide server must not stop each other's instance.
    static SERVER_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn percent_roundtrip() {
        let name = "文件 1 & two.txt";
        assert_eq!(percent_decode(&percent_encode(name)), name);
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1024), "1.00 KB");
        assert_eq!(human_size(1536), "1.50 KB");
        assert_eq!(human_size(10 * 1024 * 1024), "10.0 MB");
        assert_eq!(human_size(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn start_and_stop() {
        let dir = std::env::temp_dir();
        let _guard = SERVER_LOCK.lock().unwrap();
        let info = start(&dir, None).unwrap();
        assert!(info.port > 0);
        assert!(status().is_some());
        stop();
        assert!(status().is_none());
    }

    #[test]
    fn listing_html_contains_fluent_nav_and_brand() {
        let dir = std::env::temp_dir().join(format!("orion-transfer-html-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sample.txt"), b"hello").unwrap();

        let html = listing_html(&dir);
        for needle in ["文件", "文件目录", "保存全部", "帮助"] {
            assert!(html.contains(needle), "missing nav text: {needle}");
        }
        assert!(html.contains(crate::brand::logo_svg()), "logo SVG must be embedded");
        let powered_by = format!(
            "href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">Powered by Omini Net</a>",
            crate::brand::get().omini_net.powered_by_url
        );
        assert!(html.contains(&powered_by), "powered-by attribution link missing");
        assert!(html.contains("sample.txt"));
        assert!(html.contains("/download-all"));
        assert!(html.contains("保存全部 (.zip)"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_all_returns_valid_zip() {
        let dir = std::env::temp_dir().join(format!("orion-transfer-zip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"alpha").unwrap();
        std::fs::write(dir.join("b.bin"), [0u8, 1, 2, 3]).unwrap();

        let _guard = SERVER_LOCK.lock().unwrap();
        let info = start(&dir, None).unwrap();
        let response = std::panic::catch_unwind(|| {
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", info.port)).unwrap();
            let request = format!(
                "GET /download-all HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(request.as_bytes()).unwrap();
            let mut raw = Vec::new();
            stream.read_to_end(&mut raw).unwrap();
            raw
        });
        stop();

        let raw = response.unwrap();
        let header_end = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("valid HTTP response");
        let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
        let body = &raw[header_end + 4..];

        assert!(head.starts_with("HTTP/1.1 200"), "unexpected status: {head}");
        assert!(
            head.to_ascii_lowercase().contains("content-type: application/zip"),
            "missing zip content type: {head}"
        );
        assert!(
            head.to_ascii_lowercase().contains("content-disposition: attachment;"),
            "missing attachment disposition: {head}"
        );

        let mut archive = zip::ZipArchive::new(Cursor::new(body.to_vec())).unwrap();
        let mut names: Vec<String> = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["a.txt".to_string(), "b.bin".to_string()]);
        let mut content = String::new();
        archive.by_name("a.txt").unwrap().read_to_string(&mut content).unwrap();
        assert_eq!(content, "alpha");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_all_404_when_empty() {
        let dir = std::env::temp_dir().join(format!("orion-transfer-empty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join("unused"));

        let _guard = SERVER_LOCK.lock().unwrap();
        let info = start(&dir, None).unwrap();
        let raw = {
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", info.port)).unwrap();
            stream
                .write_all(b"GET /download-all HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
                .unwrap();
            let mut raw = Vec::new();
            stream.read_to_end(&mut raw).unwrap();
            raw
        };
        stop();
        let head = String::from_utf8_lossy(&raw).to_string();
        assert!(head.starts_with("HTTP/1.1 404"), "unexpected response: {head}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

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
//! Offline Fluent 2 **Omini Chat Net web console** served on `127.0.0.1:9501`.
//!
//! The console keeps every create/edit form inside a right-side overlay drawer so the
//! main area is strictly a header plus a clean list view. User-facing copy is
//! Simplified Chinese; brand nouns come from `brand.json`.

use crate::brand;

/// Renders the console HTML, wiring live links to the companion AI chat server.
pub(crate) fn console_html(chat_url: &str) -> String {
    let brand_cfg = brand::get();
    CONSOLE_HTML
        .replace("{{LOGO}}", brand::logo_svg())
        .replace("{{BRAND_NAME}}", &brand_cfg.omini_chat_net.name)
        .replace("{{CHAT_PRODUCT_NAME}}", &brand_cfg.omini_chat_net.chat_product_name)
        .replace("{{POWERED_BY_TEXT}}", &brand_cfg.omini_net.powered_by_text)
        .replace("{{POWERED_BY_URL}}", &brand_cfg.omini_net.powered_by_url)
        .replace("{{REPO_URL}}", &brand_cfg.product.repo_url)
        .replace("{{CHAT_URL}}", chat_url)
}

const CONSOLE_HTML: &str = r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{{BRAND_NAME}} · Chat Net 控制台</title>
<style>
* { box-sizing: border-box; }
html, body { margin: 0; padding: 0; }
body { font-family: "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", "PingFang SC", "Hiragino Sans GB", "Helvetica Neue", Arial, sans-serif; font-size: 14px; line-height: 20px; color: #242424; background: #f5f5f5; min-height: 100vh; display: flex; flex-direction: column; }
a { color: #0F6CBD; text-decoration: none; }
a:hover { text-decoration: underline; }

/* Fluent 2 Microsoft Blue menu bar */
.appbar { display: flex; align-items: center; justify-content: space-between; gap: 16px; height: 48px; padding: 0 16px; background: #0F6CBD; color: #ffffff; position: sticky; top: 0; z-index: 20; }
.appbar-left { display: flex; align-items: center; gap: 10px; min-width: 0; }
.appbar-right { display: flex; align-items: center; gap: 10px; flex: 0 0 auto; }
.waffle { display: inline-flex; width: 20px; height: 20px; color: #ffffff; flex: 0 0 auto; }
.logo svg { height: 24px; width: auto; display: block; }
.appbar-title { font-weight: 600; font-size: 15px; white-space: nowrap; }
.appbar-nav { display: flex; align-items: center; gap: 2px; margin-left: 18px; }
.topnav-item { appearance: none; border: 0; background: transparent; color: rgba(255,255,255,0.92); font: inherit; font-weight: 600; padding: 6px 14px; border-radius: 4px; cursor: pointer; position: relative; white-space: nowrap; }
.topnav-item:hover { background: rgba(255,255,255,0.14); }
.topnav-item.active { background: rgba(255,255,255,0.2); color: #ffffff; }
.topnav-item.active::after { content: ""; position: absolute; left: 14px; right: 14px; bottom: 1px; height: 2px; border-radius: 1px; background: #ffffff; }
.topnav-item:focus-visible { outline: 2px solid #ffffff; outline-offset: 1px; }
.status-pill { display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px; border-radius: 999px; font-size: 12px; font-weight: 600; background: rgba(255,255,255,0.18); color: #ffffff; white-space: nowrap; }
.status-pill .dot { width: 7px; height: 7px; border-radius: 50%; background: #54B054; }
.status-pill.off { background: rgba(255,255,255,0.1); color: rgba(255,255,255,0.8); }
.status-pill.off .dot { background: #BDBDBD; }
.appbar-btn { display: inline-flex; align-items: center; gap: 6px; padding: 5px 12px; border-radius: 4px; border: 1px solid rgba(255,255,255,0.55); color: #ffffff; font-weight: 600; font-size: 13px; white-space: nowrap; background: transparent; cursor: pointer; font-family: inherit; }
.appbar-btn:hover { background: rgba(255,255,255,0.14); text-decoration: none; }
.appbar-btn.disabled { opacity: 0.5; pointer-events: none; }

/* Main content */
.page { width: 100%; max-width: 1120px; margin: 0 auto; padding: 24px 24px 0; flex: 1; display: flex; flex-direction: column; }
.tab { display: none; flex-direction: column; gap: 16px; flex: 1; }
.tab.active { display: flex; }
.page-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
.page-head h1 { margin: 0 0 2px; font-size: 22px; line-height: 30px; font-weight: 600; }
.page-head p { margin: 0; }
.page-head-actions { display: flex; gap: 8px; flex-wrap: wrap; }
.muted { color: #616161; }
.small { font-size: 12px; line-height: 16px; }
.card { background: #ffffff; border: 1px solid #e0e0e0; border-radius: 6px; padding: 16px; box-shadow: 0 1px 2px rgba(0,0,0,0.04); }
.card h2 { margin: 0 0 12px; font-size: 15px; font-weight: 600; }

.btn { appearance: none; font: inherit; font-weight: 600; padding: 6px 14px; border-radius: 4px; border: 1px solid #d1d1d1; background: #ffffff; color: #242424; cursor: pointer; white-space: nowrap; }
.btn:hover { background: #f5f5f5; }
.btn:focus-visible { outline: 2px solid #0F6CBD; outline-offset: 1px; }
.btn-primary { background: #0F6CBD; border-color: #0F6CBD; color: #ffffff; }
.btn-primary:hover { background: #115ea3; border-color: #115ea3; }
.btn-danger { background: #C50F1F; border-color: #C50F1F; color: #ffffff; }
.btn-danger:hover { background: #B10E1C; border-color: #B10E1C; }
.btn-small { padding: 3px 10px; font-size: 12px; }
.btn-link { appearance: none; border: 0; background: transparent; color: #0F6CBD; font: inherit; font-weight: 600; cursor: pointer; padding: 2px 4px; border-radius: 4px; }
.btn-link:hover { background: #ebf3fc; }

.list { display: flex; flex-direction: column; gap: 2px; }
.list-item { display: flex; align-items: center; gap: 12px; padding: 12px 6px; border-bottom: 1px solid #f0f0f0; }
.list-item:last-child { border-bottom: 0; }
.avatar { width: 40px; height: 40px; border-radius: 50%; color: #ffffff; display: flex; align-items: center; justify-content: center; font-weight: 600; font-size: 15px; flex: 0 0 40px; overflow: hidden; }
.avatar-img { object-fit: cover; background: #e0e0e0; display: block; }
.avatar-lg { width: 64px; height: 64px; flex-basis: 64px; font-size: 22px; }
.model-chips { display: flex; flex-wrap: wrap; gap: 6px; }
.model-chip { display: inline-flex; align-items: center; gap: 4px; padding: 2px 4px 2px 10px; border-radius: 999px; background: #ebf3fc; color: #0F6CBD; font-size: 12px; font-weight: 600; }
.chip-x { appearance: none; border: 0; background: transparent; color: #0F6CBD; cursor: pointer; width: 18px; height: 18px; border-radius: 50%; font-size: 11px; line-height: 16px; padding: 0; }
.chip-x:hover { background: #cfe1f5; color: #C50F1F; }
.check-row { display: flex; align-items: center; gap: 8px; font-size: 13px; color: #424242; font-weight: 600; }
.check-row input[type="checkbox"] { width: auto; margin: 0; }
.avatar-picker-preview { display: flex; align-items: center; gap: 12px; }
.avatar-picker-preview input[type="file"] { padding: 4px; }
.list-main { flex: 1; min-width: 0; }
.list-title { font-weight: 600; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.list-actions { display: flex; gap: 6px; flex: 0 0 auto; }
.badge { display: inline-flex; align-items: center; padding: 1px 8px; border-radius: 999px; font-size: 12px; font-weight: 600; line-height: 18px; white-space: nowrap; }
.badge.ok { background: #dff6dd; color: #107c10; }
.badge.info { background: #ebf3fc; color: #0F6CBD; }
.badge.ai { background: #f3eefc; color: #8764b8; }
.badge.warn { background: #fff4ce; color: #8a5300; }
.badge.danger { background: #fde7e9; color: #C50F1F; }
.badge.muted-badge { background: #f0f0f0; color: #616161; }
table { width: 100%; border-collapse: collapse; font-size: 13px; }
th { text-align: left; font-weight: 600; color: #616161; padding: 8px 10px; border-bottom: 1px solid #e0e0e0; white-space: nowrap; }
td { padding: 9px 10px; border-bottom: 1px solid #f0f0f0; vertical-align: middle; }
tr:last-child td { border-bottom: 0; }
.row-conflict td { background: #fffafa; }
.cell-summary { max-width: 260px; }
.mono { font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12px; }
.empty { color: #616161; padding: 28px 8px; text-align: center; }
.table-wrap { overflow-x: auto; }
.footer { display: flex; align-items: center; gap: 8px; padding: 14px 24px 18px; color: #616161; font-size: 12px; margin-top: auto; }
.sep { color: #c8c8c8; }

/* Fluent 2 overlay drawer */
.scrim { position: fixed; inset: 0; background: rgba(0,0,0,0.4); opacity: 0; pointer-events: none; transition: opacity 200ms cubic-bezier(0.1, 0.9, 0.2, 1); z-index: 40; }
.scrim.open { opacity: 1; pointer-events: auto; }
.drawer { position: fixed; top: 0; right: 0; bottom: 0; width: 440px; max-width: 100vw; background: #ffffff; box-shadow: -8px 0 24px rgba(0,0,0,0.16); display: flex; flex-direction: column; transform: translateX(100%); transition: transform 250ms cubic-bezier(0.1, 0.9, 0.2, 1), visibility 0s linear 250ms; z-index: 41; visibility: hidden; }
.drawer.open { transform: translateX(0); visibility: visible; transition: transform 250ms cubic-bezier(0.1, 0.9, 0.2, 1), visibility 0s; }
.drawer-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 16px 20px; border-bottom: 1px solid #e0e0e0; flex: 0 0 auto; }
.drawer-head h2 { margin: 0; font-size: 18px; line-height: 24px; font-weight: 600; }
.icon-btn { appearance: none; border: 0; background: transparent; width: 32px; height: 32px; border-radius: 4px; font-size: 15px; color: #424242; cursor: pointer; }
.icon-btn:hover { background: #f0f0f0; }
.icon-btn:focus-visible { outline: 2px solid #0F6CBD; outline-offset: 1px; }
.drawer-body { flex: 1; overflow-y: auto; padding: 18px 20px; display: flex; flex-direction: column; gap: 14px; }
.drawer-foot { display: flex; justify-content: flex-end; gap: 8px; padding: 14px 20px; border-top: 1px solid #e0e0e0; background: #fafafa; flex: 0 0 auto; flex-wrap: wrap; }
@media (max-width: 640px) { .drawer { width: 100vw; } }
.field { display: flex; flex-direction: column; gap: 4px; font-size: 13px; color: #424242; }
.field > label { font-weight: 600; }
input, textarea, select { font: inherit; color: #242424; background: #ffffff; border: 1px solid #d1d1d1; border-radius: 4px; padding: 6px 10px; width: 100%; }
select { height: 34px; }
input[type="color"] { padding: 2px; height: 34px; }
input:focus, textarea:focus { outline: 2px solid #0F6CBD; outline-offset: -1px; border-color: #0F6CBD; }
textarea { resize: vertical; min-height: 120px; }
.row-2 { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.segmented { display: inline-flex; background: #f0f0f0; border-radius: 6px; padding: 2px; gap: 2px; align-self: flex-start; }
.seg-btn { appearance: none; border: 0; background: transparent; font: inherit; font-weight: 600; font-size: 13px; color: #424242; padding: 5px 14px; border-radius: 4px; cursor: pointer; }
.seg-btn.active { background: #ffffff; color: #0F6CBD; box-shadow: 0 1px 2px rgba(0,0,0,0.12); }
.invite-panel { display: flex; gap: 16px; align-items: center; padding: 16px; border: 1px solid #cfe1f5; background: #f5f9fe; border-radius: 6px; flex-wrap: wrap; }
.drawer .invite-panel { flex-direction: column; text-align: center; }
.invite-qr svg { width: 160px; height: 160px; display: block; background: #ffffff; border-radius: 4px; }
.invite-main { display: flex; flex-direction: column; gap: 4px; align-items: center; }
.invite-code { font-size: 32px; font-weight: 700; letter-spacing: 4px; color: #0F6CBD; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; }
.diff-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
@media (max-width: 480px) { .diff-grid { grid-template-columns: 1fr; } }
.diff-label { font-weight: 600; margin-bottom: 6px; color: #424242; }
.diff-pre { margin: 0; padding: 10px; background: #fafafa; border: 1px solid #e0e0e0; border-radius: 4px; white-space: pre-wrap; word-break: break-word; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12px; min-height: 120px; max-height: 50vh; overflow: auto; }

/* Fluent 2 switch */
.switch { appearance: none; position: relative; width: 40px; height: 20px; border-radius: 10px; border: 1px solid #8a8a8a; background: #ffffff; cursor: pointer; flex: 0 0 auto; transition: background 150ms ease, border-color 150ms ease; padding: 0; margin: 0; }
.switch::after { content: ""; position: absolute; top: 2px; left: 2px; width: 14px; height: 14px; border-radius: 50%; background: #5c5c5c; transition: transform 150ms ease, background 150ms ease; }
.switch:checked { background: #0F6CBD; border-color: #0F6CBD; }
.switch:checked::after { transform: translateX(20px); background: #ffffff; }
.switch:disabled { opacity: 0.5; cursor: default; }
.switch:focus-visible { outline: 2px solid #0F6CBD; outline-offset: 2px; }
.switch-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 0; }
.switch-row .switch-text { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.switch-row .switch-title { font-weight: 600; font-size: 13px; color: #242424; }
.field-hint { color: #616161; font-size: 12px; line-height: 16px; }
.row-2 .field-hint { margin-top: 2px; }

/* Model manager drawer */
.drawer-wide { width: 580px; }
.model-toolbar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.model-toolbar input[type="search"] { flex: 1; min-width: 140px; }
.btn:disabled { opacity: 0.6; cursor: default; }
.scan-banner { padding: 8px 12px; border-radius: 4px; font-size: 13px; font-weight: 600; background: #ebf3fc; color: #0F6CBD; word-break: break-word; }
.scan-banner.ok { background: #dff6dd; color: #107c10; }
.scan-banner.error { background: #fde7e9; color: #C50F1F; }
.spinner { display: inline-block; width: 12px; height: 12px; border: 2px solid rgba(255,255,255,0.4); border-top-color: #ffffff; border-radius: 50%; animation: spin 700ms linear infinite; vertical-align: -2px; margin-right: 6px; }
@keyframes spin { to { transform: rotate(360deg); } }
.model-row { display: flex; align-items: center; gap: 10px; padding: 10px 4px; border-bottom: 1px solid #f0f0f0; }
.model-row:last-child { border-bottom: 0; }
.model-row-main { flex: 1; min-width: 0; }
.model-row-id { font-weight: 600; font-size: 13px; word-break: break-all; }
.model-row-sub { color: #616161; font-size: 12px; word-break: break-all; }
.model-row-actions { display: flex; align-items: center; gap: 6px; flex: 0 0 auto; flex-wrap: wrap; justify-content: flex-end; }
.manual-box { border: 1px dashed #c8c8c8; border-radius: 6px; padding: 12px; background: #fafafa; display: flex; flex-direction: column; gap: 10px; }

/* Dedicated full-page agent editor sub-page */
.editor-page { position: fixed; inset: 0; z-index: 30; background: #f5f5f5; display: none; flex-direction: column; }
.editor-page.open { display: flex; }
.editor-top { display: flex; align-items: center; gap: 14px; padding: 12px 20px; background: #ffffff; border-bottom: 1px solid #e0e0e0; flex: 0 0 auto; flex-wrap: wrap; }
.editor-identity { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; }
.editor-identity-text { min-width: 0; }
.editor-name { font-size: 18px; font-weight: 600; line-height: 24px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.editor-uuid { font-size: 12px; color: #616161; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.editor-body { flex: 1; min-height: 0; display: flex; gap: 16px; padding: 16px 20px; overflow: hidden; }
.editor-nav { width: 220px; flex: 0 0 220px; display: flex; flex-direction: column; gap: 2px; overflow-y: auto; }
.editor-nav-item { appearance: none; text-align: left; border: 0; background: transparent; font: inherit; font-weight: 600; color: #424242; padding: 10px 12px; border-radius: 4px; cursor: pointer; position: relative; white-space: nowrap; }
.editor-nav-item:hover { background: #f0f0f0; }
.editor-nav-item.active { background: #ebf3fc; color: #0F6CBD; }
.editor-nav-item.active::before { content: ""; position: absolute; left: 0; top: 8px; bottom: 8px; width: 3px; border-radius: 2px; background: #0F6CBD; }
.editor-nav-item:focus-visible { outline: 2px solid #0F6CBD; outline-offset: 1px; }
.editor-main { flex: 1; min-width: 0; overflow-y: auto; background: #ffffff; border: 1px solid #e0e0e0; border-radius: 6px; padding: 20px 24px; }
.editor-section { display: none; flex-direction: column; gap: 16px; }
.editor-section.active { display: flex; }
.editor-section h2 { margin: 0; font-size: 18px; line-height: 24px; font-weight: 600; }
.editor-section h3 { margin: 8px 0 0; font-size: 14px; font-weight: 600; color: #242424; }
.var-bar { display: flex; flex-wrap: wrap; gap: 6px; padding: 10px 12px; border: 1px solid #cfe1f5; background: #f5f9fe; border-radius: 6px; }
.var-chip { appearance: none; border: 1px solid #cfe1f5; background: #ffffff; color: #0F6CBD; font: inherit; font-size: 12px; font-weight: 600; padding: 2px 8px; border-radius: 999px; cursor: pointer; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; }
.var-chip:hover { background: #ebf3fc; }
.var-chip.warn { border-color: #f3d27a; color: #8a5300; background: #fff9e6; }
.gallery { display: flex; flex-wrap: wrap; gap: 8px; }
.gallery-item { position: relative; width: 96px; height: 96px; border-radius: 6px; overflow: hidden; border: 1px solid #e0e0e0; background: #f5f5f5; }
.gallery-item img { width: 100%; height: 100%; object-fit: cover; display: block; }
.gallery-remove { position: absolute; top: 4px; right: 4px; width: 22px; height: 22px; border-radius: 50%; border: 0; background: rgba(0,0,0,0.6); color: #ffffff; cursor: pointer; font-size: 11px; line-height: 22px; padding: 0; }
.bg-card { display: flex; align-items: center; gap: 12px; padding: 10px; border: 1px solid #e0e0e0; border-radius: 6px; flex-wrap: wrap; }
.bg-preview { width: 160px; height: 100px; border-radius: 6px; border: 1px solid #e0e0e0; background: #f5f5f5; flex: 0 0 auto; overflow: hidden; display: flex; align-items: center; justify-content: center; color: #8a8a8a; font-size: 12px; }
.bg-preview img { width: 100%; height: 100%; object-fit: cover; display: block; }
.bg-card .bg-info { flex: 1; min-width: 160px; display: flex; flex-direction: column; gap: 4px; }
.bg-actions { display: flex; gap: 6px; flex-wrap: wrap; }
.relationship-row { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; padding: 12px; border: 1px solid #e0e0e0; border-radius: 6px; background: #fafafa; margin-bottom: 8px; }
.relationship-row .rel-head { grid-column: 1 / -1; display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.relationship-row .field textarea { min-height: 60px; }
.regex-rule { display: flex; align-items: center; gap: 10px; padding: 10px; border: 1px solid #e0e0e0; border-radius: 6px; flex-wrap: wrap; }
.regex-rule-main { flex: 1; min-width: 180px; display: flex; flex-direction: column; gap: 4px; }
.regex-pattern { font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12px; color: #242424; word-break: break-all; }
.regex-replacement { font-size: 12px; color: #616161; word-break: break-all; }
.list-row { display: flex; align-items: center; gap: 10px; padding: 10px 4px; border-bottom: 1px solid #f0f0f0; }
.list-row:last-child { border-bottom: 0; }
.json-status { font-size: 12px; font-weight: 600; }
.json-status.ok { color: #107c10; }
.json-status.error { color: #C50F1F; }
.json-status.neutral { color: #616161; }
.mono-area { font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12px; min-height: 100px; }
@media (max-width: 760px) {
  .editor-body { flex-direction: column; padding: 12px; overflow: auto; }
  .editor-nav { width: 100%; flex: 0 0 auto; flex-direction: row; overflow-x: auto; }
  .editor-main { overflow: visible; }
}
.toast { position: fixed; right: 20px; bottom: 20px; padding: 10px 16px; border-radius: 6px; font-weight: 600; box-shadow: 0 4px 12px rgba(0,0,0,0.18); z-index: 60; }
.toast-ok { background: #0F6CBD; color: #ffffff; }
.toast-error { background: #C50F1F; color: #ffffff; }
.hidden { display: none !important; }
@media (max-width: 760px) {
  .appbar { height: auto; min-height: 48px; flex-wrap: wrap; padding: 6px 12px; }
  .appbar-nav { margin-left: 0; overflow-x: auto; }
  .page { padding: 16px 12px 0; }
  .list-item { flex-wrap: wrap; }
}
</style>
</head>
<body>
<header class="appbar">
  <div class="appbar-left">
    <span class="waffle" aria-hidden="true">
      <svg width="20" height="20" viewBox="0 0 20 20" fill="currentColor"><circle cx="3" cy="3" r="1.6"/><circle cx="10" cy="3" r="1.6"/><circle cx="17" cy="3" r="1.6"/><circle cx="3" cy="10" r="1.6"/><circle cx="10" cy="10" r="1.6"/><circle cx="17" cy="10" r="1.6"/><circle cx="3" cy="17" r="1.6"/><circle cx="10" cy="17" r="1.6"/><circle cx="17" cy="17" r="1.6"/></svg>
    </span>
    <span class="logo">{{LOGO}}</span>
    <span class="appbar-title">Chat Net 控制台</span>
    <nav class="appbar-nav" id="topnav" aria-label="主导航">
      <button type="button" class="topnav-item active" data-tab="devices">设备</button>
      <button type="button" class="topnav-item" data-tab="agents">智能体</button>
      <button type="button" class="topnav-item" data-tab="providers">模型供应商</button>
      <button type="button" class="topnav-item" data-tab="data">数据</button>
      <button type="button" class="topnav-item" data-tab="hubs">多中心</button>
    </nav>
  </div>
  <div class="appbar-right">
    <span id="run-pill" class="status-pill off"><span class="dot"></span><span id="run-pill-text">服务已停止</span></span>
    <a id="chat-link" class="appbar-btn" href="{{CHAT_URL}}" target="_blank" rel="noreferrer">打开 AI 聊天 (:9500)</a>
  </div>
</header>
<main class="page">
  <section class="tab active" id="tab-devices">
    <div class="page-head">
      <div><h1>设备</h1><p class="muted">已通过邀请码配对的 {{CHAT_PRODUCT_NAME}} 客户端设备。</p></div>
      <div class="page-head-actions"><button type="button" class="btn btn-primary" id="device-add">＋ 添加设备</button></div>
    </div>
    <div class="card"><div id="device-table" class="table-wrap"></div></div>
  </section>

  <section class="tab" id="tab-agents">
    <div class="page-head">
      <div><h1>智能体</h1><p class="muted">在此管理 Omini Chat Net 上存储的智能体，每个智能体独立存储。</p></div>
      <div class="page-head-actions"><button type="button" class="btn btn-primary" id="agent-new">＋ 新建智能体</button></div>
    </div>
    <div class="card"><div id="agent-list" class="list"></div></div>
  </section>

  <section class="tab" id="tab-providers">
    <div class="page-head">
      <div><h1>模型供应商</h1><p class="muted">管理模型供应商与模型；API Key 加密保存在 SQLCipher 数据库中，列表只显示掩码。</p></div>
      <div class="page-head-actions"><button type="button" class="btn btn-primary" id="provider-new">＋ 添加供应商</button></div>
    </div>
    <div class="card"><div id="provider-list" class="list"></div></div>
  </section>

  <section class="tab" id="tab-data">
    <div class="page-head">
      <div><h1>数据</h1><p class="muted">追加式同步历史：每次修改都会新增版本，冲突需手动解决。</p></div>
    </div>
    <div class="card"><div id="version-table" class="table-wrap"></div></div>
  </section>

  <section class="tab" id="tab-hubs">
    <div class="page-head">
      <div><h1>多中心</h1><p class="muted">局域网内的 Omini Chat Net 中心；主中心是唯一的可信来源。</p></div>
      <div class="page-head-actions">
        <button type="button" class="btn" id="scan-hubs">扫描局域网中心</button>
        <button type="button" class="btn btn-primary" id="hub-pair">配对中枢</button>
      </div>
    </div>
    <div class="card"><div id="hub-table" class="table-wrap"></div></div>
  </section>

  <footer class="footer">
    <a href="{{POWERED_BY_URL}}" target="_blank" rel="noreferrer">{{POWERED_BY_TEXT}}</a>
    <span class="sep">·</span>
    <a href="{{REPO_URL}}" target="_blank" rel="noreferrer">{{BRAND_NAME}} · Omini ORION</a>
  </footer>
</main>

<div id="drawer-scrim" class="scrim" aria-hidden="true"></div>
<aside id="drawer" class="drawer" role="dialog" aria-modal="true" aria-labelledby="drawer-title" aria-hidden="true">
  <header class="drawer-head">
    <h2 id="drawer-title"></h2>
    <button type="button" class="icon-btn" id="drawer-close" aria-label="关闭">✕</button>
  </header>
  <div class="drawer-body" id="drawer-body"></div>
  <footer class="drawer-foot" id="drawer-foot"></footer>
</aside>

<section id="agent-editor-page" class="editor-page" aria-hidden="true" aria-label="编辑智能体">
  <header class="editor-top">
    <button type="button" class="btn" id="editor-back">← 返回智能体列表</button>
    <div class="editor-identity" id="editor-identity"></div>
    <button type="button" class="btn btn-primary" id="editor-save">保存设置</button>
  </header>
  <div class="editor-body">
    <nav class="editor-nav" id="editor-nav" aria-label="智能体配置分区"></nav>
    <main class="editor-main" id="editor-main"></main>
  </div>
</section>

<div id="toast" class="toast hidden"></div>
<script>
(function () {
  var CHAT_PRODUCT = '{{CHAT_PRODUCT_NAME}}';
  var state = { status: null, tab: 'devices', drawer: null, drawerData: null, inviteTimer: null, providers: [], modelProviderId: null, modelSearch: '', modelTestResults: {}, editor: null };

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }
  function uid() {
    return 'id-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 8);
  }
  function val(id) {
    var el = document.getElementById(id);
    return el ? el.value.trim() : '';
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
    var pillText = document.getElementById('run-pill-text');
    var link = document.getElementById('chat-link');
    if (!s || !s.running) {
      pill.className = 'status-pill off';
      pillText.textContent = '服务已停止';
      link.classList.add('disabled');
      link.setAttribute('href', '#');
      return;
    }
    pill.className = 'status-pill';
    pillText.textContent = 'SQLCipher 加密运行中';
    pill.title = s.storageDir || '';
    if (s.chatUrl) {
      link.setAttribute('href', s.chatUrl);
      link.classList.remove('disabled');
    }
  }

  function agentAvatarHtml(agent, extraClass) {
    var color = /^#[0-9a-fA-F]{6}$/.test(agent.avatarColor || '') ? agent.avatarColor : '#0F6CBD';
    if (agent.avatarImage) {
      return '<img class="avatar avatar-img' + (extraClass ? ' ' + extraClass : '') + '" src="' + esc(agent.avatarImage) + '" alt="">';
    }
    return '<div class="avatar' + (extraClass ? ' ' + extraClass : '') + '" style="background:' + esc(color) + '">' + esc(agent.avatarText || '?') + '</div>';
  }

  function providerName(providerId) {
    var provider = state.providers.filter(function (p) { return p.id === providerId; })[0];
    return provider ? provider.name : '';
  }
  function modelLabel(agent) {
    if (agent.modelId) {
      for (var i = 0; i < state.providers.length; i++) {
        var models = state.providers[i].models || [];
        for (var j = 0; j < models.length; j++) {
          if (models[j].id === agent.modelId) {
            return state.providers[i].name + ' · ' + (models[j].displayName || models[j].modelId);
          }
        }
      }
    }
    return agent.modelName || '未设置模型';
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
      var desc = agent.description ? ' · ' + esc(agent.description.slice(0, 40)) + (agent.description.length > 40 ? '…' : '') : '';
      html += '<div class="list-item">' +
        agentAvatarHtml(agent) +
        '<div class="list-main"><div class="list-title">' + esc(agent.name) + ' ' + locked + '</div>' +
        '<div class="muted small">' + esc(modelLabel(agent)) + desc + ' · UUID ' + esc(agent.uuid) + '</div></div>' +
        '<div class="list-actions"><button type="button" class="btn btn-small" data-edit-agent="' + esc(agent.uuid) + '">编辑</button>' +
        (agent.lockedByDeviceId ? '<button type="button" class="btn btn-small btn-danger" data-release-agent="' + esc(agent.uuid) + '">释放锁</button>' : '') +
        '</div></div>';
    });
    list.innerHTML = html;
  }

  var PROTOCOL_LABELS = { openai: 'OpenAI', anthropic: 'Anthropic', gemini: 'Gemini' };
  function renderProviders() {
    var providers = state.providers || [];
    var list = document.getElementById('provider-list');
    if (!list) return;
    if (!providers.length) {
      list.innerHTML = '<div class="empty">暂无模型供应商，点击右上角「添加供应商」开始。</div>';
      return;
    }
    var html = '';
    providers.forEach(function (p) {
      var keyBadge = p.hasApiKey
        ? '<span class="badge ok">API Key 已配置 · ' + esc(p.apiKeyPreview || '••••') + '</span>'
        : '<span class="badge warn">未配置 API Key</span>';
      var syncBadge = p.syncToDevices ? '<span class="badge info">允许同步至其他设备</span>' : '<span class="badge muted-badge">仅本机</span>';
      var modelList = p.models || [];
      var enabledModels = modelList.filter(function (m) { return m.enabled; }).length;
      var modelSummary = modelList.length
        ? '<span class="model-chip">' + modelList.length + ' 个模型 · 已启用 ' + enabledModels + ' 个</span>'
        : '<span class="muted small">尚未添加模型</span>';
      html += '<div class="list-item">' +
        '<div class="list-main"><div class="list-title">' + esc(p.name) +
          ' <span class="badge info">' + esc(PROTOCOL_LABELS[p.protocol] || p.protocol) + '</span> ' + syncBadge + ' ' + keyBadge +
          (p.enabled ? '' : ' <span class="badge muted-badge">已停用</span>') + '</div>' +
        '<div class="muted small mono">' + esc(p.baseUrl) + '</div>' +
        '<div class="model-chips" style="margin-top:6px">' + modelSummary + '</div></div>' +
        '<div class="list-actions"><button type="button" class="btn btn-small btn-primary" data-manage-models="' + esc(p.id) + '">管理模型</button>' +
        '<button type="button" class="btn btn-small" data-edit-provider="' + esc(p.id) + '">编辑</button>' +
        '<button type="button" class="btn btn-small btn-danger" data-delete-provider="' + esc(p.id) + '">删除</button></div></div>';
    });
    list.innerHTML = html;
  }

  function fillModelSelect(select, providerId, modelId) {
    if (!select) return;
    var html = '<option value="">未选择模型</option>';
    (state.providers || []).forEach(function (p) {
      (p.models || []).forEach(function (m) {
        var selected = p.id === providerId && m.id === modelId;
        html += '<option value="' + esc(p.id + '|' + m.id) + '"' + (selected ? ' selected' : '') + '>' +
          esc(p.name + ' · ' + (m.displayName || m.modelId)) + '</option>';
      });
    });
    select.innerHTML = html;
  }
  function selectedModelInfo() {
    var select = document.getElementById('d-agent-model');
    var value = select ? select.value : '';
    if (!value) return { providerId: null, modelId: null, modelName: null };
    var parts = value.split('|');
    var providerId = parts[0];
    var modelId = parts[1];
    var modelName = null;
    (state.providers || []).forEach(function (p) {
      if (p.id !== providerId) return;
      (p.models || []).forEach(function (m) { if (m.id === modelId) modelName = m.modelId; });
    });
    return { providerId: providerId, modelId: modelId, modelName: modelName };
  }

  var TYPE_LABELS = { phone: '手机', tablet: '平板', laptop: '笔记本电脑', desktop: '台式机' };
  function renderDevices() {
    var devices = (state.status && state.status.devices) || [];
    var host = document.getElementById('device-table');
    if (!devices.length) {
      host.innerHTML = '<div class="empty">暂无已配对设备，点击右上角「添加设备」生成邀请码。</div>';
      return;
    }
    var html = '<table><thead><tr><th>设备名称</th><th>类型</th><th>IP 地址</th><th>MAC 地址</th><th>状态</th><th>写入锁</th><th>配对时间</th><th></th></tr></thead><tbody>';
    devices.forEach(function (d) {
      html += '<tr><td><strong>' + esc(d.name) + '</strong></td><td>' + esc(TYPE_LABELS[d.deviceType] || d.deviceType) + '</td><td>' + esc(d.ip) + '</td><td>' + esc(d.mac || '—') + '</td><td>' + (d.online ? '<span class="badge ok">在线</span>' : '<span class="badge muted-badge">离线</span>') + '</td><td>' + (d.lockedAgentName ? '<span class="badge warn">' + esc(d.lockedAgentName) + '</span>' : '<span class="muted">—</span>') + '</td><td>' + formatTime(d.pairedAtMs) + '</td><td><button type="button" class="btn btn-small btn-danger" data-remove-device="' + esc(d.deviceId) + '">移除</button></td></tr>';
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
        ? '<button type="button" class="btn btn-small" data-diff-version="' + esc(v.versionId) + '">查看差异</button>'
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
      html += '<tr><td><strong>' + esc(h.name) + '</strong>' + (h.isSelf ? ' <span class="badge">本机</span>' : '') + '</td><td class="mono">' + esc(h.hubId) + '</td><td>' + esc(h.ip) + ':' + esc(h.port) + '</td><td>' + role + '</td><td>' + (h.connected ? '<span class="badge ok">已连接</span>' : '<span class="badge muted-badge">未连接</span>') + '</td><td><span class="badge ' + syncClass + '">' + esc(SYNC_LABELS[h.syncStatus] || h.syncStatus) + '</span></td><td>' + (h.isSelf ? '<span class="muted">—</span>' : esc(h.latencyMs) + ' ms') + '</td><td>' + (!h.isPrimary ? '<button type="button" class="btn btn-small" data-primary-hub="' + esc(h.hubId) + '">设为主中心</button>' : '') + '</td></tr>';
    });
    host.innerHTML = html + '</tbody></table>';
  }

  /* ---- Right-side Fluent 2 overlay drawer ---- */
  var drawerEl = document.getElementById('drawer');
  var scrimEl = document.getElementById('drawer-scrim');
  function setDrawer(title, bodyHtml, footHtml, wide) {
    document.getElementById('drawer-title').textContent = title;
    document.getElementById('drawer-body').innerHTML = bodyHtml;
    document.getElementById('drawer-foot').innerHTML = footHtml;
    drawerEl.classList.toggle('drawer-wide', !!wide);
    scrimEl.classList.add('open');
    drawerEl.classList.add('open');
    drawerEl.setAttribute('aria-hidden', 'false');
  }
  function closeDrawer() {
    scrimEl.classList.remove('open');
    drawerEl.classList.remove('open');
    drawerEl.classList.remove('drawer-wide');
    drawerEl.setAttribute('aria-hidden', 'true');
    state.drawer = null;
    state.drawerData = null;
    if (state.inviteTimer) { clearInterval(state.inviteTimer); state.inviteTimer = null; }
  }
  scrimEl.addEventListener('click', closeDrawer);
  document.getElementById('drawer-close').addEventListener('click', closeDrawer);
  document.addEventListener('keydown', function (ev) {
    if (ev.key === 'Escape' && state.drawer) closeDrawer();
  });
  drawerEl.addEventListener('keydown', function (ev) {
    if (ev.key !== 'Enter' || ev.shiftKey || ev.target.tagName === 'TEXTAREA') return;
    var primary = document.querySelector('#drawer-foot .btn-primary');
    if (primary) { ev.preventDefault(); primary.click(); }
  });

  function avatarPickerHtml(agent) {
    var image = agent && agent.avatarImage ? agent.avatarImage : '';
    var mode = image ? 'image' : 'text';
    var color = agent && /^#[0-9a-fA-F]{6}$/.test(agent.avatarColor || '') ? agent.avatarColor : '#0F6CBD';
    var preview = image
      ? '<img class="avatar avatar-lg avatar-img" src="' + esc(image) + '" alt="">'
      : '<div class="avatar avatar-lg" style="background:' + esc(color) + '">' + esc(agent && agent.avatarText ? agent.avatarText : '?') + '</div>';
    return '<div class="field"><label>头像</label>' +
        '<div class="segmented">' +
          '<button type="button" class="seg-btn' + (mode === 'text' ? ' active' : '') + '" data-avatar-mode="text">文字头像</button>' +
          '<button type="button" class="seg-btn' + (mode === 'image' ? ' active' : '') + '" data-avatar-mode="image">图片头像</button>' +
        '</div></div>' +
      '<div id="d-avatar-text-box"' + (mode === 'text' ? '' : ' class="hidden"') + '>' +
        '<div class="row-2">' +
          '<div class="field"><label for="d-agent-avatar-text">头像文字</label><input id="d-agent-avatar-text" maxlength="4" placeholder="如：写" value="' + esc(agent ? agent.avatarText : '') + '"></div>' +
          '<div class="field"><label for="d-agent-avatar-color">头像颜色</label><input id="d-agent-avatar-color" type="color" value="' + esc(color) + '"></div>' +
        '</div>' +
      '</div>' +
      '<div id="d-avatar-image-box"' + (mode === 'image' ? '' : ' class="hidden"') + '>' +
        '<div class="avatar-picker-preview">' +
          '<div id="d-avatar-preview">' + preview + '</div>' +
          '<input type="file" id="d-avatar-file" accept="image/png,image/jpeg,image/webp,image/gif">' +
        '</div>' +
        '<div class="muted small" style="margin-top:6px">选择本地图片后将上传至 File/Pictures/avatars/，支持 PNG、JPEG、WebP、GIF。</div>' +
      '</div>';
  }
  function setAvatarMode(mode) {
    if (!state.drawerData) return;
    state.drawerData.avatarMode = mode === 'image' ? 'image' : 'text';
    var textBox = document.getElementById('d-avatar-text-box');
    var imageBox = document.getElementById('d-avatar-image-box');
    if (textBox) textBox.classList.toggle('hidden', state.drawerData.avatarMode !== 'text');
    if (imageBox) imageBox.classList.toggle('hidden', state.drawerData.avatarMode !== 'image');
    Array.prototype.forEach.call(document.querySelectorAll('[data-avatar-mode]'), function (btn) {
      btn.classList.toggle('active', btn.getAttribute('data-avatar-mode') === state.drawerData.avatarMode);
    });
  }

  function openAgentDrawer(agent) {
    var creating = !agent;
    state.drawer = 'agent';
    state.drawerData = {
      uuid: agent ? agent.uuid : null,
      avatarMode: agent && agent.avatarImage ? 'image' : 'text',
      avatarImage: agent && agent.avatarImage ? agent.avatarImage : '',
      avatarDataUrl: ''
    };
    var body = avatarPickerHtml(agent) +
      '<div class="field"><label for="d-agent-name">角色名称</label><input id="d-agent-name" maxlength="60" placeholder="例如：写作助手" value="' + esc(agent ? agent.name : '') + '"></div>' +
      '<div class="field"><label for="d-agent-desc">角色描述</label><textarea id="d-agent-desc" rows="3" placeholder="描述角色的定位与性格，例如：一位温和耐心的中文写作助手…">' + esc(agent ? (agent.description || '') : '') + '</textarea></div>' +
      '<div class="field"><label for="d-agent-model">' + (creating ? '默认模型' : '关联模型') + '</label><select id="d-agent-model"></select>' +
        '<div class="muted small">模型来自「模型供应商」中已配置的供应商与模型。</div></div>' +
      (creating ? '' : '<div class="field"><label for="d-agent-prompt">系统提示词（System Prompt）</label><textarea id="d-agent-prompt" rows="10" placeholder="描述这个智能体的角色与行为…">' + esc(agent.systemPrompt || '') + '</textarea></div>');
    var foot = '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="save-agent">' + (creating ? '创建智能体' : '保存更改') + '</button>';
    setDrawer(creating ? '新建智能体' : '编辑智能体', body, foot);
    fillModelSelect(document.getElementById('d-agent-model'), agent ? agent.providerId : null, agent ? agent.modelId : null);
    setTimeout(function () { var input = document.getElementById('d-agent-name'); if (input) input.focus(); }, 180);
  }
  function saveAgent() {
    var name = val('d-agent-name');
    if (!name) { toast('请输入角色名称', 'error'); return; }
    var mode = state.drawerData ? state.drawerData.avatarMode : 'text';
    var model = selectedModelInfo();
    var uuid = state.drawerData && state.drawerData.uuid;
    var payload = {
      name: name,
      avatarText: val('d-agent-avatar-text'),
      avatarColor: val('d-agent-avatar-color') || '#0F6CBD',
      description: val('d-agent-desc'),
      providerId: model.providerId || '',
      modelId: model.modelId || '',
      modelName: model.modelName || ''
    };
    if (uuid) {
      var promptEl = document.getElementById('d-agent-prompt');
      payload.systemPrompt = promptEl ? promptEl.value : '';
    }
    if (mode === 'image' && state.drawerData && state.drawerData.avatarDataUrl) {
      api('/api/chatnet/v1/avatars', 'POST', { dataUrl: state.drawerData.avatarDataUrl }).then(function (res) {
        payload.avatarImage = res.avatarImage;
        return submitAgent(uuid, payload);
      }).catch(function (err) { toast(err.message, 'error'); });
      return;
    }
    payload.avatarImage = mode === 'image' && state.drawerData ? (state.drawerData.avatarImage || '') : '';
    submitAgent(uuid, payload);
  }
  function submitAgent(uuid, payload) {
    var request = uuid
      ? api('/api/chatnet/v1/agents', 'PUT', Object.assign({ uuid: uuid }, payload))
      : api('/api/chatnet/v1/agents', 'POST', payload);
    request.then(function () {
      toast(uuid ? '智能体已更新' : '智能体已创建');
      closeDrawer();
      return refresh();
    }).catch(function (err) { toast(err.message, 'error'); });
  }

  /* ---- Provider drawer (name / protocol / base URL / key / sync) ---- */
  function openProviderDrawer(provider) {
    var creating = !provider;
    state.drawer = 'provider';
    state.drawerData = { id: provider ? provider.id : null, mode: creating ? 'create' : 'edit' };
    var protocol = provider ? provider.protocol : 'openai';
    var body =
      '<div class="field"><label for="d-prov-name">供应商名称</label><input id="d-prov-name" maxlength="60" placeholder="例如：OpenAI" value="' + esc(provider ? provider.name : '') + '"></div>' +
      '<div class="field"><label for="d-prov-protocol">协议</label><select id="d-prov-protocol">' +
        ['openai', 'anthropic', 'gemini'].map(function (p) {
          return '<option value="' + p + '"' + (p === protocol ? ' selected' : '') + '>' + esc(PROTOCOL_LABELS[p] || p) + '</option>';
        }).join('') +
      '</select></div>' +
      '<div class="field"><label for="d-prov-base">Base URL</label><input id="d-prov-base" placeholder="https://api.openai.com/v1" value="' + esc(provider ? provider.baseUrl : '') + '"></div>' +
      '<div class="field"><label for="d-prov-key">API Key</label><input id="d-prov-key" type="password" autocomplete="off" placeholder="' + (provider && provider.hasApiKey ? esc('已配置 ' + provider.apiKeyPreview + '，留空保持不变') : 'sk-…') + '"></div>' +
      '<div class="switch-row"><div class="switch-text"><span class="switch-title">同步至其他设备</span><span class="field-hint">开启后，该供应商的 API Key 与模型配置会同步到已配对的设备。</span></div>' +
        '<input type="checkbox" class="switch" id="d-prov-sync"' + (!provider || provider.syncToDevices ? ' checked' : '') + ' aria-label="同步至其他设备"></div>' +
      (!creating ? '<div class="switch-row"><div class="switch-text"><span class="switch-title">启用该供应商</span><span class="field-hint">停用后不会在模型选择中出现。</span></div>' +
        '<input type="checkbox" class="switch" id="d-prov-enabled"' + (provider.enabled ? ' checked' : '') + ' aria-label="启用该供应商"></div>' : '') +
      (!creating ? '<div class="field-hint">供应商的模型请在列表行点击「管理模型」进行扫描、启用与连通性测试。</div>' : '<div class="field-hint">创建后可点击「管理模型」自动扫描或手动添加模型。</div>');
    var foot = '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="save-provider">' + (creating ? '创建供应商' : '保存更改') + '</button>';
    setDrawer(creating ? '添加供应商' : '编辑供应商', body, foot);
    setTimeout(function () { var input = document.getElementById('d-prov-name'); if (input) input.focus(); }, 180);
  }
  function saveProvider() {
    var name = val('d-prov-name');
    var baseUrl = val('d-prov-base');
    if (!name) { toast('请输入供应商名称', 'error'); return; }
    if (!baseUrl) { toast('请输入 Base URL', 'error'); return; }
    var payload = {
      name: name,
      protocol: val('d-prov-protocol') || 'openai',
      baseUrl: baseUrl,
      apiKey: document.getElementById('d-prov-key').value.trim(),
      syncToDevices: document.getElementById('d-prov-sync').checked
    };
    var enabledEl = document.getElementById('d-prov-enabled');
    if (enabledEl) payload.enabled = enabledEl.checked;
    var id = state.drawerData && state.drawerData.id;
    var request = id
      ? api('/api/chatnet/v1/providers/' + encodeURIComponent(id), 'PUT', payload)
      : api('/api/chatnet/v1/providers', 'POST', payload);
    request.then(function () {
      toast(id ? '供应商已更新' : '供应商已创建');
      closeDrawer();
      return refreshProviders().then(function () { return refresh(); });
    }).catch(function (err) { toast(err.message, 'error'); });
  }

  /* ---- Model drawer (scan, manual add, enable toggle, connectivity test) ---- */
  function manageModelsProvider() {
    return (state.providers || []).filter(function (p) { return p.id === state.modelProviderId; })[0] || null;
  }
  function openModelsDrawer(providerId) {
    var provider = (state.providers || []).filter(function (p) { return p.id === providerId; })[0];
    if (!provider) { toast('找不到该供应商', 'error'); return; }
    state.drawer = 'models';
    state.modelProviderId = providerId;
    state.modelSearch = '';
    state.modelTestResults = {};
    state.drawerData = { providerId: providerId };
    var body =
      '<div class="muted small">供应商：<strong>' + esc(provider.name) + '</strong> · ' + esc(PROTOCOL_LABELS[provider.protocol] || provider.protocol) + ' · <span class="mono">' + esc(provider.baseUrl) + '</span></div>' +
      '<div class="model-toolbar">' +
        '<button type="button" class="btn btn-primary" id="scan-models-btn" data-model-action="scan-models">自动扫描模型</button>' +
        '<input type="search" id="model-search" placeholder="搜索模型 ID 或显示名称" aria-label="搜索模型">' +
        '<button type="button" class="btn" data-model-action="toggle-manual">手动添加模型</button>' +
      '</div>' +
      '<div id="model-scan-banner" class="scan-banner hidden"></div>' +
      '<div id="model-manual" class="manual-box hidden">' +
        '<div class="row-2">' +
          '<div class="field"><label for="d-model-id">模型 ID</label><input id="d-model-id" placeholder="gpt-4o-mini"></div>' +
          '<div class="field"><label for="d-model-name">显示名称</label><input id="d-model-name" placeholder="GPT-4o mini"></div>' +
        '</div>' +
        '<div class="row-2">' +
          '<div class="field"><label for="d-model-ctx">上下文长度</label><input id="d-model-ctx" type="number" min="0" placeholder="128000"></div>' +
          '<div class="field"><label for="d-model-temp">Temperature</label><input id="d-model-temp" type="number" min="0" max="2" step="0.1" value="0.7"></div>' +
        '</div>' +
        '<div style="display:flex;justify-content:flex-end"><button type="button" class="btn btn-primary btn-small" data-model-action="add-manual">添加模型</button></div>' +
      '</div>' +
      '<div id="model-manager-list"></div>';
    var foot = '<button type="button" class="btn" data-drawer-action="close">关闭</button>';
    setDrawer('管理模型', body, foot, true);
    renderModelManagerList();
  }
  function renderModelManagerList() {
    var host = document.getElementById('model-manager-list');
    if (!host) return;
    var provider = manageModelsProvider();
    var models = (provider && provider.models) || [];
    var query = (state.modelSearch || '').trim().toLowerCase();
    var filtered = models.filter(function (m) {
      if (!query) return true;
      return String(m.modelId || '').toLowerCase().indexOf(query) >= 0 || String(m.displayName || '').toLowerCase().indexOf(query) >= 0;
    });
    if (!filtered.length) {
      host.innerHTML = '<div class="empty">' + (models.length ? '没有匹配的模型。' : '暂无模型，点击「自动扫描模型」或「手动添加模型」。') + '</div>';
      return;
    }
    host.innerHTML = filtered.map(function (m) {
      var tested = state.modelTestResults[m.id] || '';
      return '<div class="model-row" data-model-row="' + esc(m.id) + '">' +
        '<input type="checkbox" class="switch" data-toggle-model="' + esc(m.id) + '"' + (m.enabled ? ' checked' : '') + ' title="' + (m.enabled ? '已启用，点击停用' : '已停用，点击启用') + '" aria-label="启用模型 ' + esc(m.displayName || m.modelId) + '">' +
        '<div class="model-row-main">' +
          '<div class="model-row-id">' + esc(m.modelId) + '</div>' +
          '<div class="model-row-sub">' + esc(m.displayName || m.modelId) + ' · ' + (m.enabled ? '<span style="color:#107c10;font-weight:600">已启用</span>' : '已停用') + '</div>' +
        '</div>' +
        '<div class="model-row-actions">' +
          '<span data-test-slot="' + esc(m.id) + '">' + tested + '</span>' +
          '<button type="button" class="btn btn-small" data-test-model="' + esc(m.id) + '">测试连通性</button>' +
          '<button type="button" class="btn btn-small btn-danger" data-delete-managed-model="' + esc(m.id) + '">删除</button>' +
        '</div>' +
      '</div>';
    }).join('');
  }
  function applyModelUpdate(model) {
    (state.providers || []).forEach(function (p) {
      (p.models || []).forEach(function (m, index) { if (m.id === model.id) p.models[index] = model; });
    });
    if (state.tab === 'providers') renderProviders();
    renderModelManagerList();
  }
  function toggleModelEnabled(modelRowId, enabled, checkbox) {
    api('/api/chatnet/v1/models/' + encodeURIComponent(modelRowId), 'PUT', { enabled: enabled }).then(function (model) {
      applyModelUpdate(model);
      toast(enabled ? '模型已启用' : '模型已停用');
    }).catch(function (err) {
      if (checkbox) checkbox.checked = !enabled;
      toast(err.message, 'error');
    });
  }
  function scanModels() {
    var provider = manageModelsProvider();
    if (!provider) return;
    var btn = document.getElementById('scan-models-btn');
    var banner = document.getElementById('model-scan-banner');
    if (btn) { btn.disabled = true; btn.innerHTML = '<span class="spinner"></span>正在扫描…'; }
    if (banner) { banner.className = 'scan-banner'; banner.textContent = '正在连接供应商并获取模型列表…'; }
    api('/api/chatnet/v1/providers/' + encodeURIComponent(provider.id) + '/scan-models', 'POST', {}).then(function (res) {
      if (btn) { btn.disabled = false; btn.textContent = '自动扫描模型'; }
      var message = '扫描完成：发现 ' + res.scannedCount + ' 个模型，新增 ' + res.addedCount + ' 个';
      if (res.addedCount > 0) message += '；超过 5 个时新模型默认停用，请按需手动启用';
      if (banner) { banner.className = 'scan-banner ok'; banner.textContent = message; }
      provider.models = res.models || [];
      if (state.tab === 'providers') renderProviders();
      renderModelManagerList();
      toast('模型扫描完成');
    }).catch(function (err) {
      if (btn) { btn.disabled = false; btn.textContent = '自动扫描模型'; }
      if (banner) { banner.className = 'scan-banner error'; banner.textContent = '扫描失败：' + err.message; }
      toast(err.message, 'error');
    });
  }
  function testManagedModel(modelRowId) {
    var provider = manageModelsProvider();
    var model = ((provider && provider.models) || []).filter(function (m) { return m.id === modelRowId; })[0];
    if (!provider || !model) return;
    var setSlot = function (html) {
      state.modelTestResults[modelRowId] = html;
      Array.prototype.forEach.call(document.querySelectorAll('[data-test-slot]'), function (slot) {
        if (slot.getAttribute('data-test-slot') === modelRowId) slot.innerHTML = html;
      });
    };
    setSlot('<span class="badge info">测试中…</span>');
    api('/api/chatnet/v1/providers/' + encodeURIComponent(provider.id) + '/test-model', 'POST', { modelId: model.modelId }).then(function (res) {
      if (res.ok) {
        setSlot('<span class="badge ok" title="' + esc(res.message || '') + '">连通 · ' + esc(res.latencyMs) + 'ms</span>');
      } else {
        var detail = String(res.message || '未知错误');
        var short = detail.length > 36 ? detail.slice(0, 36) + '…' : detail;
        setSlot('<span class="badge danger" title="' + esc(detail) + '">失败 · ' + esc(short) + '</span>');
      }
    }).catch(function (err) {
      setSlot('<span class="badge danger" title="' + esc(err.message) + '">失败 · ' + esc(err.message.length > 36 ? err.message.slice(0, 36) + '…' : err.message) + '</span>');
    });
  }
  function deleteManagedModel(modelRowId) {
    if (!window.confirm('确定删除该模型吗？')) return;
    var provider = manageModelsProvider();
    var model = ((provider && provider.models) || []).filter(function (m) { return m.id === modelRowId; })[0];
    api('/api/chatnet/v1/models/' + encodeURIComponent(modelRowId), 'DELETE').then(function () {
      delete state.modelTestResults[modelRowId];
      toast('模型已删除');
      return refreshProviders().then(renderModelManagerList);
    }).catch(function (err) { toast(err.message, 'error'); });
  }
  function addManualModel() {
    var provider = manageModelsProvider();
    if (!provider) return;
    var modelId = val('d-model-id');
    if (!modelId) { toast('请输入模型 ID', 'error'); return; }
    var ctx = val('d-model-ctx');
    var payload = {
      modelId: modelId,
      displayName: val('d-model-name'),
      contextLength: ctx ? Number(ctx) : null,
      temperature: Number(val('d-model-temp') || '0.7')
    };
    api('/api/chatnet/v1/providers/' + encodeURIComponent(provider.id) + '/models', 'POST', payload).then(function () {
      toast('模型已添加');
      var idInput = document.getElementById('d-model-id');
      var nameInput = document.getElementById('d-model-name');
      var ctxInput = document.getElementById('d-model-ctx');
      if (idInput) idInput.value = '';
      if (nameInput) nameInput.value = '';
      if (ctxInput) ctxInput.value = '';
      return refreshProviders().then(renderModelManagerList);
    }).catch(function (err) { toast(err.message, 'error'); });
  }

  function renderInviteInto(host, invite) {
    if (!host) return;
    var seconds = Math.max(0, Math.round((invite.expiresAtMs - Date.now()) / 1000));
    host.innerHTML = '<div class="invite-qr">' + invite.qrSvg + '</div>' +
      '<div class="invite-main"><div class="muted small">' + (invite.kind === 'hub' ? '中心配对码' : '设备邀请码') + ' · ' + seconds + ' 秒内有效</div>' +
      '<div class="invite-code">' + esc(invite.code) + '</div>' +
      '<div class="muted small">在 ' + esc(CHAT_PRODUCT) + ' 中扫描二维码，或输入此配对码完成配对。</div></div>';
  }
  function loadInvite(kind) {
    api('/api/chatnet/v1/invites', 'POST', { kind: kind }).then(function (invite) {
      if (state.drawerData) state.drawerData.invite = invite;
      var host = document.getElementById('drawer-invite');
      renderInviteInto(host, invite);
      if (state.inviteTimer) clearInterval(state.inviteTimer);
      state.inviteTimer = setInterval(function () {
        var panel = document.getElementById('drawer-invite');
        if (!panel || !state.drawerData || !state.drawerData.invite) {
          clearInterval(state.inviteTimer);
          return;
        }
        if (state.drawerData.invite.expiresAtMs <= Date.now()) {
          panel.innerHTML = '<div class="empty">邀请码已过期，请点击「重新生成」。</div>';
          clearInterval(state.inviteTimer);
          return;
        }
        renderInviteInto(panel, state.drawerData.invite);
      }, 1000);
    }).catch(function (err) {
      var host = document.getElementById('drawer-invite');
      if (host) host.innerHTML = '<div class="empty">' + esc(err.message) + '</div>';
    });
  }
  function openInviteDrawer(kind) {
    state.drawer = 'invite';
    state.drawerData = { kind: kind };
    var title = kind === 'hub' ? '配对中枢' : '添加设备';
    var body = '<div id="drawer-invite" class="invite-panel"><div class="empty">正在生成邀请码…</div></div>';
    var foot = '<button type="button" class="btn" data-drawer-action="close">关闭</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="regenerate-invite">重新生成</button>';
    setDrawer(title, body, foot);
    loadInvite(kind);
  }

  function hubDrawerBody() {
    var mode = state.drawerData.mode;
    var seg = '<div class="segmented" role="tablist">' +
      '<button type="button" class="seg-btn' + (mode === 'pair' ? ' active' : '') + '" data-hub-mode="pair">配对远程中心</button>' +
      '<button type="button" class="seg-btn' + (mode === 'invite' ? ' active' : '') + '" data-hub-mode="invite">生成配对码</button>' +
      '</div>';
    if (mode === 'invite') {
      return seg + '<div id="drawer-invite" class="invite-panel"><div class="empty">正在生成配对码…</div></div>';
    }
    var port = state.status ? state.status.port : 9501;
    return seg +
      '<div class="field"><label for="d-hub-ip">IP 地址</label><input id="d-hub-ip" placeholder="192.168.1.20"></div>' +
      '<div class="field"><label for="d-hub-port">端口</label><input id="d-hub-port" type="number" min="1" max="65535" value="' + esc(port) + '"></div>' +
      '<div class="field"><label for="d-hub-code">配对码</label><input id="d-hub-code" placeholder="XXX-XXX"></div>';
  }
  function hubDrawerFoot() {
    if (state.drawerData.mode === 'invite') {
      return '<button type="button" class="btn" data-drawer-action="close">关闭</button>' +
        '<button type="button" class="btn btn-primary" data-drawer-action="regenerate-invite-hub">重新生成</button>';
    }
    return '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="pair-hub">配对中心</button>';
  }
  function renderHubDrawerMode() {
    document.getElementById('drawer-body').innerHTML = hubDrawerBody();
    document.getElementById('drawer-foot').innerHTML = hubDrawerFoot();
    if (state.drawerData.mode === 'invite') {
      loadInvite('hub');
    } else {
      if (state.inviteTimer) { clearInterval(state.inviteTimer); state.inviteTimer = null; }
      setTimeout(function () { var input = document.getElementById('d-hub-ip'); if (input) input.focus(); }, 180);
    }
  }
  function openHubDrawer() {
    state.drawer = 'hub';
    state.drawerData = { mode: 'pair' };
    setDrawer('配对中枢', hubDrawerBody(), hubDrawerFoot());
    setTimeout(function () { var input = document.getElementById('d-hub-ip'); if (input) input.focus(); }, 180);
  }
  function submitPairHub() {
    var ip = val('d-hub-ip');
    var code = val('d-hub-code');
    var port = Number(val('d-hub-port'));
    if (!ip) { toast('请输入中心 IP 地址', 'error'); return; }
    if (!code) { toast('请输入配对码', 'error'); return; }
    api('/api/chatnet/v1/hubs/pair', 'POST', { ip: ip, port: port, code: code }).then(function (peer) {
      toast('已配对中心：' + peer.name);
      closeDrawer();
      return refresh();
    }).catch(function (err) { toast(err.message, 'error'); });
  }

  function openDiffDrawer(version) {
    state.drawer = 'diff';
    state.drawerData = { versionId: version.versionId };
    var body = '<div class="muted small">' + esc(version.agentName) + ' · ' + formatTime(version.createdAtMs) + '</div>' +
      '<div class="diff-grid">' +
        '<div><div class="diff-label">本地内容</div><pre class="diff-pre">' + esc(version.localContent || '（空）') + '</pre></div>' +
        '<div><div class="diff-label">远端内容</div><pre class="diff-pre">' + esc(version.remoteContent || '（空）') + '</pre></div>' +
      '</div>';
    var foot = '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
      '<button type="button" class="btn" data-drawer-action="resolve-local">保留本地</button>' +
      '<button type="button" class="btn" data-drawer-action="resolve-remote">采用远端</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="resolve-ai">AI 合并</button>';
    setDrawer('查看差异', body, foot);
  }
  function resolveConflict(strategy) {
    if (!state.drawerData) return;
    api('/api/chatnet/v1/versions/resolve', 'POST', { versionId: state.drawerData.versionId, strategy: strategy })
      .then(function () {
        toast('冲突已解决，并已追加新版本');
        closeDrawer();
        return refresh();
      })
      .catch(function (err) { toast(err.message, 'error'); });
  }

  document.getElementById('drawer-foot').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-drawer-action]');
    if (!btn) return;
    var action = btn.getAttribute('data-drawer-action');
    if (action === 'close') closeDrawer();
    else if (action === 'save-agent') saveAgent();
    else if (action === 'save-provider') saveProvider();
    else if (action === 'save-memory') saveMemoryDrawer();
    else if (action === 'save-regex') saveRegexDrawer();
    else if (action === 'regenerate-invite') loadInvite(state.drawerData.kind);
    else if (action === 'regenerate-invite-hub') loadInvite('hub');
    else if (action === 'pair-hub') submitPairHub();
    else if (action.indexOf('resolve-') === 0) resolveConflict(action.slice(8));
  });
  document.getElementById('drawer-body').addEventListener('click', function (ev) {
    if (!state.drawerData) return;
    var hubBtn = ev.target.closest('[data-hub-mode]');
    if (hubBtn) {
      state.drawerData.mode = hubBtn.getAttribute('data-hub-mode');
      renderHubDrawerMode();
      return;
    }
    var avatarBtn = ev.target.closest('[data-avatar-mode]');
    if (avatarBtn && state.drawer === 'agent') {
      setAvatarMode(avatarBtn.getAttribute('data-avatar-mode'));
      return;
    }
    var modelActionBtn = ev.target.closest('[data-model-action]');
    if (modelActionBtn) {
      var modelAction = modelActionBtn.getAttribute('data-model-action');
      if (modelAction === 'scan-models') { scanModels(); return; }
      if (modelAction === 'toggle-manual') {
        var manual = document.getElementById('model-manual');
        if (manual) manual.classList.toggle('hidden');
        return;
      }
      if (modelAction === 'add-manual') { addManualModel(); return; }
    }
    var testModelBtn = ev.target.closest('[data-test-model]');
    if (testModelBtn) { testManagedModel(testModelBtn.getAttribute('data-test-model')); return; }
    var deleteManagedBtn = ev.target.closest('[data-delete-managed-model]');
    if (deleteManagedBtn) { deleteManagedModel(deleteManagedBtn.getAttribute('data-delete-managed-model')); return; }
  });
  document.getElementById('drawer-body').addEventListener('input', function (ev) {
    if (!ev.target) return;
    if (ev.target.id === 'model-search') {
      state.modelSearch = ev.target.value;
      renderModelManagerList();
      return;
    }
    if (ev.target.id === 'd-regex-pattern') { validateRegexPattern(); }
  });
  document.getElementById('drawer-body').addEventListener('change', function (ev) {
    if (!ev.target) return;
    var toggleModel = ev.target.closest('[data-toggle-model]');
    if (toggleModel) {
      toggleModelEnabled(toggleModel.getAttribute('data-toggle-model'), toggleModel.checked, toggleModel);
      return;
    }
    if (ev.target.id !== 'd-avatar-file') return;
    var file = ev.target.files && ev.target.files[0];
    if (!file) return;
    if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) {
      toast('仅支持 PNG、JPEG、WebP、GIF 图片', 'error');
      ev.target.value = '';
      return;
    }
    var reader = new FileReader();
    reader.onload = function () {
      if (state.drawer !== 'agent' || !state.drawerData) return;
      state.drawerData.avatarDataUrl = String(reader.result || '');
      var preview = document.getElementById('d-avatar-preview');
      if (preview) preview.innerHTML = '<img class="avatar avatar-lg avatar-img" src="' + esc(state.drawerData.avatarDataUrl) + '" alt="">';
    };
    reader.readAsDataURL(file);
  });

  /* ---- Dedicated full-page agent editor sub-page (7 sections) ---- */
  var EDITOR_SECTIONS = [
    { id: 'basic', label: '基础设置' },
    { id: 'character', label: '角色设计' },
    { id: 'prompt', label: '提示词' },
    { id: 'memory', label: '记忆' },
    { id: 'tools', label: '本地工具' },
    { id: 'custom', label: '自定义请求' },
    { id: 'regex', label: '正则替换' }
  ];
  var EDITOR_VARIABLES = [
    { key: '{cur_date}', warn: true, tip: '动态日期：每次请求都会变化，可能导致提示词缓存失效。' },
    { key: '{cur_time}', warn: true, tip: '动态时间：每次请求都会变化，可能导致提示词缓存失效。' },
    { key: '{cur_datetime}', warn: true, tip: '动态日期时间：每次请求都会变化，可能导致提示词缓存失效。' },
    { key: '{model_id}', warn: false, tip: '当前使用的模型 ID' },
    { key: '{model_name}', warn: false, tip: '当前使用的模型显示名称' },
    { key: '{locale}', warn: false, tip: '当前界面语言' },
    { key: '{timezone}', warn: false, tip: '当前时区' },
    { key: '{system_version}', warn: false, tip: '系统版本' },
    { key: '{device_info}', warn: false, tip: '设备信息' },
    { key: '{battery_level}', warn: false, tip: '电池电量' },
    { key: '{nickname}', warn: false, tip: '用户昵称' },
    { key: '{assistant_name}', warn: false, tip: '助手名称' }
  ];
  var REASONING_LABELS = { off: '关闭', low: '低', medium: '中', high: '高', max: '极限' };
  var REGEX_SCOPE_LABELS = { user: '用户', assistant: '助手', both: '全部' };
  var REGEX_MODE_LABELS = { visual_only: '仅视觉', replace_only: '仅替换', both: '全部' };

  function normalizeAgentConfig(raw) {
    raw = raw || {};
    var basic = raw.basic || {};
    var character = raw.character || {};
    var prompt = raw.prompt || {};
    var memory = raw.memory || {};
    var tools = raw.localTools || {};
    var custom = raw.customRequest || {};
    var regex = raw.regex || {};
    function num(value, fallback) { return typeof value === 'number' && isFinite(value) ? value : fallback; }
    return {
      basic: {
        temperature: num(basic.temperature, 0.7),
        topP: num(basic.topP, 1.0),
        topE: typeof basic.topE === 'number' ? basic.topE : null,
        contextCount: typeof basic.contextCount === 'number' ? basic.contextCount : null,
        reasoningEffort: basic.reasoningEffort || 'off',
        maxTokens: typeof basic.maxTokens === 'number' ? basic.maxTokens : null,
        stream: basic.stream !== false,
        chatBackgroundLandscape: basic.chatBackgroundLandscape || null,
        chatBackgroundPortrait: basic.chatBackgroundPortrait || null
      },
      character: {
        basicSetting: character.basicSetting || '',
        appearanceText: character.appearanceText || '',
        appearanceImages: Array.isArray(character.appearanceImages) ? character.appearanceImages.slice() : [],
        personality: character.personality || '',
        speechStyle: character.speechStyle || '',
        exampleDialogues: character.exampleDialogues || '',
        relationships: Array.isArray(character.relationships) ? character.relationships.map(function (r) {
          return { id: r.id || uid(), targetName: r.targetName || '', affix: r.affix || '', description: r.description || '' };
        }) : []
      },
      prompt: { systemPrompt: prompt.systemPrompt || '', injectDatetime: !!prompt.injectDatetime },
      memory: {
        enabled: !!memory.enabled,
        extractModelId: memory.extractModelId || '',
        maxMemories: num(memory.maxMemories, 20) > 0 ? num(memory.maxMemories, 20) : 20,
        extractPrompt: memory.extractPrompt || ''
      },
      localTools: {
        calculator: !!tools.calculator,
        askUser: !!tools.askUser,
        queryLocation: !!tools.queryLocation,
        queryTime: !!tools.queryTime,
        queryClipboard: !!tools.queryClipboard
      },
      customRequest: { extraBodyJson: custom.extraBodyJson || '', extraHeadersJson: custom.extraHeadersJson || '' },
      regex: {
        enabled: !!regex.enabled,
        rules: Array.isArray(regex.rules) ? regex.rules.map(function (r) {
          return {
            id: r.id || uid(),
            name: r.name || '',
            pattern: r.pattern || '',
            replacement: r.replacement || '',
            scope: r.scope || 'both',
            mode: r.mode || 'visual_only',
            enabled: r.enabled !== false
          };
        }) : []
      }
    };
  }

  function variableBarHtml() {
    return '<div class="var-bar">' + EDITOR_VARIABLES.map(function (v) {
      return '<button type="button" class="var-chip' + (v.warn ? ' warn' : '') + '" data-insert-var="' + esc(v.key) + '" title="' + esc(v.tip) + '">' + esc(v.key) + (v.warn ? ' ⚠️' : '') + '</button>';
    }).join('') + '</div>' +
      '<div class="field-hint">点击变量可插入到最近聚焦的文本框光标处；带 ⚠️ 的动态时间变量每次请求都会变化，可能导致提示词缓存失效。</div>';
  }
  function numberField(id, label, value, min, max, step, hint) {
    return '<div class="field"><label for="' + id + '">' + esc(label) + '</label>' +
      '<input id="' + id + '" type="number"' + (min !== '' ? ' min="' + min + '"' : '') + (max !== '' ? ' max="' + max + '"' : '') + ' step="' + step + '" value="' + esc(value) + '">' +
      (hint ? '<div class="field-hint">' + esc(hint) + '</div>' : '') + '</div>';
  }
  function editorModelOptions(selectedProviderId, selectedModelId) {
    var html = '<option value="">未选择模型</option>';
    (state.providers || []).forEach(function (p) {
      if (!p.enabled && p.id !== selectedProviderId) return;
      (p.models || []).forEach(function (m) {
        var isSelected = p.id === selectedProviderId && m.id === selectedModelId;
        if (!m.enabled && !isSelected) return;
        var value = p.id + '|' + m.id;
        var label = p.name + ' · ' + (m.displayName || m.modelId) + (m.enabled ? '' : '（已停用）');
        html += '<option value="' + esc(value) + '"' + (isSelected ? ' selected' : '') + '>' + esc(label) + '</option>';
      });
    });
    return html;
  }
  function allEnabledModelOptions(selectedRowId) {
    var html = '<option value="">使用当前聊天模型</option>';
    (state.providers || []).forEach(function (p) {
      if (!p.enabled) return;
      (p.models || []).forEach(function (m) {
        if (!m.enabled) return;
        html += '<option value="' + esc(m.id) + '"' + (m.id === selectedRowId ? ' selected' : '') + '>' + esc(p.name + ' · ' + (m.displayName || m.modelId)) + '</option>';
      });
    });
    return html;
  }
  function backgroundCardHtml(kind, label, url) {
    var has = !!url;
    return '<div class="bg-card" data-bg-card="' + kind + '">' +
      '<div class="bg-preview" data-bg-preview="' + kind + '">' + (has ? '<img src="' + esc(url) + '" alt="">' : '未设置') + '</div>' +
      '<div class="bg-info"><strong>' + esc(label) + '</strong>' +
        '<span class="field-hint" data-bg-label="' + kind + '">' + (has ? esc(url) : '未设置背景图片') + '</span>' +
        '<div class="bg-actions">' +
          '<label class="btn btn-small" style="cursor:pointer">上传图片<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" data-bg-upload="' + kind + '" style="display:none"></label>' +
          '<button type="button" class="btn btn-small" data-bg-clear="' + kind + '"' + (has ? '' : ' disabled') + '>清除</button>' +
        '</div>' +
      '</div></div>';
  }

  function basicSectionHtml() {
    var cfg = state.editor.config.basic;
    var agent = state.editor.agent;
    var unlimited = cfg.contextCount == null;
    var reasoning = ['off', 'low', 'medium', 'high', 'max'].map(function (key) {
      return '<option value="' + key + '"' + (cfg.reasoningEffort === key ? ' selected' : '') + '>' + esc(REASONING_LABELS[key]) + '</option>';
    }).join('');
    return '<h2>基础设置</h2>' +
      '<div class="field"><label for="ed-model">聊天模型</label><select id="ed-model">' + editorModelOptions(agent.providerId || '', agent.modelId || '') + '</select>' +
        '<div class="field-hint">仅显示已启用的供应商与模型；可在「模型供应商」的「管理模型」中启用或停用模型。</div></div>' +
      '<div class="row-2">' +
        numberField('ed-temperature', '温度', cfg.temperature, '0', '2', '0.1', '数值越高，回复越有创造性。') +
        numberField('ed-topP', 'Top P', cfg.topP, '0', '1', '0.05', '核采样阈值。') +
      '</div>' +
      '<div class="row-2">' +
        numberField('ed-topE', 'Top E', cfg.topE == null ? '' : cfg.topE, '0', '1', '0.05', '留空表示不设置。') +
        '<div class="field"><label for="ed-contextCount">上下文数量</label>' +
          '<div style="display:flex;align-items:center;gap:10px">' +
            '<input id="ed-contextCount" type="number" min="0" step="1" placeholder="不限" value="' + (unlimited ? '' : esc(cfg.contextCount)) + '"' + (unlimited ? ' disabled' : '') + '>' +
            '<label style="display:inline-flex;align-items:center;gap:8px;white-space:nowrap;font-size:13px;font-weight:600"><input type="checkbox" class="switch" id="ed-unlimited"' + (unlimited ? ' checked' : '') + ' aria-label="上下文数量不限"> 不限</label>' +
          '</div>' +
          '<div class="field-hint">携带的历史消息条数；开启「不限」表示携带全部上下文。</div></div>' +
      '</div>' +
      '<div class="row-2">' +
        '<div class="field"><label for="ed-reasoning">思考强度</label><select id="ed-reasoning">' + reasoning + '</select>' +
          '<div class="field-hint">控制模型的推理/思考深度（需模型支持）。</div></div>' +
        numberField('ed-maxTokens', '最大 Token', cfg.maxTokens == null ? '' : cfg.maxTokens, '0', '', '1', '留空表示由模型默认决定。') +
      '</div>' +
      '<div class="switch-row"><div class="switch-text"><span class="switch-title">流式输出</span><span class="field-hint">回复内容逐字显示。</span></div>' +
        '<input type="checkbox" class="switch" id="ed-stream"' + (cfg.stream ? ' checked' : '') + ' aria-label="流式输出"></div>' +
      '<h3>聊天背景</h3>' +
      backgroundCardHtml('landscape', '横屏背景', cfg.chatBackgroundLandscape) +
      backgroundCardHtml('portrait', '竖屏背景', cfg.chatBackgroundPortrait);
  }
  function characterSectionHtml() {
    var c = state.editor.config.character;
    return '<h2>角色设计</h2>' +
      '<div class="field"><label>可用变量</label>' + variableBarHtml() + '</div>' +
      '<div class="field"><label for="ed-basicSetting">角色基础设定</label><textarea id="ed-basicSetting" class="var-target" rows="4" placeholder="角色的身份、背景与基本设定…">' + esc(c.basicSetting) + '</textarea></div>' +
      '<div class="field"><label for="ed-appearanceText">外观设计</label><textarea id="ed-appearanceText" class="var-target" rows="3" placeholder="发色、瞳色、服装等外观描述…">' + esc(c.appearanceText) + '</textarea></div>' +
      '<div class="field"><label>外观图片</label><div id="ed-appearance-gallery" class="gallery"></div>' +
        '<div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">' +
          '<label class="btn btn-small" style="cursor:pointer">上传图片<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" multiple id="ed-appearance-upload" style="display:none"></label>' +
          '<span class="field-hint">可上传多张图片，用于后续图像生成。</span>' +
        '</div></div>' +
      '<div class="field"><label for="ed-personality">性格设计</label><textarea id="ed-personality" class="var-target" rows="3" placeholder="角色的性格特点…">' + esc(c.personality) + '</textarea></div>' +
      '<div class="field"><label for="ed-speechStyle">语言风格</label><textarea id="ed-speechStyle" class="var-target" rows="3" placeholder="说话的语气与用词习惯…">' + esc(c.speechStyle) + '</textarea></div>' +
      '<div class="field"><label for="ed-exampleDialogues">示例对话</label><textarea id="ed-exampleDialogues" class="var-target" rows="5" placeholder="用户：…&#10;角色：…">' + esc(c.exampleDialogues) + '</textarea></div>' +
      '<div class="field"><label>关系画像</label><div id="ed-relationships" class="list"></div>' +
        '<div><button type="button" class="btn btn-small" data-editor-action="add-relationship">＋ 添加关系</button></div>' +
        '<div class="field-hint">支持自定义词缀关系，例如「青梅竹马」「搭档」「导师」，也可填写任意自定义词缀。</div></div>';
  }
  function promptSectionHtml() {
    var p = state.editor.config.prompt;
    return '<h2>提示词</h2>' +
      '<div class="field"><label>可用变量</label>' + variableBarHtml() + '</div>' +
      '<div class="field"><label for="ed-systemPrompt">系统提示词</label><textarea id="ed-systemPrompt" class="var-target" rows="14" placeholder="描述这个智能体的角色与行为…">' + esc(p.systemPrompt) + '</textarea></div>' +
      '<div class="switch-row"><div class="switch-text"><span class="switch-title">注入日期和时间</span><span class="field-hint">发送请求时自动把当前日期时间附加到系统提示词末尾；动态时间可能导致提示词缓存失效。</span></div>' +
        '<input type="checkbox" class="switch" id="ed-injectDatetime"' + (p.injectDatetime ? ' checked' : '') + ' aria-label="注入日期和时间"></div>';
  }
  function memorySectionHtml() {
    var m = state.editor.config.memory;
    return '<h2>记忆</h2>' +
      '<div class="switch-row"><div class="switch-text"><span class="switch-title">启用记忆</span><span class="field-hint">开启后，智能体会在对话中提取并保存长期记忆。</span></div>' +
        '<input type="checkbox" class="switch" id="ed-memoryEnabled"' + (m.enabled ? ' checked' : '') + ' aria-label="启用记忆"></div>' +
      '<div class="row-2">' +
        '<div class="field"><label for="ed-extractModel">记忆提取模型</label><select id="ed-extractModel">' + allEnabledModelOptions(m.extractModelId) + '</select>' +
          '<div class="field-hint">用于从对话中提取记忆的模型。</div></div>' +
        '<div class="field"><label for="ed-maxMemories">最大记忆数量</label><input id="ed-maxMemories" type="number" min="1" max="500" step="1" value="' + esc(m.maxMemories) + '">' +
          '<div class="field-hint">超出数量后会优先淘汰重要性较低的记忆。</div></div>' +
      '</div>' +
      '<div class="field"><label for="ed-extractPrompt">记忆提取提示词</label><textarea id="ed-extractPrompt" rows="4" placeholder="指示模型如何从对话中总结长期记忆…">' + esc(m.extractPrompt) + '</textarea></div>' +
      '<div class="field"><label>已存储的记忆</label><div id="ed-memory-list" class="list"></div>' +
        '<div><button type="button" class="btn btn-small" data-editor-action="add-memory">＋ 添加记忆</button></div></div>';
  }
  function toolSwitchHtml(id, key, title, hint) {
    var tools = state.editor.config.localTools;
    return '<div class="switch-row"><div class="switch-text"><span class="switch-title">' + esc(title) + '</span><span class="field-hint">' + esc(hint) + '</span></div>' +
      '<input type="checkbox" class="switch" id="' + id + '" data-tool="' + key + '"' + (tools[key] ? ' checked' : '') + ' aria-label="' + esc(title) + '"></div>';
  }
  function toolsSectionHtml() {
    return '<h2>本地工具</h2>' +
      toolSwitchHtml('ed-tool-calculator', 'calculator', '计算器', '允许模型调用本地计算器完成精确的数学运算。') +
      toolSwitchHtml('ed-tool-askUser', 'askUser', '询问用户', '模型在需要更多信息时可以向用户发起追问。') +
      toolSwitchHtml('ed-tool-queryLocation', 'queryLocation', '查询位置', '允许模型获取当前设备的粗略位置。') +
      toolSwitchHtml('ed-tool-queryTime', 'queryTime', '查询时间', '允许模型查询当前日期与时间。') +
      toolSwitchHtml('ed-tool-queryClipboard', 'queryClipboard', '查询剪贴板', '允许模型读取当前剪贴板内容。');
  }
  function customSectionHtml() {
    var c = state.editor.config.customRequest;
    return '<h2>自定义请求</h2>' +
      '<div class="field"><label for="ed-extraBodyJson">自定义请求体（JSON）</label>' +
        '<textarea id="ed-extraBodyJson" class="mono-area" rows="6" spellcheck="false" placeholder="{ &quot;top_k&quot;: 40 }">' + esc(c.extraBodyJson) + '</textarea>' +
        '<div class="json-status neutral" id="ed-extraBodyJson-status"></div>' +
        '<div class="field-hint">请求体字段会合并到发往模型供应商的 JSON 请求体中。</div></div>' +
      '<div class="field"><label for="ed-extraHeadersJson">自定义请求头（JSON）</label>' +
        '<textarea id="ed-extraHeadersJson" class="mono-area" rows="6" spellcheck="false" placeholder="{ &quot;X-Custom-Header&quot;: &quot;value&quot; }">' + esc(c.extraHeadersJson) + '</textarea>' +
        '<div class="json-status neutral" id="ed-extraHeadersJson-status"></div>' +
        '<div class="field-hint">请求头会附加到每一次模型请求中，请勿填写会导致请求失效的保留头。</div></div>';
  }
  function regexSectionHtml() {
    var r = state.editor.config.regex;
    return '<h2>正则替换</h2>' +
      '<div class="switch-row"><div class="switch-text"><span class="switch-title">启用正则替换</span><span class="field-hint">对对话消息按规则进行显示替换或实际内容替换。</span></div>' +
        '<input type="checkbox" class="switch" id="ed-regexEnabled"' + (r.enabled ? ' checked' : '') + ' aria-label="启用正则替换"></div>' +
      '<div id="ed-regex-rules" class="list"></div>' +
      '<div><button type="button" class="btn btn-small" data-editor-action="add-regex">＋ 添加正则规则</button></div>' +
      '<div class="field-hint">「仅视觉」只影响界面显示；「仅替换」会修改实际保存的文本；替换内容留空表示删除匹配内容。</div>';
  }

  function renderEditorRelationships() {
    var host = document.getElementById('ed-relationships');
    if (!host || !state.editor) return;
    var items = state.editor.config.character.relationships;
    if (!items.length) {
      host.innerHTML = '<div class="empty" style="padding:12px">暂无关系画像，点击「添加关系」创建。</div>';
      return;
    }
    host.innerHTML = items.map(function (item, index) {
      return '<div class="relationship-row" data-rel-index="' + index + '">' +
        '<div class="rel-head"><span class="muted small">关系 ' + (index + 1) + '</span>' +
          '<button type="button" class="btn btn-small btn-danger" data-editor-action="remove-relationship" data-rel-index="' + index + '">删除</button></div>' +
        '<div class="field"><label>对象名称</label><input data-rel-field="targetName" value="' + esc(item.targetName) + '" placeholder="例如：小明"></div>' +
        '<div class="field"><label>关系词缀</label><input data-rel-field="affix" value="' + esc(item.affix) + '" placeholder="例如：青梅竹马 / 「搭档」"></div>' +
        '<div class="field" style="grid-column:1/-1"><label>关系描述</label><textarea data-rel-field="description" rows="2" placeholder="描述与角色的关系与互动方式…">' + esc(item.description) + '</textarea></div>' +
        '</div>';
    }).join('');
  }
  function collectEditorRelationships() {
    if (!state.editor) return;
    var items = state.editor.config.character.relationships;
    Array.prototype.forEach.call(document.querySelectorAll('#ed-relationships .relationship-row'), function (row) {
      var index = Number(row.getAttribute('data-rel-index'));
      if (!items[index]) return;
      Array.prototype.forEach.call(row.querySelectorAll('[data-rel-field]'), function (field) {
        items[index][field.getAttribute('data-rel-field')] = field.value;
      });
    });
  }
  function renderEditorAppearanceGallery() {
    var host = document.getElementById('ed-appearance-gallery');
    if (!host || !state.editor) return;
    var images = state.editor.config.character.appearanceImages;
    if (!images.length) {
      host.innerHTML = '<span class="field-hint">暂无外观图片。</span>';
      return;
    }
    host.innerHTML = images.map(function (url, index) {
      return '<div class="gallery-item"><img src="' + esc(url) + '" alt="">' +
        '<button type="button" class="gallery-remove" data-remove-appearance="' + index + '" title="移除图片" aria-label="移除图片">✕</button></div>';
    }).join('');
  }
  function renderEditorMemories() {
    var host = document.getElementById('ed-memory-list');
    if (!host || !state.editor) return;
    var memories = state.editor.memories || [];
    if (!memories.length) {
      host.innerHTML = '<div class="empty" style="padding:12px">暂无记忆内容。</div>';
      return;
    }
    host.innerHTML = memories.map(function (mem) {
      return '<div class="list-row"><div class="list-main"><div class="list-title">' + esc(mem.content) + '</div>' +
        '<div class="muted small">' + esc(mem.category || 'general') + ' · 重要性 ' + esc(mem.importance) + ' · ' + formatTime(mem.createdAtMs) + '</div></div>' +
        '<button type="button" class="btn btn-small btn-danger" data-delete-memory="' + esc(mem.id) + '">删除</button></div>';
    }).join('');
  }
  function renderEditorRegexRules() {
    var host = document.getElementById('ed-regex-rules');
    if (!host || !state.editor) return;
    var rules = state.editor.config.regex.rules;
    if (!rules.length) {
      host.innerHTML = '<div class="empty" style="padding:12px">暂无正则规则，点击「添加正则规则」创建。</div>';
      return;
    }
    host.innerHTML = rules.map(function (rule, index) {
      var replacement = rule.replacement ? ('替换为：' + esc(rule.replacement)) : '删除匹配内容';
      var scope = REGEX_SCOPE_LABELS[rule.scope] || rule.scope;
      var mode = REGEX_MODE_LABELS[rule.mode] || rule.mode;
      return '<div class="regex-rule" data-regex-index="' + index + '">' +
        '<input type="checkbox" class="switch" data-toggle-regex="' + index + '"' + (rule.enabled ? ' checked' : '') + ' title="启用或停用该规则" aria-label="启用正则规则">' +
        '<div class="regex-rule-main">' +
          '<div class="list-title">' + esc(rule.name || '未命名规则') + ' <span class="badge info">' + esc(scope) + '</span> <span class="badge ai">' + esc(mode) + '</span></div>' +
          '<div class="regex-pattern">' + esc(rule.pattern) + '</div>' +
          '<div class="regex-replacement">' + replacement + '</div>' +
        '</div>' +
        '<div class="list-actions">' +
          '<button type="button" class="btn btn-small" data-edit-regex="' + index + '">编辑</button>' +
          '<button type="button" class="btn btn-small btn-danger" data-delete-regex="' + index + '">删除</button>' +
        '</div></div>';
    }).join('');
  }
  function validateJsonField(id) {
    var el = document.getElementById(id);
    var status = document.getElementById(id + '-status');
    if (!el || !status) return true;
    var raw = el.value.trim();
    if (!raw) {
      status.className = 'json-status neutral';
      status.textContent = '未填写（不发送自定义内容）';
      return true;
    }
    try {
      var parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        status.className = 'json-status error';
        status.textContent = 'JSON 无效：需要是一个 JSON 对象';
        return false;
      }
      status.className = 'json-status ok';
      status.textContent = 'JSON 有效';
      return true;
    } catch (err) {
      status.className = 'json-status error';
      status.textContent = 'JSON 无效：' + err.message;
      return false;
    }
  }
  function validateRegexPattern() {
    var input = document.getElementById('d-regex-pattern');
    var status = document.getElementById('d-regex-pattern-status');
    if (!input || !status) return true;
    var pattern = input.value;
    if (!pattern) { status.textContent = ''; return false; }
    try {
      new RegExp(pattern);
      status.textContent = '正则表达式有效';
      status.style.color = '#107c10';
      return true;
    } catch (err) {
      status.textContent = '正则表达式无效：' + err.message;
      status.style.color = '#C50F1F';
      return false;
    }
  }

  function insertVariable(key) {
    if (!state.editor) return;
    var target = state.editor.lastTextarea;
    if (!target || !document.body.contains(target)) {
      target = document.querySelector('.editor-section.active textarea');
    }
    if (!target) { toast('请先点击要插入变量的文本框', 'error'); return; }
    var start = target.selectionStart == null ? target.value.length : target.selectionStart;
    var end = target.selectionEnd == null ? target.value.length : target.selectionEnd;
    target.value = target.value.slice(0, start) + key + target.value.slice(end);
    target.focus();
    target.selectionStart = target.selectionEnd = start + key.length;
  }

  function renderEditorShell() {
    var ed = state.editor;
    if (!ed) return;
    var agent = ed.agent;
    document.getElementById('editor-identity').innerHTML =
      agentAvatarHtml(agent) +
      '<div class="editor-identity-text"><div class="editor-name">' + esc(agent.name) + '</div>' +
      '<div class="editor-uuid">UUID ' + esc(agent.uuid) + '</div></div>';
    document.getElementById('editor-nav').innerHTML = EDITOR_SECTIONS.map(function (s) {
      return '<button type="button" class="editor-nav-item" data-editor-section="' + s.id + '">' + esc(s.label) + '</button>';
    }).join('');
    document.getElementById('editor-main').innerHTML =
      '<section class="editor-section" data-editor-panel="basic">' + basicSectionHtml() + '</section>' +
      '<section class="editor-section" data-editor-panel="character">' + characterSectionHtml() + '</section>' +
      '<section class="editor-section" data-editor-panel="prompt">' + promptSectionHtml() + '</section>' +
      '<section class="editor-section" data-editor-panel="memory">' + memorySectionHtml() + '</section>' +
      '<section class="editor-section" data-editor-panel="tools">' + toolsSectionHtml() + '</section>' +
      '<section class="editor-section" data-editor-panel="custom">' + customSectionHtml() + '</section>' +
      '<section class="editor-section" data-editor-panel="regex">' + regexSectionHtml() + '</section>';
    renderEditorRelationships();
    renderEditorAppearanceGallery();
    renderEditorMemories();
    renderEditorRegexRules();
    validateJsonField('ed-extraBodyJson');
    validateJsonField('ed-extraHeadersJson');
  }
  function selectEditorSection(id) {
    if (!state.editor) return;
    state.editor.section = id;
    Array.prototype.forEach.call(document.querySelectorAll('#editor-nav [data-editor-section]'), function (btn) {
      btn.classList.toggle('active', btn.getAttribute('data-editor-section') === id);
    });
    Array.prototype.forEach.call(document.querySelectorAll('#editor-main [data-editor-panel]'), function (panel) {
      panel.classList.toggle('active', panel.getAttribute('data-editor-panel') === id);
    });
    var main = document.getElementById('editor-main');
    if (main) main.scrollTop = 0;
  }
  function openAgentEditor(uuid) {
    if (!uuid) return;
    var agent = ((state.status && state.status.agents) || []).filter(function (a) { return a.uuid === uuid; })[0];
    if (!agent) { toast('找不到该智能体', 'error'); return; }
    Promise.all([
      api('/api/chatnet/v1/agents/' + encodeURIComponent(uuid) + '/config'),
      api('/api/chatnet/v1/agents/' + encodeURIComponent(uuid) + '/memories')
    ]).then(function (results) {
      state.editor = {
        uuid: uuid,
        agent: agent,
        config: normalizeAgentConfig(results[0]),
        memories: results[1] || [],
        section: 'basic',
        lastTextarea: null
      };
      renderEditorShell();
      var page = document.getElementById('agent-editor-page');
      page.classList.add('open');
      page.setAttribute('aria-hidden', 'false');
      selectEditorSection('basic');
    }).catch(function (err) { toast(err.message, 'error'); });
  }
  function closeAgentEditor() {
    var page = document.getElementById('agent-editor-page');
    page.classList.remove('open');
    page.setAttribute('aria-hidden', 'true');
    state.editor = null;
  }
  function collectEditorConfig() {
    var ed = state.editor;
    if (!ed) return null;
    var cfg = ed.config;
    collectEditorRelationships();
    cfg.basic.temperature = Number(val('ed-temperature') || '0.7');
    cfg.basic.topP = Number(val('ed-topP') || '1');
    cfg.basic.topE = val('ed-topE') === '' ? null : Number(val('ed-topE'));
    var unlimitedEl = document.getElementById('ed-unlimited');
    var unlimited = unlimitedEl ? unlimitedEl.checked : true;
    cfg.basic.contextCount = unlimited || val('ed-contextCount') === '' ? null : Number(val('ed-contextCount'));
    cfg.basic.reasoningEffort = val('ed-reasoning') || 'off';
    cfg.basic.maxTokens = val('ed-maxTokens') === '' ? null : Number(val('ed-maxTokens'));
    cfg.basic.stream = document.getElementById('ed-stream').checked;
    cfg.character.basicSetting = document.getElementById('ed-basicSetting').value;
    cfg.character.appearanceText = document.getElementById('ed-appearanceText').value;
    cfg.character.personality = document.getElementById('ed-personality').value;
    cfg.character.speechStyle = document.getElementById('ed-speechStyle').value;
    cfg.character.exampleDialogues = document.getElementById('ed-exampleDialogues').value;
    cfg.prompt.systemPrompt = document.getElementById('ed-systemPrompt').value;
    cfg.prompt.injectDatetime = document.getElementById('ed-injectDatetime').checked;
    cfg.memory.enabled = document.getElementById('ed-memoryEnabled').checked;
    cfg.memory.extractModelId = val('ed-extractModel');
    cfg.memory.maxMemories = Number(val('ed-maxMemories') || '20');
    cfg.memory.extractPrompt = document.getElementById('ed-extractPrompt').value;
    Array.prototype.forEach.call(document.querySelectorAll('#editor-main [data-tool]'), function (el) {
      cfg.localTools[el.getAttribute('data-tool')] = el.checked;
    });
    cfg.customRequest.extraBodyJson = document.getElementById('ed-extraBodyJson').value.trim();
    cfg.customRequest.extraHeadersJson = document.getElementById('ed-extraHeadersJson').value.trim();
    cfg.regex.enabled = document.getElementById('ed-regexEnabled').checked;
    return cfg;
  }
  function saveAgentEditor() {
    var ed = state.editor;
    if (!ed) return;
    if (!validateJsonField('ed-extraBodyJson')) { selectEditorSection('custom'); toast('自定义请求体不是有效的 JSON 对象', 'error'); return; }
    if (!validateJsonField('ed-extraHeadersJson')) { selectEditorSection('custom'); toast('自定义请求头不是有效的 JSON 对象', 'error'); return; }
    var cfg = collectEditorConfig();
    var saveBtn = document.getElementById('editor-save');
    saveBtn.disabled = true;
    var modelValue = val('ed-model');
    var providerId = '', modelId = '', modelName = '';
    if (modelValue) {
      var parts = modelValue.split('|');
      providerId = parts[0];
      modelId = parts[1];
      (state.providers || []).forEach(function (p) {
        (p.models || []).forEach(function (m) { if (m.id === modelId) modelName = m.modelId; });
      });
    }
    var agentPayload = { uuid: ed.uuid, name: ed.agent.name, providerId: providerId, modelId: modelId, modelName: modelName };
    var modelChanged = providerId !== (ed.agent.providerId || '') || modelId !== (ed.agent.modelId || '');
    var requests = [
      api('/api/chatnet/v1/agents/' + encodeURIComponent(ed.uuid) + '/config', 'PUT', cfg)
    ];
    if (modelChanged) requests.push(api('/api/chatnet/v1/agents', 'PUT', agentPayload));
    Promise.all(requests).then(function () {
      saveBtn.disabled = false;
      toast('设置已保存');
      return refresh();
    }).catch(function (err) {
      saveBtn.disabled = false;
      toast(err.message, 'error');
    });
  }
  function uploadAssetFile(kind, file) {
    return new Promise(function (resolve, reject) {
      var reader = new FileReader();
      reader.onload = function () {
        api('/api/chatnet/v1/assets/' + kind, 'POST', { dataUrl: String(reader.result || '') })
          .then(function (res) { resolve(res.url); })
          .catch(reject);
      };
      reader.onerror = function () { reject(new Error('读取图片失败')); };
      reader.readAsDataURL(file);
    });
  }
  function setEditorBackground(kind, url) {
    if (!state.editor) return;
    if (kind === 'landscape') state.editor.config.basic.chatBackgroundLandscape = url;
    else state.editor.config.basic.chatBackgroundPortrait = url;
    var card = document.querySelector('[data-bg-card="' + kind + '"]');
    if (!card) return;
    var preview = card.querySelector('[data-bg-preview]');
    var label = card.querySelector('[data-bg-label]');
    var clearBtn = card.querySelector('[data-bg-clear]');
    if (preview) preview.innerHTML = url ? '<img src="' + esc(url) + '" alt="">' : '未设置';
    if (label) label.textContent = url || '未设置背景图片';
    if (clearBtn) clearBtn.disabled = !url;
  }
  function openMemoryDrawer() {
    if (!state.editor) return;
    state.drawer = 'memory';
    state.drawerData = { uuid: state.editor.uuid };
    var body = '<div class="field"><label for="d-memory-content">记忆内容</label><textarea id="d-memory-content" rows="4" placeholder="例如：用户喜欢喝乌龙茶。"></textarea></div>' +
      '<div class="row-2">' +
        '<div class="field"><label for="d-memory-category">分类</label><input id="d-memory-category" placeholder="general" value="general"></div>' +
        '<div class="field"><label for="d-memory-importance">重要性（1-5）</label><select id="d-memory-importance">' +
          [1, 2, 3, 4, 5].map(function (n) { return '<option value="' + n + '"' + (n === 3 ? ' selected' : '') + '>' + n + '</option>'; }).join('') +
        '</select></div>' +
      '</div>';
    var foot = '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="save-memory">保存记忆</button>';
    setDrawer('添加记忆', body, foot);
    setTimeout(function () { var el = document.getElementById('d-memory-content'); if (el) el.focus(); }, 180);
  }
  function saveMemoryDrawer() {
    if (!state.editor) return;
    var content = val('d-memory-content');
    if (!content) { toast('请输入记忆内容', 'error'); return; }
    var payload = {
      content: content,
      category: val('d-memory-category') || 'general',
      importance: Number(val('d-memory-importance') || '3')
    };
    api('/api/chatnet/v1/agents/' + encodeURIComponent(state.editor.uuid) + '/memories', 'POST', payload).then(function (memory) {
      state.editor.memories.push(memory);
      renderEditorMemories();
      closeDrawer();
      toast('记忆已添加');
    }).catch(function (err) { toast(err.message, 'error'); });
  }
  function deleteEditorMemory(id) {
    if (!state.editor) return;
    if (!window.confirm('确定删除这条记忆吗？')) return;
    api('/api/chatnet/v1/memories/' + encodeURIComponent(id), 'DELETE').then(function () {
      state.editor.memories = state.editor.memories.filter(function (mem) { return mem.id !== id; });
      renderEditorMemories();
      toast('记忆已删除');
    }).catch(function (err) { toast(err.message, 'error'); });
  }
  function openRegexDrawer(index) {
    if (!state.editor) return;
    var editing = typeof index === 'number' && index >= 0;
    var rule = editing
      ? state.editor.config.regex.rules[index]
      : { id: uid(), name: '', pattern: '', replacement: '', scope: 'both', mode: 'visual_only', enabled: true };
    state.drawer = 'regex';
    state.drawerData = { index: editing ? index : -1, rule: rule };
    var scopeOptions = ['user', 'assistant', 'both'].map(function (k) {
      return '<option value="' + k + '"' + (rule.scope === k ? ' selected' : '') + '>' + REGEX_SCOPE_LABELS[k] + '</option>';
    }).join('');
    var modeOptions = ['visual_only', 'replace_only', 'both'].map(function (k) {
      return '<option value="' + k + '"' + (rule.mode === k ? ' selected' : '') + '>' + REGEX_MODE_LABELS[k] + '</option>';
    }).join('');
    var body =
      '<div class="field"><label for="d-regex-name">规则名称</label><input id="d-regex-name" maxlength="60" placeholder="例如：隐藏思考过程" value="' + esc(rule.name) + '"></div>' +
      '<div class="field"><label for="d-regex-pattern">匹配模式（正则表达式）</label><input id="d-regex-pattern" class="mono" spellcheck="false" placeholder="例如：&lt;think&gt;[\\s\\S]*?&lt;/think&gt;" value="' + esc(rule.pattern) + '"><div class="field-hint" id="d-regex-pattern-status"></div></div>' +
      '<div class="field"><label for="d-regex-replacement">替换内容</label><input id="d-regex-replacement" class="mono" spellcheck="false" placeholder="留空表示删除匹配内容" value="' + esc(rule.replacement) + '"><div class="field-hint">留空表示删除匹配内容；支持 $1、$2 等捕获组引用。</div></div>' +
      '<div class="row-2">' +
        '<div class="field"><label for="d-regex-scope">作用范围</label><select id="d-regex-scope">' + scopeOptions + '</select></div>' +
        '<div class="field"><label for="d-regex-mode">应用方式</label><select id="d-regex-mode">' + modeOptions + '</select></div>' +
      '</div>' +
      '<div class="switch-row"><div class="switch-text"><span class="switch-title">启用规则</span><span class="field-hint">停用后不会参与任何替换。</span></div>' +
        '<input type="checkbox" class="switch" id="d-regex-enabled"' + (rule.enabled ? ' checked' : '') + ' aria-label="启用规则"></div>';
    var foot = '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="save-regex">' + (editing ? '保存规则' : '添加规则') + '</button>';
    setDrawer(editing ? '编辑正则规则' : '添加正则规则', body, foot);
    validateRegexPattern();
    setTimeout(function () { var el = document.getElementById('d-regex-name'); if (el) el.focus(); }, 180);
  }
  function saveRegexDrawer() {
    if (!state.editor || !state.drawerData) return;
    var pattern = val('d-regex-pattern');
    if (!pattern) { toast('请输入匹配模式', 'error'); return; }
    if (!validateRegexPattern()) { toast('正则表达式无效', 'error'); return; }
    var replacementEl = document.getElementById('d-regex-replacement');
    var rule = {
      id: state.drawerData.rule.id || uid(),
      name: val('d-regex-name') || '未命名规则',
      pattern: pattern,
      replacement: replacementEl ? replacementEl.value : '',
      scope: val('d-regex-scope') || 'both',
      mode: val('d-regex-mode') || 'visual_only',
      enabled: document.getElementById('d-regex-enabled').checked
    };
    var rules = state.editor.config.regex.rules;
    var editing = state.drawerData.index >= 0;
    if (editing) rules[state.drawerData.index] = rule;
    else rules.push(rule);
    renderEditorRegexRules();
    closeDrawer();
    toast(editing ? '正则规则已更新' : '正则规则已添加');
  }

  document.getElementById('editor-back').addEventListener('click', closeAgentEditor);
  document.getElementById('editor-save').addEventListener('click', saveAgentEditor);
  document.getElementById('editor-nav').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-editor-section]');
    if (btn) selectEditorSection(btn.getAttribute('data-editor-section'));
  });
  document.getElementById('editor-main').addEventListener('focusin', function (ev) {
    if (state.editor && ev.target && ev.target.tagName === 'TEXTAREA') state.editor.lastTextarea = ev.target;
  });
  document.getElementById('editor-main').addEventListener('click', function (ev) {
    if (!state.editor) return;
    var varBtn = ev.target.closest('[data-insert-var]');
    if (varBtn) { insertVariable(varBtn.getAttribute('data-insert-var')); return; }
    var actionBtn = ev.target.closest('[data-editor-action]');
    if (actionBtn) {
      var action = actionBtn.getAttribute('data-editor-action');
      if (action === 'add-relationship') {
        collectEditorRelationships();
        state.editor.config.character.relationships.push({ id: uid(), targetName: '', affix: '', description: '' });
        renderEditorRelationships();
        return;
      }
      if (action === 'remove-relationship') {
        collectEditorRelationships();
        state.editor.config.character.relationships.splice(Number(actionBtn.getAttribute('data-rel-index')), 1);
        renderEditorRelationships();
        return;
      }
      if (action === 'add-memory') { openMemoryDrawer(); return; }
      if (action === 'add-regex') { openRegexDrawer(-1); return; }
    }
    var removeAppearance = ev.target.closest('[data-remove-appearance]');
    if (removeAppearance) {
      state.editor.config.character.appearanceImages.splice(Number(removeAppearance.getAttribute('data-remove-appearance')), 1);
      renderEditorAppearanceGallery();
      return;
    }
    var deleteMemoryBtn = ev.target.closest('[data-delete-memory]');
    if (deleteMemoryBtn) { deleteEditorMemory(deleteMemoryBtn.getAttribute('data-delete-memory')); return; }
    var bgClear = ev.target.closest('[data-bg-clear]');
    if (bgClear) {
      setEditorBackground(bgClear.getAttribute('data-bg-clear'), null);
      toast('背景已清除');
      return;
    }
    var editRegexBtn = ev.target.closest('[data-edit-regex]');
    if (editRegexBtn) { openRegexDrawer(Number(editRegexBtn.getAttribute('data-edit-regex'))); return; }
    var deleteRegexBtn = ev.target.closest('[data-delete-regex]');
    if (deleteRegexBtn) {
      state.editor.config.regex.rules.splice(Number(deleteRegexBtn.getAttribute('data-delete-regex')), 1);
      renderEditorRegexRules();
      return;
    }
  });
  document.getElementById('editor-main').addEventListener('input', function (ev) {
    if (!ev.target) return;
    if (ev.target.id === 'ed-extraBodyJson' || ev.target.id === 'ed-extraHeadersJson') {
      validateJsonField(ev.target.id);
    }
  });
  document.getElementById('editor-main').addEventListener('change', function (ev) {
    if (!state.editor || !ev.target) return;
    var bgUpload = ev.target.closest('[data-bg-upload]');
    if (bgUpload) {
      var kind = bgUpload.getAttribute('data-bg-upload');
      var file = bgUpload.files && bgUpload.files[0];
      bgUpload.value = '';
      if (!file) return;
      if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) { toast('仅支持 PNG、JPEG、WebP、GIF 图片', 'error'); return; }
      uploadAssetFile('backgrounds', file).then(function (url) {
        if (!state.editor) return;
        setEditorBackground(kind, url);
        toast('背景图片已上传');
      }).catch(function (err) { toast(err.message, 'error'); });
      return;
    }
    if (ev.target.id === 'ed-appearance-upload') {
      var files = Array.prototype.slice.call(ev.target.files || []);
      ev.target.value = '';
      if (!files.length) return;
      var chain = Promise.resolve();
      files.forEach(function (file) {
        if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) { toast('仅支持 PNG、JPEG、WebP、GIF 图片', 'error'); return; }
        chain = chain.then(function () {
          return uploadAssetFile('appearances', file).then(function (url) {
            if (!state.editor) return;
            state.editor.config.character.appearanceImages.push(url);
            renderEditorAppearanceGallery();
          });
        }).catch(function (err) { toast(err.message, 'error'); });
      });
      chain.then(function () { if (state.editor) toast('外观图片已上传'); });
      return;
    }
    if (ev.target.id === 'ed-unlimited') {
      var contextInput = document.getElementById('ed-contextCount');
      if (contextInput) {
        contextInput.disabled = ev.target.checked;
        if (ev.target.checked) contextInput.value = '';
      }
      return;
    }
    var toggleRegex = ev.target.closest('[data-toggle-regex]');
    if (toggleRegex) {
      var index = Number(toggleRegex.getAttribute('data-toggle-regex'));
      var rule = state.editor.config.regex.rules[index];
      if (rule) rule.enabled = toggleRegex.checked;
    }
  });

  /* ---- Tabs & lists ---- */
  function renderTab() {
    if (state.tab === 'devices') renderDevices();
    else if (state.tab === 'agents') renderAgents();
    else if (state.tab === 'providers') renderProviders();
    else if (state.tab === 'data') renderVersions();
    else if (state.tab === 'hubs') renderHubs();
  }
  document.getElementById('topnav').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-tab]');
    if (!btn) return;
    state.tab = btn.getAttribute('data-tab');
    Array.prototype.forEach.call(document.querySelectorAll('.topnav-item'), function (item) {
      item.classList.toggle('active', item === btn);
    });
    Array.prototype.forEach.call(document.querySelectorAll('.tab'), function (sec) {
      sec.classList.toggle('active', sec.id === 'tab-' + state.tab);
    });
    renderTab();
  });

  document.getElementById('device-add').addEventListener('click', function () { openInviteDrawer('device'); });
  document.getElementById('agent-new').addEventListener('click', function () { openAgentDrawer(null); });
  document.getElementById('provider-new').addEventListener('click', function () { openProviderDrawer(null); });
  document.getElementById('provider-list').addEventListener('click', function (ev) {
    var manageBtn = ev.target.closest('[data-manage-models]');
    if (manageBtn) {
      openModelsDrawer(manageBtn.getAttribute('data-manage-models'));
      return;
    }
    var editBtn = ev.target.closest('[data-edit-provider]');
    if (editBtn) {
      var id = editBtn.getAttribute('data-edit-provider');
      var provider = (state.providers || []).filter(function (p) { return p.id === id; })[0];
      if (provider) openProviderDrawer(provider);
      return;
    }
    var deleteBtn = ev.target.closest('[data-delete-provider]');
    if (deleteBtn) {
      var providerId = deleteBtn.getAttribute('data-delete-provider');
      if (!window.confirm('确定删除该供应商及其全部模型吗？')) return;
      api('/api/chatnet/v1/providers/' + encodeURIComponent(providerId), 'DELETE').then(function () {
        toast('供应商已删除');
        return refreshProviders().then(function () { return refresh(); });
      }).catch(function (err) { toast(err.message, 'error'); });
      return;
    }
  });
  document.getElementById('hub-pair').addEventListener('click', openHubDrawer);
  document.getElementById('scan-hubs').addEventListener('click', function () {
    api('/api/chatnet/v1/hubs/scan', 'POST', {})
      .then(function () { toast('已扫描局域网中心'); return refresh(); })
      .catch(function (err) { toast(err.message, 'error'); });
  });

  document.getElementById('agent-list').addEventListener('click', function (ev) {
    var editBtn = ev.target.closest('[data-edit-agent]');
    if (editBtn) {
      openAgentEditor(editBtn.getAttribute('data-edit-agent'));
      return;
    }
    var releaseBtn = ev.target.closest('[data-release-agent]');
    if (releaseBtn) {
      api('/api/chatnet/v1/unlock', 'POST', { agentUuid: releaseBtn.getAttribute('data-release-agent') })
        .then(function () { toast('已释放写入锁'); return refresh(); })
        .catch(function (err) { toast(err.message, 'error'); });
    }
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
    var version = (state.status.versions || []).filter(function (v) { return v.versionId === btn.getAttribute('data-diff-version'); })[0];
    if (version) openDiffDrawer(version);
  });
  document.getElementById('hub-table').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-primary-hub]');
    if (!btn) return;
    api('/api/chatnet/v1/hubs/primary', 'POST', { hubId: btn.getAttribute('data-primary-hub') })
      .then(function () { toast('已切换主中心'); return refresh(); })
      .catch(function (err) { toast(err.message, 'error'); });
  });

  function refreshProviders() {
    return api('/api/chatnet/v1/providers').then(function (list) {
      state.providers = list || [];
      if (state.tab === 'providers') renderProviders();
    }).catch(function () {});
  }
  function refresh() {
    return api('/api/chatnet/v1/status').then(function (data) {
      state.status = data;
      renderTop();
      return refreshProviders().then(renderTab);
    }).catch(function () {
      var pill = document.getElementById('run-pill');
      pill.className = 'status-pill off';
      document.getElementById('run-pill-text').textContent = '连接中断';
    });
  }

  refresh().then(function () {
    try {
      var agentParam = new URLSearchParams(window.location.search).get('agent');
      if (agentParam) openAgentEditor(agentParam);
    } catch (e) { /* URLSearchParams unavailable: ignore deep link */ }
  });
  setInterval(refresh, 3000);
})();
</script>
</body>
</html>
"##;

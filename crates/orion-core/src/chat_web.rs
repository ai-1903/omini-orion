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
//! Offline Fluent 2 **Omini Chat web client** served on `127.0.0.1:9500`.
//!
//! This is the official live web client that dogfoods the Omini Chat Net REST
//! surface: agents come from the encrypted SQLCipher `agents` table, and
//! conversations/messages live in the `chat_*` extension tables. Every create/edit
//! form lives inside a right-side overlay drawer; the main area stays a clean
//! two-pane chat layout.

use crate::brand;

/// Renders the Omini Chat web client HTML with live console/chat links.
pub(crate) fn chat_web_html(chat_url: &str, console_url: &str) -> String {
    let brand_cfg = brand::get();
    CHAT_WEB_HTML
        .replace("{{LOGO}}", brand::logo_svg())
        .replace("{{CHAT_PRODUCT_NAME}}", &brand_cfg.omini_chat_net.chat_product_name)
        .replace("{{POWERED_BY_TEXT}}", &brand_cfg.omini_net.powered_by_text)
        .replace("{{POWERED_BY_URL}}", &brand_cfg.omini_net.powered_by_url)
        .replace("{{REPO_URL}}", &brand_cfg.product.repo_url)
        .replace("{{CHAT_URL}}", chat_url)
        .replace("{{CONSOLE_URL}}", console_url)
}

const CHAT_WEB_HTML: &str = r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{{CHAT_PRODUCT_NAME}}</title>
<style>
* { box-sizing: border-box; }
html, body { margin: 0; padding: 0; height: 100%; overflow: hidden; }
body { font-family: "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", "PingFang SC", "Hiragino Sans GB", "Helvetica Neue", Arial, sans-serif; font-size: 14px; line-height: 20px; color: #242424; background: #ffffff; display: flex; flex-direction: column; }
a { color: #0F6CBD; text-decoration: none; }
a:hover { text-decoration: underline; }
.muted { color: #616161; }
.small { font-size: 12px; line-height: 16px; }

/* Fluent 2 Microsoft Blue menu bar */
.appbar { display: flex; align-items: center; justify-content: space-between; gap: 12px; height: 48px; padding: 0 16px; background: #0F6CBD; color: #ffffff; flex: 0 0 auto; }
.appbar-left { display: flex; align-items: center; gap: 10px; min-width: 0; }
.appbar-right { display: flex; align-items: center; gap: 8px; flex: 0 0 auto; overflow-x: auto; }
.waffle { display: inline-flex; width: 20px; height: 20px; color: #ffffff; flex: 0 0 auto; }
.logo svg { height: 24px; width: auto; display: block; }
.appbar-title { font-weight: 600; font-size: 15px; white-space: nowrap; }
.appbar-btn { display: inline-flex; align-items: center; gap: 6px; padding: 5px 12px; border-radius: 4px; border: 1px solid rgba(255,255,255,0.55); color: #ffffff; font-weight: 600; font-size: 13px; white-space: nowrap; background: transparent; cursor: pointer; font-family: inherit; }
.appbar-btn:hover { background: rgba(255,255,255,0.14); text-decoration: none; }
.appbar-btn:focus-visible { outline: 2px solid #ffffff; outline-offset: 1px; }

/* Two-pane chat layout (zero page scroll) */
.chat-layout { display: flex; flex: 1; min-height: 0; height: calc(100vh - 48px); }
.sidebar { width: 280px; flex: 0 0 280px; background: #fafafa; border-right: 1px solid #e0e0e0; display: flex; flex-direction: column; min-height: 0; }
.sidebar-top { padding: 14px 12px 10px; display: flex; flex-direction: column; gap: 8px; flex: 0 0 auto; }
.sidebar-label-row { display: flex; align-items: center; justify-content: space-between; }
.sidebar-label { font-size: 12px; font-weight: 600; color: #616161; }
.link-btn { appearance: none; border: 0; background: transparent; color: #0F6CBD; font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; padding: 2px 6px; border-radius: 4px; }
.link-btn:hover { background: #ebf3fc; }
.select { font: inherit; color: #242424; background: #ffffff; border: 1px solid #d1d1d1; border-radius: 4px; padding: 6px 8px; width: 100%; }
.select:focus { outline: 2px solid #0F6CBD; outline-offset: -1px; border-color: #0F6CBD; }
.sidebar-section-title { padding: 6px 16px 4px; font-size: 12px; font-weight: 600; color: #616161; flex: 0 0 auto; }
.conversation-list { flex: 1; overflow-y: auto; padding: 2px 8px 12px; display: flex; flex-direction: column; gap: 2px; }
.conversation-item { display: flex; align-items: center; gap: 6px; padding: 8px 10px; border-radius: 4px; cursor: pointer; }
.conversation-item:hover { background: #f0f0f0; }
.conversation-item.active { background: #ebf3fc; color: #0F6CBD; }
.conversation-title { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-weight: 600; font-size: 13px; }
.conversation-time { font-size: 11px; color: #8a8a8a; flex: 0 0 auto; }
.conv-delete { appearance: none; border: 0; background: transparent; color: #a0a0a0; cursor: pointer; border-radius: 4px; width: 22px; height: 22px; line-height: 18px; flex: 0 0 auto; font-size: 12px; }
.conv-delete:hover { background: #fde7e9; color: #C50F1F; }
.conversation-empty { padding: 12px 8px; color: #616161; font-size: 12px; }
.sidebar-foot { padding: 10px 14px; border-top: 1px solid #e0e0e0; color: #616161; font-size: 11px; flex: 0 0 auto; }
.sidebar-scrim { display: none; }

.chat-main { flex: 1; min-width: 0; display: flex; flex-direction: column; background: #ffffff; min-height: 0; position: relative; }
/* Active agent chat background, applied subtly behind the message stream */
.chat-bg { position: absolute; inset: 0; background-position: center; background-size: cover; background-repeat: no-repeat; opacity: 0.16; pointer-events: none; z-index: 0; transition: opacity 200ms ease; }
.chat-main > .chat-head, .chat-main > .message-stream, .chat-main > .composer { position: relative; z-index: 1; }
.chat-bg-empty { opacity: 0; }
.chat-head { display: flex; align-items: center; gap: 12px; padding: 12px 20px; border-bottom: 1px solid #e0e0e0; flex: 0 0 auto; min-height: 62px; }
.chat-head-agent { display: flex; align-items: center; gap: 10px; min-width: 0; flex: 1; }
.chat-head-text { min-width: 0; }
.chat-head-name { font-weight: 600; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.chat-head-right { display: flex; align-items: center; gap: 6px; flex: 0 0 auto; flex-wrap: wrap; justify-content: flex-end; }
.avatar { width: 36px; height: 36px; border-radius: 50%; color: #ffffff; display: flex; align-items: center; justify-content: center; font-weight: 600; flex: 0 0 36px; overflow: hidden; }
.avatar.avatar-sm { width: 28px; height: 28px; flex-basis: 28px; font-size: 12px; }
.avatar.avatar-lg { width: 64px; height: 64px; flex-basis: 64px; font-size: 22px; }
.avatar-img { object-fit: cover; background: #e0e0e0; display: block; }
.agent-select { display: flex; flex-direction: column; gap: 2px; max-height: 190px; overflow-y: auto; }
.agent-option { appearance: none; display: flex; align-items: center; gap: 8px; width: 100%; padding: 5px 8px; border-radius: 4px; border: 1px solid transparent; background: transparent; font: inherit; color: #242424; text-align: left; cursor: pointer; }
.agent-option:hover { background: #f0f0f0; }
.agent-option.active { background: #ebf3fc; border-color: #cfe1f5; color: #0F6CBD; font-weight: 600; }
.agent-option-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.agent-empty { color: #616161; font-size: 12px; padding: 6px 8px; }
.model-switch { width: auto; max-width: 240px; font-size: 12px; padding: 4px 8px; }
.provider-card { display: flex; flex-direction: column; gap: 6px; padding: 12px; border: 1px solid #e0e0e0; border-radius: 6px; background: #ffffff; }
.provider-card-head { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
.provider-card-actions { display: flex; gap: 6px; justify-content: flex-end; }
.model-chips { display: flex; flex-wrap: wrap; gap: 6px; }
.model-chip { display: inline-flex; align-items: center; gap: 4px; padding: 2px 4px 2px 10px; border-radius: 999px; background: #ebf3fc; color: #0F6CBD; font-size: 12px; font-weight: 600; }
.chip-x { appearance: none; border: 0; background: transparent; color: #0F6CBD; cursor: pointer; width: 18px; height: 18px; border-radius: 50%; font-size: 11px; line-height: 16px; padding: 0; }
.chip-x:hover { background: #cfe1f5; color: #C50F1F; }
.check-row { display: flex; align-items: center; gap: 8px; font-size: 13px; color: #424242; font-weight: 600; }
.check-row input[type="checkbox"] { width: auto; margin: 0; }
.avatar-picker-preview { display: flex; align-items: center; gap: 12px; }
.avatar-picker-preview input[type="file"] { padding: 4px; }
.segmented { display: inline-flex; background: #f0f0f0; border-radius: 6px; padding: 2px; gap: 2px; align-self: flex-start; }
.seg-btn { appearance: none; border: 0; background: transparent; font: inherit; font-weight: 600; font-size: 13px; color: #424242; padding: 5px 14px; border-radius: 4px; cursor: pointer; }
.seg-btn.active { background: #ffffff; color: #0F6CBD; box-shadow: 0 1px 2px rgba(0,0,0,0.12); }
.badge.warn { background: #fff4ce; color: #8a5300; }
.btn-danger { background: #C50F1F; border-color: #C50F1F; color: #ffffff; }
.btn-danger:hover { background: #B10E1C; border-color: #B10E1C; }
.badge { display: inline-flex; align-items: center; gap: 5px; padding: 1px 8px; border-radius: 999px; font-size: 12px; font-weight: 600; line-height: 18px; white-space: nowrap; }
.badge.info { background: #ebf3fc; color: #0F6CBD; }
.badge.ok { background: #dff6dd; color: #107c10; }
.badge .dot { width: 6px; height: 6px; border-radius: 50%; background: #54B054; }
.icon-btn { appearance: none; border: 0; background: transparent; width: 32px; height: 32px; border-radius: 4px; font-size: 16px; color: #424242; cursor: pointer; flex: 0 0 auto; }
.icon-btn:hover { background: #f0f0f0; }
.icon-btn:focus-visible { outline: 2px solid #0F6CBD; outline-offset: 1px; }
.menu-btn { display: none; }

.message-stream { flex: 1; overflow-y: auto; padding: 20px; display: flex; flex-direction: column; gap: 16px; }
.msg-row { display: flex; gap: 10px; }
.msg-row.user { flex-direction: column; align-items: flex-end; gap: 2px; }
.msg-bubble.user { background: #0F6CBD; color: #ffffff; padding: 10px 14px; border-radius: 12px 12px 4px 12px; max-width: min(680px, 82%); white-space: pre-wrap; word-break: break-word; }
.msg-row.assistant { align-items: flex-start; }
.msg-assistant { min-width: 0; max-width: min(760px, calc(100% - 44px)); display: flex; flex-direction: column; gap: 4px; }
.msg-card { background: #ffffff; border: 1px solid #e0e0e0; border-radius: 8px; padding: 12px 14px; box-shadow: 0 1px 2px rgba(0,0,0,0.04); word-break: break-word; }
.msg-meta { display: flex; align-items: center; gap: 10px; color: #616161; font-size: 12px; }
.msg-time { color: #8a8a8a; font-size: 11px; }
.copy-btn { appearance: none; border: 0; background: transparent; color: #0F6CBD; font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; padding: 1px 6px; border-radius: 4px; }
.copy-btn:hover { background: #ebf3fc; }
.code-block { margin: 8px 0; padding: 10px 12px; background: #f5f5f5; border: 1px solid #e0e0e0; border-radius: 4px; overflow-x: auto; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12px; white-space: pre; }
.inline-code { background: #f0f0f0; border-radius: 3px; padding: 0 4px; font-family: "Cascadia Mono", "SF Mono", Menlo, Consolas, monospace; font-size: 12.5px; }
.typing { color: #616161; font-size: 13px; }

.empty-state { margin: auto; display: flex; flex-direction: column; align-items: center; gap: 12px; text-align: center; max-width: 520px; padding: 16px; }
.empty-state .avatar { width: 56px; height: 56px; flex-basis: 56px; font-size: 20px; }
.empty-state h2 { margin: 0; font-size: 20px; line-height: 28px; font-weight: 600; }
.starters { display: flex; flex-direction: column; gap: 8px; width: 100%; margin-top: 4px; }
.starter { appearance: none; text-align: left; font: inherit; border: 1px solid #d1d1d1; background: #ffffff; border-radius: 6px; padding: 10px 14px; cursor: pointer; color: #242424; }
.starter:hover { background: #f5f9fe; border-color: #0F6CBD; }

.composer { display: flex; align-items: flex-end; gap: 10px; padding: 12px 20px 16px; border-top: 1px solid #e0e0e0; background: #ffffff; flex: 0 0 auto; }
.composer textarea { flex: 1; resize: none; min-height: 38px; max-height: 160px; border-radius: 6px; border: 1px solid #d1d1d1; padding: 8px 12px; font: inherit; line-height: 20px; color: #242424; background: #ffffff; }
.composer textarea:focus { outline: 2px solid #0F6CBD; outline-offset: -1px; border-color: #0F6CBD; }
.composer textarea:disabled { background: #f5f5f5; color: #8a8a8a; }

.btn { appearance: none; font: inherit; font-weight: 600; padding: 6px 14px; border-radius: 4px; border: 1px solid #d1d1d1; background: #ffffff; color: #242424; cursor: pointer; white-space: nowrap; }
.btn:hover { background: #f5f5f5; }
.btn:focus-visible { outline: 2px solid #0F6CBD; outline-offset: 1px; }
.btn:disabled { opacity: 0.5; cursor: default; }
.btn-primary { background: #0F6CBD; border-color: #0F6CBD; color: #ffffff; }
.btn-primary:hover { background: #115ea3; border-color: #115ea3; }
.btn-block { width: 100%; }
.btn-small { padding: 3px 10px; font-size: 12px; }

/* Fluent 2 overlay drawer */
.scrim { position: fixed; inset: 0; background: rgba(0,0,0,0.4); opacity: 0; pointer-events: none; transition: opacity 200ms cubic-bezier(0.1, 0.9, 0.2, 1); z-index: 40; }
.scrim.open { opacity: 1; pointer-events: auto; }
.drawer { position: fixed; top: 0; right: 0; bottom: 0; width: 440px; max-width: 100vw; background: #ffffff; box-shadow: -8px 0 24px rgba(0,0,0,0.16); display: flex; flex-direction: column; transform: translateX(100%); transition: transform 250ms cubic-bezier(0.1, 0.9, 0.2, 1), visibility 0s linear 250ms; z-index: 41; visibility: hidden; }
.drawer.open { transform: translateX(0); visibility: visible; transition: transform 250ms cubic-bezier(0.1, 0.9, 0.2, 1), visibility 0s; }
.drawer-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 16px 20px; border-bottom: 1px solid #e0e0e0; flex: 0 0 auto; }
.drawer-head h2 { margin: 0; font-size: 18px; line-height: 24px; font-weight: 600; }
.drawer-body { flex: 1; overflow-y: auto; padding: 18px 20px; display: flex; flex-direction: column; gap: 14px; }
.drawer-foot { display: flex; justify-content: flex-end; gap: 8px; padding: 14px 20px; border-top: 1px solid #e0e0e0; background: #fafafa; flex: 0 0 auto; flex-wrap: wrap; }
@media (max-width: 640px) { .drawer { width: 100vw; } }
.field { display: flex; flex-direction: column; gap: 4px; font-size: 13px; color: #424242; }
.field > label { font-weight: 600; }
.field input, .field textarea, .field select { font: inherit; color: #242424; background: #ffffff; border: 1px solid #d1d1d1; border-radius: 4px; padding: 6px 10px; width: 100%; }
.field select { height: 34px; }
.field input[type="color"] { padding: 2px; height: 34px; }
.field input[type="range"] { padding: 0; border: 0; }
.field input:focus, .field textarea:focus { outline: 2px solid #0F6CBD; outline-offset: -1px; border-color: #0F6CBD; }
.field textarea { resize: vertical; min-height: 120px; }
.row-2 { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.empty { color: #616161; padding: 24px 8px; text-align: center; }

.toast { position: fixed; right: 20px; bottom: 20px; padding: 10px 16px; border-radius: 6px; font-weight: 600; box-shadow: 0 4px 12px rgba(0,0,0,0.18); z-index: 60; }
.toast-ok { background: #0F6CBD; color: #ffffff; }
.toast-error { background: #C50F1F; color: #ffffff; }
.hidden { display: none !important; }

@media (max-width: 760px) {
  .menu-btn { display: inline-flex; }
  .sidebar { position: fixed; top: 48px; bottom: 0; left: 0; z-index: 30; transform: translateX(-100%); transition: transform 250ms cubic-bezier(0.1, 0.9, 0.2, 1); box-shadow: 4px 0 16px rgba(0,0,0,0.16); }
  .sidebar.open { transform: translateX(0); }
  .sidebar-scrim { display: block; position: fixed; top: 48px; left: 0; right: 0; bottom: 0; background: rgba(0,0,0,0.35); z-index: 29; opacity: 0; pointer-events: none; transition: opacity 200ms; }
  .sidebar-scrim.open { opacity: 1; pointer-events: auto; }
  .chat-head { padding: 10px 12px; }
  .message-stream { padding: 14px 12px; }
  .composer { padding: 10px 12px 12px; }
  .appbar-title { display: none; }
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
    <span class="appbar-title">Chat</span>
  </div>
  <div class="appbar-right">
    <button type="button" class="appbar-btn" id="open-provider">模型与供应商</button>
    <button type="button" class="appbar-btn" id="open-agent">角色设置</button>
    <a class="appbar-btn" href="{{CONSOLE_URL}}" target="_blank" rel="noreferrer">管理控制台 (:9501)</a>
  </div>
</header>

<div class="chat-layout">
  <aside class="sidebar" id="sidebar">
    <div class="sidebar-top">
      <div class="sidebar-label-row">
        <label class="sidebar-label">角色</label>
        <button type="button" class="link-btn" id="sidebar-new-agent">＋ 新建角色</button>
      </div>
      <div id="agent-select" class="agent-select" role="listbox" aria-label="选择角色"></div>
      <button type="button" class="btn btn-primary btn-block" id="new-conversation">＋ 新建对话</button>
    </div>
    <div class="sidebar-section-title">对话列表</div>
    <div id="conversation-list" class="conversation-list"></div>
    <div class="sidebar-foot">SQLCipher AES-256 加密存储 · {{POWERED_BY_TEXT}}</div>
  </aside>
  <div id="sidebar-scrim" class="sidebar-scrim"></div>

  <main class="chat-main">
    <div id="chat-bg" class="chat-bg chat-bg-empty" aria-hidden="true"></div>
    <header class="chat-head" id="chat-head"></header>
    <div class="message-stream" id="message-stream"></div>
    <form class="composer" id="composer" autocomplete="off">
      <textarea id="composer-input" rows="1" placeholder="输入消息，Enter 发送，Shift+Enter 换行"></textarea>
      <button type="submit" class="btn btn-primary composer-send" id="composer-send">发送</button>
    </form>
  </main>
</div>

<div id="drawer-scrim" class="scrim" aria-hidden="true"></div>
<aside id="drawer" class="drawer" role="dialog" aria-modal="true" aria-labelledby="drawer-title" aria-hidden="true">
  <header class="drawer-head">
    <h2 id="drawer-title"></h2>
    <button type="button" class="icon-btn" id="drawer-close" aria-label="关闭">✕</button>
  </header>
  <div class="drawer-body" id="drawer-body"></div>
  <footer class="drawer-foot" id="drawer-foot"></footer>
</aside>

<div id="toast" class="toast hidden"></div>
<script>
(function () {
  var AGENT_KEY = 'omini.chat.activeAgent';
  var CONV_KEY_PREFIX = 'omini.chat.conversation.';
  var CONSOLE_URL = '{{CONSOLE_URL}}';
  var STARTERS = [
    '帮我整理一下今天的待办事项',
    '用一个生活中的比喻解释一个概念',
    '写一段简洁的自我介绍'
  ];
  var state = {
    agents: [], activeAgentUuid: null,
    conversations: [], activeConversationId: null,
    messages: [], provider: null, sending: false,
    providers: [], selectedTarget: '',
    agentConfig: null,
    drawer: null, drawerData: null
  };

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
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
  function errText(message) {
    var text = String(message || '');
    if (/locked by/i.test(text)) return '智能体正在被其他设备写入，请稍后重试。';
    if (/not found/i.test(text)) return '目标不存在或已被删除，请刷新后重试。';
    if (/model API/i.test(text)) return '模型接口调用失败，请检查「模型与供应商」中的 Base URL、API Key 与模型名称。';
    if (/timed out|timeout/i.test(text)) return '请求超时，请检查网络与模型服务地址。';
    return text || '请求失败，请稍后重试。';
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
  function pad(n) { return n < 10 ? '0' + n : '' + n; }
  function clockTime(ms) {
    if (!ms) return '';
    var d = new Date(Number(ms));
    return pad(d.getHours()) + ':' + pad(d.getMinutes());
  }
  function listTime(ms) {
    if (!ms) return '';
    var d = new Date(Number(ms));
    var now = new Date();
    if (d.toDateString() === now.toDateString()) return clockTime(ms);
    return (d.getMonth() + 1) + '-' + d.getDate();
  }
  function avatarColor(color) {
    return /^#[0-9a-fA-F]{6}$/.test(color || '') ? color : '#0F6CBD';
  }
  function agentAvatarHtml(agent, extraClass) {
    var cls = 'avatar' + (extraClass ? ' ' + extraClass : '');
    if (agent && agent.avatarImage) {
      return '<img class="' + cls + ' avatar-img" src="' + esc(agent.avatarImage) + '" alt="">';
    }
    return '<div class="' + cls + '" style="background:' + esc(avatarColor(agent && agent.avatarColor)) + '">' + esc(agent && agent.avatarText ? agent.avatarText : '?') + '</div>';
  }
  function activeAgent() {
    return state.agents.filter(function (a) { return a.uuid === state.activeAgentUuid; })[0] || null;
  }
  function modelDisplayName(model) {
    return model.displayName || model.modelId;
  }
  function findProvider(providerId) {
    return (state.providers || []).filter(function (p) { return p.id === providerId; })[0] || null;
  }
  function findModel(providerId, modelId) {
    var provider = findProvider(providerId);
    if (!provider) return null;
    return (provider.models || []).filter(function (m) { return m.id === modelId; })[0] || null;
  }

  /* ---- Active agent extended config: chat background + visual regex ---- */
  function applyChatBackground() {
    var layer = document.getElementById('chat-bg');
    if (!layer) return;
    var basic = state.agentConfig && state.agentConfig.basic ? state.agentConfig.basic : null;
    var landscape = window.innerWidth >= window.innerHeight;
    var url = null;
    if (basic) {
      url = landscape ? basic.chatBackgroundLandscape : basic.chatBackgroundPortrait;
      if (!url) url = landscape ? basic.chatBackgroundPortrait : basic.chatBackgroundLandscape;
    }
    if (url) {
      layer.style.backgroundImage = 'url("' + String(url).replace(/"/g, '%22') + '")';
      layer.classList.remove('chat-bg-empty');
    } else {
      layer.style.backgroundImage = 'none';
      layer.classList.add('chat-bg-empty');
    }
  }
  function loadAgentConfig(agentUuid) {
    if (!agentUuid) {
      state.agentConfig = null;
      applyChatBackground();
      return Promise.resolve();
    }
    return api('/api/chat/agents/' + encodeURIComponent(agentUuid) + '/config').then(function (cfg) {
      if (state.activeAgentUuid !== agentUuid) return;
      state.agentConfig = cfg || null;
      applyChatBackground();
      if (state.messages.length) renderMessages();
    }).catch(function () {
      if (state.activeAgentUuid === agentUuid) {
        state.agentConfig = null;
        applyChatBackground();
      }
    });
  }
  function applyVisualRegex(text, role) {
    var out = String(text == null ? '' : text);
    var cfg = state.agentConfig;
    if (!cfg || !cfg.regex || !cfg.regex.enabled) return out;
    var rules = cfg.regex.rules || [];
    rules.forEach(function (rule) {
      if (!rule || !rule.enabled) return;
      if (rule.mode !== 'visual_only' && rule.mode !== 'both') return;
      if (rule.scope !== 'both' && rule.scope !== role) return;
      if (!rule.pattern) return;
      try {
        out = out.replace(new RegExp(rule.pattern, 'g'), rule.replacement == null ? '' : String(rule.replacement));
      } catch (e) { /* ignore invalid user-supplied patterns */ }
    });
    return out;
  }

  /* ---- Message formatting (safe, supports code blocks, inline code, bold) ---- */
  function formatContent(text) {
    var blocks = [];
    var escaped = esc(text || '');
    escaped = escaped.replace(/```([\w+-]*)\n?([\s\S]*?)```/g, function (_, lang, code) {
      blocks.push('<pre class="code-block"><code>' + code.replace(/\n$/, '') + '</code></pre>');
      return '\u0000BLOCK' + (blocks.length - 1) + '\u0000';
    });
    escaped = escaped.replace(/`([^`\n]+)`/g, '<code class="inline-code">$1</code>');
    escaped = escaped.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
    escaped = escaped.replace(/\n/g, '<br>');
    return escaped.replace(/\u0000BLOCK(\d+)\u0000/g, function (_, index) {
      return blocks[Number(index)] || '';
    });
  }

  /* ---- Chat head + sidebar ---- */
  function renderAgentSelect() {
    var host = document.getElementById('agent-select');
    if (!state.agents.length) {
      host.innerHTML = '<div class="agent-empty">暂无角色</div>';
      document.getElementById('new-conversation').disabled = true;
      return;
    }
    document.getElementById('new-conversation').disabled = false;
    host.innerHTML = state.agents.map(function (agent) {
      var active = agent.uuid === state.activeAgentUuid;
      return '<button type="button" class="agent-option' + (active ? ' active' : '') + '" role="option" aria-selected="' + (active ? 'true' : 'false') + '" data-agent-uuid="' + esc(agent.uuid) + '">' +
        agentAvatarHtml(agent, 'avatar-sm') +
        '<span class="agent-option-name">' + esc(agent.name) + '</span>' +
      '</button>';
    }).join('');
  }
  function activeTargetValue() {
    if (state.selectedTarget) {
      var parts = state.selectedTarget.split('|');
      if (findModel(parts[0], parts[1])) return state.selectedTarget;
    }
    var agent = activeAgent();
    if (agent && agent.providerId && agent.modelId && findModel(agent.providerId, agent.modelId)) {
      return agent.providerId + '|' + agent.modelId;
    }
    return '';
  }
  function modelTargetLabel(value) {
    if (!value) return '';
    var parts = value.split('|');
    var provider = findProvider(parts[0]);
    var model = findModel(parts[0], parts[1]);
    if (!provider || !model) return '';
    return provider.name + ' · ' + modelDisplayName(model);
  }
  function renderModelSwitch() {
    var select = document.getElementById('model-switch');
    if (!select) return;
    var current = activeTargetValue();
    var html = '';
    (state.providers || []).forEach(function (p) {
      if (!p.enabled) return;
      (p.models || []).forEach(function (m) {
        if (!m.enabled) return;
        var value = p.id + '|' + m.id;
        html += '<option value="' + esc(value) + '"' + (value === current ? ' selected' : '') + '>' +
          esc(p.name + ' · ' + modelDisplayName(m)) + '</option>';
      });
    });
    if (!html) {
      select.innerHTML = '<option value="">未配置模型</option>';
      select.disabled = true;
      return;
    }
    select.disabled = false;
    select.innerHTML = html;
    select.value = current || select.options[0].value;
  }
  function renderChatHead() {
    var head = document.getElementById('chat-head');
    var agent = activeAgent();
    var menu = '<button type="button" class="icon-btn menu-btn" id="sidebar-toggle" aria-label="打开侧栏">☰</button>';
    if (!agent) {
      head.innerHTML = menu + '<div class="chat-head-agent"><div class="chat-head-text"><div class="chat-head-name">尚未创建角色</div><div class="muted small">点击右上角「角色设置」新建一个角色</div></div></div>';
      return;
    }
    var targetLabel = modelTargetLabel(activeTargetValue()) || agent.modelName || '未设置模型';
    head.innerHTML = menu +
      '<div class="chat-head-agent">' +
        agentAvatarHtml(agent) +
        '<div class="chat-head-text">' +
          '<div class="chat-head-name">' + esc(agent.name) + '</div>' +
          '<div class="muted small">' + esc(targetLabel) + '</div>' +
        '</div>' +
      '</div>' +
      '<div class="chat-head-right">' +
        '<select id="model-switch" class="select model-switch" aria-label="切换模型"></select>' +
        '<a class="btn btn-small" href="' + esc(CONSOLE_URL + '?agent=' + encodeURIComponent(agent.uuid)) + '" target="_blank" rel="noreferrer">进入完整角色配置 (:9501)</a>' +
        '<span class="badge ok"><span class="dot"></span>SQLCipher 已加密</span>' +
      '</div>';
    renderModelSwitch();
  }
  function renderConversations() {
    var host = document.getElementById('conversation-list');
    if (!state.conversations.length) {
      host.innerHTML = '<div class="conversation-empty">暂无对话，点击「新建对话」开始。</div>';
      return;
    }
    host.innerHTML = state.conversations.map(function (conv) {
      var active = conv.id === state.activeConversationId;
      return '<div class="conversation-item' + (active ? ' active' : '') + '" data-conversation="' + esc(conv.id) + '" role="button" tabindex="0">' +
        '<span class="conversation-title">' + esc(conv.title || '新对话') + '</span>' +
        '<span class="conversation-time">' + esc(listTime(conv.updatedAtMs)) + '</span>' +
        '<button type="button" class="conv-delete" data-delete-conversation="' + esc(conv.id) + '" aria-label="删除对话" title="删除对话">✕</button>' +
      '</div>';
    }).join('');
  }
  function renderMessages() {
    var stream = document.getElementById('message-stream');
    var agent = activeAgent();
    if (!agent) {
      stream.innerHTML = '<div class="empty-state">' +
        '<h2>欢迎使用 {{CHAT_PRODUCT_NAME}}</h2>' +
        '<div class="muted">还没有可用的智能体。点击右上角「智能体设置」创建一个智能体后即可开始对话。</div>' +
      '</div>';
      return;
    }
    if (!state.messages.length) {
      var starters = STARTERS.map(function (prompt) {
        return '<button type="button" class="starter" data-starter="' + esc(prompt) + '">' + esc(prompt) + '</button>';
      }).join('');
      var welcomeText = agent.description || agent.systemPrompt || '今天想聊点什么？可以从下面的问题开始。';
      stream.innerHTML = '<div class="empty-state">' +
        agentAvatarHtml(agent, 'avatar-lg') +
        '<h2>你好，我是「' + esc(agent.name) + '」</h2>' +
        '<div class="muted">' + esc(welcomeText) + '</div>' +
        '<div class="starters">' + starters + '</div>' +
      '</div>';
      return;
    }
    var html = '';
    state.messages.forEach(function (message, index) {
      if (message.role === 'user') {
        html += '<div class="msg-row user">' +
          '<div class="msg-bubble user">' + esc(applyVisualRegex(message.content, 'user')) + '</div>' +
          '<div class="msg-time">' + esc(clockTime(message.createdAtMs)) + '</div>' +
        '</div>';
      } else {
        html += '<div class="msg-row assistant">' +
          agentAvatarHtml(agent, 'avatar-sm') +
          '<div class="msg-assistant">' +
            '<div class="msg-card">' + formatContent(applyVisualRegex(message.content, 'assistant')) + '</div>' +
            '<div class="msg-meta">' +
              (message.modelName ? '<span>' + esc(message.modelName) + '</span>' : '') +
              '<span class="msg-time">' + esc(clockTime(message.createdAtMs)) + '</span>' +
              '<button type="button" class="copy-btn" data-copy-message="' + index + '">复制</button>' +
            '</div>' +
          '</div>' +
        '</div>';
      }
    });
    if (state.sending) {
      html += '<div class="msg-row assistant"><div class="msg-assistant"><div class="msg-card typing">正在思考…</div></div></div>';
    }
    stream.innerHTML = html;
  }
  function renderComposerState() {
    var agent = activeAgent();
    var input = document.getElementById('composer-input');
    var send = document.getElementById('composer-send');
    input.disabled = !agent || state.sending;
    send.disabled = !agent || state.sending;
    if (!agent) input.placeholder = '请先创建智能体';
    else input.placeholder = '输入消息，Enter 发送，Shift+Enter 换行';
  }
  function scrollToBottom() {
    var stream = document.getElementById('message-stream');
    stream.scrollTop = stream.scrollHeight;
  }
  function closeSidebar() {
    document.getElementById('sidebar').classList.remove('open');
    document.getElementById('sidebar-scrim').classList.remove('open');
  }

  /* ---- Data loading ---- */
  function loadMessages(conversationId) {
    return api('/api/chat/conversations/' + encodeURIComponent(conversationId) + '/messages').then(function (messages) {
      if (state.activeConversationId !== conversationId) return;
      state.messages = messages || [];
      renderMessages();
      scrollToBottom();
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }
  function loadConversations(skipMessages) {
    var agentUuid = state.activeAgentUuid;
    if (!agentUuid) {
      state.conversations = [];
      state.activeConversationId = null;
      state.messages = [];
      renderConversations();
      renderMessages();
      return Promise.resolve();
    }
    return api('/api/chat/conversations?agentUuid=' + encodeURIComponent(agentUuid)).then(function (list) {
      if (state.activeAgentUuid !== agentUuid) return;
      state.conversations = list || [];
      var exists = state.conversations.some(function (c) { return c.id === state.activeConversationId; });
      if (!exists) {
        var stored = localStorage.getItem(CONV_KEY_PREFIX + agentUuid);
        var pick = state.conversations.filter(function (c) { return c.id === stored; })[0] || state.conversations[0];
        state.activeConversationId = pick ? pick.id : null;
      }
      renderConversations();
      if (state.activeConversationId) {
        if (skipMessages) {
          renderMessages();
          return;
        }
        return loadMessages(state.activeConversationId);
      }
      state.messages = [];
      renderMessages();
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }
  function loadAgents(preferredUuid) {
    return loadProviders().then(function () {
      return api('/api/chatnet/v1/agents');
    }).then(function (agents) {
      state.agents = agents || [];
      var preferred = preferredUuid || localStorage.getItem(AGENT_KEY) || state.activeAgentUuid;
      var exists = state.agents.some(function (a) { return a.uuid === preferred; });
      state.activeAgentUuid = exists ? preferred : (state.agents[0] ? state.agents[0].uuid : null);
      if (state.activeAgentUuid) localStorage.setItem(AGENT_KEY, state.activeAgentUuid);
      state.activeConversationId = null;
      state.agentConfig = null;
      applyChatBackground();
      renderAgentSelect();
      renderChatHead();
      renderComposerState();
      loadAgentConfig(state.activeAgentUuid);
      return loadConversations();
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }

  function selectAgent(uuid) {
    if (uuid === state.activeAgentUuid) return;
    state.activeAgentUuid = uuid;
    state.selectedTarget = '';
    state.activeConversationId = null;
    state.messages = [];
    state.agentConfig = null;
    applyChatBackground();
    if (uuid) localStorage.setItem(AGENT_KEY, uuid);
    renderAgentSelect();
    renderChatHead();
    renderComposerState();
    closeSidebar();
    loadAgentConfig(uuid);
    return loadConversations();
  }
  function selectConversation(id) {
    state.activeConversationId = id;
    if (state.activeAgentUuid) localStorage.setItem(CONV_KEY_PREFIX + state.activeAgentUuid, id);
    state.messages = [];
    renderConversations();
    renderMessages();
    closeSidebar();
    return loadMessages(id);
  }
  function newConversation() {
    if (!state.activeAgentUuid) { toast('请先创建智能体', 'error'); return; }
    api('/api/chat/conversations', 'POST', { agentUuid: state.activeAgentUuid, title: '新对话' }).then(function (conversation) {
      state.conversations.unshift(conversation);
      state.activeConversationId = conversation.id;
      localStorage.setItem(CONV_KEY_PREFIX + state.activeAgentUuid, conversation.id);
      state.messages = [];
      renderConversations();
      renderMessages();
      closeSidebar();
      var input = document.getElementById('composer-input');
      if (input && !input.disabled) input.focus();
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }
  function deleteConversation(id) {
    api('/api/chat/conversations/' + encodeURIComponent(id), 'DELETE').then(function () {
      state.conversations = state.conversations.filter(function (c) { return c.id !== id; });
      if (state.activeConversationId === id) {
        state.activeConversationId = state.conversations[0] ? state.conversations[0].id : null;
        if (state.activeConversationId) {
          localStorage.setItem(CONV_KEY_PREFIX + state.activeAgentUuid, state.activeConversationId);
          renderConversations();
          loadMessages(state.activeConversationId);
        } else {
          state.messages = [];
          renderConversations();
          renderMessages();
        }
      } else {
        renderConversations();
      }
      toast('对话已删除');
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }
  function ensureConversation() {
    if (state.activeConversationId) {
      var existing = state.conversations.filter(function (c) { return c.id === state.activeConversationId; })[0];
      if (existing) return Promise.resolve(existing);
    }
    return api('/api/chat/conversations', 'POST', { agentUuid: state.activeAgentUuid, title: '新对话' }).then(function (conversation) {
      state.conversations.unshift(conversation);
      state.activeConversationId = conversation.id;
      localStorage.setItem(CONV_KEY_PREFIX + state.activeAgentUuid, conversation.id);
      renderConversations();
      return conversation;
    });
  }
  function sendPayload(content) {
    var payload = { content: content };
    var target = activeTargetValue();
    if (target) {
      var parts = target.split('|');
      payload.providerId = parts[0];
      payload.modelId = parts[1];
    }
    return payload;
  }
  function sendMessage(preset) {
    var input = document.getElementById('composer-input');
    var content = (preset != null ? preset : input.value).trim();
    if (!content || state.sending) return;
    if (!state.activeAgentUuid) { toast('请先创建智能体', 'error'); return; }
    state.sending = true;
    input.value = '';
    autoGrow();
    renderComposerState();
    var conversationId = null;
    ensureConversation().then(function (conversation) {
      conversationId = conversation.id;
      var optimistic = { id: 'pending-' + Date.now(), conversationId: conversationId, role: 'user', content: content, modelName: null, createdAtMs: Date.now() };
      state.messages = state.messages.concat([optimistic]);
      renderMessages();
      scrollToBottom();
      return api('/api/chat/conversations/' + encodeURIComponent(conversationId) + '/messages', 'POST', sendPayload(content));
    }).then(function (result) {
      state.sending = false;
      state.messages = state.messages.filter(function (m) { return String(m.id).indexOf('pending-') !== 0; });
      state.messages.push(result.userMessage, result.assistantMessage);
      renderMessages();
      scrollToBottom();
      renderComposerState();
      var node = document.getElementById('composer-input');
      if (node && !node.disabled) node.focus();
      return loadConversations(true);
    }).catch(function (err) {
      state.sending = false;
      state.messages = state.messages.filter(function (m) { return String(m.id).indexOf('pending-') !== 0; });
      renderMessages();
      renderComposerState();
      toast(errText(err.message), 'error');
    });
  }

  /* ---- Right-side Fluent 2 overlay drawer ---- */
  var drawerEl = document.getElementById('drawer');
  var scrimEl = document.getElementById('drawer-scrim');
  function setDrawer(title, bodyHtml, footHtml) {
    document.getElementById('drawer-title').textContent = title;
    document.getElementById('drawer-body').innerHTML = bodyHtml;
    document.getElementById('drawer-foot').innerHTML = footHtml;
    scrimEl.classList.add('open');
    drawerEl.classList.add('open');
    drawerEl.setAttribute('aria-hidden', 'false');
  }
  function closeDrawer() {
    scrimEl.classList.remove('open');
    drawerEl.classList.remove('open');
    drawerEl.setAttribute('aria-hidden', 'true');
    state.drawer = null;
    state.drawerData = null;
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

  function loadProviders() {
    return api('/api/chat/providers').then(function (list) {
      state.providers = list || [];
      renderModelSwitch();
      renderProvidersDrawer();
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }

  var PROTOCOL_LABELS = { openai: 'OpenAI', anthropic: 'Anthropic', gemini: 'Gemini' };
  function providersListHtml() {
    if (!state.providers.length) return '<div class="empty">暂无模型供应商，点击下方「添加供应商」开始。</div>';
    return state.providers.map(function (p) {
      var models = (p.models || []).map(function (m) {
        return '<span class="model-chip">' + esc(modelDisplayName(m)) +
          ' <button type="button" class="chip-x" data-delete-model="' + esc(m.id) + '" title="删除模型" aria-label="删除模型">✕</button></span>';
      }).join('') || '<span class="muted small">尚未添加模型</span>';
      return '<div class="provider-card">' +
        '<div class="provider-card-head"><strong>' + esc(p.name) + '</strong>' +
          '<span class="badge info">' + esc(PROTOCOL_LABELS[p.protocol] || p.protocol) + '</span>' +
          (p.syncToDevices ? '<span class="badge ok">允许同步</span>' : '') +
          (p.hasApiKey ? '<span class="badge ok">' + esc(p.apiKeyPreview || '••••') + '</span>' : '<span class="badge warn">未配置 Key</span>') +
          (p.enabled ? '' : '<span class="badge">已停用</span>') +
        '</div>' +
        '<div class="muted small mono">' + esc(p.baseUrl) + '</div>' +
        '<div class="model-chips">' + models + '</div>' +
        '<div class="provider-card-actions">' +
          '<button type="button" class="btn btn-small" data-edit-provider="' + esc(p.id) + '">编辑</button>' +
          '<button type="button" class="btn btn-small btn-danger" data-delete-provider="' + esc(p.id) + '">删除</button>' +
        '</div>' +
      '</div>';
    }).join('');
  }
  function renderProvidersDrawer() {
    if (state.drawer !== 'providers') return;
    var body = document.getElementById('providers-body');
    if (body) body.innerHTML = providersListHtml();
  }
  function openProvidersDrawer() {
    state.drawer = 'providers';
    state.drawerData = null;
    setDrawer('模型与供应商', '<div id="providers-body">' + providersListHtml() + '</div>',
      '<button type="button" class="btn" data-drawer-action="close">关闭</button>' +
      '<button type="button" class="btn btn-primary" data-drawer-action="new-provider">添加供应商</button>');
  }
  function openProviderEditDrawer(provider) {
    var creating = !provider;
    state.drawer = 'provider';
    state.drawerData = { id: provider ? provider.id : null };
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
      '<label class="check-row"><input type="checkbox" id="d-prov-sync"' + (!provider || provider.syncToDevices ? ' checked' : '') + '> 允许同步至其他设备</label>' +
      (!creating ? '<label class="check-row"><input type="checkbox" id="d-prov-enabled"' + (provider.enabled ? ' checked' : '') + '> 启用该供应商</label>' : '') +
      (!creating
        ? '<div class="field"><label>模型</label><div class="model-chips" id="d-prov-models"></div></div>' +
          '<div class="row-2">' +
            '<div class="field"><label for="d-model-id">模型 ID</label><input id="d-model-id" placeholder="gpt-4o-mini"></div>' +
            '<div class="field"><label for="d-model-name">显示名称</label><input id="d-model-name" placeholder="GPT-4o mini"></div>' +
          '</div>' +
          '<div class="row-2">' +
            '<div class="field"><label for="d-model-ctx">上下文长度</label><input id="d-model-ctx" type="number" min="0" placeholder="128000"></div>' +
            '<div class="field"><label for="d-model-temp">Temperature</label><input id="d-model-temp" type="number" min="0" max="2" step="0.1" value="0.7"></div>' +
          '</div>'
        : '<div class="muted small">创建供应商后，可在同一抽屉中继续添加模型。</div>');
    var foot = '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
      (!creating ? '<button type="button" class="btn" data-drawer-action="add-model">添加模型</button>' : '') +
      '<button type="button" class="btn btn-primary" data-drawer-action="save-provider">' + (creating ? '创建供应商' : '保存更改') + '</button>';
    setDrawer(creating ? '添加供应商' : '编辑供应商', body, foot);
    if (!creating && provider) renderModelChips(provider.models || []);
    setTimeout(function () { var input = document.getElementById('d-prov-name'); if (input) input.focus(); }, 180);
  }
  function renderModelChips(models) {
    var host = document.getElementById('d-prov-models');
    if (!host) return;
    host.innerHTML = models.length ? models.map(function (m) {
      return '<span class="model-chip">' + esc(modelDisplayName(m)) +
        ' <span class="muted small">' + esc(m.modelId) + '</span>' +
        ' <button type="button" class="chip-x" data-delete-drawer-model="' + esc(m.id) + '" title="删除模型" aria-label="删除模型">✕</button></span>';
    }).join('') : '<span class="muted small">尚未添加模型</span>';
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
      ? api('/api/chat/providers/' + encodeURIComponent(id), 'PUT', payload)
      : api('/api/chat/providers', 'POST', payload);
    request.then(function (provider) {
      toast(id ? '供应商已更新' : '供应商已创建');
      return loadProviders().then(function () {
        if (id) openProvidersDrawer();
        else openProviderEditDrawer(provider);
      });
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }
  function addModelInDrawer() {
    var id = state.drawerData && state.drawerData.id;
    if (!id) return;
    var modelId = val('d-model-id');
    if (!modelId) { toast('请输入模型 ID', 'error'); return; }
    var ctx = val('d-model-ctx');
    var payload = {
      modelId: modelId,
      displayName: val('d-model-name'),
      contextLength: ctx ? Number(ctx) : null,
      temperature: Number(val('d-model-temp') || '0.7')
    };
    api('/api/chat/providers/' + encodeURIComponent(id) + '/models', 'POST', payload).then(function () {
      toast('模型已添加');
      var idInput = document.getElementById('d-model-id');
      var nameInput = document.getElementById('d-model-name');
      if (idInput) idInput.value = '';
      if (nameInput) nameInput.value = '';
      return loadProviders().then(function () {
        var provider = findProvider(id);
        renderModelChips(provider ? provider.models || [] : []);
      });
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }
  function deleteModelById(id) {
    return api('/api/chat/models/' + encodeURIComponent(id), 'DELETE').then(function () {
      toast('模型已删除');
      return loadProviders();
    });
  }

  function avatarPickerHtml(agent) {
    var image = !agent ? '' : (agent.avatarImage || '');
    var mode = image ? 'image' : 'text';
    var color = avatarColor(agent ? agent.avatarColor : '');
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
  function fillAgentModelSelect(providerId, modelId) {
    var select = document.getElementById('d-agent-model');
    if (!select) return;
    var html = '<option value="">未选择模型</option>';
    (state.providers || []).forEach(function (p) {
      (p.models || []).forEach(function (m) {
        var value = p.id + '|' + m.id;
        html += '<option value="' + esc(value) + '"' + (p.id === providerId && m.id === modelId ? ' selected' : '') + '>' +
          esc(p.name + ' · ' + modelDisplayName(m)) + '</option>';
      });
    });
    select.innerHTML = html;
  }
  function selectedAgentModel() {
    var select = document.getElementById('d-agent-model');
    var value = select ? select.value : '';
    if (!value) return { providerId: '', modelId: '', modelName: '' };
    var parts = value.split('|');
    var model = findModel(parts[0], parts[1]);
    return { providerId: parts[0], modelId: parts[1], modelName: model ? model.modelId : '' };
  }

  function openAgentDrawer(agent, forceCreate) {
    var creating = forceCreate || !agent;
    state.drawer = 'agent';
    state.drawerData = {
      uuid: creating ? null : agent.uuid,
      avatarMode: !creating && agent.avatarImage ? 'image' : 'text',
      avatarImage: !creating && agent.avatarImage ? agent.avatarImage : '',
      avatarDataUrl: ''
    };
    var body = avatarPickerHtml(creating ? null : agent) +
      '<div class="field"><label for="d-agent-name">角色名称</label><input id="d-agent-name" maxlength="60" placeholder="例如：写作助手" value="' + esc(creating ? '' : agent.name) + '"></div>' +
      '<div class="field"><label for="d-agent-desc">角色描述</label><textarea id="d-agent-desc" rows="3" placeholder="描述角色的定位与性格，例如：一位温和耐心的中文写作助手…">' + esc(creating ? '' : (agent.description || '')) + '</textarea></div>' +
      '<div class="field"><label for="d-agent-model">' + (creating ? '默认模型' : '关联模型') + '</label><select id="d-agent-model"></select>' +
        '<div class="muted small">模型来自「模型与供应商」中已配置的供应商与模型。</div></div>' +
      (creating ? '' : '<div class="field"><label for="d-agent-prompt">系统提示词（System Prompt）</label><textarea id="d-agent-prompt" rows="10" placeholder="描述这个角色的角色与行为…">' + esc(agent.systemPrompt || '') + '</textarea></div>');
    var foot = creating
      ? '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
        '<button type="button" class="btn btn-primary" data-drawer-action="save-agent">创建角色</button>'
      : '<button type="button" class="btn" data-drawer-action="close">取消</button>' +
        '<button type="button" class="btn" data-drawer-action="new-agent-mode">新建角色</button>' +
        '<button type="button" class="btn btn-primary" data-drawer-action="save-agent">保存更改</button>';
    setDrawer(creating ? '新建角色' : '角色设置', body, foot);
    fillAgentModelSelect(creating ? '' : agent.providerId, creating ? '' : agent.modelId);
    setTimeout(function () { var input = document.getElementById('d-agent-name'); if (input) input.focus(); }, 180);
  }
  function saveAgent() {
    var name = val('d-agent-name');
    if (!name) { toast('请输入角色名称', 'error'); return; }
    var mode = state.drawerData ? state.drawerData.avatarMode : 'text';
    var model = selectedAgentModel();
    var uuid = state.drawerData && state.drawerData.uuid;
    var payload = {
      name: name,
      avatarText: val('d-agent-avatar-text'),
      avatarColor: val('d-agent-avatar-color') || '#0F6CBD',
      description: val('d-agent-desc'),
      providerId: model.providerId,
      modelId: model.modelId,
      modelName: model.modelName
    };
    if (uuid) {
      var promptEl = document.getElementById('d-agent-prompt');
      payload.systemPrompt = promptEl ? promptEl.value : '';
    }
    if (mode === 'image' && state.drawerData && state.drawerData.avatarDataUrl) {
      api('/api/chatnet/v1/avatars', 'POST', { dataUrl: state.drawerData.avatarDataUrl }).then(function (res) {
        payload.avatarImage = res.avatarImage;
        return submitAgent(uuid, payload);
      }).catch(function (err) { toast(errText(err.message), 'error'); });
      return;
    }
    payload.avatarImage = mode === 'image' && state.drawerData ? (state.drawerData.avatarImage || '') : '';
    submitAgent(uuid, payload);
  }
  function submitAgent(uuid, payload) {
    var request = uuid
      ? api('/api/chatnet/v1/agents', 'PUT', Object.assign({ uuid: uuid }, payload))
      : api('/api/chatnet/v1/agents', 'POST', payload);
    request.then(function (agent) {
      toast(uuid ? '角色已更新' : '角色已创建');
      closeDrawer();
      return loadAgents(uuid ? uuid : agent.uuid);
    }).catch(function (err) { toast(errText(err.message), 'error'); });
  }

  document.getElementById('drawer-foot').addEventListener('click', function (ev) {
    var btn = ev.target.closest('[data-drawer-action]');
    if (!btn) return;
    var action = btn.getAttribute('data-drawer-action');
    if (action === 'close') closeDrawer();
    else if (action === 'save-provider') saveProvider();
    else if (action === 'add-model') addModelInDrawer();
    else if (action === 'new-provider') openProviderEditDrawer(null);
    else if (action === 'save-agent') saveAgent();
    else if (action === 'new-agent-mode') openAgentDrawer(null, true);
  });
  document.getElementById('drawer-body').addEventListener('click', function (ev) {
    if (!state.drawerData && state.drawer !== 'providers') return;
    var avatarBtn = ev.target.closest('[data-avatar-mode]');
    if (avatarBtn && state.drawer === 'agent') {
      setAvatarMode(avatarBtn.getAttribute('data-avatar-mode'));
      return;
    }
    var editProviderBtn = ev.target.closest('[data-edit-provider]');
    if (editProviderBtn) {
      var provider = findProvider(editProviderBtn.getAttribute('data-edit-provider'));
      if (provider) openProviderEditDrawer(provider);
      return;
    }
    var deleteProviderBtn = ev.target.closest('[data-delete-provider]');
    if (deleteProviderBtn) {
      var providerId = deleteProviderBtn.getAttribute('data-delete-provider');
      if (!window.confirm('确定删除该供应商及其全部模型吗？')) return;
      api('/api/chat/providers/' + encodeURIComponent(providerId), 'DELETE').then(function () {
        toast('供应商已删除');
        return loadProviders();
      }).catch(function (err) { toast(errText(err.message), 'error'); });
      return;
    }
    var deleteModelBtn = ev.target.closest('[data-delete-model]');
    if (deleteModelBtn) {
      deleteModelById(deleteModelBtn.getAttribute('data-delete-model')).catch(function (err) { toast(errText(err.message), 'error'); });
      return;
    }
    var deleteDrawerModelBtn = ev.target.closest('[data-delete-drawer-model]');
    if (deleteDrawerModelBtn && state.drawer === 'provider' && state.drawerData) {
      deleteModelById(deleteDrawerModelBtn.getAttribute('data-delete-drawer-model')).then(function () {
        var provider = findProvider(state.drawerData.id);
        renderModelChips(provider ? provider.models || [] : []);
      }).catch(function (err) { toast(errText(err.message), 'error'); });
    }
  });
  document.getElementById('drawer-body').addEventListener('change', function (ev) {
    if (!ev.target || ev.target.id !== 'd-avatar-file') return;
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

  /* ---- Composer ---- */
  var composerInput = document.getElementById('composer-input');
  function autoGrow() {
    composerInput.style.height = 'auto';
    composerInput.style.height = Math.min(composerInput.scrollHeight, 160) + 'px';
  }
  composerInput.addEventListener('input', autoGrow);
  composerInput.addEventListener('keydown', function (ev) {
    if (ev.key === 'Enter' && !ev.shiftKey && !ev.isComposing) {
      ev.preventDefault();
      sendMessage();
    }
  });
  document.getElementById('composer').addEventListener('submit', function (ev) {
    ev.preventDefault();
    sendMessage();
  });

  /* ---- Events ---- */
  document.getElementById('agent-select').addEventListener('click', function (ev) {
    var option = ev.target.closest('[data-agent-uuid]');
    if (option) selectAgent(option.getAttribute('data-agent-uuid'));
  });
  document.getElementById('new-conversation').addEventListener('click', newConversation);
  document.getElementById('sidebar-new-agent').addEventListener('click', function () { openAgentDrawer(null, true); });
  document.getElementById('open-provider').addEventListener('click', openProvidersDrawer);
  document.getElementById('open-agent').addEventListener('click', function () { openAgentDrawer(activeAgent(), false); });
  document.getElementById('sidebar-scrim').addEventListener('click', closeSidebar);
  document.getElementById('conversation-list').addEventListener('click', function (ev) {
    var deleteBtn = ev.target.closest('[data-delete-conversation]');
    if (deleteBtn) {
      ev.stopPropagation();
      deleteConversation(deleteBtn.getAttribute('data-delete-conversation'));
      return;
    }
    var item = ev.target.closest('[data-conversation]');
    if (item) selectConversation(item.getAttribute('data-conversation'));
  });
  document.getElementById('conversation-list').addEventListener('keydown', function (ev) {
    if (ev.key !== 'Enter' && ev.key !== ' ') return;
    var item = ev.target.closest('[data-conversation]');
    if (!item) return;
    ev.preventDefault();
    selectConversation(item.getAttribute('data-conversation'));
  });
  document.getElementById('message-stream').addEventListener('click', function (ev) {
    var starter = ev.target.closest('[data-starter]');
    if (starter) { sendMessage(starter.getAttribute('data-starter')); return; }
    var copyBtn = ev.target.closest('[data-copy-message]');
    if (copyBtn) {
      var message = state.messages[Number(copyBtn.getAttribute('data-copy-message'))];
      if (!message) return;
      var text = String(message.content || '');
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(function () { toast('已复制'); }).catch(function () { toast('复制失败', 'error'); });
      } else {
        var area = document.createElement('textarea');
        area.value = text;
        document.body.appendChild(area);
        area.select();
        try { document.execCommand('copy'); toast('已复制'); } catch (e) { toast('复制失败', 'error'); }
        document.body.removeChild(area);
      }
    }
  });
  document.getElementById('chat-head').addEventListener('click', function (ev) {
    if (ev.target.closest('#sidebar-toggle')) {
      document.getElementById('sidebar').classList.add('open');
      document.getElementById('sidebar-scrim').classList.add('open');
    }
  });
  document.getElementById('chat-head').addEventListener('change', function (ev) {
    if (!ev.target || ev.target.id !== 'model-switch') return;
    state.selectedTarget = ev.target.value;
    var agent = activeAgent();
    var label = modelTargetLabel(state.selectedTarget);
    if (agent && label) {
      var sub = document.querySelector('#chat-head .chat-head-text .muted');
      if (sub) sub.textContent = label;
    }
  });

  var bgResizeTimer = null;
  window.addEventListener('resize', function () {
    clearTimeout(bgResizeTimer);
    bgResizeTimer = setTimeout(applyChatBackground, 120);
  });

  loadAgents();
})();
</script>
</body>
</html>
"##;

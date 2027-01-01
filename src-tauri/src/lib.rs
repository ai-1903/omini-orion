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
//! Thin Tauri adapter: every command here delegates to `orion-core`.

mod compare_commands;
mod download_progress;
mod settings;
mod lan_workbench;

use orion_core::compare::LanShareSessionManager;

use std::path::PathBuf;
use std::sync::Arc;

use orion_core::chatnet::{
    self, ChatAgent, ChatHubPeer, ChatInvite, ChatNetStatus, ChatVersion, PendingDeleteAuth,
};
use orion_core::checksum::ChecksumResult;
use orion_core::{file_audit, rename};
use orion_core::downloader::DownloadStatus;
use orion_core::localsend::{
    self, OminiNetPeer, OminiNetSendResult, OminiNetStatus, TransferProgress,
};
use orion_core::mcp::McpStatus;
use orion_core::media::{self, ConvertImageRequest, ConvertedImageItem};
use orion_core::pack::PackMode;
use orion_core::port_guard::{self, PortEntry};
use orion_core::qrcode::QrOptions;
use orion_core::textconf::DocFormat;
use orion_core::transfer::TransferInfo;
use orion_core::unzip::{FilenameSliceRule, UnzipOutcome, UnzipScanResult};
use orion_core::{
    OrionError, Result, checksum, downloader, mcp, pack, qrcode, textconf, transfer, unzip,
};
use settings::AppSettings;
use orion_core::updater::{self, UpdateChannel, UpdateCheckResult};
use serde::Serialize;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use tauri::menu::{PredefinedMenuItem, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

/// Run a blocking core-engine task off the UI thread.
async fn run_blocking<F, T>(task: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|err| OrionError::Other(format!("background task failed: {err}")))?
}

#[derive(Debug, Clone, Serialize)]
struct PackProgressPayload {
    percent: u8,
}

#[tauri::command]
async fn pack_paths(
    app: tauri::AppHandle,
    paths: Vec<String>,
    output: String,
    mode: Option<String>,
    compression_level: Option<u32>,
) -> Result<String> {
    let mode = match mode.as_deref() {
        Some("tar") => PackMode::Tar,
        _ => PackMode::TarGz,
    };
    let compression_level = compression_level.unwrap_or(6);
    run_blocking(move || {
        let inputs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let out = pack::pack_with_options(
            &inputs,
            &PathBuf::from(output),
            mode,
            compression_level,
            |percent| {
                let _ = app.emit("pack-progress", PackProgressPayload { percent });
            },
        )?;
        Ok(out.display().to_string())
    })
    .await
}

#[tauri::command]
async fn batch_unzip(
    dir: String,
    template: String,
    start: u32,
    end: u32,
    out_root: Option<String>,
    filename_rules: Option<Vec<FilenameSliceRule>>,
) -> Result<Vec<UnzipOutcome>> {
    run_blocking(move || {
        unzip::batch_unzip(
            &PathBuf::from(dir),
            &template,
            start,
            end,
            out_root.map(PathBuf::from).as_deref(),
            filename_rules.as_deref(),
        )
    })
    .await
}

#[tauri::command]
async fn unzip_scan_dir(dir: String) -> Result<UnzipScanResult> {
    run_blocking(move || unzip::scan_dir(&PathBuf::from(dir))).await
}

#[tauri::command]
async fn port_guard_list() -> Result<Vec<PortEntry>> {
    run_blocking(port_guard::list_listening_ports).await
}

#[tauri::command]
async fn port_guard_kill(pid: u32) -> Result<()> {
    run_blocking(move || port_guard::kill_process(pid)).await
}

#[tauri::command]
async fn media_estimate_size(req: ConvertImageRequest) -> Result<u64> {
    run_blocking(move || media::estimate_converted_bytes(req)).await
}

#[tauri::command]
async fn media_convert_images(req: ConvertImageRequest) -> Result<Vec<ConvertedImageItem>> {
    run_blocking(move || media::convert_images(req)).await
}

#[tauri::command]
async fn file_checksum(path: String) -> Result<ChecksumResult> {
    run_blocking(move || checksum::compute_file(&PathBuf::from(path))).await
}

#[tauri::command]
fn textconf_format(format: String, content: String) -> Result<String> {
    textconf::format(DocFormat::from_name(&format)?, &content)
}

#[tauri::command]
fn textconf_validate(format: String, content: String) -> Result<String> {
    textconf::validate(DocFormat::from_name(&format)?, &content)
}

#[tauri::command]
fn textconf_convert(from: String, to: String, content: String) -> Result<String> {
    textconf::convert(
        DocFormat::from_name(&from)?,
        DocFormat::from_name(&to)?,
        &content,
    )
}

#[tauri::command]
fn qrcode_svg(text: String, size: Option<u32>) -> Result<String> {
    qrcode::generate_svg(&text, size)
}

#[tauri::command]
fn qrcode_generate(options: QrOptions) -> Result<String> {
    qrcode::generate_custom_svg(&options)
}

#[tauri::command]
fn mcp_status() -> McpStatus {
    mcp::status()
}

#[tauri::command]
async fn download_status(app: AppHandle) -> Result<DownloadStatus> {
    let settings = settings::load(&app);
    let status = downloader::status(&settings.downloader).await;
    let progress = downloader::compute_active_download_progress(&status.tasks);
    download_progress::update(&app, Some(progress));
    Ok(status)
}

#[tauri::command]
async fn download_start_engine(app: AppHandle) -> Result<DownloadStatus> {
    let settings = settings::load(&app);
    let status = downloader::start(&settings.downloader).await?;
    let progress = downloader::compute_active_download_progress(&status.tasks);
    download_progress::update(&app, Some(progress));
    Ok(status)
}

#[tauri::command]
async fn download_stop_engine(app: AppHandle) {
    downloader::stop().await;
    download_progress::update(&app, None);
}

#[tauri::command]
async fn download_add_uri(
    app: AppHandle,
    uris: Vec<String>,
    dir: Option<String>,
    out: Option<String>,
    headers: Option<Vec<String>>,
    user_agent: Option<String>,
    split: Option<u32>,
) -> Result<String> {
    let settings = settings::load(&app);
    let result = downloader::add_uri(uris, dir, out, headers, user_agent, split, &settings.downloader).await;
    download_progress::update(&app, None);
    result
}

#[tauri::command]
async fn download_add_torrent(
    app: AppHandle,
    torrent_path: String,
    dir: Option<String>,
) -> Result<String> {
    let settings = settings::load(&app);
    let result = downloader::add_torrent(&PathBuf::from(torrent_path), dir, &settings.downloader).await;
    download_progress::update(&app, None);
    result
}

#[tauri::command]
async fn download_pause(gid: String) -> Result<()> {
    downloader::pause(&gid).await
}

#[tauri::command]
async fn download_resume(gid: String) -> Result<()> {
    downloader::resume(&gid).await
}

#[tauri::command]
async fn download_remove(gid: String) -> Result<()> {
    downloader::remove(&gid).await
}

#[tauri::command]
async fn download_pause_all() -> Result<()> {
    downloader::pause_all().await
}

#[tauri::command]
async fn download_resume_all() -> Result<()> {
    downloader::resume_all().await
}

#[tauri::command]
async fn download_purge_stopped() -> Result<()> {
    downloader::purge_stopped().await
}

#[tauri::command]
async fn mcp_start(port: Option<u16>) -> Result<McpStatus> {
    mcp::start(port).await
}

#[tauri::command]
async fn mcp_stop() {
    mcp::stop().await
}

#[tauri::command]
fn settings_get(app: AppHandle) -> Result<AppSettings> {
    Ok(settings::load(&app))
}

#[tauri::command]
async fn settings_update(app: AppHandle, mut settings: AppSettings) -> Result<AppSettings> {
    lan_workbench::save_preferences(&app, &mut settings).await?;
    settings::set_hide_dock_in_background(settings.hide_dock_in_background);

    // Push downloader settings to a running aria2 engine (no-op when stopped).
    let _ = downloader::apply_settings(&settings.downloader).await;

    // Sync OS autostart. Failures (e.g. sandboxed or dev environments) are ignored so
    // that saving the settings itself never fails.
    let autolaunch = app.autolaunch();
    if settings.auto_start_silent {
        let _ = autolaunch.enable();
    } else {
        let _ = autolaunch.disable();
    }

    // Apply the Dock visibility change immediately if the window is hidden.
    #[cfg(target_os = "macos")]
    {
        let hidden = app
            .get_webview_window("main")
            .map(|window| !window.is_visible().unwrap_or(false))
            .unwrap_or(true);
        if hidden {
            let show_in_dock = !settings.hide_dock_in_background;
            let policy = if show_in_dock {
                tauri::ActivationPolicy::Regular
            } else {
                tauri::ActivationPolicy::Accessory
            };
            let _ = app.set_activation_policy(policy);
            if show_in_dock {
                restore_macos_dock_icon();
            }
        }
    }

    Ok(settings)
}

#[tauri::command]
fn app_commit() -> &'static str {
    updater::CURRENT_COMMIT
}

#[tauri::command]
async fn check_for_updates(channel: Option<String>) -> std::result::Result<UpdateCheckResult, String> {
    let channel = match channel.as_deref().unwrap_or("stable") {
        "stable" => UpdateChannel::Stable,
        "prerelease" => UpdateChannel::Prerelease,
        _ => return Err("更新通道无效".into()),
    };
    updater::check_for_updates(channel, &app_version(), updater::CURRENT_COMMIT).await
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Opens an `http://` or `https://` URL in the OS default browser.
#[tauri::command]
fn open_external_url(url: String) -> Result<()> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(OrionError::InvalidInput(format!(
            "unsupported URL scheme (only http/https allowed): {url}"
        )));
    }

    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("cmd")
        .args(["/C", "start", "", &url])
        .spawn();
    #[cfg(target_os = "linux")]
    let spawned = std::process::Command::new("xdg-open").arg(&url).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    let spawned: std::io::Result<std::process::Child> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "opening external URLs is not supported on this platform",
    ));

    spawned.map_err(|err| OrionError::Other(format!("cannot open external URL: {err}")))?;
    Ok(())
}

#[tauri::command]
fn transfer_start(directory: String, port: Option<u16>) -> Result<TransferInfo> {
    transfer::start(&PathBuf::from(directory), port)
}

#[tauri::command]
fn transfer_status() -> Option<TransferInfo> {
    transfer::status()
}

#[tauri::command]
fn transfer_stop() {
    transfer::stop()
}

#[tauri::command]
async fn audit_scan_duplicates(
    root_dir: PathBuf,
    min_size_bytes: Option<u64>,
) -> Result<file_audit::DuplicateScanResult> {
    run_blocking(move || file_audit::scan_duplicate_files(&root_dir, min_size_bytes.unwrap_or(1))).await
}

#[tauri::command]
async fn audit_scan_large_files(
    root_dir: PathBuf,
    min_size_mb: u64,
    limit: Option<usize>,
) -> Result<file_audit::LargeFileScanResult> {
    run_blocking(move || file_audit::scan_large_files(&root_dir, min_size_mb, limit.unwrap_or(200))).await
}

#[tauri::command]
async fn audit_delete_file(path: PathBuf) -> Result<()> {
    run_blocking(move || file_audit::delete_audit_file(&path)).await
}

#[tauri::command]
async fn batch_rename_preview(
    paths: Vec<String>,
    options: rename::RenameOptions,
) -> Result<Vec<rename::RenamePreviewItem>> {
    run_blocking(move || rename::preview_batch_rename(&paths, &options)).await
}

#[tauri::command]
async fn batch_rename_apply(pairs: Vec<rename::RenamePair>) -> Result<rename::RenameApplyResult> {
    run_blocking(move || rename::apply_batch_rename(&pairs)).await
}

#[tauri::command]
async fn omininet_status() -> OminiNetStatus {
    localsend::status().await
}

#[tauri::command]
async fn omininet_start(
    name: Option<String>,
    save_dir: Option<String>,
    port: Option<u16>,
) -> Result<OminiNetStatus> {
    localsend::start(name, save_dir, port).await
}

#[tauri::command]
async fn omininet_stop() {
    localsend::stop().await
}

#[tauri::command]
async fn omininet_set_name(name: String) -> Result<OminiNetStatus> {
    localsend::set_name(&name).await
}

#[tauri::command]
async fn omininet_scan() -> Result<Vec<OminiNetPeer>> {
    localsend::scan().await
}

#[tauri::command]
async fn omininet_send(
    peer_fingerprint: String,
    paths: Vec<String>,
) -> Result<OminiNetSendResult> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    localsend::send_files(&peer_fingerprint, &paths).await
}

#[tauri::command]
async fn omininet_respond_incoming(session_id: String, accept: bool) -> Result<()> {
    localsend::respond_incoming(&session_id, accept).await
}

// ---------------------------------------------------------------------------
// Omini Chat Net commands
// ---------------------------------------------------------------------------

#[tauri::command]
async fn chatnet_status() -> Result<ChatNetStatus> {
    Ok(chatnet::status().await)
}

#[tauri::command]
async fn chatnet_start(port: Option<u16>) -> Result<ChatNetStatus> {
    chatnet::start(port).await
}

#[tauri::command]
async fn chatnet_stop() {
    chatnet::stop().await
}

#[tauri::command]
async fn chatnet_create_invite(kind: String) -> Result<ChatInvite> {
    chatnet::create_invite(kind).await
}

#[tauri::command]
async fn chatnet_pair_hub(ip: String, port: u16, code: String) -> Result<ChatHubPeer> {
    chatnet::pair_hub(ip, port, code).await
}

#[tauri::command]
async fn chatnet_remove_device(device_id: String) -> Result<ChatNetStatus> {
    chatnet::remove_device(device_id).await
}

#[tauri::command]
async fn chatnet_create_agent(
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
    chatnet::create_agent(
        name,
        avatar_text,
        avatar_color,
        system_prompt,
        model_name,
        description,
        avatar_image,
        provider_id,
        model_id,
    )
    .await
}

#[tauri::command]
async fn chatnet_update_agent(
    uuid: String,
    name: String,
    system_prompt: String,
    model_name: String,
) -> Result<ChatAgent> {
    chatnet::update_agent(uuid, name, system_prompt, model_name).await
}

#[tauri::command]
async fn chatnet_release_lock(agent_uuid: String) -> Result<ChatNetStatus> {
    chatnet::release_lock(agent_uuid).await
}

#[tauri::command]
async fn chatnet_resolve_conflict(version_id: String, strategy: String) -> Result<ChatVersion> {
    chatnet::resolve_conflict(version_id, strategy).await
}

#[tauri::command]
async fn chatnet_set_primary_hub(hub_id: String) -> Result<ChatNetStatus> {
    chatnet::set_primary_hub(hub_id).await
}

#[tauri::command]
async fn chatnet_scan_hubs() -> Result<Vec<ChatHubPeer>> {
    chatnet::scan_hubs().await
}

#[tauri::command]
async fn chatnet_request_delete(
    agent_uuid: String,
    target_summary: String,
    requested_by: String,
) -> Result<PendingDeleteAuth> {
    chatnet::request_delete(agent_uuid, target_summary, requested_by).await
}

#[tauri::command]
async fn chatnet_respond_delete(request_id: String, approve: bool) -> Result<ChatNetStatus> {
    chatnet::respond_delete(request_id, approve).await
}

/// Opens (or focuses) the dedicated side-by-side diff window for a conflict version.
#[tauri::command]
fn chatnet_open_diff_window(app: AppHandle, version_id: String) -> Result<()> {
    let label = format!("chatnet-diff-{version_id}");
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let url = tauri::WebviewUrl::App(
        format!("index.html?window=chatnet-diff&versionId={version_id}").into(),
    );
    tauri::WebviewWindowBuilder::new(&app, &label, url)
        .title("版本冲突对比 — Omini Chat Net")
        .inner_size(960.0, 640.0)
        .min_inner_size(720.0, 480.0)
        .build()
        .map_err(|err| OrionError::Other(format!("cannot open diff window: {err}")))?;
    Ok(())
}

/// Re-applies the Omini Orion Dock icon.
///
/// Switching `NSApplication` between `Accessory` and `Regular` makes AppKit reset the
/// Dock icon of an unbundled binary (`tauri dev`) to the generic `exec` icon, so the
/// icon is set explicitly after every activation-policy switch (and once at startup).
#[cfg(target_os = "macos")]
fn restore_macos_dock_icon() {
    use objc2::AnyThread;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};

    // Static application icons (see `src-tauri/icons`), embedded at compile time.
    static ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON_PNG);
    // SAFETY: `initWithData:` is the designated initializer on the freshly allocated
    // `NSImage` instance, and we are on the main thread (checked above).
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: `setApplicationIconImage:` is a plain AppKit setter; called on the main
    // thread.
    unsafe { app.setApplicationIconImage(Some(&image)) };
}

/// Shows, unminimizes, and focuses the main window.
fn show_main_window(app: &AppHandle) {
    // Bring the app back into the Dock and foreground before showing the window.
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
        restore_macos_dock_icon();
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Formats a byte count as a short human-readable string (e.g. `1.5 MB`).
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 10.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open_item = MenuItemBuilder::with_id("tray_open", "Omini Orion")
        .build(app)?;
    let settings_item = MenuItemBuilder::with_id("tray_settings", "设置").build(app)?;
    let about_item = MenuItemBuilder::with_id("tray_about", "关于").build(app)?;
    let quit_item = MenuItemBuilder::with_id("tray_quit", "退出").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&open_item)
        .item(&settings_item)
        .item(&about_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Omini Orion")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray_open" => show_main_window(app),
            "tray_settings" => {
                show_main_window(app);
                let _ = app.emit("navigate-settings", "general");
            }
            "tray_about" => {
                show_main_window(app);
                let _ = app.emit("navigate-settings", "about");
            }
            "tray_quit" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    download_stop_engine(handle.clone()).await;
                    localsend::stop().await;
                    mcp::stop().await;
                    chatnet::stop().await;
                    transfer::stop();
                    handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

/// Builds and attaches the native OS application menu bar (macOS menu bar / Linux
/// global menu). Windows uses the tray menu only, so no menu bar is attached there.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn setup_app_menu(app: &tauri::App) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    let menu = {
        let app_submenu = SubmenuBuilder::new(app, "Omini Orion")
            .item(
                &MenuItemBuilder::with_id("menu_about", "关于 Omini Orion").build(app)?,
            )
            .separator()
            .item(
                &MenuItemBuilder::with_id("menu_settings", "设置…")
                    .accelerator("CmdOrCtrl+,")
                    .build(app)?,
            )
            .separator()
            .item(&PredefinedMenuItem::hide(app, None)?)
            .item(&PredefinedMenuItem::hide_others(app, None)?)
            .item(&PredefinedMenuItem::show_all(app, None)?)
            .separator()
            .item(&PredefinedMenuItem::quit(app, None)?)
            .build()?;

        let edit_submenu = SubmenuBuilder::new(app, "编辑")
            .item(&PredefinedMenuItem::undo(app, None)?)
            .item(&PredefinedMenuItem::redo(app, None)?)
            .separator()
            .item(&PredefinedMenuItem::cut(app, None)?)
            .item(&PredefinedMenuItem::copy(app, None)?)
            .item(&PredefinedMenuItem::paste(app, None)?)
            .item(&PredefinedMenuItem::select_all(app, None)?)
            .build()?;

        MenuBuilder::new(app)
            .item(&app_submenu)
            .item(&edit_submenu)
            .build()?
    };

    #[cfg(target_os = "linux")]
    let menu = {
        let file_submenu = SubmenuBuilder::new(app, "文件")
            .item(
                &MenuItemBuilder::with_id("menu_settings", "设置…")
                    .accelerator("CmdOrCtrl+,")
                    .build(app)?,
            )
            .item(
                &MenuItemBuilder::with_id("menu_about", "关于 Omini Orion").build(app)?,
            )
            .separator()
            .item(&PredefinedMenuItem::quit(app, None)?)
            .build()?;

        MenuBuilder::new(app).item(&file_submenu).build()?
    };

    app.set_menu(menu)?;
    app.on_menu_event(|app, event| match event.id.as_ref() {
        "menu_settings" => {
            show_main_window(app);
            let _ = app.emit("navigate-settings", "general");
        }
        "menu_about" => {
            show_main_window(app);
            let _ = app.emit("navigate-settings", "about");
        }
        _ => {}
    });
    Ok(())
}

fn setup_chatnet_delete_handler(app_handle: AppHandle) {
    chatnet::set_delete_request_handler(Arc::new(move |pending: &PendingDeleteAuth| {
        let _ = app_handle.emit("chatnet-delete-request", pending);
        let needs_notification = match app_handle.get_webview_window("main") {
            Some(window) => {
                !window.is_visible().unwrap_or(false) || !window.is_focused().unwrap_or(false)
            }
            None => true,
        };
        if needs_notification {
            let _ = app_handle
                .notification()
                .builder()
                .title("Omini Chat Net 删除授权请求")
                .body(format!(
                    "{} 请求删除智能体「{}」：{}。请打开 Omini ORION 决定是否授权。",
                    pending.requested_by, pending.agent_name, pending.target_summary
                ))
                .show();
        }
    }));
}

fn setup_progress_handler(app_handle: AppHandle) {
    localsend::set_progress_handler(Arc::new(move |progress: Option<TransferProgress>| {
        let _ = app_handle.emit("omininet-progress", progress);
    }));
}

fn setup_incoming_handler(app_handle: AppHandle) {
    localsend::set_incoming_handler(Arc::new(move |pending| {
        let _ = app_handle.emit("omininet-incoming", &pending);

        let needs_notification = match app_handle.get_webview_window("main") {
            Some(window) => {
                !window.is_visible().unwrap_or(false) || !window.is_focused().unwrap_or(false)
            }
            None => true,
        };
        if needs_notification {
            let _ = app_handle
                .notification()
                .builder()
                .title("Omini Net 收到文件传输请求")
                .body(format!(
                    "{} 请求发送 {} 个文件（{}），请打开 Omini ORION 选择接收或拒绝。",
                    pending.from_alias,
                    pending.files.len(),
                    format_bytes(pending.total_size)
                ))
                .show();
        }
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(lan_workbench::Workbench::default())
        .manage(download_progress::DownloadProgress::default())
        .manage(Arc::new(LanShareSessionManager::new()))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            setup_tray(app)?;
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            setup_app_menu(app)?;

            let handle = app.handle().clone();
            let stored_settings = settings::load(&handle);
            tauri::async_runtime::block_on(lan_workbench::initialize(&handle, &stored_settings));
            settings::set_hide_dock_in_background(stored_settings.hide_dock_in_background);

            // Closing the window keeps Omini ORION running in the system tray.
            if let Some(window) = app.get_webview_window("main") {
                let window_for_event = window.clone();
                let app_handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = window_for_event.hide();
                        // Hide from the Dock so the app lives purely in the menu bar.
                        #[cfg(target_os = "macos")]
                        if settings::hide_dock_in_background() {
                            let _ = app_handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
                        }
                        #[cfg(not(target_os = "macos"))]
                        let _ = &app_handle;
                    }
                });
            }

            // Launched at login (or otherwise) with `--silent`: start hidden in the tray.
            let launched_silently = std::env::args().any(|arg| arg == "--silent");
            if launched_silently {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
                #[cfg(target_os = "macos")]
                if settings::hide_dock_in_background() {
                    let _ = app.handle().set_activation_policy(tauri::ActivationPolicy::Accessory);
                }
            }
            // Apply the custom Dock icon on startup when the window is visible so the
            // Dock never shows the generic `exec` icon in `tauri dev`.
            #[cfg(target_os = "macos")]
            if !launched_silently {
                restore_macos_dock_icon();
            }

            if stored_settings.auto_start_omininet {
                tauri::async_runtime::spawn(async move {
                    let _ = localsend::start(None, None, None).await;
                });
            }
            if stored_settings.auto_start_mcp {
                tauri::async_runtime::spawn(async move {
                    let _ = mcp::start(None).await;
                });
            }
            if stored_settings.auto_start_chatnet {
                tauri::async_runtime::spawn(async move {
                    let _ = chatnet::start(None).await;
                });
            }

            setup_progress_handler(handle.clone());
            setup_incoming_handler(handle.clone());
            setup_chatnet_delete_handler(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            pack_paths,
            batch_unzip,
            unzip_scan_dir,
            port_guard_list,
            port_guard_kill,
            media_convert_images,
            media_estimate_size,
            lan_workbench::lan_workbench_status,
            lan_workbench::lan_workbench_apply,
            file_checksum,
            compare_commands::compare_directories,
            compare_commands::compare_file_checksums,
            compare_commands::compare_migrate_file,
            compare_commands::compare_sync_directories,
            compare_commands::reveal_in_file_manager,
            compare_commands::open_with_default_app,
            compare_commands::read_text_file,
            compare_commands::write_text_file,
            compare_commands::open_omini_editor_window,
            compare_commands::compare_pack_and_share_lan,
            compare_commands::lan_share_session_status,
            compare_commands::lan_share_session_stop,
            textconf_format,
            textconf_validate,
            textconf_convert,
            qrcode_svg,
            qrcode_generate,
            mcp_status,
            mcp_start,
            mcp_stop,
            download_status,
            download_start_engine,
            download_stop_engine,
            download_add_uri,
            download_add_torrent,
            download_pause,
            download_resume,
            download_remove,
            download_pause_all,
            download_resume_all,
            download_purge_stopped,
            settings_get,
            settings_update,
            app_version,
            app_commit,
            check_for_updates,
            open_external_url,
            transfer_start,
            transfer_status,
            transfer_stop,
            audit_scan_duplicates,
            audit_scan_large_files,
            audit_delete_file,
            batch_rename_preview,
            batch_rename_apply,
            omininet_status,
            omininet_start,
            omininet_stop,
            omininet_set_name,
            omininet_scan,
            omininet_send,
            omininet_respond_incoming,
            chatnet_status,
            chatnet_start,
            chatnet_stop,
            chatnet_create_invite,
            chatnet_pair_hub,
            chatnet_remove_device,
            chatnet_create_agent,
            chatnet_update_agent,
            chatnet_release_lock,
            chatnet_resolve_conflict,
            chatnet_set_primary_hub,
            chatnet_scan_hubs,
            chatnet_request_delete,
            chatnet_respond_delete,
            chatnet_open_diff_window
        ])
        .build(tauri::generate_context!())
        .expect("error while building Omini ORION")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                tauri::async_runtime::block_on(lan_workbench::shutdown(app_handle));
                app_handle.state::<Arc<LanShareSessionManager>>().stop_all();
            }
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main_window(app_handle);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}

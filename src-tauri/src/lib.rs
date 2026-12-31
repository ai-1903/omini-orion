//! Thin Tauri adapter: every command here delegates to `orion-core`.

use std::path::PathBuf;
use std::sync::Arc;

use orion_core::checksum::ChecksumResult;
use orion_core::localsend::{
    self, OminiNetPeer, OminiNetSendResult, OminiNetStatus, TransferProgress,
};
use orion_core::pack::PackMode;
use orion_core::textconf::DocFormat;
use orion_core::transfer::TransferInfo;
use orion_core::unzip::{FilenameSliceRule, UnzipOutcome, UnzipScanResult};
use orion_core::{OrionError, Result, checksum, pack, qrcode, textconf, transfer, unzip};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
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
async fn file_checksum(path: String) -> Result<ChecksumResult> {
    run_blocking(move || checksum::compute_file(&PathBuf::from(path))).await
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String> {
    std::fs::read_to_string(path).map_err(Into::into)
}

#[tauri::command]
fn write_text_file(path: String, content: String) -> Result<()> {
    std::fs::write(path, content)?;
    Ok(())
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

/// Shows, unminimizes, and focuses the main window.
fn show_main_window(app: &AppHandle) {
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
    let show_item = MenuItem::with_id(app, "show", "打开 Omini ORION", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 Omini ORION", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Omini ORION")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "quit" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    localsend::stop().await;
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
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            setup_tray(app)?;

            // Closing the window keeps Omini ORION running in the system tray.
            if let Some(window) = app.get_webview_window("main") {
                let window_for_event = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = window_for_event.hide();
                    }
                });
            }

            setup_progress_handler(app.handle().clone());
            setup_incoming_handler(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            pack_paths,
            batch_unzip,
            unzip_scan_dir,
            file_checksum,
            read_text_file,
            write_text_file,
            textconf_format,
            textconf_validate,
            textconf_convert,
            qrcode_svg,
            transfer_start,
            transfer_status,
            transfer_stop,
            omininet_status,
            omininet_start,
            omininet_stop,
            omininet_set_name,
            omininet_scan,
            omininet_send,
            omininet_respond_incoming
        ])
        .build(tauri::generate_context!())
        .expect("error while building Omini ORION")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main_window(app_handle);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}

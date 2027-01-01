//! Native progress belongs to the main window even when the panel is unmounted.
use orion_core::downloader::{self, TaskbarProgress};
use std::sync::Mutex;
use std::time::Duration;
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Manager};

#[derive(Default)]
pub struct DownloadProgress(Mutex<Option<tauri::async_runtime::JoinHandle<()>>>);

fn display(app: &AppHandle, value: TaskbarProgress) {
    let (status, progress) = match value {
        TaskbarProgress::Clear => (ProgressBarStatus::None, None),
        TaskbarProgress::Indeterminate => (ProgressBarStatus::Indeterminate, None),
        TaskbarProgress::Percent(percent) => (ProgressBarStatus::Normal, Some(percent)),
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_progress_bar(ProgressBarState {
            status: Some(status),
            progress,
        });
    }
}

/// Serialize updates with shutdown so an outstanding RPC cannot restore a stopped bar.
pub fn update(app: &AppHandle, value: Option<TaskbarProgress>) {
    let state = app.state::<DownloadProgress>();
    let mut poller = state.0.lock().unwrap();
    if !downloader::is_running() {
        if let Some(handle) = poller.take() {
            handle.abort();
        }
        display(app, TaskbarProgress::Clear);
        return;
    }
    if let Some(value) = value {
        display(app, value);
    }
    if poller.is_none() {
        let app = app.clone();
        *poller = Some(tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let progress = downloader::active_download_progress().await.ok();
                update(&app, progress);
            }
        }));
    }
}

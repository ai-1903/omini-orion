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
use super::run_blocking;
use orion_core::{
    OrionError, Result,
    compare::{self, LanShareSessionManager},
};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, Manager, WindowEvent};

#[tauri::command]
pub async fn compare_directories(
    app: AppHandle,
    left_dir: String,
    right_dir: String,
    added_side: Option<String>,
) -> Result<compare::CompareResult> {
    run_blocking(move || {
        let side =
            added_side.unwrap_or_else(|| super::settings::load(&app).file_compare_added_side);
        compare::compare_directories(left_dir.as_ref(), right_dir.as_ref(), &side)
    })
    .await
}

#[tauri::command]
pub async fn compare_file_checksums(
    left_path: Option<PathBuf>,
    right_path: Option<PathBuf>,
) -> Result<compare::ChecksumCompareResult> {
    run_blocking(move || {
        compare::compare_file_checksums(left_path.as_deref(), right_path.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn compare_migrate_file(
    src_path: PathBuf,
    dst_dir: PathBuf,
    rel_path: String,
) -> Result<String> {
    run_blocking(move || compare::migrate_file(&src_path, &dst_dir, &rel_path)).await
}

#[tauri::command]
pub async fn compare_sync_directories(
    src_dir: PathBuf,
    dst_dir: PathBuf,
) -> Result<compare::SyncResult> {
    run_blocking(move || compare::sync_directories(&src_dir, &dst_dir)).await
}

#[tauri::command]
pub fn reveal_in_file_manager(path: PathBuf) -> Result<()> {
    compare::reveal_in_file_manager(&path)
}

#[tauri::command]
pub fn open_with_default_app(path: PathBuf) -> Result<()> {
    compare::open_with_default_app(&path)
}

#[derive(serde::Serialize)]
#[serde(untagged)]
pub enum TextResponse {
    Editor(compare::TextFileContent),
    Plain(String),
}

#[tauri::command]
pub async fn read_text_file(window: tauri::WebviewWindow, path: PathBuf) -> Result<TextResponse> {
    let file = run_blocking(move || compare::read_text_file(&path)).await?;
    // The JSON/YAML panel consumes the original plain string response.
    Ok(if window.label().starts_with("omini-editor-") {
        TextResponse::Editor(file)
    } else {
        TextResponse::Plain(file.content)
    })
}

#[tauri::command]
pub async fn write_text_file(path: PathBuf, content: String) -> Result<()> {
    run_blocking(move || compare::write_text_file(&path, &content)).await
}

#[tauri::command]
pub async fn open_omini_editor_window(app: AppHandle, path: String) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let label = format!("omini-editor-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let mut url = tauri::Url::parse("https://localhost/index.html?window=omini-editor").unwrap();
    url.query_pairs_mut().append_pair("path", &path);
    let route = format!("index.html?{}", url.query().unwrap());
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::App(route.into()))
        .title("Omini Editor")
        .inner_size(960., 680.)
        .build()
        .map_err(|e| OrionError::Other(e.to_string()))?;
    Ok(())
}

type Shares = Arc<LanShareSessionManager>;
#[tauri::command]
pub async fn compare_pack_and_share_lan(
    app: AppHandle,
    dir_path: PathBuf,
) -> Result<compare::LanShareSessionInfo> {
    let manager = app.state::<Shares>().inner().clone();
    let starter = manager.clone();
    let info = run_blocking(move || starter.start_pack_and_share(&dir_path)).await?;
    let id = info.session_id.clone();
    let route = format!("index.html?window=lan-share-live&session={id}");
    let window = tauri::WebviewWindowBuilder::new(
        &app,
        format!("lan-share-live-{id}"),
        tauri::WebviewUrl::App(route.into()),
    )
    .title("Omini ORION · LAN Share")
    .inner_size(780., 560.)
    .build()
    .map_err(|e| {
        let _ = manager.stop_share_session(&id);
        OrionError::Other(e.to_string())
    })?;
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let _ = manager.stop_share_session(&id);
        }
    });
    Ok(info)
}

#[tauri::command]
pub fn lan_share_session_status(
    manager: tauri::State<'_, Shares>,
    session_id: String,
) -> Result<compare::LanShareSessionStatus> {
    manager.get_share_session(&session_id)
}

#[tauri::command]
pub fn lan_share_session_stop(manager: tauri::State<'_, Shares>, session_id: String) -> Result<()> {
    manager.stop_share_session(&session_id)
}

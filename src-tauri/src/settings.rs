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
//! Persisted application settings (stored as JSON in the app config directory).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use orion_core::{OrionError, Result};
use serde::{Deserialize, Serialize};
use tauri::Manager;

/// User preferences persisted in `app_config_dir()/settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub lan_workbench_enabled: bool,
    pub lan_workbench_port: u16,
    pub auto_check_update: bool,
    pub update_channel: String,
    pub auto_start_silent: bool,
    pub hide_dock_in_background: bool,
    pub auto_start_omininet: bool,
    pub auto_start_mcp: bool,
    pub auto_start_chatnet: bool,
    pub code_block_dark_mode: bool,
    pub code_font_mode: String,
    pub code_font_custom: String,
    pub file_compare_added_side: String,
    pub last_seen_version: String,
    pub downloader: orion_core::downloader::DownloadSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            lan_workbench_enabled: false,
            lan_workbench_port: 9008,
            auto_check_update: true,
            update_channel: "stable".into(),
            auto_start_silent: false,
            hide_dock_in_background: false,
            auto_start_omininet: false,
            auto_start_mcp: false,
            auto_start_chatnet: false,
            code_block_dark_mode: false,
            code_font_mode: "builtin".into(),
            code_font_custom: String::new(),
            file_compare_added_side: "right".into(),
            last_seen_version: String::new(),
            downloader: Default::default(),
        }
    }
}

/// In-memory copy of `hide_dock_in_background`, read by window lifecycle handlers.
static HIDE_DOCK_IN_BACKGROUND: AtomicBool = AtomicBool::new(false);

pub fn hide_dock_in_background() -> bool {
    HIDE_DOCK_IN_BACKGROUND.load(Ordering::Relaxed)
}

pub fn set_hide_dock_in_background(value: bool) {
    HIDE_DOCK_IN_BACKGROUND.store(value, Ordering::Relaxed);
}

fn settings_path(app: &tauri::AppHandle) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|err| OrionError::Other(format!("cannot resolve config directory: {err}")))?;
    Ok(dir.join("settings.json"))
}

/// Load settings from disk; a missing or malformed file falls back to defaults.
pub fn load(app: &tauri::AppHandle) -> AppSettings {
    let Ok(path) = settings_path(app) else {
        return AppSettings::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => AppSettings::default(),
    }
}

/// Persist settings to disk, creating the config directory if needed.
pub fn save(app: &tauri::AppHandle, settings: &AppSettings) -> Result<()> {
    let path = settings_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|err| OrionError::Other(format!("cannot serialize settings: {err}")))?;
    std::fs::write(&path, json)?;
    Ok(())
}

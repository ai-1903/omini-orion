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
//! Omini ORION core engine.
//!
//! UI-agnostic: modules here know nothing about Tauri or React. The desktop shell
//! (`src-tauri`) and the MCP server are thin adapters over these functions.

pub mod brand;
mod chat_web;
pub mod chatnet;
mod chatnet_console;
pub mod checksum;
pub mod compare;
pub mod downloader;
pub mod error;
pub mod file_audit;
pub mod localsend;
pub mod mcp;
pub mod media;
pub mod pack;
pub mod port_guard;
pub mod qrcode;
pub mod rename;
pub mod textconf;
pub mod transfer;
pub mod unzip;
pub mod updater;

pub use error::{OrionError, Result};

/// Initialize TLS for reqwest clients built with rustls-no-provider.
#[allow(deprecated)] // ring is our TLS backend; aws-lc-rs is deliberately not pulled in.
pub fn ensure_crypto_provider() {
    static ONCE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

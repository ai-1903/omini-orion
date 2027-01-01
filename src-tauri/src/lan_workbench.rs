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
//! Opt-in LAN frontend. Only the public info endpoint and frontend assets are exposed.
use crate::settings::{self, AppSettings};
use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, Uri, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
    routing::get,
};
use orion_core::localsend::local_ipv4;
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::{
    net::TcpListener,
    sync::{Mutex, oneshot},
    task::JoinHandle,
};

#[derive(Default)]
pub struct Workbench(Mutex<Server>);

#[derive(Default)]
struct Server {
    port: u16,
    enabled: bool,
    error: Option<String>,
    listener: Option<(oneshot::Sender<()>, JoinHandle<()>)>,
}

#[derive(Serialize)]
pub struct LanWorkbenchStatus {
    running: bool,
    port: u16,
    url: Option<String>,
    error: Option<String>,
}

impl Server {
    fn status(&self) -> LanWorkbenchStatus {
        let running = self
            .listener
            .as_ref()
            .is_some_and(|(_, job)| !job.is_finished());
        LanWorkbenchStatus {
            running,
            port: self.port,
            url: running.then(|| format!("http://{}:{}", local_ipv4(), self.port)),
            error: self
                .error
                .clone()
                .or_else(|| (self.enabled && !running).then(|| "工作台服务已停止".into())),
        }
    }

    async fn stop(&mut self) {
        if let Some((stop, mut job)) = self.listener.take() {
            let _ = stop.send(());
            if tokio::time::timeout(Duration::from_millis(500), &mut job)
                .await
                .is_err()
            {
                job.abort();
                let _ = job.await;
            }
        }
    }

    async fn apply(
        &mut self,
        enabled: bool,
        port: u16,
        persist: impl FnOnce() -> Result<(), String>,
        router: impl FnOnce() -> Router,
    ) -> Result<LanWorkbenchStatus, String> {
        if port == 0 {
            return Err("端口范围为 1–65535".into());
        }
        let restart = enabled && (port != self.port || !self.status().running);
        let next = if restart {
            Some(
                TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, port))
                    .await
                    .map_err(|e| {
                        if e.kind() == std::io::ErrorKind::AddrInUse {
                            format!("端口 {port} 已被占用")
                        } else {
                            format!("无法监听端口 {port}：{e}")
                        }
                    })?,
            )
        } else {
            None
        };
        persist()?;
        if !enabled || restart {
            self.stop().await;
        }
        self.port = port;
        self.enabled = enabled;
        self.error = None;
        if let Some(listener) = next {
            let routes = router();
            let (stop, rx) = oneshot::channel();
            let job = tokio::spawn(async move {
                if let Err(e) = axum::serve(listener, routes)
                    .with_graceful_shutdown(async {
                        let _ = rx.await;
                    })
                    .await
                {
                    eprintln!("LAN workbench: {e}");
                }
            });
            self.listener = Some((stop, job));
        }
        Ok(self.status())
    }
}

pub async fn initialize(app: &AppHandle, prefs: &AppSettings) {
    let state = app.state::<Workbench>();
    let mut server = state.0.lock().await;
    server.port = prefs.lan_workbench_port;
    server.enabled = prefs.lan_workbench_enabled;
    if let Err(e) = server
        .apply(
            prefs.lan_workbench_enabled,
            prefs.lan_workbench_port,
            || Ok(()),
            || routes(app.clone(), prefs.lan_workbench_port),
        )
        .await
    {
        server.error = Some(e);
    }
}

pub async fn shutdown(app: &AppHandle) {
    app.state::<Workbench>().0.lock().await.stop().await;
}

// Serialize full preference writes with LAN updates and preserve the authoritative pair.
pub async fn save_preferences(app: &AppHandle, prefs: &mut AppSettings) -> orion_core::Result<()> {
    let state = app.state::<Workbench>();
    let server = state.0.lock().await;
    prefs.lan_workbench_port = server.port;
    prefs.lan_workbench_enabled = server.enabled;
    settings::save(app, prefs)
}

#[tauri::command]
pub async fn lan_workbench_status(app: AppHandle) -> LanWorkbenchStatus {
    app.state::<Workbench>().0.lock().await.status()
}

#[tauri::command]
pub async fn lan_workbench_apply(
    app: AppHandle,
    enabled: bool,
    port: u16,
) -> Result<LanWorkbenchStatus, String> {
    app.state::<Workbench>()
        .0
        .lock()
        .await
        .apply(
            enabled,
            port,
            || {
                let mut prefs = settings::load(&app);
                prefs.lan_workbench_enabled = enabled;
                prefs.lan_workbench_port = port;
                settings::save(&app, &prefs).map_err(|e| format!("无法保存设置：{e}"))
            },
            || routes(app.clone(), port),
        )
        .await
}

fn routes(app: AppHandle, port: u16) -> Router {
    info_router(app.package_info().version.to_string(), port)
        .fallback(get(frontend).with_state((app, port)))
}

fn info_router(version: String, port: u16) -> Router {
    Router::new().route(
        "/api/workbench/info",
        get(move || async move {
            Json(serde_json::json!({
                "mode": "lan-web",
                "hostIp": local_ipv4(),
                "port": port,
                "version": version
            }))
        }),
    )
}

async fn frontend(State((app, _port)): State<(AppHandle, u16)>, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    // In development the resolver reads from disk, so accept only relative asset paths.
    if path.contains(['\\', ':']) || path.split('/').any(|p| p == ".." || p == ".") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let key = if path.is_empty() { "index.html" } else { path }.to_owned();
    let asset = tokio::task::spawn_blocking(move || {
        let resolver = app.asset_resolver();
        resolver
            .get(key)
            .or_else(|| resolver.get("index.html".into()))
    })
    .await;
    if let Ok(Some(asset)) = asset {
        return ([(CONTENT_TYPE, asset.mime_type)], asset.bytes).into_response();
    }
    #[cfg(debug_assertions)]
    if let Ok(response) = vite(&uri, _port).await {
        return response;
    }
    (StatusCode::BAD_GATEWAY, "工作台前端暂不可用").into_response()
}

#[cfg(debug_assertions)]
async fn vite(uri: &Uri, port: u16) -> Result<Response, reqwest::Error> {
    orion_core::ensure_crypto_provider();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()?;
    // Only forward frontend module paths. Other routes load the SPA shell.
    let path = uri.path();
    let module = matches!(
        path,
        "/@react-refresh" | "/@vite/client" | "/brand.json" | "/package.json"
    ) || path.starts_with("/src/")
        || path.starts_with("/node_modules/");
    let target = if module && !path.contains('%') {
        uri.path_and_query().map_or("/", |v| v.as_str())
    } else {
        "/"
    };
    // Node may bind localhost to IPv6 only.
    let fetch = |host: &str| client.get(format!("http://{host}:1420{target}")).send();
    let upstream = if port == 1420 {
        fetch("[::1]").await?
    } else {
        match fetch("127.0.0.1").await {
            Err(e) if e.is_connect() => fetch("[::1]").await?,
            result => result?,
        }
    };
    let status = upstream.status();
    let mime = upstream.headers().get(CONTENT_TYPE).cloned();
    let mut response = (status, upstream.bytes().await?).into_response();
    if let Some(mime) = mime {
        response.headers_mut().insert(CONTENT_TYPE, mime);
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listener_lifecycle() {
        tauri::async_runtime::block_on(async {
            let available = || std::net::TcpListener::bind("0.0.0.0:0").unwrap();
            let port = available().local_addr().unwrap().port();
            let mut server = Server::default();
            let status = server
                .apply(true, port, || Ok(()), || info_router("test".into(), port))
                .await
                .unwrap();
            assert!(status.running);
            let occupied = available();
            let other = occupied.local_addr().unwrap().port();
            assert!(
                server
                    .apply(true, other, || panic!("must not persist"), Router::new)
                    .await
                    .is_err()
            );
            orion_core::ensure_crypto_provider();
            let client = reqwest::Client::builder().no_proxy().build().unwrap();
            let info: serde_json::Value = client
                .get(format!("http://127.0.0.1:{port}/api/workbench/info"))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(info["mode"], "lan-web");
            assert_eq!(info["port"], port);
            drop(occupied);
            server
                .apply(true, other, || Ok(()), Router::new)
                .await
                .unwrap();
            assert!(
                tokio::net::TcpStream::connect(("127.0.0.1", port))
                    .await
                    .is_err()
            );
            assert!(
                !server
                    .apply(false, other, || Ok(()), Router::new)
                    .await
                    .unwrap()
                    .running
            );
            assert!(
                tokio::net::TcpStream::connect(("127.0.0.1", other))
                    .await
                    .is_err()
            );
        });
    }

    #[test]
    #[cfg(debug_assertions)]
    #[ignore = "requires pnpm dev on port 1420"]
    fn vite_assets() {
        tauri::async_runtime::block_on(async {
            for (path, mime) in [
                ("/nested/route", "html"),
                ("/src/main.tsx", "javascript"),
                ("/node_modules/.vite/deps/react.js", "javascript"),
            ] {
                let response = vite(&path.parse().unwrap(), 9008).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                assert!(
                    response.headers()[CONTENT_TYPE]
                        .to_str()
                        .unwrap()
                        .contains(mime)
                );
            }
        });
    }
}

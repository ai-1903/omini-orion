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
use super::{invalid, millis};
use crate::{
    OrionError, Result, pack,
    transfer::{html_escape, human_size, local_ip, percent_encode},
};
use axum::{
    Router,
    body::Body,
    extract::{ConnectInfo, State},
    http::{Method, StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::SystemTime,
};
use tokio::sync::oneshot;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanShareSessionInfo {
    pub session_id: String,
    pub url: String,
    pub archive_name: String,
    pub archive_size: u64,
    pub port: u16,
    pub started_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareAccessLog {
    pub timestamp_ms: u64,
    pub remote_addr: String,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub action: String,
}

#[derive(Debug, Serialize)]
pub struct LanShareSessionStatus {
    #[serde(flatten)]
    pub info: LanShareSessionInfo,
    pub running: bool,
    pub logs: Vec<ShareAccessLog>,
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Shared {
    info: LanShareSessionInfo,
    archive: PathBuf,
    logs: Mutex<Vec<ShareAccessLog>>,
}

struct Session {
    shared: Arc<Shared>,
    stop: Option<oneshot::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
    _temp: TempDir,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
pub struct LanShareSessionManager {
    sessions: Mutex<HashMap<String, Session>>,
}

impl LanShareSessionManager {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn start_pack_and_share(&self, dir_path: &Path) -> Result<LanShareSessionInfo> {
        let dir = dir_path.canonicalize()?;
        if !dir.is_dir() {
            return Err(invalid("Expected directory"));
        }
        let name = dir
            .file_name()
            .ok_or_else(|| invalid("Cannot share filesystem root"))?
            .to_string_lossy();
        let archive_name = format!("{name}.tar.gz");
        let session_id = uuid::Uuid::new_v4().to_string();
        let root = std::env::temp_dir()
            .canonicalize()?
            .join(format!("orion-{session_id}"));
        if root.starts_with(&dir) {
            return Err(invalid("Cannot pack the temporary directory into itself"));
        }
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root)?;
        let temp = TempDir(root);
        let archive = pack::pack(&[dir], &temp.0.join(&archive_name))?;
        let listener = TcpListener::bind("0.0.0.0:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let info = LanShareSessionInfo {
            session_id: session_id.clone(),
            url: format!("http://{}:{port}/", local_ip()),
            archive_name,
            archive_size: archive.metadata()?.len(),
            port,
            started_at_ms: millis(SystemTime::now()),
        };
        let shared = Arc::new(Shared {
            info: info.clone(),
            archive,
            logs: Mutex::default(),
        });
        let router = Router::new().fallback(serve).with_state(shared.clone());
        let (tx, rx) = oneshot::channel();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let listener = {
            let _guard = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let worker = thread::Builder::new()
            .name("orion-share".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let service = router.into_make_service_with_connect_info::<SocketAddr>();
                    tokio::select! {
                        _ = rx => {},
                        _ = axum::serve(listener, service) => {}
                    }
                });
            })?;
        self.sessions.lock().unwrap().insert(
            session_id,
            Session {
                shared,
                stop: Some(tx),
                worker: Some(worker),
                _temp: temp,
            },
        );
        Ok(info)
    }
    pub fn get_share_session(&self, id: &str) -> Result<LanShareSessionStatus> {
        let sessions = self.sessions.lock().unwrap();
        let s = sessions
            .get(id)
            .ok_or_else(|| OrionError::NotFound(id.into()))?;
        Ok(LanShareSessionStatus {
            info: s.shared.info.clone(),
            running: s.worker.as_ref().is_some_and(|h| !h.is_finished()),
            logs: s.shared.logs.lock().unwrap().clone(),
        })
    }
    pub fn stop_share_session(&self, id: &str) -> Result<()> {
        let session = self.sessions.lock().unwrap().remove(id);
        drop(session);
        Ok(())
    }
    pub fn stop_all(&self) {
        self.sessions.lock().unwrap().clear();
    }
}

async fn serve(
    State(s): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    method: Method,
    uri: Uri,
) -> Response {
    let info = &s.info;
    let (action, response) = match uri.path() {
        _ if method != Method::GET && method != Method::HEAD => {
            ("rejected", StatusCode::METHOD_NOT_ALLOWED.into_response())
        }
        "/" => ("page", download_page(info).into_response()),
        "/download" => match tokio::fs::File::open(&s.archive).await {
            Ok(file) => {
                let disposition = format!(
                    "attachment; filename*=UTF-8''{}",
                    percent_encode(&info.archive_name)
                );
                let stream = tokio_util::io::ReaderStream::new(file);
                let response = Response::builder()
                    .header(header::CONTENT_TYPE, "application/gzip")
                    .header(header::CONTENT_LENGTH, info.archive_size)
                    .header(header::CONTENT_DISPOSITION, disposition)
                    .body(Body::from_stream(stream))
                    .unwrap();
                ("download", response)
            }
            Err(_) => ("error", StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        },
        _ => ("notFound", StatusCode::NOT_FOUND.into_response()),
    };
    s.logs.lock().unwrap().push(ShareAccessLog {
        timestamp_ms: millis(SystemTime::now()),
        remote_addr: addr.to_string(),
        method: method.to_string(),
        path: uri.to_string(),
        status: response.status().as_u16(),
        action: action.into(),
    });
    response
}

fn download_page(info: &LanShareSessionInfo) -> Html<String> {
    Html(format!(
        r#"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Omini ORION · LAN Share</title>
<style>body{{margin:0;background:#f5f5f5;color:#242424;font:15px 'Segoe UI',system-ui,sans-serif;display:grid;min-height:100vh;place-items:center}}
main{{background:white;border-radius:12px;box-shadow:0 4px 18px #0002;padding:36px;width:min(75vw,420px)}}
strong{{color:#0f6cbd}}
h1{{font-size:24px;overflow-wrap:anywhere;margin:32px 0 4px}}
p{{color:#616161;margin:0 0 28px}}
a{{display:block;text-align:center;padding:11px;background:#0f6cbd;color:white;font-weight:600;text-decoration:none;border-radius:6px}}
a:hover{{background:#115ea3}}
</style>
<main>
<strong>Omini ORION · LAN Share</strong>
<h1>{}</h1>
<p>Gzip archive · {}</p>
<a href="/download" download>Download archive</a>
</main>
</html>"#,
        html_escape(&info.archive_name),
        human_size(info.archive_size)
    ))
}

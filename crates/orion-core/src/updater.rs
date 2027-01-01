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
//! Read-only update checks against the branded GitHub repository.
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CURRENT_COMMIT: &str = env!("ORION_GIT_SHA");

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    Stable,
    Prerelease,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub has_update: bool,
    pub current_version: String,
    pub current_commit: String,
    pub channel: String,
    pub latest_tag: Option<String>,
    pub latest_name: Option<String>,
    pub is_prerelease: bool,
    pub published_at: Option<String>,
    pub release_url: String,
    pub notes: Option<String>,
    pub checked_at_ms: u64,
    pub status_message: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    name: Option<String>,
    prerelease: bool,
    draft: bool,
    published_at: Option<String>,
    html_url: Option<String>,
    body: Option<String>,
}

fn repository(url: &str) -> Option<&str> {
    let path = url
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, repo) = path.split_once('/')?;
    [owner, repo]
        .iter()
        .all(|s| {
            !s.is_empty()
                && *s != "."
                && *s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
        .then_some(path)
}

fn version(s: &str) -> Option<(u64, u64, u64)> {
    let mut parts = s
        .strip_prefix('v')
        .unwrap_or(s)
        .split(['-', '+'])
        .next()?
        .split('.');
    let tuple = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(tuple)
}

fn available(tag: &str, current: &str, commit: &str) -> Option<bool> {
    if let Some((_, hash)) = tag.rsplit_once('_')
        && hash.len() == 7
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return (commit != "UNKNOWN").then(|| !hash.eq_ignore_ascii_case(commit));
    }
    Some(version(tag)? > version(current)?)
}

pub async fn check_for_updates(
    channel: UpdateChannel,
    current_version: &str,
    current_commit: &str,
) -> Result<UpdateCheckResult, String> {
    let repo = repository(&crate::brand::get().product.repo_url).ok_or("项目仓库地址无效")?;
    let (key, suffix) = match channel {
        UpdateChannel::Stable => ("stable", "/latest"),
        UpdateChannel::Prerelease => ("prerelease", "?per_page=10"),
    };
    crate::ensure_crypto_provider();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("Omini-ORION/{current_version}"))
        .build()
        .map_err(|_| "无法初始化更新检查")?;
    let response = client
        .get(format!(
            "https://api.github.com/repos/{repo}/releases{suffix}"
        ))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "检查更新超时，请重试"
            } else {
                "无法连接 GitHub，请检查网络"
            }
        })?;
    let invalid = "无法读取 GitHub 发布信息";
    let release = match (channel, response.status()) {
        (UpdateChannel::Stable, reqwest::StatusCode::NOT_FOUND) => None,
        (_, status) if !status.is_success() => {
            return Err(format!("GitHub 请求失败（HTTP {}）", status.as_u16()));
        }
        (UpdateChannel::Stable, _) => Some(response.json::<Release>().await.map_err(|_| invalid)?),
        (UpdateChannel::Prerelease, _) => response
            .json::<Vec<Release>>()
            .await
            .map_err(|_| invalid)?
            .into_iter()
            .find(|r| !r.draft),
    };
    let mut result = UpdateCheckResult {
        has_update: false,
        current_version: current_version.into(),
        current_commit: current_commit.into(),
        channel: key.into(),
        latest_tag: None,
        latest_name: None,
        is_prerelease: false,
        published_at: None,
        release_url: format!("https://github.com/{repo}/releases"),
        notes: None,
        checked_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        status_message: match channel {
            UpdateChannel::Stable => "暂无正式版发布，可切换至预览通道检查 Pre-release",
            UpdateChannel::Prerelease => "暂无可用发布",
        }
        .into(),
    };
    if let Some(r) = release {
        let update = available(&r.tag_name, current_version, current_commit);
        result.has_update = update == Some(true);
        result.status_message = match update {
            Some(true) => "发现可用更新",
            Some(false) => "你使用的是最新版本",
            None => "无法比较版本，请核对发布标签或当前提交号",
        }
        .into();
        result.latest_tag = Some(r.tag_name);
        result.latest_name = r.name;
        result.is_prerelease = r.prerelease;
        result.published_at = r.published_at;
        if let Some(url) = r.html_url.filter(|url| !url.is_empty()) {
            result.release_url = url;
        }
        result.notes = r.body;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_repository() {
        assert_eq!(repository("https://github.com/a/b.git/"), Some("a/b"));
        assert_eq!(repository("https://github.com/a/b/releases"), None);
        assert_eq!(repository("https://example.com/a/b"), None);
    }
    #[test]
    fn compares_numbers() {
        assert_eq!(available("v0.10.0", "0.9.9", "UNKNOWN"), Some(true));
        assert_eq!(available("1.0.0", "v1.0.0", "UNKNOWN"), Some(false));
        assert_eq!(available("v1.9.9", "2.0.0", "UNKNOWN"), Some(false));
    }
    #[test]
    fn compares_builds() {
        let tag = "Omini_Orion_270101_ab36853";
        assert_eq!(available(tag, "0.1.0", "AB36853"), Some(false));
        assert_eq!(available(tag, "0.1.0", "5636853"), Some(true));
        assert_eq!(available(tag, "0.1.0", "UNKNOWN"), None);
    }
}

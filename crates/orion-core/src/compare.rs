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
//! File comparison, one-way copying and ephemeral archive sharing.
use crate::{
    OrionError, Result,
    checksum::{self, ChecksumResult},
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
mod share;
pub use share::*;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMeta {
    pub full_path: String,
    pub size_bytes: u64,
    pub modified_ms: u64,
    pub created_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareEntry {
    pub rel_path: String,
    pub file_name: String,
    pub extension: String,
    pub file_type: String,
    pub left: Option<FileMeta>,
    pub right: Option<FileMeta>,
    pub status: String,
}

#[derive(Debug, Default, Serialize)]
pub struct CompareSummary {
    pub total: usize,
    pub added: usize,
    pub missing: usize,
    pub different: usize,
    pub same: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareResult {
    pub left_dir: String,
    pub right_dir: String,
    pub added_side: String,
    pub entries: Vec<CompareEntry>,
    pub summary: CompareSummary,
}

pub(crate) fn millis(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

pub(crate) fn kind(ext: &str) -> &'static str {
    match ext {
        "rs" | "js" | "jsx" | "ts" | "tsx" | "py" | "java" | "c" | "h" | "cpp" | "cs" | "go"
        | "swift" | "html" | "css" | "json" | "yaml" | "yml" | "toml" | "xml" | "sh" | "php"
        | "sql" | "vue" => "code",
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "svg" | "webp" | "heic" | "avif" | "tiff" => {
            "image"
        }
        "tar" | "gz" | "zip" | "rar" | "7z" | "xz" | "bz2" | "tgz" => "archive",
        "txt" | "md" | "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "csv" | "rtf" => {
            "document"
        }
        "mp3" | "ogg" | "wav" | "aac" | "m4a" | "flac" => "audio",
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "m4v" => "video",
        _ => "other",
    }
}

fn invalid(msg: &str) -> OrionError {
    OrionError::InvalidInput(msg.into())
}

fn scan(root: &Path) -> Result<BTreeMap<String, FileMeta>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(dir)? {
            let item = item?;
            if item.file_name() == ".DS_Store" || item.file_name() == "Thumbs.db" {
                continue;
            }
            let path = item.path();
            let meta = item.metadata()?;
            if meta.is_dir() {
                pending.push(path)
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .ok_or_else(|| invalid("Non-UTF-8 filename"))?
                    .replace(std::path::MAIN_SEPARATOR, "/");
                files.insert(
                    rel,
                    FileMeta {
                        full_path: path.display().to_string(),
                        size_bytes: meta.len(),
                        modified_ms: millis(meta.modified()?),
                        created_ms: meta.created().ok().map(millis),
                    },
                );
            }
        }
    }
    Ok(files)
}

pub fn compare_directories(
    left_dir: &Path,
    right_dir: &Path,
    added_side: &str,
) -> Result<CompareResult> {
    let left_dir = left_dir.canonicalize()?;
    let right_dir = right_dir.canonicalize()?;
    let added_left = added_side == "left";
    let mut pairs = BTreeMap::new();
    for (key, file) in scan(&left_dir)? {
        pairs.insert(key, (Some(file), None));
    }
    for (key, file) in scan(&right_dir)? {
        pairs.entry(key).or_default().1 = Some(file);
    }
    let mut summary = CompareSummary {
        total: pairs.len(),
        ..Default::default()
    };
    let mut entries = Vec::with_capacity(pairs.len());
    for (rel_path, (left, right)) in pairs {
        let status = match (&left, &right) {
            (Some(l), Some(r))
                if l.size_bytes == r.size_bytes && l.modified_ms == r.modified_ms =>
            {
                summary.same += 1;
                "same"
            }
            (Some(_), Some(_)) => {
                summary.different += 1;
                "different"
            }
            _ if left.is_some() == added_left => {
                summary.added += 1;
                "added"
            }
            _ => {
                summary.missing += 1;
                "missing"
            }
        };
        let path = Path::new(&rel_path);
        let extension = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        entries.push(CompareEntry {
            file_name: path.file_name().unwrap().to_string_lossy().into_owned(),
            file_type: kind(&extension).into(),
            extension,
            rel_path,
            left,
            right,
            status: status.into(),
        });
    }
    Ok(CompareResult {
        left_dir: left_dir.display().to_string(),
        right_dir: right_dir.display().to_string(),
        added_side: if added_left { "left" } else { "right" }.into(),
        entries,
        summary,
    })
}

#[derive(Debug, Serialize)]
pub struct ChecksumCompareResult {
    pub left: Option<ChecksumResult>,
    pub right: Option<ChecksumResult>,
    pub matched: Option<bool>,
}

pub fn compare_file_checksums(
    left_path: Option<&Path>,
    right_path: Option<&Path>,
) -> Result<ChecksumCompareResult> {
    let left = left_path.map(checksum::compute_file).transpose()?;
    let right = right_path.map(checksum::compute_file).transpose()?;
    let matched = left
        .as_ref()
        .zip(right.as_ref())
        .map(|(l, r)| l.md5 == r.md5 && l.sha256 == r.sha256);
    Ok(ChecksumCompareResult {
        left,
        right,
        matched,
    })
}

fn destination(root: &Path, rel: &str) -> Result<PathBuf> {
    if rel.is_empty()
        || rel.starts_with(['/', '\\'])
        || rel.split(['/', '\\']).any(|s| s == "..")
        || rel.as_bytes().get(1) == Some(&b':')
        || Path::new(rel)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid("Invalid relative path"));
    }
    let mut dst = root.to_owned();
    for part in Path::new(rel).components() {
        dst.push(part);
        if dst.is_symlink() {
            return Err(invalid("Symlink in destination"));
        }
    }
    Ok(dst)
}

fn copy(src: &Path, dst: &Path) -> Result<u64> {
    let meta = src.metadata()?;
    if !meta.is_file() || src.canonicalize()? == dst.canonicalize().unwrap_or_default() {
        return Err(invalid("Expected distinct files"));
    }
    let parent = dst.parent().unwrap();
    fs::create_dir_all(parent)?;
    // Stage beside the destination to avoid truncating hard links or leaving partial files.
    let tmp = parent.join(format!(".orion-{}", uuid::Uuid::new_v4()));
    let mut out = File::create_new(&tmp)?;
    let result = (|| {
        let bytes = std::io::copy(&mut File::open(src)?, &mut out)?;
        out.set_modified(meta.modified()?)?;
        out.set_permissions(meta.permissions())?;
        drop(out);
        fs::rename(&tmp, dst)?;
        Ok(bytes)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn migrate_file(src_path: &Path, dst_dir: &Path, rel_path: &str) -> Result<String> {
    let dst = destination(dst_dir, rel_path)?;
    copy(src_path, &dst)?;
    Ok(dst.display().to_string())
}

#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub copied_count: usize,
    pub skipped_count: usize,
    pub total_bytes: u64,
}

pub fn sync_directories(src_dir: &Path, dst_dir: &Path) -> Result<SyncResult> {
    let src = src_dir.canonicalize()?;
    if !src.is_dir() {
        return Err(invalid("Expected source directory"));
    }
    fs::create_dir_all(dst_dir)?;
    let dst = dst_dir.canonicalize()?;
    if dst.starts_with(&src) || src.starts_with(&dst) {
        return Err(invalid("Overlapping directories"));
    }
    let mut result = SyncResult::default();
    for (rel, file) in scan(&src)? {
        let target = destination(&dst, &rel)?;
        if target.try_exists()? {
            let m = target.metadata()?;
            if m.is_file()
                && m.len() == file.size_bytes
                && millis(m.modified()?) == file.modified_ms
            {
                result.skipped_count += 1;
                continue;
            }
        }
        result.total_bytes += copy(&src.join(rel), &target)?;
        result.copied_count += 1;
    }
    Ok(result)
}

pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    let path = path.canonicalize()?;
    #[cfg(target_os = "macos")]
    Command::new("open").arg("-R").arg(path).spawn()?;
    #[cfg(windows)]
    Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .spawn()?;
    #[cfg(target_os = "linux")]
    Command::new("xdg-open")
        .arg(path.parent().unwrap_or(&path))
        .spawn()?;
    Ok(())
}

pub fn open_with_default_app(path: &Path) -> Result<()> {
    let path = std::path::absolute(path)?;
    #[cfg(target_os = "macos")]
    Command::new("open").arg(path).spawn()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if path.to_string_lossy().contains(['"', '\r', '\n']) {
            return Err(invalid("Invalid filename"));
        }
        Command::new("cmd")
            .env("ORION_OPEN", path)
            .raw_arg(r#"/D /V:OFF /C start "" "%ORION_OPEN%""#)
            .spawn()?;
    }
    #[cfg(target_os = "linux")]
    Command::new("xdg-open").arg(path).spawn()?;
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFileContent {
    pub path: String,
    pub file_name: String,
    pub content: String,
    pub size_bytes: u64,
}

pub fn read_text_file(path: &Path) -> Result<TextFileContent> {
    const LIMIT: u64 = 5 * 1024 * 1024;
    let mut data = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err(invalid("Text exceeds 5 MiB"));
    }
    Ok(TextFileContent {
        path: path.display().to_string(),
        file_name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        size_bytes: data.len() as u64,
        content: String::from_utf8(data).map_err(|_| invalid("Expected UTF-8 text"))?,
    })
}

pub fn write_text_file(path: &Path, content: &str) -> Result<()> {
    Ok(fs::write(path, content)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
        fn file(&self, name: &str, data: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, data).unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn comparison_both_directions() {
        let a = Fixture::new();
        let b = Fixture::new();
        a.file("a.rs", "a");
        b.file("b.png", "b");
        a.file("c/d", "x");
        b.file("c/d", "xx");
        a.file("c/Thumbs.db", "");
        b.file(".DS_Store", "");
        let same = a.file("same", "same");
        fs::hard_link(same, b.0.join("same")).unwrap();
        for (side, first, second) in [("right", "missing", "added"), ("left", "added", "missing")] {
            let r = compare_directories(&a.0, &b.0, side).unwrap();
            let s = r.summary;
            assert_eq!(
                (s.total, s.added, s.missing, s.same, s.different),
                (4, 1, 1, 1, 1)
            );
            assert_eq!(r.entries[0].status, first);
            assert_eq!(r.entries[1].status, second);
            assert_eq!(r.entries[2].rel_path, "c/d");
            assert_eq!(r.entries[0].file_type, "code");
        }
    }
    #[test]
    fn checksums() {
        let f = Fixture::new();
        let a = f.file("a", "hello");
        let b = f.file("b", "world");
        for (right, expected) in [
            (Some(a.as_path()), Some(true)),
            (Some(b.as_path()), Some(false)),
            (None, None),
        ] {
            assert_eq!(
                compare_file_checksums(Some(&a), right).unwrap().matched,
                expected
            );
        }
    }
    #[test]
    fn migration() {
        let f = Fixture::new();
        let a = f.file("a", "hello");
        let dst = f.0.join("dest");
        let path = migrate_file(&a, &dst, "sub/file").unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "hello");
        for rel in [
            "../outside",
            "a/../../b",
            "/absolute",
            "..\\outside",
            "C:\\escape",
            "",
        ] {
            assert!(migrate_file(&a, &dst, rel).is_err());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&f.0, dst.join("link")).unwrap();
            assert!(migrate_file(&a, &dst, "link/escape").is_err());
        }
    }
    #[test]
    fn sync_is_repeatable() {
        let a = Fixture::new();
        let b = Fixture::new();
        a.file("sub/file", "hello");
        a.file("replace", "new");
        b.file("replace", "old value");
        b.file("keep", "keep");
        let r = sync_directories(&a.0, &b.0).unwrap();
        assert_eq!((r.copied_count, r.skipped_count, r.total_bytes), (2, 0, 8));
        assert_eq!(fs::read_to_string(b.0.join("replace")).unwrap(), "new");
        assert!(b.0.join("keep").exists());
        let r = sync_directories(&a.0, &b.0).unwrap();
        assert_eq!((r.copied_count, r.skipped_count, r.total_bytes), (0, 2, 0));
    }
    #[test]
    fn editor_limit() {
        let f = Fixture::new();
        let p = f.file("file", "ok");
        assert_eq!(read_text_file(&p).unwrap().content, "ok");
        File::create(&p)
            .unwrap()
            .set_len(5 * 1024 * 1024 + 1)
            .unwrap();
        assert!(read_text_file(&p).is_err());
    }
    #[test]
    fn lan_share_lifecycle() {
        use std::{io::Write, net::TcpStream, time::Duration};
        let f = Fixture::new();
        f.file("test", "hello");
        let m = LanShareSessionManager::new();
        let info = m.start_pack_and_share(&f.0).unwrap();
        let archive = std::env::temp_dir()
            .join(format!("orion-{}", info.session_id))
            .join(&info.archive_name);
        let addr = ("127.0.0.1", info.port);
        for path in ["/", "/download", "/missing"] {
            let mut stream = TcpStream::connect(addr).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            write!(
                stream,
                "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut data = vec![];
            stream.read_to_end(&mut data).unwrap();
            if path == "/download" {
                assert!(data.ends_with(&fs::read(&archive).unwrap()));
            }
        }
        let status = m.get_share_session(&info.session_id).unwrap();
        assert_eq!(
            status.logs.iter().map(|log| log.status).collect::<Vec<_>>(),
            [200, 200, 404]
        );
        m.stop_share_session(&info.session_id).unwrap();
        assert!(!archive.exists());
        assert!(TcpStream::connect(addr).is_err());
    }
}

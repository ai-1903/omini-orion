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
//! Read-only directory audits and explicit single-file deletion.
use crate::{
    OrionError, Result,
    compare::{kind, millis},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    cmp::Reverse,
    collections::HashMap,
    fs,
    io::{self, Read},
    path::Path,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditFileEntry {
    pub full_path: String,
    pub rel_path: String,
    pub file_name: String,
    pub extension: String,
    pub file_type: String,
    pub size_bytes: u64,
    pub modified_ms: u64,
    pub created_ms: Option<u64>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub sha256: String,
    pub size_bytes: u64,
    pub wasted_bytes: u64,
    pub files: Vec<AuditFileEntry>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateScanResult {
    pub groups: Vec<DuplicateGroup>,
    pub total_groups: usize,
    pub total_duplicate_files: usize,
    pub total_wasted_bytes: u64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFileScanResult {
    pub files: Vec<AuditFileEntry>,
    pub total_scanned: usize,
    pub total_matched_bytes: u64,
}

fn walk(root: &Path, min: u64, mut visit: impl FnMut(AuditFileEntry)) -> Result<usize> {
    let root = fs::canonicalize(root)?;
    let mut dirs = vec![root.clone()];
    let mut count = 0;
    while let Some(dir) = dirs.pop() {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| OrionError::InvalidInput("Non-UTF-8 filename".into()))?;
            if matches!(
                name.as_str(),
                ".git" | "node_modules" | ".DS_Store" | "Thumbs.db"
            ) {
                continue;
            }
            let path = item.path();
            let meta = item.metadata()?;
            if meta.is_dir() {
                dirs.push(path);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            count += 1;
            if meta.len() < min {
                continue;
            }
            let extension = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            visit(AuditFileEntry {
                full_path: path
                    .to_str()
                    .ok_or_else(|| OrionError::InvalidInput("Non-UTF-8 path".into()))?
                    .into(),
                rel_path: path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/"),
                file_name: name,
                file_type: kind(&extension).into(),
                extension,
                size_bytes: meta.len(),
                modified_ms: millis(meta.modified()?),
                created_ms: meta.created().ok().map(millis),
            });
        }
    }
    Ok(count)
}

fn hash_groups(
    files: Vec<AuditFileEntry>,
    limit: u64,
) -> Result<HashMap<[u8; 32], Vec<AuditFileEntry>>> {
    let mut groups = HashMap::<_, Vec<_>>::new();
    for entry in files {
        let mut hash = Sha256::new();
        let file = fs::File::open(&entry.full_path)?;
        let bytes = io::copy(&mut file.take(limit), &mut hash)?;
        if bytes != limit.min(entry.size_bytes) {
            return Err(OrionError::Other(format!(
                "File changed during scan: {}",
                entry.full_path
            )));
        }
        groups
            .entry(hash.finalize().into())
            .or_default()
            .push(entry);
    }
    Ok(groups)
}

pub fn scan_duplicate_files(root_dir: &Path, min_size_bytes: u64) -> Result<DuplicateScanResult> {
    let mut sizes = HashMap::<_, Vec<_>>::new();
    walk(root_dir, min_size_bytes, |file| {
        sizes.entry(file.size_bytes).or_default().push(file)
    })?;
    let mut groups = vec![];
    for (size_bytes, files) in sizes {
        if files.len() < 2 {
            continue;
        }
        for partial in hash_groups(files, 65536)?
            .into_values()
            .filter(|v| v.len() > 1)
        {
            for (hash, mut files) in hash_groups(partial, u64::MAX)? {
                if files.len() < 2 {
                    continue;
                }
                files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
                groups.push(DuplicateGroup {
                    sha256: hash.iter().map(|b| format!("{b:02x}")).collect(),
                    size_bytes,
                    wasted_bytes: size_bytes * (files.len() - 1) as u64,
                    files,
                });
            }
        }
    }
    groups.sort_by(|a, b| {
        b.wasted_bytes
            .cmp(&a.wasted_bytes)
            .then(a.sha256.cmp(&b.sha256))
    });
    Ok(DuplicateScanResult {
        total_groups: groups.len(),
        total_duplicate_files: groups.iter().map(|g| g.files.len() - 1).sum(),
        total_wasted_bytes: groups.iter().map(|g| g.wasted_bytes).sum(),
        groups,
    })
}

pub fn scan_large_files(
    root_dir: &Path,
    min_size_mb: u64,
    limit: usize,
) -> Result<LargeFileScanResult> {
    let min = min_size_mb
        .checked_mul(1024 * 1024)
        .ok_or_else(|| OrionError::InvalidInput("Size overflow".into()))?;
    let mut files = vec![];
    let mut total_matched_bytes = 0;
    let total_scanned = walk(root_dir, min, |f| {
        total_matched_bytes += f.size_bytes;
        files.push(f)
    })?;
    files.sort_by(|a, b| {
        Reverse(a.size_bytes)
            .cmp(&Reverse(b.size_bytes))
            .then(a.rel_path.cmp(&b.rel_path))
    });
    files.truncate(limit);
    Ok(LargeFileScanResult {
        files,
        total_scanned,
        total_matched_bytes,
    })
}

pub fn delete_audit_file(path: &Path) -> Result<()> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(OrionError::InvalidInput("Expected a regular file".into()));
    }
    Ok(fs::remove_file(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staged_hashes_and_limits() -> Result<()> {
        let d = tempfile::tempdir()?;
        let p = d.path();
        for name in ["sub", ".git", "node_modules"] {
            fs::create_dir(p.join(name))?;
        }
        let mut data = vec![1; 65537];
        for name in [
            "a",
            "sub/b",
            ".git/a",
            "node_modules/a",
            "Thumbs.db",
            ".DS_Store",
        ] {
            fs::write(p.join(name), &data)?
        }
        data[65536] = 2;
        fs::write(p.join("c"), &data)?;
        for name in ["x", "y"] {
            fs::write(p.join(name), "x")?
        }
        let r = scan_duplicate_files(p, 1)?;
        assert_eq!(
            (
                r.total_groups,
                r.total_duplicate_files,
                r.total_wasted_bytes
            ),
            (2, 2, 65538)
        );
        assert_eq!(r.groups[0].files[1].rel_path, "sub/b");
        let l = scan_large_files(p, 0, 1)?;
        assert_eq!(
            (l.total_scanned, l.total_matched_bytes, l.files.len()),
            (5, 196613, 1)
        );
        assert_eq!(l.files[0].size_bytes, 65537);
        assert!(scan_large_files(p, 1, 200)?.files.is_empty());
        assert!(delete_audit_file(p).is_err());
        delete_audit_file(&p.join("a"))?;
        assert!(!p.join("a").exists());
        Ok(())
    }
}

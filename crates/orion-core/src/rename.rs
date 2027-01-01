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
//! PowerRename-style filename transforms and reversible, same-directory batches.
use crate::{OrionError, Result};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};
use time::{OffsetDateTime, UtcOffset};

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct RenameOptions {
    pub search: String,
    pub replace: String,
    pub use_regex: bool,
    pub case_sensitive: bool,
    pub match_all: bool,
    pub apply_to: String,
    pub text_case: String,
    pub enumerate_items: bool,
}
impl Default for RenameOptions {
    fn default() -> Self {
        Self {
            search: String::new(),
            replace: String::new(),
            use_regex: false,
            case_sensitive: false,
            match_all: false,
            apply_to: "name".into(),
            text_case: "none".into(),
            enumerate_items: false,
        }
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewItem {
    pub source_path: String,
    pub target_path: String,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub conflict: Option<String>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePair {
    pub source_path: String,
    pub target_path: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameApplyResult {
    pub renamed_count: usize,
    pub undo_pairs: Vec<RenamePair>,
}

fn invalid(msg: &str) -> OrionError {
    OrionError::InvalidInput(msg.into())
}

fn counter(spec: &str, index: usize) -> Result<String> {
    let (mut start, mut padding, mut increment) = (1i64, 0usize, 1i64);
    for part in spec.split(',').filter(|s| !s.is_empty()) {
        let (key, val) = part
            .split_once('=')
            .ok_or_else(|| invalid("Invalid counter"))?;
        let n = val
            .trim()
            .parse::<i64>()
            .map_err(|_| invalid("Invalid counter value"))?;
        match key.trim() {
            "start" => start = n,
            "increment" => increment = n,
            "padding" if (0..=255).contains(&n) => padding = n as usize,
            _ => return Err(invalid("Invalid counter option")),
        }
    }
    let value = increment
        .checked_mul(index as i64)
        .and_then(|n| start.checked_add(n))
        .ok_or_else(|| invalid("Counter overflow"))?;
    Ok(format!("{value:0padding$}"))
}

fn replacement(opts: &RenameOptions, index: usize, path: &Path, vars: &Regex) -> Result<String> {
    let mut out = String::new();
    let mut last = 0;
    let mut date = None;
    for m in vars.find_iter(&opts.replace) {
        out.push_str(&opts.replace[last..m.start()]);
        last = m.end();
        let token = m.as_str();
        if token.starts_with("${") {
            if opts.enumerate_items {
                out.push_str(&counter(&token[2..token.len() - 1], index)?)
            } else {
                out.push_str(token)
            }
            continue;
        }
        if date.is_none() {
            let dt = OffsetDateTime::from(fs::metadata(path)?.modified()?);
            date = Some(dt.to_offset(UtcOffset::local_offset_at(dt).unwrap_or(UtcOffset::UTC)));
        }
        let dt = date.unwrap();
        out.push_str(&match token {
            "$YYYY" => format!("{:04}", dt.year()),
            "$MM" => format!("{:02}", dt.month() as u8),
            "$DD" => format!("{:02}", dt.day()),
            "$hh" => format!("{:02}", dt.hour()),
            "$mm" => format!("{:02}", dt.minute()),
            _ => format!("{:02}", dt.second()),
        });
    }
    out.push_str(&opts.replace[last..]);
    Ok(out)
}

fn transform(s: &str, case: &str) -> Result<String> {
    let mut first = true;
    Ok(match case {
        "none" => s.into(),
        "lower" => s.to_lowercase(),
        "upper" => s.to_uppercase(),
        "title" | "capitalize" => {
            let mut out = String::new();
            for c in s.chars() {
                if first {
                    out.extend(c.to_uppercase())
                } else {
                    out.extend(c.to_lowercase())
                }
                first = case == "title" && !c.is_alphanumeric();
            }
            out
        }
        _ => return Err(invalid("Invalid textCase")),
    })
}

fn occupied(path: &Path, sources: &HashSet<PathBuf>) -> Result<bool> {
    if sources.contains(path) {
        return Ok(false);
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
        Ok(_) => {
            // Case-only renames on case-insensitive filesystems resolve to the source.
            let resolved = path.canonicalize()?;
            Ok(!sources.contains(&resolved) || fs::symlink_metadata(path)?.is_symlink())
        }
    }
}

pub fn preview_batch_rename(
    paths: &[String],
    opts: &RenameOptions,
) -> Result<Vec<RenamePreviewItem>> {
    let pattern = if opts.use_regex {
        opts.search.clone()
    } else {
        regex::escape(&opts.search)
    };
    let re = RegexBuilder::new(&pattern)
        .case_insensitive(!opts.case_sensitive)
        .build()
        .map_err(|e| invalid(&e.to_string()))?;
    let vars = Regex::new(r"\$(?:YYYY|MM|DD|hh|mm|ss|\{(?:[a-z]+\s*=[^{}]*)?\})").unwrap();
    let mut result = Vec::new();
    let mut counts = HashMap::new();
    let mut sources = HashSet::new();
    for (index, source) in paths.iter().enumerate() {
        let path = Path::new(source);
        let old = path
            .file_name()
            .ok_or_else(|| invalid("Missing filename"))?
            .to_string_lossy();
        let stem = path.file_stem().unwrap().to_string_lossy();
        let ext = path.extension().map(|s| s.to_string_lossy());
        let part = match opts.apply_to.as_str() {
            "name" => &*stem,
            "extension" => ext.as_deref().unwrap_or(""),
            "both" => &*old,
            _ => return Err(invalid("Invalid applyTo")),
        };
        let replace = replacement(opts, index, path, &vars)?;
        let text = if opts.search.is_empty() {
            if replace.is_empty() {
                part.to_owned()
            } else {
                replace
            }
        } else {
            let limit = if opts.match_all { 0 } else { 1 };
            if opts.use_regex {
                re.replacen(part, limit, replace.as_str()).into_owned()
            } else {
                re.replacen(part, limit, regex::NoExpand(&replace))
                    .into_owned()
            }
        };
        let text = transform(&text, &opts.text_case)?;
        let new_name = match opts.apply_to.as_str() {
            "name" if ext.is_some() => format!("{text}.{}", ext.unwrap()),
            "extension" if text.is_empty() => stem.into_owned(),
            "extension" => format!("{stem}.{text}"),
            _ => text,
        };
        let bad =
            matches!(new_name.as_str(), "" | "." | "..") || new_name.contains(['/', '\\', '\0']);
        let target = if bad {
            path.to_owned()
        } else {
            path.with_file_name(&new_name)
        };
        *counts.entry(target.clone()).or_insert(0usize) += 1;
        sources.insert(path.to_owned());
        result.push(RenamePreviewItem {
            source_path: source.clone(),
            target_path: target.display().to_string(),
            changed: new_name != old,
            old_name: old.into_owned(),
            new_name,
            conflict: bad.then(|| "Invalid filename".into()),
        });
    }
    for item in &mut result {
        let target = Path::new(&item.target_path);
        if item.conflict.is_none() {
            if counts[target] > 1 {
                item.conflict = Some("Duplicate target".into())
            } else if occupied(target, &sources)? {
                item.conflict = Some("Destination exists".into())
            }
        }
    }
    Ok(result)
}

// Never overwrite a file created between preview, staging and commit.
#[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}
#[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    if let Err(e) = fs::remove_file(from) {
        let _ = fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

pub fn apply_batch_rename(items: &[RenamePair]) -> Result<RenameApplyResult> {
    let mut sources = HashSet::new();
    let mut targets = HashSet::new();
    let mut moves = vec![];
    let mut undo_pairs = vec![];
    for pair in items {
        let src = Path::new(&pair.source_path);
        let dst = Path::new(&pair.target_path);
        if src.parent() != dst.parent()
            || dst.file_name().is_none()
            || !fs::symlink_metadata(src)?.is_file()
        {
            return Err(invalid("Expected regular files within the same directory"));
        }
        if !sources.insert(src.to_owned()) || !targets.insert(dst) {
            return Err(invalid("Duplicate source or target"));
        }
        if src == dst {
            continue;
        }
        let temp = src.with_file_name(format!(".orion-{}", uuid::Uuid::new_v4()));
        moves.push((src, temp, dst));
        undo_pairs.push(RenamePair {
            source_path: pair.target_path.clone(),
            target_path: pair.source_path.clone(),
        });
    }
    for dst in targets {
        if occupied(dst, &sources)? {
            return Err(invalid("Destination exists"));
        }
    }
    execute_moves(&moves, move_file)?;
    Ok(RenameApplyResult {
        renamed_count: undo_pairs.len(),
        undo_pairs,
    })
}

fn execute_moves(
    moves: &[(&Path, PathBuf, &Path)],
    mut move_file: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    // Reverse the completed operations on either staging or commit failure.
    let mut log: Vec<(&Path, &Path)> = vec![];
    let stage = moves.iter().map(|(src, temp, _)| (*src, temp.as_path()));
    let commit = moves.iter().map(|(_, temp, dst)| (temp.as_path(), *dst));
    for (from, to) in stage.chain(commit) {
        if let Err(err) = move_file(from, to) {
            let mut errors = vec![format!("{} -> {}: {err}", from.display(), to.display())];
            for (old, new) in log.into_iter().rev() {
                if let Err(e) = move_file(new, old) {
                    errors.push(format!(
                        "Rollback {} -> {}: {e}",
                        new.display(),
                        old.display()
                    ))
                }
            }
            return Err(OrionError::Other(errors.join("\n")));
        }
        log.push((from, to));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transforms_and_conflicts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths = ["PicA.JPG", "PicB.JPG"].map(|n| dir.path().join(n).display().to_string());
        for p in &paths {
            fs::File::create(p)?.set_modified(
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000),
            )?;
        }
        let mut opts = RenameOptions {
            search: "pic(.)".into(),
            replace: "$1-$YYYY-${}-${start=4,padding=3,increment=2}".into(),
            use_regex: true,
            enumerate_items: true,
            text_case: "lower".into(),
            ..Default::default()
        };
        let rows = preview_batch_rename(&paths, &opts)?;
        assert_eq!(rows[0].new_name, "a-2020-1-004.JPG");
        assert_eq!(rows[1].new_name, "b-2020-2-006.JPG");
        opts.replace = "same".into();
        assert!(
            preview_batch_rename(&paths, &opts)?
                .iter()
                .all(|r| r.conflict.is_some())
        );
        fs::write(dir.path().join("same.JPG"), "existing")?;
        assert!(
            preview_batch_rename(&paths[..1], &opts)?[0]
                .conflict
                .is_some()
        );
        opts = RenameOptions {
            apply_to: "extension".into(),
            text_case: "lower".into(),
            ..Default::default()
        };
        assert_eq!(preview_batch_rename(&paths, &opts)?[0].new_name, "PicA.jpg");
        opts = RenameOptions {
            search: "p".into(),
            replace: "x".into(),
            match_all: true,
            ..Default::default()
        };
        assert_eq!(
            preview_batch_rename(&["Pip.txt".into()], &opts)?[0].new_name,
            "xix.txt"
        );
        Ok(())
    }

    #[test]
    fn rollback_after_partial_commit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        fs::write(&a, "first")?;
        fs::write(&b, "second")?;
        let moves = [
            (a.as_path(), dir.path().join("temp1"), b.as_path()),
            (b.as_path(), dir.path().join("temp2"), a.as_path()),
        ];
        let mut calls = 0;
        let result = execute_moves(&moves, |from, to| {
            calls += 1;
            if calls == 4 {
                return Err(io::Error::other("simulated failure"));
            }
            move_file(from, to)
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&a)?, b"first");
        assert_eq!(fs::read(&b)?, b"second");
        assert_eq!(fs::read_dir(dir.path())?.count(), 2);
        Ok(())
    }

    #[test]
    fn swap_and_undo() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = |n: &str| dir.path().join(n).display().to_string();
        let pair = |a: &str, b: &str| RenamePair {
            source_path: path(a),
            target_path: path(b),
        };
        fs::write(path("a"), "first")?;
        fs::write(path("b"), "second")?;
        assert!(apply_batch_rename(&[pair("a", "b")]).is_err());
        let result = apply_batch_rename(&[pair("a", "b"), pair("b", "a")])?;
        assert_eq!(result.renamed_count, 2);
        assert_eq!(fs::read(path("b"))?, b"first");
        assert_eq!(fs::read(path("a"))?, b"second");
        apply_batch_rename(&result.undo_pairs)?;
        assert_eq!(fs::read(path("a"))?, b"first");
        assert_eq!(fs::read(path("b"))?, b"second");
        Ok(())
    }
}

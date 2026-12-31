//! Batch Unzip: unlock archives with a regular passcode pattern.
//!
//! Example: pattern `XXX{num}` with range `0..=100` tries `XXX0`, `XXX1`, … `XXX100`.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{OrionError, Result};

pub const NUM_PLACEHOLDER: &str = "{num}";

/// Expand `template` over `start..=end`, replacing `{num}` with each number.
pub fn expand_template(template: &str, start: u32, end: u32) -> Result<Vec<String>> {
    if !template.contains(NUM_PLACEHOLDER) {
        return Err(OrionError::InvalidInput(format!(
            "passcode pattern must contain {NUM_PLACEHOLDER}, e.g. XXX{{num}}"
        )));
    }
    if end < start {
        return Err(OrionError::InvalidInput(format!(
            "range end ({end}) is smaller than start ({start})"
        )));
    }
    if end - start > 100_000 {
        return Err(OrionError::InvalidInput("passcode range is too large".into()));
    }
    Ok((start..=end)
        .map(|n| template.replace(NUM_PLACEHOLDER, &n.to_string()))
        .collect())
}

#[derive(Debug, Clone, Serialize)]
pub struct UnzipOutcome {
    pub archive: PathBuf,
    pub output_dir: PathBuf,
    /// Password that unlocked the archive, or `None` when it was not encrypted.
    pub password: Option<String>,
    pub extracted: usize,
    /// Set when the archive could not be unlocked with any candidate password.
    pub error: Option<String>,
}

fn try_extract(
    archive_path: &Path,
    password: Option<&str>,
    out_dir: &Path,
) -> std::result::Result<usize, String> {
    let file = File::open(archive_path).map_err(|e| e.to_string())?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("not a zip archive: {e}"))?;
    let mut extracted = 0;
    for i in 0..archive.len() {
        let mut entry = match password {
            Some(pw) => archive
                .by_index_decrypt(i, pw.as_bytes())
                .map_err(|e| e.to_string())?,
            None => archive.by_index(i).map_err(|e| e.to_string())?,
        };
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let dest = out_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut buf = Vec::new();
        entry
            .read_to_end_authenticated(&mut buf, true)
            .map_err(|e| e.to_string())?;
        fs::write(&dest, buf).map_err(|e| e.to_string())?;
        extracted += 1;
    }
    Ok(extracted)
}

/// Unzip one archive, trying `None` first, then every password from `candidates`.
pub fn unzip_one(
    archive_path: &Path,
    output_dir: &Path,
    candidates: &[String],
) -> UnzipOutcome {
    let mut outcome = UnzipOutcome {
        archive: archive_path.to_path_buf(),
        output_dir: output_dir.to_path_buf(),
        password: None,
        extracted: 0,
        error: None,
    };

    let mut last_err = String::new();
    for pw in std::iter::once(None).chain(candidates.iter().map(|s| Some(s.as_str()))) {
        if pw.is_some() {
            fs::remove_dir_all(output_dir).ok();
        }
        match try_extract(archive_path, pw, output_dir) {
            Ok(count) => {
                outcome.password = pw.map(str::to_string);
                outcome.extracted = count;
                return outcome;
            }
            Err(e) => last_err = e,
        }
    }
    fs::remove_dir_all(output_dir).ok();
    outcome.error = Some(if last_err.is_empty() {
        "could not unlock archive".into()
    } else {
        last_err
    });
    outcome
}

/// Unzip every `.zip` directly inside `dir`.
///
/// Each archive is extracted into `<out_root>/<archive name>/`; `out_root` defaults to `dir`.
pub fn batch_unzip(
    dir: &Path,
    template: &str,
    start: u32,
    end: u32,
    out_root: Option<&Path>,
) -> Result<Vec<UnzipOutcome>> {
    if !dir.is_dir() {
        return Err(OrionError::NotFound(dir.display().to_string()));
    }
    if template.is_empty() {
        return Err(OrionError::InvalidInput("passcode pattern is empty".into()));
    }
    let candidates = if template.contains(NUM_PLACEHOLDER) {
        expand_template(template, start, end)?
    } else {
        vec![template.to_string()]
    };

    let mut archives: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")))
        .collect();
    archives.sort();

    let root = out_root.unwrap_or(dir);
    let outcomes = archives
        .iter()
        .map(|archive| {
            let stem = archive.file_stem().unwrap_or_default().to_string_lossy();
            unzip_one(archive, &root.join(stem.as_ref()), &candidates)
        })
        .collect();
    Ok(outcomes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_template() {
        let c = expand_template("XXX{num}", 0, 3).unwrap();
        assert_eq!(c, vec!["XXX0", "XXX1", "XXX2", "XXX3"]);
    }

    #[test]
    fn template_requires_placeholder() {
        assert!(expand_template("XXX", 0, 100).is_err());
    }
}

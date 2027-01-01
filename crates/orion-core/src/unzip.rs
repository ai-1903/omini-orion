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
//! Batch Unzip: unlock archives with a regular passcode pattern.
//!
//! Example: pattern `XXX{num}` with range `0..=100` tries `XXX0`, `XXX1`, … `XXX100`.
//! Templates may also reference archive file names with `{filename}`: the archive
//! stem is tokenized into letters, digits and separators, and password fragments
//! are assembled from selected tokens and characters (e.g. `S84` from `AS_134584`).

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{OrionError, Result};

pub const NUM_PLACEHOLDER: &str = "{num}";
pub const FILENAME_PLACEHOLDER: &str = "{filename}";

/// A contiguous run of characters of one kind within an archive file-name stem.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilenameToken {
    pub index: usize,
    /// One of `"letters"`, `"digits"`, `"separator"`, or `"other"`.
    pub kind: String,
    pub text: String,
}

/// Selects characters from one [`FilenameToken`] to build a `{filename}` value.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilenameSliceRule {
    pub token_index: usize,
    pub token_kind: String,
    /// `None` = the entire token. `Some(i)` where `i >= 0` = 0-based char from the
    /// start; `i < 0` = char from the end (`-1` = last char, `-2` = 2nd-to-last).
    pub char_index: Option<i32>,
}

/// One `.zip` file discovered by [`scan_dir`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedArchive {
    pub file_name: String,
    pub stem: String,
    pub tokens: Vec<FilenameToken>,
}

/// Result of scanning a directory for `.zip` archives.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnzipScanResult {
    pub archives: Vec<ScannedArchive>,
    pub pattern_summary: String,
}

fn char_kind(ch: char) -> &'static str {
    if ch.is_ascii_alphabetic() {
        "letters"
    } else if ch.is_ascii_digit() {
        "digits"
    } else if ch.is_ascii() {
        "separator"
    } else {
        "other"
    }
}

/// Splits an archive stem into contiguous letter, digit, separator, and other runs.
///
/// Example: `"AS_134584"` yields `letters "AS"`, `separator "_"`, `digits "134584"`.
pub fn tokenize_stem(stem: &str) -> Vec<FilenameToken> {
    let mut tokens: Vec<FilenameToken> = Vec::new();
    for ch in stem.chars() {
        let kind = char_kind(ch);
        if let Some(last) = tokens.last_mut() {
            if last.kind == kind {
                last.text.push(ch);
                continue;
            }
        }
        let index = tokens.len();
        tokens.push(FilenameToken {
            index,
            kind: kind.to_string(),
            text: ch.to_string(),
        });
    }
    tokens
}

/// Builds the `{filename}` replacement for `stem` from `rules`.
///
/// Returns the whole stem when `rules` is empty. Missing tokens and out-of-range
/// character indexes are skipped.
pub fn extract_filename_var(stem: &str, rules: &[FilenameSliceRule]) -> String {
    if rules.is_empty() {
        return stem.to_string();
    }
    let tokens = tokenize_stem(stem);
    let mut out = String::new();
    for rule in rules {
        let Some(token) = tokens.get(rule.token_index) else {
            continue;
        };
        match rule.char_index {
            None => out.push_str(&token.text),
            Some(idx) => {
                let chars: Vec<char> = token.text.chars().collect();
                let picked = if idx >= 0 {
                    chars.get(idx as usize)
                } else {
                    chars
                        .len()
                        .checked_sub(idx.unsigned_abs() as usize)
                        .and_then(|pos| chars.get(pos))
                };
                if let Some(ch) = picked {
                    out.push(*ch);
                }
            }
        }
    }
    out
}

fn token_signature(tokens: &[FilenameToken]) -> String {
    tokens
        .iter()
        .map(|token| token.kind.as_str())
        .collect::<Vec<_>>()
        .join(" + ")
}

fn summarize_patterns(archives: &[ScannedArchive]) -> String {
    let count = archives.len();
    if count == 0 {
        return "No .zip archives found".to_string();
    }
    let first = token_signature(&archives[0].tokens);
    let all_same = archives
        .iter()
        .all(|archive| token_signature(&archive.tokens) == first);
    if all_same {
        if count == 1 {
            format!("1 archive matches: {first}")
        } else {
            format!("All {count} archives match: {first}")
        }
    } else {
        format!("Mixed filename patterns across {count} archives")
    }
}

/// Scans `.zip` files directly inside `dir` and tokenizes their file-name stems.
pub fn scan_dir(dir: &Path) -> Result<UnzipScanResult> {
    if !dir.is_dir() {
        return Err(OrionError::NotFound(dir.display().to_string()));
    }
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file() && is_zip(path))
        .collect();
    paths.sort();

    let archives: Vec<ScannedArchive> = paths
        .iter()
        .map(|path| {
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let stem = path
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let tokens = tokenize_stem(&stem);
            ScannedArchive {
                file_name,
                stem,
                tokens,
            }
        })
        .collect();
    let pattern_summary = summarize_patterns(&archives);
    Ok(UnzipScanResult {
        archives,
        pattern_summary,
    })
}

fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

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

/// Resolves the candidate passwords for one archive stem: fills in `{filename}`
/// (using `rules`) first, then expands `{num}` over `start..=end` when present.
fn resolve_candidates(
    template: &str,
    stem: &str,
    start: u32,
    end: u32,
    rules: &[FilenameSliceRule],
) -> Result<Vec<String>> {
    let resolved = if template.contains(FILENAME_PLACEHOLDER) {
        template.replace(
            FILENAME_PLACEHOLDER,
            &extract_filename_var(stem, rules),
        )
    } else {
        template.to_string()
    };
    if resolved.contains(NUM_PLACEHOLDER) {
        expand_template(&resolved, start, end)
    } else {
        Ok(vec![resolved])
    }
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
///
/// `template` may contain `{num}` (expanded over `start..=end`), `{filename}`
/// (replaced per archive with [`extract_filename_var`] using `filename_rules`),
/// both, or neither (used as a literal password).
pub fn batch_unzip(
    dir: &Path,
    template: &str,
    start: u32,
    end: u32,
    out_root: Option<&Path>,
    filename_rules: Option<&[FilenameSliceRule]>,
) -> Result<Vec<UnzipOutcome>> {
    if !dir.is_dir() {
        return Err(OrionError::NotFound(dir.display().to_string()));
    }
    if template.is_empty() {
        return Err(OrionError::InvalidInput("passcode pattern is empty".into()));
    }
    let rules = filename_rules.unwrap_or(&[]);
    // Validate the template and range up front, even when there are no archives.
    if !template.contains(FILENAME_PLACEHOLDER) {
        resolve_candidates(template, "", start, end, rules)?;
    }

    let mut archives: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && is_zip(p))
        .collect();
    archives.sort();

    let root = out_root.unwrap_or(dir);
    let mut outcomes = Vec::with_capacity(archives.len());
    for archive in &archives {
        let stem = archive
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let candidates = resolve_candidates(template, &stem, start, end, rules)?;
        outcomes.push(unzip_one(archive, &root.join(&stem), &candidates));
    }
    Ok(outcomes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-unzip-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_zip(path: &Path, name: &str, content: &[u8], password: Option<&str>) {
        let file = File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = match password {
            Some(pw) => zip::write::SimpleFileOptions::default()
                .with_aes_encryption(zip::AesMode::Aes256, pw),
            None => zip::write::SimpleFileOptions::default(),
        };
        writer.start_file(name, options).unwrap();
        writer.write_all(content).unwrap();
        writer.finish().unwrap();
    }

    #[test]
    fn expands_template() {
        let c = expand_template("XXX{num}", 0, 3).unwrap();
        assert_eq!(c, vec!["XXX0", "XXX1", "XXX2", "XXX3"]);
    }

    #[test]
    fn template_requires_placeholder() {
        assert!(expand_template("XXX", 0, 100).is_err());
    }

    #[test]
    fn tokenizes_archive_stem() {
        let tokens = tokenize_stem("AS_134584");
        assert_eq!(tokens.len(), 3);
        assert_eq!(
            (tokens[0].index, tokens[0].kind.as_str(), tokens[0].text.as_str()),
            (0, "letters", "AS")
        );
        assert_eq!(
            (tokens[1].index, tokens[1].kind.as_str(), tokens[1].text.as_str()),
            (1, "separator", "_")
        );
        assert_eq!(
            (tokens[2].index, tokens[2].kind.as_str(), tokens[2].text.as_str()),
            (2, "digits", "134584")
        );

        let mixed = tokenize_stem("ab-12 cd");
        let kinds: Vec<&str> = mixed.iter().map(|t| t.kind.as_str()).collect();
        assert_eq!(kinds, vec!["letters", "separator", "digits", "separator", "letters"]);

        let unicode = tokenize_stem("报告_01");
        let kinds: Vec<&str> = unicode.iter().map(|t| t.kind.as_str()).collect();
        assert_eq!(kinds, vec!["other", "separator", "digits"]);
        assert_eq!(unicode[0].text, "报告");
    }

    #[test]
    fn extracts_filename_var_from_rules() {
        let rules = [
            FilenameSliceRule {
                token_index: 0,
                token_kind: "letters".into(),
                char_index: Some(1),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-2),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-1),
            },
        ];
        assert_eq!(extract_filename_var("AS_134584", &rules), "S84");

        // Empty rules keep the whole stem.
        assert_eq!(extract_filename_var("AS_134584", &[]), "AS_134584");

        // Whole tokens, missing tokens, and out-of-range indexes are handled safely.
        let whole = [
            FilenameSliceRule {
                token_index: 0,
                token_kind: "letters".into(),
                char_index: None,
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: None,
            },
            FilenameSliceRule {
                token_index: 9,
                token_kind: "digits".into(),
                char_index: None,
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(99),
            },
        ];
        assert_eq!(extract_filename_var("AS_134584", &whole), "AS134584");
    }

    #[test]
    fn scans_directory_and_summarizes_patterns() {
        let dir = temp_dir("scan");
        write_zip(&dir.join("AS_134584.zip"), "a.txt", b"a", None);
        write_zip(&dir.join("AB_000001.zip"), "b.txt", b"b", None);
        write_zip(&dir.join("CD_999999.zip"), "c.txt", b"c", None);
        fs::write(dir.join("ignore.txt"), b"not an archive").unwrap();

        let result = scan_dir(&dir).unwrap();
        assert_eq!(result.archives.len(), 3);
        let names: Vec<&str> = result
            .archives
            .iter()
            .map(|a| a.file_name.as_str())
            .collect();
        assert_eq!(names, vec!["AB_000001.zip", "AS_134584.zip", "CD_999999.zip"]);
        assert_eq!(result.archives[1].stem, "AS_134584");
        assert_eq!(result.archives[1].tokens.len(), 3);
        assert_eq!(
            result.pattern_summary,
            "All 3 archives match: letters + separator + digits"
        );

        // Adding an archive with a different shape makes the summary mixed.
        write_zip(&dir.join("report-final.zip"), "d.txt", b"d", None);
        let mixed = scan_dir(&dir).unwrap();
        assert_eq!(mixed.archives.len(), 4);
        assert_eq!(
            mixed.pattern_summary,
            "Mixed filename patterns across 4 archives"
        );

        let empty = temp_dir("scan-empty");
        let none = scan_dir(&empty).unwrap();
        assert!(none.archives.is_empty());
        assert_eq!(none.pattern_summary, "No .zip archives found");

        let missing = scan_dir(&dir.join("missing"));
        assert!(matches!(missing, Err(OrionError::NotFound(_))));

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn resolves_filename_placeholder_candidates() {
        let rules = [
            FilenameSliceRule {
                token_index: 0,
                token_kind: "letters".into(),
                char_index: Some(1),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-2),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-1),
            },
        ];
        // {filename} alone resolves to one password.
        assert_eq!(
            resolve_candidates("{filename}", "AS_134584", 0, 10, &rules).unwrap(),
            vec!["S84".to_string()]
        );
        // {filename} combined with {num} expands over the range.
        assert_eq!(
            resolve_candidates("pw-{filename}-{num}", "AS_134584", 1, 2, &rules).unwrap(),
            vec!["pw-S84-1".to_string(), "pw-S84-2".to_string()]
        );
        // Without rules the whole stem is used.
        assert_eq!(
            resolve_candidates("{filename}", "AS_134584", 0, 10, &[]).unwrap(),
            vec!["AS_134584".to_string()]
        );
        // A template without placeholders is a literal candidate.
        assert_eq!(
            resolve_candidates("literal", "AS_134584", 0, 10, &rules).unwrap(),
            vec!["literal".to_string()]
        );
    }

    #[test]
    fn batch_unzip_unlocks_with_filename_placeholder() {
        let dir = temp_dir("batch");
        let password = "S84";
        write_zip(&dir.join("AS_134584.zip"), "secret.txt", b"secret", Some(password));

        let rules = [
            FilenameSliceRule {
                token_index: 0,
                token_kind: "letters".into(),
                char_index: Some(1),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-2),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-1),
            },
        ];
        let outcomes = batch_unzip(&dir, "{filename}", 0, 0, None, Some(&rules)).unwrap();
        assert_eq!(outcomes.len(), 1);
        let outcome = &outcomes[0];
        assert!(outcome.error.is_none(), "unexpected error: {:?}", outcome.error);
        assert_eq!(outcome.password.as_deref(), Some(password));
        assert_eq!(outcome.extracted, 1);
        assert_eq!(
            fs::read(dir.join("AS_134584").join("secret.txt")).unwrap(),
            b"secret"
        );

        // Wrong rule selection fails to unlock.
        let wrong = [FilenameSliceRule {
            token_index: 0,
            token_kind: "letters".into(),
            char_index: None,
        }];
        let outcomes = batch_unzip(&dir, "{filename}", 0, 0, None, Some(&wrong)).unwrap();
        assert_eq!(outcomes[0].password, None);
        assert!(outcomes[0].error.is_some());

        // {filename} combined with {num}.
        let numbered = temp_dir("batch-num");
        write_zip(&numbered.join("AS_134584.zip"), "n.txt", b"n", Some("S84-7"));
        let numbered_rules = [
            FilenameSliceRule {
                token_index: 0,
                token_kind: "letters".into(),
                char_index: Some(1),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-2),
            },
            FilenameSliceRule {
                token_index: 2,
                token_kind: "digits".into(),
                char_index: Some(-1),
            },
        ];
        let outcomes =
            batch_unzip(&numbered, "{filename}-{num}", 5, 9, None, Some(&numbered_rules)).unwrap();
        assert_eq!(outcomes[0].password.as_deref(), Some("S84-7"));
        assert_eq!(outcomes[0].extracted, 1);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&numbered);
    }
}

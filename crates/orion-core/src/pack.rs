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
//! Quick Pack: pack files and folders into a `.tar` or `.tar.gz` archive.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::{Compression, write::GzEncoder};

use crate::{OrionError, Result};

/// Archive format used by [`pack_with_options`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackMode {
    /// Plain uncompressed `.tar`.
    Tar,
    /// Gzip-compressed `.tar.gz`.
    TarGz,
}

/// Sum of the content sizes of all regular files at `path`, recursing into directories.
fn sum_input_bytes(path: &Path) -> Result<u64> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        let mut total = 0;
        for entry in std::fs::read_dir(path)? {
            total += sum_input_bytes(&entry?.path())?;
        }
        Ok(total)
    } else if metadata.is_file() {
        Ok(metadata.len())
    } else {
        // Symlinks and other special entries store no file content.
        Ok(0)
    }
}

/// Writer wrapper that reports the completion percentage of the bytes written.
struct ProgressWriter<'a, W, F: FnMut(u8)> {
    inner: W,
    total_bytes: u64,
    written: u64,
    last_percent: u8,
    on_progress: &'a mut F,
}

impl<W: Write, F: FnMut(u8)> ProgressWriter<'_, W, F> {
    /// Emits the current integer percentage whenever it advances. Values during
    /// writing are capped at 99 so `100` is only reported by [`Self::finish`].
    fn update(&mut self) {
        if self.total_bytes == 0 {
            return;
        }
        let percent = ((self.written as u128 * 100) / self.total_bytes as u128).min(99) as u8;
        if percent > self.last_percent {
            self.last_percent = percent;
            (self.on_progress)(percent);
        }
    }

    /// Flushes the underlying writer and always reports `100` once.
    fn finish(mut self) -> std::io::Result<W> {
        self.inner.flush()?;
        if self.last_percent < 100 {
            self.last_percent = 100;
            (self.on_progress)(100);
        }
        Ok(self.inner)
    }
}

impl<W: Write, F: FnMut(u8)> Write for ProgressWriter<'_, W, F> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.written += written as u64;
        self.update();
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn append_inputs<W: Write>(builder: &mut tar::Builder<W>, paths: &[PathBuf]) -> Result<()> {
    builder.follow_symlinks(false);
    for path in paths {
        let name = path
            .file_name()
            .ok_or_else(|| OrionError::InvalidInput(format!("cannot pack {}", path.display())))?;
        if path.is_dir() {
            builder.append_dir_all(name, path)?;
        } else {
            builder.append_path_with_name(path, name)?;
        }
    }
    Ok(())
}

/// Create a `.tar` archive at `output` containing `paths`.
///
/// Entries are stored under each input's file name (no absolute paths).
pub fn pack(paths: &[PathBuf], output: &Path) -> Result<PathBuf> {
    pack_with_options(paths, output, PackMode::TarGz, 6, |_| {})
}

/// Create a `.tar` or `.tar.gz` archive at `output` containing `paths`.
///
/// `compression_level` is clamped to `0..=9` (ignored for [`PackMode::Tar`]).
/// `on_progress` receives monotonically increasing percentages `0..=100`; `100`
/// is always emitted on completion (including for empty input).
pub fn pack_with_options<F: FnMut(u8)>(
    paths: &[PathBuf],
    output: &Path,
    mode: PackMode,
    compression_level: u32,
    mut on_progress: F,
) -> Result<PathBuf> {
    if paths.is_empty() {
        return Err(OrionError::InvalidInput("no input paths given".into()));
    }
    for p in paths {
        if !p.exists() {
            return Err(OrionError::NotFound(p.display().to_string()));
        }
    }
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    let total_bytes = paths
        .iter()
        .try_fold(0u64, |total, path| -> Result<u64> {
            Ok(total + sum_input_bytes(path)?)
        })?;

    let file = File::create(output)?;
    let writer = ProgressWriter {
        inner: file,
        total_bytes,
        written: 0,
        last_percent: 0,
        on_progress: &mut on_progress,
    };

    match mode {
        PackMode::Tar => {
            let mut builder = tar::Builder::new(writer);
            append_inputs(&mut builder, paths)?;
            builder.into_inner()?.finish()?;
        }
        PackMode::TarGz => {
            let level = compression_level.min(9);
            let encoder = GzEncoder::new(writer, Compression::new(level));
            let mut builder = tar::Builder::new(encoder);
            append_inputs(&mut builder, paths)?;
            let encoder = builder.into_inner()?;
            let writer = encoder.finish()?;
            writer.finish()?;
        }
    }
    Ok(output.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-pack-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn packs_a_directory() {
        let tmp = temp_dir("default");
        let src = tmp.join("hello.txt");
        std::fs::write(&src, b"hi").unwrap();

        let out = tmp.join("out.tar.gz");
        pack(&[src.clone()], &out).unwrap();

        let decoder = flate2::read::GzDecoder::new(File::open(&out).unwrap());
        let mut archive = tar::Archive::new(decoder);
        let names: Vec<String> = archive
            .entries()
            .unwrap()
            .map(|e| e.unwrap().path().unwrap().display().to_string())
            .collect();
        assert_eq!(names, vec!["hello.txt"]);
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn packs_plain_tar() {
        let tmp = temp_dir("tar");
        let src = tmp.join("note.txt");
        std::fs::write(&src, b"plain tar content").unwrap();

        let out = tmp.join("out.tar");
        let mut percents = Vec::new();
        pack_with_options(&[src.clone()], &out, PackMode::Tar, 6, |p| percents.push(p)).unwrap();

        let bytes = std::fs::read(&out).unwrap();
        // Not gzip-wrapped.
        assert_ne!(&bytes[..2], &[0x1f, 0x8b]);

        let mut archive = tar::Archive::new(File::open(&out).unwrap());
        let mut entries = archive.entries().unwrap();
        let mut entry = entries.next().unwrap().unwrap();
        assert_eq!(entry.path().unwrap().display().to_string(), "note.txt");
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        assert_eq!(content, b"plain tar content");
        assert!(entries.next().is_none());

        assert_eq!(percents.last(), Some(&100));
        assert!(percents.windows(2).all(|w| w[0] <= w[1]));
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn tar_gz_respects_compression_level_and_progress() {
        let tmp = temp_dir("gzip");
        let src = tmp.join("data.bin");
        // Highly compressible payload so level 0 and level 9 differ clearly.
        let data = vec![b'a'; 128 * 1024];
        std::fs::write(&src, &data).unwrap();

        let out_low = tmp.join("low.tar.gz");
        let mut low_percents = Vec::new();
        pack_with_options(&[src.clone()], &out_low, PackMode::TarGz, 0, |p| {
            low_percents.push(p)
        })
        .unwrap();

        let out_high = tmp.join("high.tar.gz");
        let mut high_percents = Vec::new();
        // Out-of-range levels are clamped rather than rejected.
        pack_with_options(&[src.clone()], &out_high, PackMode::TarGz, 42, |p| {
            high_percents.push(p)
        })
        .unwrap();

        let low_len = std::fs::metadata(&out_low).unwrap().len();
        let high_len = std::fs::metadata(&out_high).unwrap().len();
        assert!(high_len < low_len, "level 9 ({high_len}) should beat level 0 ({low_len})");

        for (out, percents) in [(&out_low, &low_percents), (&out_high, &high_percents)] {
            let bytes = std::fs::read(out).unwrap();
            assert_eq!(&bytes[..2], &[0x1f, 0x8b]);
            assert_eq!(percents.last(), Some(&100));
            assert!(percents.windows(2).all(|w| w[0] <= w[1]), "progress must be monotonic");
            assert!(percents.iter().all(|p| *p <= 100));
            let decoder = flate2::read::GzDecoder::new(File::open(out).unwrap());
            let mut archive = tar::Archive::new(decoder);
            let names: Vec<String> = archive
                .entries()
                .unwrap()
                .map(|e| e.unwrap().path().unwrap().display().to_string())
                .collect();
            assert_eq!(names, vec!["data.bin"]);
        }
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn empty_input_still_reports_100() {
        let tmp = temp_dir("empty");
        let src = tmp.join("empty.txt");
        std::fs::write(&src, b"").unwrap();

        let out = tmp.join("empty.tar.gz");
        let mut percents = Vec::new();
        pack_with_options(&[src], &out, PackMode::TarGz, 6, |p| percents.push(p)).unwrap();
        assert_eq!(percents, vec![100]);
        std::fs::remove_dir_all(&tmp).ok();
    }
}

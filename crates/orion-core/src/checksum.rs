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
//! Streaming file checksums (MD5 + SHA-256).

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use md5::Md5;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::{OrionError, Result};

/// Size of the read buffer used while streaming the file.
const READ_BUFFER_SIZE: usize = 64 * 1024;

/// Checksums and byte size of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChecksumResult {
    /// Lowercase hexadecimal MD5 digest.
    pub md5: String,
    /// Lowercase hexadecimal SHA-256 digest.
    pub sha256: String,
    /// File size in bytes.
    pub size: u64,
}

/// Compute MD5 and SHA-256 for the file at `path`.
///
/// The file is streamed in fixed-size chunks so large files do not need to fit in memory.
/// Returns [`OrionError::NotFound`] when `path` does not exist or is not a regular file.
pub fn compute_file(path: &Path) -> Result<ChecksumResult> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(OrionError::NotFound(path.display().to_string()));
        }
        Err(err) => return Err(err.into()),
    };

    if !metadata.is_file() {
        return Err(OrionError::NotFound(path.display().to_string()));
    }

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(READ_BUFFER_SIZE, file);
    let mut md5 = Md5::new();
    let mut sha256 = Sha256::new();
    let mut buffer = vec![0u8; READ_BUFFER_SIZE];
    let mut size: u64 = 0;

    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        md5.update(&buffer[..read]);
        sha256.update(&buffer[..read]);
        size += read as u64;
    }

    Ok(ChecksumResult {
        md5: format!("{:x}", md5.finalize()),
        sha256: format!("{:x}", sha256.finalize()),
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Create a unique temporary file with the given contents, returning its path.
    fn temp_file(contents: &[u8]) -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "orion-checksum-test-{}-{}.bin",
            std::process::id(),
            id
        ));
        std::fs::write(&path, contents).expect("write temp file");
        path
    }

    #[test]
    fn empty_file_digests() {
        let path = temp_file(b"");
        let result = compute_file(&path).expect("compute checksum");
        std::fs::remove_file(&path).ok();

        assert_eq!(result.md5, "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(
            result.sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(result.size, 0);
    }

    #[test]
    fn hello_orion_digests() {
        let path = temp_file(b"hello orion");
        let result = compute_file(&path).expect("compute checksum");
        std::fs::remove_file(&path).ok();

        assert_eq!(result.md5, "b15059fde5ccd9d871871b5314fea11f");
        assert_eq!(
            result.sha256,
            "100be08c455105015a189d732310a213dee12c270527797c2dc94f6ccef66f7f"
        );
        assert_eq!(result.size, 11);
    }

    #[test]
    fn large_file_streams_correctly() {
        // Larger than the read buffer to exercise multi-chunk streaming.
        let contents = vec![b'a'; READ_BUFFER_SIZE * 2 + 123];
        let path = temp_file(&contents);
        let result = compute_file(&path).expect("compute checksum");
        std::fs::remove_file(&path).ok();

        let mut expected_md5 = Md5::new();
        expected_md5.update(&contents);
        let mut expected_sha256 = Sha256::new();
        expected_sha256.update(&contents);

        assert_eq!(result.md5, format!("{:x}", expected_md5.finalize()));
        assert_eq!(result.sha256, format!("{:x}", expected_sha256.finalize()));
        assert_eq!(result.size, contents.len() as u64);
    }

    #[test]
    fn missing_file_is_not_found() {
        let path = std::env::temp_dir().join(format!(
            "orion-checksum-missing-{}.bin",
            std::process::id()
        ));
        let result = compute_file(&path);
        assert!(matches!(result, Err(OrionError::NotFound(_))));
    }

    #[test]
    fn directory_is_not_found() {
        let result = compute_file(&std::env::temp_dir());
        assert!(matches!(result, Err(OrionError::NotFound(_))));
    }
}

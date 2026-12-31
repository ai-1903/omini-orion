//! Quick Pack: pack files and folders into a `.tar.gz` archive.

use std::fs::File;
use std::path::{Path, PathBuf};

use flate2::{Compression, write::GzEncoder};

use crate::{OrionError, Result};

/// Create a gzip-compressed tar archive at `output` containing `paths`.
///
/// Entries are stored under each input's file name (no absolute paths).
pub fn pack(paths: &[PathBuf], output: &Path) -> Result<PathBuf> {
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

    let file = File::create(output)?;
    let encoder = GzEncoder::new(file, Compression::default());
    let mut builder = tar::Builder::new(encoder);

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

    let encoder = builder.into_inner()?;
    encoder.finish()?;
    Ok(output.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_a_directory() {
        let tmp = std::env::temp_dir().join(format!("orion-pack-test-{}", std::process::id()));
        let src = tmp.join("hello.txt");
        std::fs::create_dir_all(&tmp).unwrap();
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
}

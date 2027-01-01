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
use crate::{OrionError, Result};
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader,
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
    imageops::FilterType,
};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

fn quality_default() -> u8 {
    85
}
fn strip_default() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertImageRequest {
    pub inputs: Vec<String>,
    pub target_format: String,
    #[serde(default = "quality_default")]
    pub quality: u8,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    #[serde(default = "strip_default")]
    pub strip_metadata: bool,
    pub output_dir: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertedImageItem {
    pub source_path: String,
    pub output_path: String,
    pub source_bytes: u64,
    pub output_bytes: u64,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub saved_percent: f64,
}

pub fn convert_images(req: ConvertImageRequest) -> Result<Vec<ConvertedImageItem>> {
    validate(&req)?;
    req.inputs
        .iter()
        .map(|source| {
            convert_one(source, &req).map_err(|e| OrionError::Other(format!("{source}: {e}")))
        })
        .collect()
}

pub fn estimate_converted_bytes(req: ConvertImageRequest) -> Result<u64> {
    validate(&req)?;
    req.inputs.iter().try_fold(0, |total, source| {
        let mut buffer = std::io::Cursor::new(Vec::new());
        encode(Path::new(source), &req, &mut buffer)
            .map_err(|e| OrionError::Other(format!("{source}: {e}")))?;
        Ok(total + buffer.get_ref().len() as u64)
    })
}

fn validate(req: &ConvertImageRequest) -> Result<()> {
    if !matches!(
        req.target_format.as_str(),
        "png" | "jpeg" | "webp" | "bmp" | "ico"
    ) || req.inputs.is_empty()
        || !(1..=100).contains(&req.quality)
        || req.max_width == Some(0)
        || req.max_height == Some(0)
    {
        return Err(OrionError::InvalidInput(
            "Expected images, a supported format, quality 1–100 and positive dimensions".into(),
        ));
    }
    Ok(())
}

fn image_error(err: impl std::fmt::Display) -> OrionError {
    OrionError::Other(err.to_string())
}

fn encode(
    path: &Path,
    req: &ConvertImageRequest,
    mut file: impl Write + std::io::Seek,
) -> Result<(u32, u32)> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()
        .map_err(image_error)?;
    let exif = if req.strip_metadata {
        None
    } else {
        decoder.exif_metadata().map_err(image_error)?
    };
    let mut img = DynamicImage::from_decoder(decoder).map_err(image_error)?;
    let fmt = req.target_format.as_str();
    let limit = if fmt == "ico" { 256 } else { u32::MAX };
    let w = req.max_width.unwrap_or(img.width()).min(limit);
    let h = req.max_height.unwrap_or(img.height()).min(limit);
    if img.width() > w || img.height() > h {
        img = img.resize(w, h, FilterType::Lanczos3);
    }
    let (width, height) = (img.width(), img.height());
    match fmt {
        "jpeg" => {
            let mut encoder = JpegEncoder::new_with_quality(&mut file, req.quality);
            if let Some(data) = exif {
                encoder.set_exif_metadata(data).map_err(image_error)?;
            }
            encoder.encode_image(&img.to_rgb8()).map_err(image_error)?;
        }
        "png" => {
            let mut encoder = PngEncoder::new(&mut file);
            if let Some(data) = exif {
                encoder.set_exif_metadata(data).map_err(image_error)?;
            }
            img.write_with_encoder(encoder).map_err(image_error)?;
        }
        "webp" => {
            if width > 16383 || height > 16383 {
                return Err(OrionError::InvalidInput(
                    "WebP dimensions cannot exceed 16383".into(),
                ));
            }
            let pixels = img.to_rgba8();
            let bytes = webp::Encoder::from_rgba(&pixels, width, height)
                .encode_simple(false, req.quality.into())
                .map_err(|e| OrionError::Other(format!("WebP encoding failed: {e:?}")))?;
            file.write_all(&bytes)?;
        }
        "bmp" | "ico" => DynamicImage::ImageRgba8(img.to_rgba8())
            .write_to(
                &mut file,
                if fmt == "bmp" {
                    ImageFormat::Bmp
                } else {
                    ImageFormat::Ico
                },
            )
            .map_err(image_error)?,
        _ => unreachable!(),
    }
    Ok((width, height))
}

fn convert_one(source: &str, req: &ConvertImageRequest) -> Result<ConvertedImageItem> {
    let path = Path::new(source);
    let source_bytes = fs::metadata(path)?.len();
    let fmt = req.target_format.as_str();
    let dir = req
        .output_dir
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(Path::new)
        .or_else(|| path.parent())
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    let (width, height) = encode(path, req, &mut file)?;
    file.flush()?;
    let output_bytes = file.as_file().metadata()?.len();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut index = 0u64;
    let output = loop {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!(" ({index})")
        };
        let candidate = dir.join(format!("{stem}{suffix}.{fmt}"));
        match file.persist_noclobber(&candidate) {
            Ok(_) => break candidate,
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                file = e.file;
                index += 1;
            }
            Err(e) => return Err(e.error.into()),
        }
    };
    Ok(ConvertedImageItem {
        source_path: source.into(),
        output_path: output.to_string_lossy().into_owned(),
        source_bytes,
        output_bytes,
        width,
        height,
        format: fmt.into(),
        saved_percent: 100.0 * (1.0 - output_bytes as f64 / source_bytes as f64),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn estimate_batch_does_not_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.png");
        DynamicImage::new_rgb8(32, 16).save(&path).unwrap();
        let output = dir.path().join("output");
        let mut req: ConvertImageRequest = serde_json::from_value(serde_json::json!({
            "inputs":[path,path],"targetFormat":"jpeg","quality":55,"maxHeight":8,
            "stripMetadata":false,"outputDir":output
        }))
        .unwrap();
        let total = estimate_converted_bytes(req.clone()).unwrap();
        assert!(!output.exists());
        assert_eq!(
            total,
            convert_images(req.clone())
                .unwrap()
                .iter()
                .map(|i| i.output_bytes)
                .sum::<u64>()
        );
        req.inputs.clear();
        assert!(estimate_converted_bytes(req).is_err());
    }

    #[test]
    fn conversion_and_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.png");
        let mut bytes = Vec::new();
        let mut png = PngEncoder::new(&mut bytes);
        png.set_exif_metadata(b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec())
            .unwrap();
        png.write_image(&[128; 8 * 4 * 4], 8, 4, image::ExtendedColorType::Rgba8)
            .unwrap();
        fs::write(&path, &bytes).unwrap();
        let metadata = |p: &Path| {
            ImageReader::open(p)
                .unwrap()
                .into_decoder()
                .unwrap()
                .exif_metadata()
                .unwrap()
        };
        assert!(metadata(&path).is_some());
        for fmt in ["jpeg", "webp", "png", "bmp", "ico"] {
            let req: ConvertImageRequest = serde_json::from_value(
                serde_json::json!({"inputs":[path],"targetFormat":fmt,"maxWidth":4}),
            )
            .unwrap();
            assert_eq!(req.quality, 85);
            let estimate = estimate_converted_bytes(req.clone()).unwrap();
            let item = convert_images(req).unwrap().remove(0);
            assert_eq!(estimate, item.output_bytes);
            let out = Path::new(&item.output_path);
            assert!(out.is_file());
            assert_eq!(image::image_dimensions(out).unwrap(), (4, 2));
            assert!(metadata(out).is_none());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }
}

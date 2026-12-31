//! QR Code: generate an SVG QR code from text.

use crate::{OrionError, Result};

/// Render `text` as a standalone SVG QR code, `size_px` wide and tall (default 256).
pub fn generate_svg(text: &str, size_px: Option<u32>) -> Result<String> {
    if text.is_empty() {
        return Err(OrionError::InvalidInput("text is empty".into()));
    }
    let code = qrcode::QrCode::new(text.as_bytes())
        .map_err(|e| OrionError::Other(format!("qr encode failed: {e}")))?;
    let size = size_px.unwrap_or(256).clamp(64, 2048);
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(size, size)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#0b1020"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders_svg() {
        let svg = super::generate_svg("https://example.com", Some(128)).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }
}

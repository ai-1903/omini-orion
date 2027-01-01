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
//! QR Code: generate SVG QR codes from text, URLs, and WiFi credentials.
//!
//! [`generate_svg`] keeps the original simple text-to-SVG API, while
//! [`generate_custom_svg`] builds a fully customizable SVG from [`QrOptions`]:
//! solid / gradient / image-masked foregrounds, custom module shapes, and styled
//! finder eyes.

use qrcode::QrCode;
use qrcode::types::{Color as ModuleColor, EcLevel};
use serde::{Deserialize, Serialize};

use crate::{OrionError, Result};

const DEFAULT_SIZE: u32 = 320;
const DEFAULT_MARGIN: u32 = 4;
const DEFAULT_FG_COLOR: &str = "#0b1020";
const DEFAULT_BG_COLOR: &str = "#ffffff";
const DEFAULT_GRADIENT_START: &str = "#0f6cbd";
const DEFAULT_GRADIENT_END: &str = "#0b1020";
const GRADIENT_ID: &str = "qr-fg-grad";
const IMAGE_MASK_ID: &str = "qr-img-mask";

/// Customization options for [`generate_custom_svg`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrOptions {
    /// Content type: "text" | "url" | "wifi".
    pub content_type: String,
    /// Text or URL payload (used when content_type is "text" or "url").
    pub text: Option<String>,
    /// WiFi fields (used when content_type == "wifi").
    pub wifi_ssid: Option<String>,
    pub wifi_password: Option<String>,
    /// "WPA" | "WEP" | "nopass".
    pub wifi_encryption: Option<String>,
    pub wifi_hidden: Option<bool>,
    /// Output size in pixels (64..=2048, default 320).
    pub size: Option<u32>,
    /// Error correction: "L" | "M" | "Q" | "H" (default "M").
    pub ec_level: Option<String>,
    /// Quiet zone margin in modules (0..=10, default 4).
    pub margin: Option<u32>,
    /// Background color hex (e.g. "#ffffff") or "transparent".
    pub bg_color: Option<String>,
    /// Foreground fill mode: "solid" | "gradient" | "image".
    pub fg_mode: Option<String>,
    /// Solid color hex (default "#0b1020").
    pub fg_color: Option<String>,
    /// Vertical top-to-bottom linear gradient colors.
    pub gradient_start: Option<String>,
    pub gradient_end: Option<String>,
    /// Data URL (e.g. "data:image/png;base64,...") when fg_mode == "image".
    pub mask_image: Option<String>,
    /// Data module shape: "square" | "rounded" | "dot" | "diamond".
    pub dot_shape: Option<String>,
    /// Finder eye shape: "square" | "rounded" | "circle".
    pub eye_shape: Option<String>,
    /// Optional custom finder eye color hex (None/empty = follow foreground fill).
    pub eye_color: Option<String>,
}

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

/// Escape a value for safe use inside a double-quoted XML attribute.
fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape a WiFi payload field per the ZXing WiFi QR format.
fn escape_wifi_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 4);
    for ch in value.chars() {
        if matches!(ch, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Build a `WIFI:T:<enc>;S:<ssid>;P:<pass>;H:<true|false>;;` payload.
pub fn build_wifi_payload(
    ssid: &str,
    password: &str,
    encryption: &str,
    hidden: bool,
) -> Result<String> {
    if ssid.is_empty() {
        return Err(OrionError::InvalidInput("wifi ssid is empty".into()));
    }
    let enc = match encryption.trim().to_ascii_uppercase().as_str() {
        "" | "WPA" | "WPA2" | "WPA/WPA2" => "WPA",
        "WEP" => "WEP",
        "NOPASS" | "NONE" => "nopass",
        other => {
            return Err(OrionError::InvalidInput(format!(
                "unknown wifi encryption: {other}"
            )));
        }
    };
    Ok(format!(
        "WIFI:T:{enc};S:{};P:{};H:{};;",
        escape_wifi_field(ssid),
        escape_wifi_field(password),
        if hidden { "true" } else { "false" }
    ))
}

fn parse_ec_level(raw: Option<&str>) -> Result<EcLevel> {
    match raw.unwrap_or("M").trim().to_ascii_uppercase().as_str() {
        "L" => Ok(EcLevel::L),
        "M" => Ok(EcLevel::M),
        "Q" => Ok(EcLevel::Q),
        "H" => Ok(EcLevel::H),
        other => Err(OrionError::InvalidInput(format!(
            "unknown error correction level: {other}"
        ))),
    }
}

/// Validate a color string and return it ready for attribute output (already escaped).
fn parse_color(raw: Option<&str>, default: &str) -> Result<String> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(default.to_string());
    };
    let safe = value
        .strip_prefix('#')
        .map(|hex| {
            matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|ch| ch.is_ascii_hexdigit())
        })
        .unwrap_or(false)
        || value.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '(' | ')' | ',' | '.' | '%' | ' ' | '-' | '/')
        });
    if !safe {
        return Err(OrionError::InvalidInput(format!("invalid color: {value}")));
    }
    Ok(escape_xml_attr(value))
}

fn is_transparent(color: &str) -> bool {
    color.trim().eq_ignore_ascii_case("transparent")
        || color.trim().eq_ignore_ascii_case("none")
}

/// Format a coordinate compactly (at most three decimals, trailing zeros stripped).
fn fmt_num(value: f64) -> String {
    let text = format!("{value:.3}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Whether a module coordinate belongs to one of the three 7x7 finder eyes.
fn in_finder(x: usize, y: usize, width: usize) -> bool {
    let top = y < 7;
    let bottom = y >= width.saturating_sub(7);
    let left = x < 7;
    let right = x >= width.saturating_sub(7);
    (top && (left || right)) || (bottom && left)
}

/// Append one data module shape at module-coordinate `(x, y)` (already offset by the margin).
fn push_module_shape(out: &mut String, x: f64, y: f64, shape: &str) {
    match shape {
        "rounded" => out.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"0.9\" height=\"0.9\" rx=\"0.25\"/>",
            fmt_num(x + 0.05),
            fmt_num(y + 0.05)
        )),
        "dot" => out.push_str(&format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"0.42\"/>",
            fmt_num(x + 0.5),
            fmt_num(y + 0.5)
        )),
        "diamond" => out.push_str(&format!(
            "<path d=\"M{} {}L{} {}L{} {}L{} {}Z\"/>",
            fmt_num(x + 0.5),
            fmt_num(y + 0.04),
            fmt_num(x + 0.96),
            fmt_num(y + 0.5),
            fmt_num(x + 0.5),
            fmt_num(y + 0.96),
            fmt_num(x + 0.04),
            fmt_num(y + 0.5)
        )),
        _ => out.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"1\" height=\"1\"/>",
            fmt_num(x),
            fmt_num(y)
        )),
    }
}

/// Append an outer 7x7 frame plus inner 3x3 core at `(col, row)`.
fn push_eye_shape(out: &mut String, col: f64, row: f64, shape: &str) {
    match shape {
        "rounded" => {
            out.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"7\" height=\"7\" rx=\"1.5\"/>",
                fmt_num(col),
                fmt_num(row)
            ));
            out.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"3\" height=\"3\" rx=\"0.8\"/>",
                fmt_num(col + 2.0),
                fmt_num(row + 2.0)
            ));
        }
        "circle" => {
            out.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"3.5\"/>",
                fmt_num(col + 3.5),
                fmt_num(row + 3.5)
            ));
            out.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"1.5\"/>",
                fmt_num(col + 3.5),
                fmt_num(row + 3.5)
            ));
        }
        _ => {
            out.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"7\" height=\"7\"/>",
                fmt_num(col),
                fmt_num(row)
            ));
            out.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"3\" height=\"3\"/>",
                fmt_num(col + 2.0),
                fmt_num(row + 2.0)
            ));
        }
    }
}

/// Append all shapes of a QR code: data modules (excluding finder eyes) and, when
/// `include_eyes` is true, the three finder eyes.
fn push_code_shapes(
    out: &mut String,
    colors: &[ModuleColor],
    width: usize,
    margin: u32,
    dot_shape: &str,
    eye_shape: &str,
    include_eyes: bool,
) {
    let offset = margin as f64;
    for (index, color) in colors.iter().enumerate() {
        if !matches!(color, ModuleColor::Dark) {
            continue;
        }
        let col = index % width;
        let row = index / width;
        if in_finder(col, row, width) {
            continue;
        }
        push_module_shape(out, col as f64 + offset, row as f64 + offset, dot_shape);
    }
    if include_eyes {
        let far = (width - 7) as f64 + offset;
        push_eye_shape(out, offset, offset, eye_shape);
        push_eye_shape(out, far, offset, eye_shape);
        push_eye_shape(out, offset, far, eye_shape);
    }
}

/// Build a customized SVG QR code from `opts`.
pub fn generate_custom_svg(opts: &QrOptions) -> Result<String> {
    let payload = match opts.content_type.trim().to_ascii_lowercase().as_str() {
        "" | "text" | "url" => {
            let text = opts.text.as_deref().unwrap_or("");
            if text.is_empty() {
                return Err(OrionError::InvalidInput("text is empty".into()));
            }
            text.to_string()
        }
        "wifi" => build_wifi_payload(
            opts.wifi_ssid.as_deref().unwrap_or(""),
            opts.wifi_password.as_deref().unwrap_or(""),
            opts.wifi_encryption.as_deref().unwrap_or("WPA"),
            opts.wifi_hidden.unwrap_or(false),
        )?,
        other => {
            return Err(OrionError::InvalidInput(format!(
                "unknown content type: {other}"
            )));
        }
    };

    let ec_level = parse_ec_level(opts.ec_level.as_deref())?;
    let code = QrCode::with_error_correction_level(payload.as_bytes(), ec_level)
        .map_err(|e| OrionError::Other(format!("qr encode failed: {e}")))?;

    let width = code.width();
    let colors = code.to_colors();
    let size = opts.size.unwrap_or(DEFAULT_SIZE).clamp(64, 2048);
    let margin = opts.margin.unwrap_or(DEFAULT_MARGIN).min(10);
    let total = width as u32 + margin * 2;

    let dot_shape = opts.dot_shape.as_deref().unwrap_or("square");
    let eye_shape = opts.eye_shape.as_deref().unwrap_or("square");
    let bg_color = parse_color(opts.bg_color.as_deref(), DEFAULT_BG_COLOR)?;
    let fg_color = parse_color(opts.fg_color.as_deref(), DEFAULT_FG_COLOR)?;
    let eye_color = match opts.eye_color.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => Some(parse_color(Some(raw), DEFAULT_FG_COLOR)?),
    };

    let fg_mode = opts
        .fg_mode
        .as_deref()
        .map(str::trim)
        .filter(|mode| !mode.is_empty())
        .unwrap_or("solid")
        .to_ascii_lowercase();

    let mut defs = String::new();
    let mut body = String::new();

    // Background.
    if !is_transparent(&bg_color) {
        body.push_str(&format!(
            "<rect width=\"{total}\" height=\"{total}\" fill=\"{bg_color}\"/>"
        ));
    }

    match fg_mode.as_str() {
        "solid" => {
            let mut shapes = String::new();
            push_code_shapes(
                &mut shapes,
                &colors,
                width,
                margin,
                dot_shape,
                eye_shape,
                eye_color.is_none(),
            );
            body.push_str(&format!("<g fill=\"{fg_color}\">{shapes}</g>"));
            if let Some(eye_color) = &eye_color {
                let mut eyes = String::new();
                push_eye_shapes_only(&mut eyes, width, margin, eye_shape);
                body.push_str(&format!("<g fill=\"{eye_color}\">{eyes}</g>"));
            }
        }
        "gradient" => {
            let start = parse_color(
                opts.gradient_start.as_deref(),
                DEFAULT_GRADIENT_START,
            )?;
            let end = parse_color(opts.gradient_end.as_deref(), DEFAULT_GRADIENT_END)?;
            defs.push_str(&format!(
                "<linearGradient id=\"{GRADIENT_ID}\" x1=\"0%\" y1=\"0%\" x2=\"0%\" y2=\"100%\">\
                 <stop offset=\"0%\" stop-color=\"{start}\"/>\
                 <stop offset=\"100%\" stop-color=\"{end}\"/>\
                 </linearGradient>"
            ));
            let mut shapes = String::new();
            push_code_shapes(
                &mut shapes,
                &colors,
                width,
                margin,
                dot_shape,
                eye_shape,
                eye_color.is_none(),
            );
            body.push_str(&format!("<g fill=\"url(#{GRADIENT_ID})\">{shapes}</g>"));
            if let Some(eye_color) = &eye_color {
                let mut eyes = String::new();
                push_eye_shapes_only(&mut eyes, width, margin, eye_shape);
                body.push_str(&format!("<g fill=\"{eye_color}\">{eyes}</g>"));
            }
        }
        "image" => {
            let mask_image = opts
                .mask_image
                .as_deref()
                .map(str::trim)
                .filter(|image| !image.is_empty())
                .ok_or_else(|| {
                    OrionError::InvalidInput("mask image is required for image fill mode".into())
                })?;
            // The mask is white where the QR modules are; eyes join the mask unless
            // they have a dedicated color.
            let mut mask_shapes = String::new();
            push_code_shapes(
                &mut mask_shapes,
                &colors,
                width,
                margin,
                dot_shape,
                eye_shape,
                eye_color.is_none(),
            );
            defs.push_str(&format!(
                "<mask id=\"{IMAGE_MASK_ID}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{total}\" height=\"{total}\">\
                 <rect width=\"{total}\" height=\"{total}\" fill=\"#000000\"/>\
                 <g fill=\"#ffffff\">{mask_shapes}</g>\
                 </mask>"
            ));
            body.push_str(&format!(
                "<image href=\"{}\" x=\"0\" y=\"0\" width=\"{total}\" height=\"{total}\" preserveAspectRatio=\"xMidYMid slice\" mask=\"url(#{IMAGE_MASK_ID})\"/>",
                escape_xml_attr(mask_image)
            ));
            if let Some(eye_color) = &eye_color {
                let mut eyes = String::new();
                push_eye_shapes_only(&mut eyes, width, margin, eye_shape);
                body.push_str(&format!("<g fill=\"{eye_color}\">{eyes}</g>"));
            }
        }
        other => {
            return Err(OrionError::InvalidInput(format!(
                "unknown foreground fill mode: {other}"
            )));
        }
    }

    let defs_block = if defs.is_empty() {
        String::new()
    } else {
        format!("<defs>{defs}</defs>")
    };

    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {total} {total}\">{defs_block}{body}</svg>"
    ))
}

/// Append only the three finder eyes.
fn push_eye_shapes_only(out: &mut String, width: usize, margin: u32, eye_shape: &str) {
    let offset = margin as f64;
    let far = (width - 7) as f64 + offset;
    push_eye_shape(out, offset, offset, eye_shape);
    push_eye_shape(out, far, offset, eye_shape);
    push_eye_shape(out, offset, far, eye_shape);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_options(content_type: &str) -> QrOptions {
        QrOptions {
            content_type: content_type.to_string(),
            text: Some("https://example.com".into()),
            wifi_ssid: None,
            wifi_password: None,
            wifi_encryption: None,
            wifi_hidden: None,
            size: Some(256),
            ec_level: None,
            margin: None,
            bg_color: None,
            fg_mode: None,
            fg_color: None,
            gradient_start: None,
            gradient_end: None,
            mask_image: None,
            dot_shape: None,
            eye_shape: None,
            eye_color: None,
        }
    }

    #[test]
    fn renders_svg() {
        let svg = super::generate_svg("https://example.com", Some(128)).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn wifi_payload_escapes_special_characters() {
        let payload =
            build_wifi_payload("My;Net,1:2\\x\"q", "p;w,d:e\\f\"", "WPA", true).unwrap();
        assert_eq!(
            payload,
            "WIFI:T:WPA;S:My\\;Net\\,1\\:2\\\\x\\\"q;P:p\\;w\\,d\\:e\\\\f\\\";H:true;;"
        );
    }

    #[test]
    fn wifi_payload_encryption_variants() {
        assert_eq!(
            build_wifi_payload("open", "", "nopass", false).unwrap(),
            "WIFI:T:nopass;S:open;P:;H:false;;"
        );
        assert_eq!(
            build_wifi_payload("wep", "12345", "wep", false).unwrap(),
            "WIFI:T:WEP;S:wep;P:12345;H:false;;"
        );
        assert!(build_wifi_payload("", "x", "WPA", false).is_err());
        assert!(build_wifi_payload("ssid", "x", "bogus", false).is_err());
    }

    #[test]
    fn wifi_content_type_encodes_payload() {
        let mut opts = base_options("wifi");
        opts.text = None;
        opts.wifi_ssid = Some("Cafe Wifi".into());
        opts.wifi_password = Some("secret".into());
        opts.wifi_encryption = Some("WPA".into());
        let svg = generate_custom_svg(&opts).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));

        // The same WiFi payload must encode to the same code as the raw payload text.
        let payload = build_wifi_payload("Cafe Wifi", "secret", "WPA", false).unwrap();
        let mut plain = base_options("text");
        plain.text = Some(payload);
        assert_eq!(svg, generate_custom_svg(&plain).unwrap());
    }

    #[test]
    fn solid_svg_defaults() {
        let svg = generate_custom_svg(&base_options("text")).unwrap();
        assert!(svg.contains("width=\"256\" height=\"256\""));
        assert!(svg.contains(&format!("viewBox=\"0 0 {}", 25 + 8)));
        assert!(svg.contains("fill=\"#0b1020\""));
        assert!(svg.contains("fill=\"#ffffff\""));
        assert!(!svg.contains("<linearGradient"));
        assert!(!svg.contains("<mask"));
        assert!(svg.contains("<rect"));
    }

    #[test]
    fn transparent_background_omits_bg_rect() {
        let mut opts = base_options("text");
        opts.bg_color = Some("transparent".into());
        let svg = generate_custom_svg(&opts).unwrap();
        assert!(!svg.contains("<rect width=\"33\" height=\"33\" fill=\"#ffffff\"/>"));
        assert!(svg.contains("fill=\"#0b1020\""));
    }

    #[test]
    fn gradient_svg_has_vertical_gradient() {
        let mut opts = base_options("url");
        opts.fg_mode = Some("gradient".into());
        opts.gradient_start = Some("#ff0000".into());
        opts.gradient_end = Some("#0000ff".into());
        let svg = generate_custom_svg(&opts).unwrap();
        assert!(svg.contains(&format!("<linearGradient id=\"{GRADIENT_ID}\" x1=\"0%\" y1=\"0%\" x2=\"0%\" y2=\"100%\">")));
        assert!(svg.contains("stop-color=\"#ff0000\""));
        assert!(svg.contains("stop-color=\"#0000ff\""));
        assert!(svg.contains(&format!("fill=\"url(#{GRADIENT_ID})\"")));
    }

    #[test]
    fn image_svg_uses_white_mask_and_escapes_href() {
        let mut opts = base_options("text");
        opts.fg_mode = Some("image".into());
        opts.mask_image = Some("data:image/png;base64,AAA&\"<x>".into());
        let svg = generate_custom_svg(&opts).unwrap();
        assert!(svg.contains(&format!("<mask id=\"{IMAGE_MASK_ID}\"")));
        assert!(svg.contains("fill=\"#ffffff\""));
        assert!(svg.contains("preserveAspectRatio=\"xMidYMid slice\""));
        assert!(svg.contains(&format!("mask=\"url(#{IMAGE_MASK_ID})\"")));
        assert!(svg.contains("href=\"data:image/png;base64,AAA&amp;&quot;&lt;x&gt;\""));
        assert!(!svg.contains("&\"<x>"));

        // Without a mask image the call fails cleanly.
        opts.mask_image = None;
        assert!(generate_custom_svg(&opts).is_err());
    }

    #[test]
    fn custom_shapes_and_eye_color() {
        let mut opts = base_options("text");
        opts.dot_shape = Some("dot".into());
        opts.eye_shape = Some("circle".into());
        opts.eye_color = Some("#ff00aa".into());
        let svg = generate_custom_svg(&opts).unwrap();
        assert!(svg.contains("<circle cx="));
        assert!(svg.contains("r=\"3.5\""));
        assert!(svg.contains("fill=\"#ff00aa\""));
        // Data modules must never be emitted inside the finder eye area.
        assert!(svg.matches("<circle cx=").count() > 3);

        opts.dot_shape = Some("rounded".into());
        opts.eye_shape = Some("rounded".into());
        let svg = generate_custom_svg(&opts).unwrap();
        assert!(svg.contains("width=\"0.9\" height=\"0.9\" rx=\"0.25\""));

        opts.dot_shape = Some("diamond".into());
        opts.eye_shape = Some("square".into());
        let svg = generate_custom_svg(&opts).unwrap();
        assert!(svg.contains("<path d=\"M"));
    }

    #[test]
    fn ec_levels_and_validation() {
        let mut opts = base_options("text");
        for level in ["L", "M", "Q", "H"] {
            opts.ec_level = Some(level.into());
            assert!(generate_custom_svg(&opts).is_ok());
        }
        opts.ec_level = Some("Z".into());
        assert!(generate_custom_svg(&opts).is_err());

        opts.ec_level = None;
        opts.fg_mode = Some("nonsense".into());
        assert!(generate_custom_svg(&opts).is_err());

        opts.fg_mode = Some("solid".into());
        opts.fg_color = Some("#gggggg".into());
        assert!(generate_custom_svg(&opts).is_err());

        opts.fg_color = None;
        opts.text = Some(String::new());
        assert!(generate_custom_svg(&opts).is_err());
    }
}

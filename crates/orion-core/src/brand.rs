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
//! Unified brand registry.
//!
//! `brand.json` at the repository root is the single source of truth for proper
//! nouns, brand identities, and repository/attribution URLs. It is embedded at
//! compile time so the core stays self-contained at runtime.

use std::sync::OnceLock;

use serde::Deserialize;

/// Raw contents of `brand.json`, embedded at compile time.
const BRAND_JSON: &str = include_str!("../../../brand.json");

/// Omini SVG wordmark, embedded so the offline LAN share page needs no external
/// requests.
const LOGO_SVG: &str = include_str!("../../../src/assets/logo.svg");

/// Organisation identity.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgBrand {
    pub name: String,
}

/// Product (Omini ORION) identity and repository links.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductBrand {
    pub name: String,
    pub full_name: String,
    pub repo_url: String,
    pub repo_git_url: String,
}

/// Omini Net (LAN transfer) identity and attribution.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OminiNetBrand {
    pub name: String,
    pub broadcast_prefix: String,
    pub powered_by_text: String,
    pub powered_by_url: String,
}

/// Omini Chat Net (centralized chat storage & sync hub) identity.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OminiChatNetBrand {
    pub name: String,
    pub chat_product_name: String,
}

/// Brand configuration loaded from `brand.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct BrandConfig {
    pub org: OrgBrand,
    pub product: ProductBrand,
    #[serde(rename = "ominiNet")]
    pub omini_net: OminiNetBrand,
    #[serde(rename = "ominiChatNet")]
    pub omini_chat_net: OminiChatNetBrand,
}

static BRAND: OnceLock<BrandConfig> = OnceLock::new();

/// Returns the parsed `brand.json` configuration, loading it on first use.
///
/// `brand.json` is a compile-time dependency, so a parse failure is a build-time
/// mistake; it panics with a clear message instead of returning a broken value.
pub fn get() -> &'static BrandConfig {
    BRAND.get_or_init(|| {
        serde_json::from_str(BRAND_JSON).expect("brand.json must be valid brand configuration")
    })
}

/// Returns the Omini SVG wordmark as a string, ready to be embedded in HTML.
pub fn logo_svg() -> &'static str {
    LOGO_SVG
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_brand_registry() {
        let brand = get();
        assert_eq!(brand.org.name, "Omini");
        assert_eq!(brand.product.name, "Omini ORION");
        assert_eq!(
            brand.product.full_name,
            "Omini Omni-domain Runtime & Intelligent Orchestration Nexus"
        );
        assert_eq!(brand.product.repo_url, "https://github.com/ai-1903/omini-orion");
        assert_eq!(
            brand.product.repo_git_url,
            "https://github.com/ai-1903/omini-orion.git"
        );
        assert_eq!(brand.omini_net.name, "Omini Net");
        assert_eq!(brand.omini_net.broadcast_prefix, "Omini Net | ");
        assert_eq!(brand.omini_net.powered_by_text, "Powered by Omini Net");
        assert_eq!(
            brand.omini_net.powered_by_url,
            "https://github.com/ai-1903/omini-orion"
        );
        assert_eq!(brand.omini_chat_net.name, "Omini Chat Net");
        assert_eq!(brand.omini_chat_net.chat_product_name, "Omini Chat");
    }

    #[test]
    fn logo_is_embedded() {
        let svg = logo_svg();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("Omini"));
    }
}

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
//! JSON / YAML Studio: format, validate and convert JSON and YAML documents.

use serde::Serialize;

use crate::{OrionError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocFormat {
    Json,
    Yaml,
}

impl DocFormat {
    pub fn from_name(name: &str) -> Result<Self> {
        match name.to_ascii_lowercase().as_str() {
            "json" => Ok(Self::Json),
            "yaml" | "yml" => Ok(Self::Yaml),
            other => Err(OrionError::InvalidInput(format!("unknown format: {other}"))),
        }
    }

    /// Guess a format from a file extension.
    pub fn from_path(path: &std::path::Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "json" => Some(Self::Json),
            "yaml" | "yml" => Some(Self::Yaml),
            _ => None,
        }
    }
}

fn parse_json(text: &str) -> Result<serde_json::Value> {
    serde_json::from_str(text).map_err(|e| OrionError::Parse(format!("JSON: {e}")))
}

fn parse_yaml(text: &str) -> Result<serde_yaml_ng::Value> {
    serde_yaml_ng::from_str(text).map_err(|e| OrionError::Parse(format!("YAML: {e}")))
}

/// Reformat / pretty-print a document. Returns an error if it does not parse.
pub fn format(format: DocFormat, text: &str) -> Result<String> {
    match format {
        DocFormat::Json => {
            let value = parse_json(text)?;
            Ok(serde_json::to_string_pretty(&value).map_err(|e| OrionError::Other(e.to_string()))?)
        }
        DocFormat::Yaml => {
            let value = parse_yaml(text)?;
            serde_yaml_ng::to_string(&value).map_err(|e| OrionError::Other(e.to_string()))
        }
    }
}

/// Convert between JSON and YAML.
pub fn convert(from: DocFormat, to: DocFormat, text: &str) -> Result<String> {
    if from == to {
        return format(from, text);
    }
    match (from, to) {
        (DocFormat::Json, DocFormat::Yaml) => {
            let value = parse_json(text)?;
            serde_yaml_ng::to_string(&value).map_err(|e| OrionError::Other(e.to_string()))
        }
        (DocFormat::Yaml, DocFormat::Json) => {
            let value = parse_yaml(text)?;
            let json: serde_json::Value = serde_yaml_ng::from_value(value)
                .map_err(|e| OrionError::Parse(format!("YAML is not JSON-compatible: {e}")))?;
            Ok(serde_json::to_string_pretty(&json).map_err(|e| OrionError::Other(e.to_string()))?)
        }
        _ => unreachable!(),
    }
}

/// Validate a document. Returns the detected format name on success.
pub fn validate(format: DocFormat, text: &str) -> Result<String> {
    match format {
        DocFormat::Json => {
            parse_json(text)?;
            Ok("json".into())
        }
        DocFormat::Yaml => {
            parse_yaml(text)?;
            Ok("yaml".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_to_yaml_and_back() {
        let yaml = convert(DocFormat::Json, DocFormat::Yaml, r#"{"a":1,"b":[2,3]}"#).unwrap();
        assert!(yaml.contains("a: 1"));
        let json = convert(DocFormat::Yaml, DocFormat::Json, &yaml).unwrap();
        assert!(json.contains("\"a\": 1"));
    }

    #[test]
    fn invalid_json_errors() {
        assert!(validate(DocFormat::Json, "{not json").is_err());
    }
}

use crate::models::collection::Collection;
use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::str::FromStr;

const MAX_IMPORT_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn read_import_file(path: &Path) -> Result<String> {
    let metadata =
        fs::symlink_metadata(path).with_context(|| format!("Read import {}", path.display()))?;
    anyhow::ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "Import must be a regular file, not a symlink"
    );
    let mut content = String::new();
    fs::File::open(path)?
        .take(MAX_IMPORT_BYTES + 1)
        .read_to_string(&mut content)?;
    anyhow::ensure!(
        content.len() as u64 <= MAX_IMPORT_BYTES,
        "Import exceeds 16 MiB limit"
    );
    Ok(content)
}

pub fn expand_path(input: &str) -> Result<std::path::PathBuf> {
    let input = input.trim();
    let input = input
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| input.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(input);
    anyhow::ensure!(!input.is_empty(), "Import path cannot be empty");
    Ok(if let Some(relative) = input.strip_prefix("~/") {
        dirs::home_dir()
            .context("Cannot expand ~ without a home directory")?
            .join(relative)
    } else {
        input.into()
    })
}

pub mod bruno;
pub mod common;
pub mod insomnia;
pub mod openapi;
pub mod postman;
pub mod yaak;

#[derive(Debug, Clone)]
pub struct ImportBundle {
    pub collection: Collection,
    pub environments: Vec<ImportedEnvironment>,
    pub cookies: Vec<ImportedCookie>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedEnvironment {
    pub name: String,
    pub variables: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedCookie {
    pub url: String,
    pub cookie: String,
}

impl ImportBundle {
    pub fn collection_only(collection: Collection) -> Self {
        Self {
            collection,
            environments: Vec::new(),
            cookies: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Postman,
    Insomnia,
    OpenApi,
    Bruno,
    Yaak,
}

impl ImportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            ImportFormat::Postman => "postman",
            ImportFormat::Insomnia => "insomnia",
            ImportFormat::OpenApi => "openapi",
            ImportFormat::Bruno => "bruno",
            ImportFormat::Yaak => "yaak",
        }
    }
}

impl fmt::Display for ImportFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ImportFormat {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "postman" | "pm" => Ok(ImportFormat::Postman),
            "insomnia" | "ins" => Ok(ImportFormat::Insomnia),
            "openapi" | "open-api" | "open_api" | "oas" => Ok(ImportFormat::OpenApi),
            "bruno" | "bru" => Ok(ImportFormat::Bruno),
            "yaak" | "yark" => Ok(ImportFormat::Yaak),
            other => Err(anyhow!("Unsupported import format: {}", other)),
        }
    }
}

pub fn import_from_file(format: ImportFormat, path: &Path) -> Result<Collection> {
    Ok(import_bundle_from_file(format, path)?.collection)
}

pub fn import_bundle_from_file(format: ImportFormat, path: &Path) -> Result<ImportBundle> {
    let bundle = if format == ImportFormat::Bruno {
        bruno::import_bundle_from_file(path)?
    } else {
        return parse_bundle_from_str(format, &read_import_file(path)?);
    };
    validate_bundle(bundle)
}

pub fn import_auto_from_file(path: &Path) -> Result<(ImportFormat, Collection)> {
    let (format, bundle) = import_auto_bundle_from_file(path)?;
    Ok((format, bundle.collection))
}

pub fn import_auto_bundle_from_file(path: &Path) -> Result<(ImportFormat, ImportBundle)> {
    let format = detect_format(path)?;
    let bundle = import_bundle_from_file(format, path)?;
    Ok((format, bundle))
}

pub fn detect_format(path: &Path) -> Result<ImportFormat> {
    if path.is_dir() {
        return detect_directory_format(path);
    }

    if path.extension().and_then(|extension| extension.to_str()) == Some("bru") {
        return Ok(ImportFormat::Bruno);
    }

    let content = read_import_file(path).with_context(|| {
        format!(
            "Failed to read import file for detection: {}",
            path.display()
        )
    })?;
    detect_format_from_str(&content)
}

pub fn detect_format_from_str(content: &str) -> Result<ImportFormat> {
    anyhow::ensure!(
        content.len() as u64 <= MAX_IMPORT_BYTES,
        "Import exceeds 16 MiB limit"
    );
    if let Ok(yaml) = openapi::read_yaml(content) {
        if yaml.get("openapi").is_some() || yaml.get("swagger").is_some() {
            return Ok(ImportFormat::OpenApi);
        }
    }

    let json: serde_json::Value = serde_json::from_str(content)
        .context("Could not parse import file as JSON or OpenAPI YAML")?;

    if json.get("openapi").is_some() || json.get("swagger").is_some() {
        return Ok(ImportFormat::OpenApi);
    }

    if json
        .get("info")
        .and_then(|info| info.get("schema"))
        .and_then(|schema| schema.as_str())
        .is_some_and(|schema| schema.contains("schema.getpostman.com"))
        || (json.get("info").is_some() && json.get("item").is_some())
    {
        return Ok(ImportFormat::Postman);
    }

    if json
        .get("resources")
        .and_then(|resources| resources.get("httpRequests"))
        .is_some()
    {
        return Ok(ImportFormat::Yaak);
    }

    if json.get("resources").is_some()
        && json
            .get("__export_format")
            .or_else(|| json.get("_type"))
            .is_some()
    {
        return Ok(ImportFormat::Insomnia);
    }

    Err(anyhow!("Could not detect import format"))
}

fn detect_directory_format(path: &Path) -> Result<ImportFormat> {
    if contains_bru_files(path)? {
        Ok(ImportFormat::Bruno)
    } else {
        Err(anyhow!(
            "Could not detect import format for directory '{}'",
            path.display()
        ))
    }
}

fn contains_bru_files(path: &Path) -> Result<bool> {
    contains_bru_files_at_depth(path, 0)
}

fn contains_bru_files_at_depth(path: &Path, depth: usize) -> Result<bool> {
    anyhow::ensure!(depth <= 32, "Import directory nesting exceeds 32 levels");
    anyhow::ensure!(
        !fs::symlink_metadata(path)?.file_type().is_symlink(),
        "Import directories must not be symlinks"
    );
    for entry in fs::read_dir(path)
        .with_context(|| format!("Failed to read import directory: {}", path.display()))?
    {
        let entry = entry?;
        let entry_path = entry.path();
        anyhow::ensure!(
            !entry.file_type()?.is_symlink(),
            "Import directory contains a symlink"
        );
        if entry_path.is_dir() {
            if contains_bru_files_at_depth(&entry_path, depth + 1)? {
                return Ok(true);
            }
        } else if entry_path
            .extension()
            .and_then(|extension| extension.to_str())
            == Some("bru")
        {
            return Ok(true);
        }
    }

    Ok(false)
}

pub fn parse_from_str(format: ImportFormat, content: &str) -> Result<Collection> {
    Ok(parse_bundle_from_str(format, content)?.collection)
}

pub fn parse_bundle_from_str(format: ImportFormat, content: &str) -> Result<ImportBundle> {
    anyhow::ensure!(
        content.len() as u64 <= MAX_IMPORT_BYTES,
        "Import exceeds 16 MiB limit"
    );
    if format != ImportFormat::Bruno {
        let value: serde_json::Value = if format == ImportFormat::OpenApi {
            openapi::read_yaml(content).context("Invalid OpenAPI document")?
        } else {
            serde_json::from_str(content).context("Invalid import JSON")?
        };
        validate_execution_metadata(&value)?;
    }
    let bundle = match format {
        ImportFormat::Postman => postman::parse_bundle_from_str(content),
        ImportFormat::Insomnia => insomnia::parse_bundle_from_str(content),
        ImportFormat::OpenApi => openapi::parse_bundle_from_str(content),
        ImportFormat::Bruno => bruno::parse_from_str(content).map(ImportBundle::collection_only),
        ImportFormat::Yaak => yaak::parse_bundle_from_str(content),
    }?;
    validate_bundle(bundle)
}

fn validate_bundle(bundle: ImportBundle) -> Result<ImportBundle> {
    for warning in &bundle.warnings {
        anyhow::ensure!(
            !warning.to_ascii_lowercase().contains("unsupported")
                && !warning.contains("Unresolved OpenAPI reference"),
            "Cannot preserve imported request behavior: {warning}"
        );
    }
    anyhow::ensure!(
        !bundle.collection.info.name.trim().is_empty(),
        "Collection name cannot be empty"
    );
    for item in &bundle.collection.requests {
        if let crate::models::CollectionItem::Request(saved) = item {
            anyhow::ensure!(
                crate::app::HttpMethod::parse(&saved.request.method).is_some(),
                "Unsupported HTTP method: {}",
                saved.request.method
            );
            anyhow::ensure!(
                !saved.request.url.trim().is_empty(),
                "Request '{}' has no URL",
                saved.name
            );
            if let Some(crate::models::RequestBodyKind::Multipart { parts }) =
                &saved.request.body_kind
            {
                anyhow::ensure!(!parts.iter().any(|part| matches!(part, crate::models::MultipartPart::File { .. })), "Imported file uploads require explicit local file selection and are not supported");
            }
        }
    }
    Ok(bundle)
}

pub(crate) fn validate_parent_links<'a>(
    links: impl Iterator<Item = (&'a str, Option<&'a str>)>,
) -> Result<()> {
    let mut parents = HashMap::new();
    for (id, parent) in links {
        anyhow::ensure!(
            parents.insert(id, parent).is_none(),
            "Duplicate resource ID: {id}"
        );
    }
    for id in parents.keys() {
        let mut seen = std::collections::HashSet::new();
        let mut current = Some(*id);
        while let Some(id) = current {
            anyhow::ensure!(
                seen.len() < 128 && seen.insert(id),
                "Cyclic or excessively nested resource parents"
            );
            current = *parents
                .get(id)
                .with_context(|| format!("Missing parent resource: {id}"))?;
        }
    }
    Ok(())
}

fn validate_execution_metadata(value: &serde_json::Value) -> Result<()> {
    match value {
        serde_json::Value::Object(map) => {
            if map.get("disabled").and_then(|v| v.as_bool()) == Some(true) {
                return Ok(());
            }
            for (key, value) in map {
                if matches!(
                    key.as_str(),
                    "script"
                        | "scripts"
                        | "preRequestScript"
                        | "afterResponseScript"
                        | "pre_request_script"
                        | "post_request_script"
                        | "proxy"
                        | "certificate"
                        | "protocolProfileBehavior"
                ) {
                    let empty = value.is_null()
                        || value.as_str().is_some_and(|s| s.trim().is_empty())
                        || value.as_array().is_some_and(|a| a.is_empty())
                        || value.as_object().is_some_and(|o| o.is_empty());
                    anyhow::ensure!(empty, "Unsupported execution setting: {key}");
                }
                if matches!(key.as_str(), "fileName" | "filePath" | "file_path" | "src")
                    && !value.is_null()
                {
                    anyhow::bail!("Imported file references require explicit local file selection and are not supported");
                }
                validate_execution_metadata(value)?;
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                validate_execution_metadata(value)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CollectionItem;

    #[test]
    fn parses_supported_import_formats() {
        assert_eq!(
            "postman".parse::<ImportFormat>().unwrap(),
            ImportFormat::Postman
        );
        assert_eq!("pm".parse::<ImportFormat>().unwrap(), ImportFormat::Postman);
        assert_eq!(
            "insomnia".parse::<ImportFormat>().unwrap(),
            ImportFormat::Insomnia
        );
        assert_eq!(
            "ins".parse::<ImportFormat>().unwrap(),
            ImportFormat::Insomnia
        );
        assert_eq!(
            "openapi".parse::<ImportFormat>().unwrap(),
            ImportFormat::OpenApi
        );
        assert_eq!(
            "oas".parse::<ImportFormat>().unwrap(),
            ImportFormat::OpenApi
        );
        assert_eq!(
            "bruno".parse::<ImportFormat>().unwrap(),
            ImportFormat::Bruno
        );
        assert_eq!("bru".parse::<ImportFormat>().unwrap(), ImportFormat::Bruno);
        assert_eq!("yaak".parse::<ImportFormat>().unwrap(), ImportFormat::Yaak);
        assert_eq!("yark".parse::<ImportFormat>().unwrap(), ImportFormat::Yaak);
        assert!("curl".parse::<ImportFormat>().is_err());
    }

    #[test]
    fn detects_json_import_formats() {
        assert_eq!(
            detect_format_from_str(r#"{ "openapi": "3.0.3", "info": { "title": "API" } }"#)
                .unwrap(),
            ImportFormat::OpenApi
        );
        assert_eq!(
            detect_format_from_str(r#"{ "info": { "name": "API" }, "item": [] }"#).unwrap(),
            ImportFormat::Postman
        );
        assert_eq!(
            detect_format_from_str(
                r#"{ "_type": "export", "__export_format": 4, "resources": [] }"#
            )
            .unwrap(),
            ImportFormat::Insomnia
        );
        assert_eq!(
            detect_format_from_str(r#"{ "resources": { "httpRequests": [] } }"#).unwrap(),
            ImportFormat::Yaak
        );
        assert!(detect_format_from_str(r#"{ "unknown": true }"#).is_err());
    }

    #[test]
    fn dispatches_postman_parser() {
        let json = r#"
{
  "info": { "name": "Dispatch Collection" },
  "item": [
    {
      "name": "Ping",
      "request": {
        "method": "GET",
        "url": "https://example.com/ping"
      }
    }
  ]
}
        "#;

        let collection =
            parse_from_str(ImportFormat::Postman, json).expect("postman collection should parse");

        assert_eq!(collection.info.name, "Dispatch Collection");
        assert_eq!(collection.requests.len(), 1);

        let request = match &collection.requests[0] {
            CollectionItem::Request(request) => request,
            CollectionItem::Folder(_) => panic!("expected request item"),
        };

        assert_eq!(request.name, "Ping");
        assert_eq!(request.request.method, "GET");
        assert_eq!(request.request.url, "https://example.com/ping");
    }
}

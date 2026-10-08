//! Postman bundle metadata around the strict, shared collection converter.
use super::{ImportBundle, ImportedCookie, ImportedEnvironment};
use crate::models::Collection;
use anyhow::{Context, Result};
use serde_json::Value;
use std::{collections::HashMap, path::Path};

pub fn import_from_file(path: &Path) -> Result<Collection> {
    Ok(import_bundle_from_file(path)?.collection)
}

pub fn import_bundle_from_file(path: &Path) -> Result<ImportBundle> {
    let content = super::read_import_file(path)?;
    parse_bundle_from_str(&content)
}

pub fn parse_from_str(content: &str) -> Result<Collection> {
    Ok(parse_bundle_from_str(content)?.collection)
}

pub fn parse_bundle_from_str(content: &str) -> Result<ImportBundle> {
    let collection = crate::data::postman::parse_from_str(content)?;
    let value: Value = serde_json::from_str(content)?;
    let variables = crate::data::postman::read_variables(value.get("variable"))?;
    let mut bundle = ImportBundle::collection_only(collection);
    if !variables.is_empty() {
        bundle.environments.push(ImportedEnvironment {
            name: format!("{} Environment", bundle.collection.info.name),
            variables: variables.clone(),
        });
    }
    if let Some(url) = variables.get("base_url") {
        collect_cookies(value.get("cookie"), url, &variables, &mut bundle)?;
    }
    collect_items(value.get("item"), &variables, &mut bundle)?;
    Ok(bundle)
}

fn collect_items(
    items: Option<&Value>,
    inherited: &HashMap<String, String>,
    bundle: &mut ImportBundle,
) -> Result<()> {
    for item in items.and_then(Value::as_array).into_iter().flatten() {
        let mut variables = inherited.clone();
        variables.extend(crate::data::postman::read_variables(item.get("variable"))?);
        if let Some(request) = item.get("request").filter(|r| r.is_object()) {
            if let Some(value) = request.get("url") {
                let url = crate::data::postman::extract_url(value, &variables)?;
                collect_cookies(item.get("cookie"), &url, &variables, bundle)?;
                collect_cookies(request.get("cookie"), &url, &variables, bundle)?;
            }
        }
        collect_items(item.get("item"), &variables, bundle)?;
    }
    Ok(())
}

fn collect_cookies(
    source: Option<&Value>,
    url: &str,
    variables: &HashMap<String, String>,
    bundle: &mut ImportBundle,
) -> Result<()> {
    for cookie in source.and_then(Value::as_array).into_iter().flatten() {
        if cookie.get("disabled").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let name = cookie
            .get("name")
            .or_else(|| cookie.get("key"))
            .and_then(Value::as_str)
            .context("Cookie has no name")?;
        let value = cookie.get("value").and_then(Value::as_str).unwrap_or("");
        let mut text = format!("{}={}", name, value);
        for (field, attribute) in [("path", "Path"), ("domain", "Domain")] {
            if let Some(value) = cookie.get(field).and_then(Value::as_str) {
                text.push_str(&format!("; {}={}", attribute, value));
            }
        }
        let text = crate::utils::variables::substitute(&text, variables);
        let url = crate::utils::variables::substitute(url, variables);
        if url.contains("{{") {
            bundle
                .warnings
                .push("Cookie with an unresolved URL was not added to the session jar".into());
        } else {
            bundle.cookies.push(ImportedCookie { url, cookie: text });
        }
    }
    Ok(())
}
